use crate::{book::Book, detect, progress};
use image::{ImageFormat, codecs::jpeg::JpegEncoder, imageops};
use std::{
    fs::{self, File},
    io::{Cursor, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Cbz,
    Cbt,
    Folder,
}

impl ExportFormat {
    pub fn is_archive(self) -> bool {
        !matches!(self, Self::Folder)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageEncoding {
    Jpeg(u8),
    Png,
}

impl ImageEncoding {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Jpeg(_) => "jpg",
            Self::Png => "png",
        }
    }
}

/// Parses comma-separated 1-based page numbers and inclusive `start-end` ranges
/// (for example `"1-20, 42"`) into a sorted, deduplicated 0-based page list.
pub fn parse_page_range(spec: &str, total: usize) -> Result<Vec<usize>, String> {
    if total == 0 {
        return Err("This comic has no pages.".into());
    }
    if spec.trim().is_empty() {
        return Err("Enter a page or range (e.g. 1-20, 42).".into());
    }
    let mut pages = Vec::new();
    for raw in spec.split(',') {
        let part = raw.trim();
        if part.is_empty() {
            return Err("Empty entry in page range.".into());
        }
        if let Some((start_s, end_s)) = part.split_once('-') {
            let start = start_s
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("Invalid page number \"{part}\"."))?;
            let end = end_s
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("Invalid page number \"{part}\"."))?;
            if start == 0 || end == 0 {
                return Err("Page numbers start at 1.".into());
            }
            if start > total || end > total {
                return Err(format!("Page range \"{part}\" exceeds {total} pages."));
            }
            if start > end {
                return Err(format!("Reversed page range \"{part}\"."));
            }
            pages.extend((start - 1)..end);
        } else {
            let page = part
                .parse::<usize>()
                .map_err(|_| format!("Invalid page number \"{part}\"."))?;
            if page == 0 {
                return Err("Page numbers start at 1.".into());
            }
            if page > total {
                return Err(format!("Page {page} exceeds {total} pages."));
            }
            pages.push(page - 1);
        }
    }
    pages.sort_unstable();
    pages.dedup();
    Ok(pages)
}

enum Sink<W: Write + Seek = File> {
    Zip(Box<ZipWriter<W>>, SimpleFileOptions),
    Tar(Box<tar::Builder<W>>),
    Folder(PathBuf),
}

impl<W: Write + Seek> Sink<W> {
    fn write_entry(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        match self {
            Self::Zip(zip, options) => {
                zip.start_file(name, *options).map_err(|e| e.to_string())?;
                zip.write_all(bytes).map_err(|e| e.to_string())
            }
            Self::Tar(builder) => {
                let mut header = tar::Header::new_gnu();
                header.set_size(bytes.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder
                    .append_data(&mut header, name, bytes)
                    .map_err(|e| e.to_string())
            }
            Self::Folder(dir) => {
                let path = dir.join(name);
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .map_err(|e| {
                        if e.kind() == std::io::ErrorKind::AlreadyExists {
                            format!("Cannot overwrite existing file {name}: {e}")
                        } else {
                            e.to_string()
                        }
                    })?;
                file.write_all(bytes).map_err(|e| e.to_string())
            }
        }
    }

    fn finish(self) -> Result<(), String> {
        match self {
            Self::Zip(zip, _) => zip.finish().map(|_| ()).map_err(|e| e.to_string()),
            Self::Tar(mut builder) => builder.finish().map_err(|e| e.to_string()),
            Self::Folder(_) => Ok(()),
        }
    }
}

// Keep the approved file open so a different file at the same path does
// not inherit the user's confirmation while a long export is running.
pub fn replacement(src: &Path, out: &Path) -> Result<same_file::Handle, String> {
    let metadata = fs::symlink_metadata(out).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Choose a regular file, not a directory or symbolic link.".into());
    }
    let target = same_file::Handle::from_path(out).map_err(|e| e.to_string())?;
    if !src.is_dir() && target == same_file::Handle::from_path(src).map_err(|e| e.to_string())? {
        return Err("Cannot replace the open comic. Choose another file.".into());
    }
    Ok(target)
}

