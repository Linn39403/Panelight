use hayro::{
    PixmapSettings, RenderCache, hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};
use image::{
    DynamicImage, ImageDecoder, ImageReader, Pixel, RgbImage, Rgba, metadata::Orientation,
};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

pub const EXTENSIONS: &[&str] = &[
    "cbz", "cbr", "cb7", "cbt", "zip", "rar", "7z", "tar", "pdf", "jpg", "jpeg", "png", "webp",
    "bmp", "gif",
];
const MAX_ENTRY: u64 = 64 * 1024 * 1024;
const PDF_LONG_EDGE: u32 = 3200;

pub enum Book {
    Images(Vec<PathBuf>),
    Zip(ZipArchive<File>, Vec<String>),
    Rar(Box<rar_reader::Archive<File>>, Vec<usize>),
    SevenZip(Box<sevenz_rust2::ArchiveReader<File>>, Vec<String>),
    Tar(File, Vec<(u64, u64)>),
    Pdf(Pdf),
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

fn is_page(path: &Path) -> bool {
    image::ImageFormat::from_path(path).is_ok_and(|format| format.reading_enabled())
        && !path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .starts_with('.')
        && !path.iter().any(|part| part == "__MACOSX")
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

    fn archive(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(message)?;
        // Some readers rename archives without converting the container.
        let mut signature = [0; 6];
        file.read_exact(&mut signature).map_err(message)?;
        file.rewind().map_err(message)?;
        match &signature {
            b"Rar!\x1a\x07" => {
                let mut limits = rar_reader::Limits::default();
                limits.max_entry_size = MAX_ENTRY;
                limits.max_memory = 128 << 20;
                let archive = rar_reader::Archive::with_limits(file, limits).map_err(message)?;
                let entries = archive.entries();
                let mut pages: Vec<_> = (0..entries.len())
                    .filter(|&i| entries[i].is_file() && is_page(Path::new(&entries[i].name)))
                    .collect();
                pages.sort_by(|&a, &b| {
                    natord::compare_ignore_case(&entries[a].name, &entries[b].name)
                });
                Ok(Self::Rar(Box::new(archive), pages))
            }
            b"7z\xbc\xaf\x27\x1c" => {
                let archive = sevenz_rust2::ArchiveReader::new_with_memory_limit(
                    file,
                    Default::default(),
                    128 * 1024,
                )
                .map_err(message)?;
                let mut pages = Vec::new();
                for entry in &archive.archive().files {
                    if !entry.is_directory && is_page(Path::new(&entry.name)) {
                        if entry.size > MAX_ENTRY {
                            return Err("Archived image exceeds 64 MiB".into());
                        }
                        pages.push(entry.name.clone());
                    }
                }
                pages.sort_by(|a, b| natord::compare_ignore_case(a, b));
                // read_file selects the last occurrence of a duplicate 7z path.
                pages.dedup();
                Ok(Self::SevenZip(Box::new(archive), pages))
            }
            [b'P', b'K', 3, 4, ..] | [b'P', b'K', 5, 6, ..] | [b'P', b'K', 7, 8, ..] => {
                let archive = ZipArchive::new(file).map_err(message)?;
                let mut pages: Vec<_> = archive
                    .file_names()
                    .filter(|name| !name.ends_with('/') && is_page(Path::new(name)))
                    .map(str::to_owned)
                    .collect();
                pages.sort_by(|a, b| natord::compare_ignore_case(a, b));
                Ok(Self::Zip(archive, pages))
            }
            _ if matches!(extension(path).as_str(), "cbt" | "tar") => {
                // Store byte ranges so turning a page never rescans the tarball.
                let mut archive = tar::Archive::new(file);
                let mut pages = Vec::new();
                for entry in archive.entries_with_seek().map_err(message)? {
                    let entry = entry.map_err(message)?;
                    let name = entry.path().map_err(message)?;
                    if entry.header().entry_type().is_file() && is_page(&name) {
                        pages.push((
                            name.to_string_lossy().into_owned(),
                            (entry.raw_file_position(), entry.size()),
                        ));
                    }
                }
                pages.sort_by(|a, b| natord::compare_ignore_case(&a.0, &b.0));
                Ok(Self::Tar(
                    archive.into_inner(),
                    pages.into_iter().map(|(_, range)| range).collect(),
                ))
            }
            _ => Err("Unrecognized comic archive. Check the file format.".into()),
        }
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
                "zip" | "cbz" | "rar" | "cbr" | "7z" | "cb7" | "tar" | "cbt" => {
                    Self::archive(path)?
                }
                "pdf" => Self::Pdf(Pdf::new(fs::read(path).map_err(message)?).map_err(message)?),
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
            Self::Zip(_, names) | Self::SevenZip(_, names) => names.len(),
            Self::Rar(_, pages) => pages.len(),
            Self::Tar(_, pages) => pages.len(),
            Self::Pdf(pdf) => pdf.pages().len(),
        }
    }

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
        if index >= self.len() {
            return Err("Page out of range".into());
        }
        let (x, y) = page_limit.map_or((200, 244), |limit| (limit, limit));
        let (mut image, orientation) = match self {
            Self::Images(paths) => {
                decode(BufReader::new(File::open(&paths[index]).map_err(message)?))
            }
            Self::Rar(archive, pages) => decode(Cursor::new(
                archive.extract_to_vec(pages[index]).map_err(message)?,
            )),
            Self::SevenZip(archive, names) => decode(Cursor::new(
                archive.read_file(&names[index]).map_err(message)?,
            )),
            Self::Tar(file, pages) => {
                let (start, size) = pages[index];
                file.seek(SeekFrom::Start(start)).map_err(message)?;
                decode_entry(file.take(size))
            }
            Self::Zip(archive, names) => {
                let entry = archive.by_name(&names[index]).map_err(message)?;
                decode_entry(entry)
            }
            Self::Pdf(pdf) => {
                let page = &pdf.pages()[index];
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
                let pixmap = hayro::render(
                    page,
                    &RenderCache::new(),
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
            let mut rgba = image.into_rgba8();
            for pixel in rgba.pixels_mut() {
                let mut white = Rgba([255; 4]);
                white.blend(pixel);
                *pixel = white;
            }
            image = DynamicImage::ImageRgba8(rgba);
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

fn decode_entry(entry: impl Read) -> Result<(DynamicImage, Orientation), String> {
    let mut bytes = Vec::new();
    entry
        .take(MAX_ENTRY + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() as u64 > MAX_ENTRY {
        return Err("Archived image exceeds 64 MiB".into());
    }
    decode(Cursor::new(bytes))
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
                let mut book = Book::open(&path).unwrap();
                assert_eq!(book.len(), 2);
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
            let mut book = Book::open(path).unwrap();
            assert_eq!(book.len(), 2);
            assert_eq!(book.page(0).unwrap().get_pixel(0, 0).0, [255; 3]);
            assert_eq!(book.page(1).unwrap().get_pixel(0, 0).0, [255, 0, 0]);
            assert_eq!(book.thumbnail(1).unwrap().dimensions(), (1, 1));
            assert!(book.page(2).is_err());
        }
        let page = dir.join("portrait.png");
        RgbImage::new(300, 600).save(&page).unwrap();
        let mut book = Book::open(&page).unwrap();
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
        let (image, source_edge) = Book::open(&alpha).unwrap().page_limited(0, 1).unwrap();
        assert_eq!(source_edge, 2);
        assert_eq!(image.get_pixel(0, 0).0, [128, 128, 255]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn render_pdf() {
        let pdf = b"%PDF-1.4
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Count 1 /Kids [3 0 R] >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] >> endobj
trailer << /Root 1 0 R /Size 4 >>
%%EOF";
        let mut book = Book::Pdf(Pdf::new(pdf.to_vec()).unwrap());
        assert_eq!(book.len(), 1);
        assert_eq!(book.thumbnail(0).unwrap().dimensions(), (200, 100));
        let (image, source_edge) = book.page_limited(0, 2048).unwrap();
        assert_eq!(image.dimensions(), (2048, 1024));
        assert_eq!(source_edge, 3200);
        let (image, source_edge) = book.page_limited(0, 4096).unwrap();
        assert_eq!(source_edge, 3200);
        assert_eq!(image.dimensions(), (3200, 1600));
        assert_eq!(image.get_pixel(0, 0).0, [255; 3]);
    }
}
