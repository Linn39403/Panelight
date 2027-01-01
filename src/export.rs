use crate::{book::Book, detect, progress};
use image::{codecs::jpeg::JpegEncoder, imageops};
use std::{
    fs::File,
    io::{Cursor, Write},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};
use zip::{ZipWriter, write::SimpleFileOptions};

/// Exports every detected (or manually edited) panel as a JPEG inside a standard CBZ archive.
/// Using JPEG keeps large compendiums well under the 4 GiB ZIP32 limit for broad reader compatibility.
pub fn panels_to_cbz(
    book: &Book,
    layouts: &progress::Layouts,
    rtl: bool,
    ai: bool,
    out: &Path,
    done_pages: Option<&AtomicUsize>,
) -> Result<usize, String> {
    let file = File::create(out).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(false);
    let mut reader = book.reader();
    let mut count = 0usize;
    for page_idx in 0..book.len() {
        if let Some(progress) = done_pages {
            progress.store(page_idx + 1, Ordering::Relaxed);
        }
        let (image, _) = reader.page_limited(page_idx, 4096)?;
        let (w, h) = image.dimensions();
        let mut panels = if let Some(saved) = layouts.get(&page_idx)
            && let Some(scaled) = saved.scaled_to([w as usize, h as usize])
        {
            scaled
        } else {
            let mut found = detect::detect(&image, ai)?;
            detect::order(&mut found, rtl);
            found
        };
        if panels.is_empty() {
            panels.push([0, 0, w, h]);
        }
        for (pi, [l, t, r, b]) in panels.into_iter().enumerate() {
            let cw = r.saturating_sub(l).min(w.saturating_sub(l));
            let ch = b.saturating_sub(t).min(h.saturating_sub(t));
            if cw == 0 || ch == 0 {
                continue;
            }
            let crop = imageops::crop_imm(&image, l, t, cw, ch).to_image();
            let mut buf = Cursor::new(Vec::new());
            JpegEncoder::new_with_quality(&mut buf, 90)
                .encode_image(&crop)
                .map_err(|e| e.to_string())?;
            let name = format!("{:04}_{:02}.jpg", page_idx + 1, pi + 1);
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(buf.get_ref()).map_err(|e| e.to_string())?;
            count += 1;
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(count)
}
