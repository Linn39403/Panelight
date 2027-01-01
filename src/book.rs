use crate::archive::{Archive, extension, is_page};
use hayro::{
    PixmapSettings, RenderCache, hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};
use image::{
    DynamicImage, ImageDecoder, ImageReader, Pixel, RgbImage, Rgba, metadata::Orientation,
};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Cursor, Read, Seek},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub const EXTENSIONS: &[&str] = &[
    "cbz", "cbr", "cb7", "cbt", "epub", "zip", "rar", "7z", "tar", "pdf", "jpg", "jpeg", "jfif",
    "png", "apng", "webp", "bmp", "gif",
];
const PDF_LONG_EDGE: u32 = 3200;
const MAX_PDF_BYTES: u64 = 256 * 1024 * 1024;

pub enum Book {
    Images(Vec<PathBuf>),
    Archive(Mutex<Archive<File>>),
    Pdf(Pdf),
}

// Hayro's cache borrows the PDF and must stay on the thread that created it.
pub struct PageReader<'a> {
    book: &'a Book,
    pdf_cache: Option<(usize, RenderCache<'a>)>,
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl Book {
    pub fn title(path: &Path) -> String {
        let name = if path.is_dir() {
            path.file_name()
        } else {
            path.file_stem()
        };
        name.unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let book = if path.is_dir() {
            let mut pages = Vec::new();
            for entry in fs::read_dir(path).map_err(message)? {
                let path = entry.map_err(message)?.path();
                if is_page(&path) && path.is_file() {
                    pages.push(path);
                }
            }
            pages.sort_by(|a, b| {
                natord::compare_ignore_case(&a.to_string_lossy(), &b.to_string_lossy())
            });
            Self::Images(pages)
        } else if !path.is_file() {
            return Err("File unavailable".into());
        } else {
            match extension(path).as_str() {
                ext @ ("zip" | "cbz" | "epub" | "rar" | "cbr" | "7z" | "cb7" | "tar" | "cbt") => {
                    Self::Archive(Mutex::new(Archive::open(
                        File::open(path).map_err(message)?,
                        ext,
                    )?))
                }
                "pdf" => {
                    let mut file = File::open(path).map_err(message)?;
                    let size = file.metadata().map_err(message)?.len();
                    if size > MAX_PDF_BYTES {
                        return Err("PDF exceeds the 256 MiB limit".into());
                    }
                    // Read only the checked length, even if the file grows after metadata().
                    let mut bytes = vec![0; size as usize];
                    file.read_exact(&mut bytes).map_err(message)?;
                    Self::Pdf(Pdf::new(bytes).map_err(message)?)
                }
                ext if EXTENSIONS.contains(&ext) => Self::Images(vec![path.to_owned()]),
                _ => return Err("Unsupported comic format".into()),
            }
        };
        if book.len() == 0 {
            return Err("No readable pages found".into());
        }
        Ok(book)
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Images(paths) => paths.len(),
            Self::Archive(archive) => archive.lock().unwrap_or_else(|e| e.into_inner()).len(),
            Self::Pdf(pdf) => pdf.pages().len(),
        }
    }

    pub fn comic_info(&self) -> Option<crate::archive::ComicInfo> {
        match self {
            Self::Archive(archive) => archive.lock().ok()?.comic_info(),
            _ => None,
        }
    }

    pub fn reader(&self) -> PageReader<'_> {
        PageReader {
            book: self,
            pdf_cache: None,
        }
    }
}