fn write_output(
    format: ExportFormat,
    out: &Path,
    approved: Option<same_file::Handle>,
    cancel: Option<&AtomicBool>,
    write: impl FnOnce(&mut Sink) -> Result<usize, String>,
) -> Result<usize, String> {
    write_with(format, out, approved, cancel, std::convert::identity, write)
}

fn write_with<W: Write + Seek>(
    format: ExportFormat,
    out: &Path,
    approved: Option<same_file::Handle>,
    cancel: Option<&AtomicBool>,
    wrap: impl FnOnce(File) -> W,
    write: impl FnOnce(&mut Sink<W>) -> Result<usize, String>,
) -> Result<usize, String> {
    let suffix = match format {
        ExportFormat::Folder => {
            fs::create_dir_all(out).map_err(|e| e.to_string())?;
            return write(&mut Sink::Folder(out.to_owned()))
                .map_err(|e| format!("{e}. Already exported images remain in the folder."));
        }
        ExportFormat::Cbz => ".cbz",
        ExportFormat::Cbt => ".cbt",
    };
    let dir = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let staged = tempfile::Builder::new()
        .prefix(".panelight-")
        .suffix(suffix)
        .tempfile_in(dir)
        .map_err(|e| format!("Cannot stage archive in {}: {e}", dir.display()))?;
    let file = wrap(staged.reopen().map_err(|e| e.to_string())?);
    let mut sink = if format == ExportFormat::Cbz {
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .large_file(false);
        Sink::Zip(Box::new(ZipWriter::new(file)), options)
    } else {
        Sink::Tar(Box::new(tar::Builder::new(file)))
    };
    let count = write(&mut sink)?;
    sink.finish()?;
    staged.as_file().sync_all().map_err(|e| e.to_string())?;
    if count == 0 || Book::open(staged.path())?.len() != count {
        return Err("Exported archive failed panel count verification.".into());
    }
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err("Export cancelled".into());
    }
    if let Some(original) = approved {
        let current = same_file::Handle::from_path(out).map_err(|e| e.to_string())?;
        if current != original || out.is_symlink() {
            return Err("Destination changed during export. Choose the file again.".into());
        }
        // A portable rename cannot compare file identities atomically.
        // Windows requires closing the check handles before replacement.
        drop(current);
        drop(original);
        staged.persist(out)
    } else {
        staged.persist_noclobber(out)
    }
    .map_err(|e| format!("Cannot save {}: {}", out.display(), e.error))?;
    // Publication has already succeeded. Some filesystems cannot sync a
    // directory, so warn without reporting a failed export or removing it.
    #[cfg(unix)]
    if let Err(e) = File::open(dir).and_then(|folder| folder.sync_all()) {
        eprintln!("Archive saved, but could not sync its parent directory: {e}");
    }
    Ok(count)
}

/// Exports the requested 0-based `pages` as cropped panel images in CBZ, CBT, or a folder.
/// Partial archive files are deleted on error or cancellation.
#[allow(clippy::too_many_arguments)]
pub fn export_panels(
    book: &Book,
    layouts: &progress::Layouts,
    pages: &[usize],
    rtl: bool,
    ai: bool,
    format: ExportFormat,
    encoding: ImageEncoding,
    out: &Path,
    approved: Option<same_file::Handle>,
    done_pages: Option<&AtomicUsize>,
    cancel: Option<&AtomicBool>,
) -> Result<usize, String> {
    write_output(format, out, approved, cancel, |sink| {
        let mut reader = book.reader();
        let mut count = 0usize;
        for (idx, &page_idx) in pages.iter().enumerate() {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err("Export cancelled".into());
            }
            if page_idx >= book.len() {
                return Err(format!("Page {} is out of range.", page_idx + 1));
            }
            if let Some(progress) = done_pages {
                progress.store(idx + 1, Ordering::Relaxed);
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
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err("Export cancelled".into());
                }
                let cw = r.saturating_sub(l).min(w.saturating_sub(l));
                let ch = b.saturating_sub(t).min(h.saturating_sub(t));
                if cw == 0 || ch == 0 {
                    continue;
                }
                let crop = imageops::crop_imm(&image, l, t, cw, ch).to_image();
                let mut buf = Cursor::new(Vec::new());
                match encoding {
                    ImageEncoding::Jpeg(quality) => {
                        JpegEncoder::new_with_quality(&mut buf, quality)
                            .encode_image(&crop)
                            .map_err(|e| e.to_string())?;
                    }
                    ImageEncoding::Png => {
                        crop.write_to(&mut buf, ImageFormat::Png)
                            .map_err(|e| e.to_string())?;
                    }
                }
                let name = format!("{:04}_{:02}.{}", page_idx + 1, pi + 1, encoding.ext());
                sink.write_entry(&name, buf.get_ref())?;
                count += 1;
            }
        }
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err("Export cancelled".into());
        }
        Ok(count)
    })
}

