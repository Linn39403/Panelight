//! Comic containers shared by the desktop reader and the browser worker.
use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use zip::ZipArchive;

const MAX_ENTRY: u64 = 64 * 1024 * 1024;

pub enum Archive<R: Read + Seek> {
    Zip(ZipArchive<R>, Vec<String>),
    Rar(Box<rar_reader::Archive<R>>, Vec<usize>),
    SevenZip(Box<sevenz_rust2::ArchiveReader<R>>, Vec<String>),
    Tar(R, Vec<(u64, u64)>),
}

pub(crate) fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

pub(crate) fn is_page(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "jpg" | "jpeg" | "jfif" | "png" | "apng" | "webp" | "gif" | "bmp"
    ) && !path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .starts_with('.')
        && !path.iter().any(|part| part == "__MACOSX")
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl<R: Read + Seek> Archive<R> {
    pub fn open(mut file: R, extension: &str) -> Result<Self, String> {
        // Some readers rename archives without converting the container.
        let mut signature = [0; 6];
        file.read_exact(&mut signature).map_err(message)?;
        file.rewind().map_err(message)?;
        let archive = match &signature {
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
                Self::Rar(Box::new(archive), pages)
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
                Self::SevenZip(Box::new(archive), pages)
            }
            [b'P', b'K', 3, 4, ..] | [b'P', b'K', 5, 6, ..] | [b'P', b'K', 7, 8, ..] => {
                let archive = ZipArchive::new(file).map_err(message)?;
                let mut pages: Vec<_> = archive
                    .file_names()
                    .filter(|name| !name.ends_with('/') && is_page(Path::new(name)))
                    .map(str::to_owned)
                    .collect();
                pages.sort_by(|a, b| natord::compare_ignore_case(a, b));
                Self::Zip(archive, pages)
            }
            _ if extension.eq_ignore_ascii_case("cbt") || extension.eq_ignore_ascii_case("tar") => {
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
                Self::Tar(
                    archive.into_inner(),
                    pages.into_iter().map(|(_, range)| range).collect(),
                )
            }
            _ => return Err("Unrecognized comic archive. Check the file format.".into()),
        };
        if archive.len() == 0 {
            return Err("No readable pages found".into());
        }
        Ok(archive)
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Zip(_, names) | Self::SevenZip(_, names) => names.len(),
            Self::Rar(_, pages) => pages.len(),
            Self::Tar(_, pages) => pages.len(),
        }
    }

    pub fn page(&mut self, index: usize) -> Result<Vec<u8>, String> {
        if index >= self.len() {
            return Err("Page out of range".into());
        }
        match self {
            Self::Rar(archive, pages) => archive.extract_to_vec(pages[index]).map_err(message),
            Self::SevenZip(archive, names) => archive.read_file(&names[index]).map_err(message),
            Self::Tar(file, pages) => {
                let (start, size) = pages[index];
                file.seek(SeekFrom::Start(start)).map_err(message)?;
                read_entry(file.take(size), size)
            }
            Self::Zip(archive, names) => {
                let entry = archive.by_name(&names[index]).map_err(message)?;
                let size = entry.size();
                read_entry(entry, size)
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn comic_info(&mut self) -> Option<ComicInfo> {
        let Self::Zip(archive, _) = self else {
            return None;
        };
        let name = archive
            .file_names()
            .find(|n| {
                Path::new(n)
                    .file_name()
                    .is_some_and(|f| f.eq_ignore_ascii_case("ComicInfo.xml"))
            })?
            .to_owned();
        let entry = archive.by_name(&name).ok()?;
        let mut text = String::new();
        entry.take(1024 * 1024).read_to_string(&mut text).ok()?;
        parse_comic_info(&text)
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ComicInfo {
    pub title: Option<String>,
    pub manga_rtl: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_comic_info(xml: &str) -> Option<ComicInfo> {
    let tag = |name: &str| {
        let open = format!("<{name}>");
        let close = format!("</{name}>");
        let start = xml.find(&open)? + open.len();
        let end = xml[start..].find(&close)?;
        let value = xml[start..start + end].trim();
        (!value.is_empty()).then(|| value.to_owned())
    };
    let series = tag("Series");
    let number = tag("Number");
    let title = match (series, number, tag("Title")) {
        (Some(s), Some(n), _) => Some(format!("{s} #{n}")),
        (Some(s), None, _) => Some(s),
        (None, _, t) => t,
    };
    let manga_rtl = tag("Manga").is_some_and(|m| m.eq_ignore_ascii_case("YesAndRightToLeft"));
    (title.is_some() || manga_rtl).then_some(ComicInfo { title, manga_rtl })
}

fn read_entry(entry: impl Read, size: u64) -> Result<Vec<u8>, String> {
    if size > MAX_ENTRY {
        return Err("Archived image exceeds 64 MiB".into());
    }
    // Use the archive's size hint without reserving 64 MiB for a bad header.
    let mut bytes = Vec::with_capacity(size.min(4 * 1024 * 1024) as usize);
    entry
        .take(MAX_ENTRY + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() as u64 > MAX_ENTRY {
        return Err("Archived image exceeds 64 MiB".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn in_memory_archive_returns_original_bytes_in_natural_order() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["10.APNG", "2.Jfif", "._2.jpg", "__MACOSX/1.png", "info.xml"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let mut book = Archive::open(Cursor::new(&bytes), "cbz").unwrap();
        assert_eq!(book.len(), 2);
        assert_eq!(book.page(1).unwrap(), b"10.APNG");
        assert_eq!(book.page(0).unwrap(), b"2.Jfif");
        assert!(book.page(2).is_err());
    }

    #[test]
    fn entry_reservation_is_bounded_but_larger_pages_still_load() {
        let cap = 4 * 1024 * 1024;
        for (declared, expected) in [(8192, 8192), (MAX_ENTRY, cap)] {
            let bytes = read_entry(std::io::empty(), declared).unwrap();
            assert_eq!(bytes.capacity(), expected as usize);
        }
        let bytes = read_entry(std::io::repeat(42).take(cap + 1), cap + 1).unwrap();
        assert_eq!(bytes.len(), cap as usize + 1);
        assert_eq!(bytes.last(), Some(&42));
    }

    #[test]
    fn tar_pages_stop_at_their_entry_boundaries() {
        let mut tar = tar::Builder::new(Vec::new());
        for name in ["10.jpg", "2.png"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(name.len() as u64);
            tar.append_data(&mut header, name, name.as_bytes()).unwrap();
        }
        let bytes = tar.into_inner().unwrap();
        let mut book = Archive::open(Cursor::new(bytes), "cbt").unwrap();
        assert_eq!(book.page(0).unwrap(), b"2.png");
        assert_eq!(book.page(1).unwrap(), b"10.jpg");
    }

    #[test]
    fn rejects_oversize_and_empty_archives() {
        assert!(read_entry(std::io::empty(), MAX_ENTRY + 1).is_err());
        let zip = ZipWriter::new(Cursor::new(Vec::new())).finish().unwrap();
        assert!(Archive::open(Cursor::new(zip.into_inner()), "zip").is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn comic_info_extracts_title_and_manga_direction() {
        let xml = "<ComicInfo><Series>Orbit</Series><Number>3</Number><Manga>YesAndRightToLeft</Manga></ComicInfo>";
        let info = parse_comic_info(xml).unwrap();
        assert_eq!(info.title.as_deref(), Some("Orbit #3"));
        assert!(info.manga_rtl);
        assert!(parse_comic_info("<ComicInfo></ComicInfo>").is_none());
    }
}