impl PageReader<'_> {
    #[cfg(test)]
    fn page(&mut self, index: usize) -> Result<RgbImage, String> {
        self.page_limited(index, 4096).map(|(image, _)| image)
    }

    /// Returns the resized page and its original long edge, or the render limit for PDFs.
    pub fn page_limited(&mut self, index: usize, limit: u32) -> Result<(RgbImage, u32), String> {
        if limit == 0 {
            return Err("Page size must be positive".into());
        }
        self.load(index, Some(limit))
    }

    pub fn thumbnail(&mut self, index: usize) -> Result<RgbImage, String> {
        self.load(index, None).map(|(image, _)| image)
    }

    fn load(&mut self, index: usize, page_limit: Option<u32>) -> Result<(RgbImage, u32), String> {
        let (x, y) = page_limit.map_or((200, 244), |limit| (limit, limit));
        let (mut image, orientation) = match self.book {
            Book::Images(paths) => {
                let path = paths.get(index).ok_or("Page out of range")?;
                decode(BufReader::new(File::open(path).map_err(message)?))
            }
            Book::Archive(archive) => {
                // Drop the seek lock before decoding, resizing or rotating.
                let bytes = archive
                    .lock()
                    .map_err(|_| "Archive unavailable")?
                    .page(index)?;
                decode(Cursor::new(bytes))
            }
            Book::Pdf(pdf) => {
                let page = pdf.pages().get(index).ok_or("Page out of range")?;
                let (w, h) = page.render_dimensions();
                let scale = match page_limit {
                    Some(limit) => limit.min(PDF_LONG_EDGE) as f32 / w.max(h),
                    None => (x as f32 / w).min(y as f32 / h).min(1.0),
                };
                if !(scale.is_finite() && w * scale >= 1.0 && h * scale >= 1.0) {
                    return Err("Invalid PDF page dimensions".into());
                }
                let settings = PixmapSettings {
                    x_scale: scale,
                    y_scale: scale,
                    bg_color: WHITE,
                };
                // Only retain resources for the last page at the two reader scales.
                if self.pdf_cache.as_ref().is_some_and(|(n, _)| *n != index) {
                    self.pdf_cache = None;
                }
                let (_, cache) = self
                    .pdf_cache
                    .get_or_insert_with(|| (index, RenderCache::new()));
                let pixmap = hayro::render(
                    page,
                    cache,
                    &Default::default(),
                    &Default::default(),
                    &settings,
                );
                let mut image = RgbImage::new(pixmap.width().into(), pixmap.height().into());
                for (pixel, src) in image.pixels_mut().zip(pixmap.data()) {
                    pixel.0 = [src.r, src.g, src.b];
                }
                return Ok((image, PDF_LONG_EDGE));
            }
        }?;

        // Composite before averaging so transparent pixels don't bleed into the artwork.
        if image.color().has_alpha() {
            image = DynamicImage::ImageRgb8(on_white(image.into_rgba8()));
        }
        // EXIF 5–8 exchange width and height. Shrink before rotating or expanding grayscale to RGB.
        let (x, y) = if orientation.to_exif() >= 5 {
            (y, x)
        } else {
            (x, y)
        };
        let source_edge = image.width().max(image.height());
        if image.width() > x || image.height() > y {
            image = image.thumbnail(x, y);
        }
        image.apply_orientation(orientation);
        Ok((image.into_rgb8(), source_edge))
    }
}

fn on_white(image: image::RgbaImage) -> RgbImage {
    let (width, height) = image.dimensions();
    let mut bytes = image.into_raw();
    // Pack RGB into the same allocation. The write cursor never passes the read cursor.
    for i in 0..bytes.len() / 4 {
        let rgb = match bytes.as_chunks::<4>().0[i] {
            [r, g, b, 255] => [r, g, b],
            [_, _, _, 0] => [255; 3],
            rgba => {
                let mut white = Rgba([255; 4]);
                white.blend(&Rgba(rgba));
                white.to_rgb().0
            }
        };
        bytes[3 * i..3 * i + 3].copy_from_slice(&rgb);
    }
    bytes.truncate(bytes.len() / 4 * 3);
    RgbImage::from_raw(width, height, bytes).unwrap()
}