/// Exports every detected (or manually edited) panel as a JPEG inside a standard CBZ archive.
/// Using JPEG keeps large compendiums well under the 4 GiB ZIP32 limit for broad reader compatibility.
#[cfg(test)]
pub fn panels_to_cbz(
    book: &Book,
    layouts: &progress::Layouts,
    rtl: bool,
    ai: bool,
    out: &Path,
    done_pages: Option<&AtomicUsize>,
) -> Result<usize, String> {
    let pages: Vec<usize> = (0..book.len()).collect();
    export_panels(
        book,
        layouts,
        &pages,
        rtl,
        ai,
        ExportFormat::Cbz,
        ImageEncoding::Jpeg(90),
        out,
        None,
        done_pages,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "panelight-export-{name}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn reject_source_and_aliases_before_export() {
        for name in ["source.cbz", "source.cbt"] {
            let dir = tempfile::tempdir().unwrap();
            let src = dir.path().join(name);
            fs::write(&src, b"original").unwrap();
            let alias = src.with_extension("link");
            fs::hard_link(&src, &alias).unwrap();
            assert!(replacement(&src, &src).is_err());
            assert!(replacement(&src, &dir.path().join(".").join(name)).is_err());
            assert!(replacement(&src, &alias).is_err());
            #[cfg(unix)]
            {
                let link = src.with_extension("symlink");
                std::os::unix::fs::symlink(&src, &link).unwrap();
                assert!(replacement(&src, &link).is_err());
            }
            assert_eq!(fs::read(&src).unwrap(), b"original");
        }
    }

    struct FailingWriter(File, std::io::ErrorKind);

    impl Write for FailingWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes == b"fail here" {
                return Err(self.1.into());
            }
            self.0.write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }

    impl Seek for FailingWriter {
        fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
            self.0.seek(pos)
        }
    }

    #[test]
    fn archive_commit_requires_success_and_approval() {
        let src = crate::asset(crate::SAMPLE);
        let book = Book::open(&src).unwrap();
        for format in [ExportFormat::Cbz, ExportFormat::Cbt] {
            let dir = tempfile::tempdir().unwrap();
            let name = if format == ExportFormat::Cbz {
                "out.cbz"
            } else {
                "out.cbt"
            };
            let out = dir.path().join(name);
            fs::write(&out, b"keep").unwrap();
            let approve = || Some(replacement(&src, &out).unwrap());
            let unchanged = || {
                assert_eq!(fs::read(&out).unwrap(), b"keep");
                assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            };
            let cancel = AtomicBool::new(false);
            let result = write_output(format, &out, approve(), Some(&cancel), |sink| {
                sink.write_entry("first.jpg", b"partial")?;
                cancel.store(true, Ordering::Relaxed);
                Ok(1)
            });
            assert_eq!(result.unwrap_err(), "Export cancelled");
            unchanged();

            // Fail the second payload after a successful entry in the staged archive.
            use std::io::ErrorKind::{PermissionDenied, StorageFull};
            for kind in [PermissionDenied, StorageFull] {
                let message = std::io::Error::from(kind).to_string();
                let result = write_with(
                    format,
                    &out,
                    approve(),
                    None,
                    |file| FailingWriter(file, kind),
                    |sink| {
                        sink.write_entry("first.jpg", b"partial")?;
                        sink.write_entry("second.jpg", b"fail here")?;
                        Ok(2)
                    },
                );
                let error = result.unwrap_err();
                assert!(error.contains(&message), "{error}");
                unchanged();
            }

            let export = |approved| {
                export_panels(
                    &book,
                    &progress::Layouts::new(),
                    &[0],
                    false,
                    false,
                    format,
                    ImageEncoding::Jpeg(90),
                    &out,
                    approved,
                    None,
                    None,
                )
            };
            assert!(export(None).is_err());
            unchanged();
            let stale = same_file::Handle::from_path(&src).unwrap();
            let err = export(Some(stale)).unwrap_err();
            assert!(err.contains("Destination changed"));
            unchanged();
            let count = export(approve()).unwrap();
            let saved = Book::open(&out).unwrap();
            assert_eq!(saved.len(), count);
            saved.reader().page_limited(0, 512).unwrap();
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn parse_page_range_validates_sorts_and_dedups() {
        assert_eq!(parse_page_range("1-3, 2, 5", 6).unwrap(), [0, 1, 2, 4]);
        assert_eq!(parse_page_range(" 4 , 1 - 2 , 4 ", 5).unwrap(), [0, 1, 3]);
        assert_eq!(parse_page_range("3-3", 5).unwrap(), [2]);
        for bad in [
            "", "   ", "0", "6", "4-2", "1-6", "abc", "1,,2", "1-2-3", "1-",
        ] {
            assert!(
                parse_page_range(bad, 5).is_err(),
                "expected error for \"{bad}\""
            );
        }
        assert!(parse_page_range("1", 0).is_err());
    }

    #[test]
    fn exports_cbt_folder_png_and_subset_and_cleans_up_on_cancel() {
        let book = Book::open(&crate::asset(crate::SAMPLE)).unwrap();
        let layouts = progress::Layouts::new();

        // CBT archive with PNG encoding for a 2-page subset.
        let cbt_path = temp_path("subset.cbt");
        let count = export_panels(
            &book,
            &layouts,
            &[0, 2],
            false,
            false,
            ExportFormat::Cbt,
            ImageEncoding::Png,
            &cbt_path,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(count >= 2);
        let mut archive = tar::Archive::new(File::open(&cbt_path).unwrap());
        let names: Vec<String> = archive
            .entries()
            .unwrap()
            .map(|e| e.unwrap().path().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), count);
        assert!(names.iter().all(|n| n.ends_with(".png")));
        assert!(names.iter().any(|n| n.starts_with("0001_")));
        assert!(names.iter().any(|n| n.starts_with("0003_")));
        assert!(!names.iter().any(|n| n.starts_with("0002_")));
        let _ = fs::remove_file(&cbt_path);

        // Folder export with JPEG 85% for a single page.
        let dir_path = temp_path("folder");
        let folder_count = export_panels(
            &book,
            &layouts,
            &[1],
            false,
            false,
            ExportFormat::Folder,
            ImageEncoding::Jpeg(85),
            &dir_path,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(folder_count >= 1);
        let files: Vec<String> = fs::read_dir(&dir_path)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), folder_count);
        assert!(
            files
                .iter()
                .all(|n| n.starts_with("0002_") && n.ends_with(".jpg"))
        );
        // Folder export must refuse to overwrite existing panel files.
        let existing = dir_path.join("0002_01.jpg");
        let sentinel = b"keep-existing";
        fs::write(&existing, sentinel).unwrap();
        let overwrite_err = export_panels(
            &book,
            &layouts,
            &[1],
            false,
            false,
            ExportFormat::Folder,
            ImageEncoding::Jpeg(85),
            &dir_path,
            None,
            None,
            None,
        )
        .unwrap_err();
        assert!(overwrite_err.contains("Cannot overwrite existing file 0002_01.jpg"));
        assert_eq!(fs::read(&existing).unwrap(), sentinel);
        let _ = fs::remove_dir_all(&dir_path);

        // Cancelled export removes partial archive file.
        let cancelled_path = temp_path("cancelled.cbz");
        let cancel = AtomicBool::new(true);
        let err = export_panels(
            &book,
            &layouts,
            &[0, 1],
            false,
            false,
            ExportFormat::Cbz,
            ImageEncoding::Jpeg(90),
            &cancelled_path,
            None,
            None,
            Some(&cancel),
        )
        .unwrap_err();
        assert_eq!(err, "Export cancelled");
        assert!(!cancelled_path.exists());
    }
}