fn decode(stream: impl BufRead + Seek) -> Result<(DynamicImage, Orientation), String> {
    let mut decoder = ImageReader::new(stream)
        .with_guessed_format()
        .map_err(message)?
        .into_decoder()
        .map_err(message)?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w.max(h) > 16384 || u64::from(w) * u64::from(h) > 48_000_000 {
        return Err("Image must fit within 16384 pixels per side and 48 megapixels".into());
    }
    let orientation = decoder.orientation().map_err(message)?;
    let image = DynamicImage::from_decoder(decoder).map_err(message)?;
    Ok((image, orientation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbaImage};
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn comic_archives_and_aliases() {
        let dir = std::env::temp_dir().join(format!("panelight-archives-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for (format, alias) in [("cbr", "rar"), ("cb7", "7z"), ("cbt", "tar")] {
            let fixture = Path::new("tests/fixtures").join(format!("pages.{format}"));
            for ext in [format, alias] {
                assert!(EXTENSIONS.contains(&ext));
                let path = dir.join(format!("comic.{}", ext.to_ascii_uppercase()));
                fs::copy(&fixture, &path).unwrap();
                let source = Book::open(&path).unwrap();
                assert_eq!(source.len(), 2);
                let mut book = source.reader();
                for i in [0, 1, 0] {
                    let expected = if i == 0 { [255, 0, 0] } else { [0, 0, 255] };
                    assert_eq!(book.page(i).unwrap().get_pixel(0, 0).0, expected);
                }
                assert_eq!(book.page_limited(1, 8).unwrap().0.dimensions(), (8, 8));
                assert!(book.page(2).is_err());
                fs::write(&path, b"broken archive").unwrap();
                assert!(Book::open(&path).is_err());
            }
        }
        let cbt = dir.join("cover.CbT");
        let mut tar = tar::Builder::new(File::create(&cbt).unwrap());
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        tar.append_data(&mut header, "PK-cover.png", &[0u8][..])
            .unwrap();
        tar.finish().unwrap();
        assert_eq!(Book::open(&cbt).unwrap().len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn independent_readers_share_archive_without_mixing_pages() {
        let source = Book::open(Path::new("tests/fixtures/pages.cbt")).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..8 {
                    let cover = source.reader().thumbnail(0).unwrap();
                    assert_eq!(cover.get_pixel(0, 0).0, [255, 0, 0]);
                }
            });
            let mut reader = source.reader();
            for _ in 0..8 {
                assert_eq!(reader.page(1).unwrap().get_pixel(0, 0).0, [0, 0, 255]);
            }
        });
    }

    #[test]
    fn reject_invalid_or_oversized_images() {
        assert!(decode(Cursor::new(b"Not an image")).is_err());
        let mut png = Cursor::new(Vec::new());
        RgbImage::new(16385, 1)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        png.set_position(0);
        assert!(decode(png).is_err());
    }

    #[test]
    fn folder_and_archive() {
        let dir = std::env::temp_dir().join(format!("panelight-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("comic.cbz");
        let mut zip = ZipWriter::new(File::create(&file).unwrap());
        for (name, alpha) in [("10.png", 255), ("2.PNG", 0), ("._page.png", 1)] {
            let mut png = Cursor::new(Vec::new());
            RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, alpha]))
                .write_to(&mut png, ImageFormat::Png)
                .unwrap();
            fs::write(dir.join(name), png.get_ref()).unwrap();
            zip.start_file(format!("sub/{name}"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(png.get_ref()).unwrap();
        }
        zip.start_file("__MACOSX/ignored.png", SimpleFileOptions::default())
            .unwrap();
        zip.finish().unwrap();
        for path in [&dir, &file] {
            let source = Book::open(path).unwrap();
            assert_eq!(source.len(), 2);
            let mut book = source.reader();
            assert_eq!(book.page(0).unwrap().get_pixel(0, 0).0, [255; 3]);
            assert_eq!(book.page(1).unwrap().get_pixel(0, 0).0, [255, 0, 0]);
            assert_eq!(book.thumbnail(1).unwrap().dimensions(), (1, 1));
            assert!(book.page(2).is_err());
        }
        let page = dir.join("portrait.png");
        RgbImage::new(300, 600).save(&page).unwrap();
        let source = Book::open(&page).unwrap();
        let mut book = source.reader();
        assert_eq!(book.thumbnail(0).unwrap().dimensions(), (122, 244));
        for limit in [256, 600, 2048] {
            let (image, source_edge) = book.page_limited(0, limit).unwrap();
            assert_eq!(source_edge, 600);
            assert_eq!(image.dimensions(), (limit.min(600) / 2, limit.min(600)));
        }
        assert!(book.page_limited(0, 0).is_err());
        assert!(book.thumbnail(1).is_err());

        let alpha = dir.join("alpha.png");
        let mut pixels = RgbaImage::new(2, 1);
        pixels.put_pixel(1, 0, Rgba([0, 0, 255, 255]));
        pixels.save(&alpha).unwrap();
        let (image, source_edge) = Book::open(&alpha)
            .unwrap()
            .reader()
            .page_limited(0, 1)
            .unwrap();
        assert_eq!(source_edge, 2);
        assert_eq!(image.get_pixel(0, 0).0, [128, 128, 255]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn composites_into_the_original_buffer_for_all_alpha_values() {
        let rgba = RgbaImage::from_fn(16, 16, |x, y| Rgba([32, 128, 234, (16 * y + x) as u8]));
        let ptr = rgba.as_ptr();
        let expected = RgbImage::from_fn(16, 16, |x, y| {
            let mut white = Rgba([255; 4]);
            white.blend(rgba.get_pixel(x, y));
            white.to_rgb()
        });
        let rgb = on_white(rgba);
        assert_eq!(rgb.as_ptr(), ptr);
        assert_eq!(rgb, expected);
    }

    #[test]
    fn rejects_oversized_pdf_before_parsing() {
        let path = std::env::temp_dir().join(format!("panelight-large-{}.pdf", std::process::id()));
        File::create_new(&path)
            .unwrap()
            .set_len(MAX_PDF_BYTES + 1)
            .unwrap();
        let error = Book::open(&path).err().unwrap();
        fs::remove_file(path).unwrap();
        assert!(error.contains("256 MiB"));
    }

    #[test]
    fn render_pdf() {
        let pdf = b"%PDF-1.4
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] >> endobj
4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] >> endobj
trailer << /Root 1 0 R /Size 5 >>
%%EOF";
        let source = Book::Pdf(Pdf::new(pdf.to_vec()).unwrap());
        assert_eq!(source.len(), 2);
        let mut book = source.reader();
        assert_eq!(
            source.reader().thumbnail(0).unwrap().dimensions(),
            (200, 100)
        );
        let (image, source_edge) = book.page_limited(0, 2048).unwrap();
        assert_eq!(image.dimensions(), (2048, 1024));
        assert_eq!(source_edge, 3200);
        let (image, source_edge) = book.page_limited(0, 4096).unwrap();
        assert_eq!(source_edge, 3200);
        assert_eq!(image.dimensions(), (3200, 1600));
        assert_eq!(image.get_pixel(0, 0).0, [255; 3]);
        assert_eq!(book.pdf_cache.as_ref().unwrap().0, 0);
        assert_eq!(
            book.page_limited(1, 200).unwrap().0.dimensions(),
            (100, 200)
        );
        assert_eq!(book.pdf_cache.as_ref().unwrap().0, 1);
        assert!(book.page(2).is_err());
    }
}
