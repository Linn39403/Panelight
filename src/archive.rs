//! Comic containers shared by the desktop reader and the browser worker.
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use zip::ZipArchive;

const MAX_ENTRY: u64 = 64 * 1024 * 1024;
const MAX_META: u64 = 2 * 1024 * 1024;

pub enum Archive<R: Read + Seek> {
    Zip(ZipArchive<R>, Vec<usize>, bool),
    Rar(Box<rar_reader::Archive<R>>, Vec<usize>),
    SevenZip(Box<sevenz_rust2::ArchiveReader<R>>, Vec<String>),
    Tar(R, Vec<(u64, u64)>, Option<(u64, u64)>),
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
                let mut archive = ZipArchive::new(file).map_err(message)?;
                let is_epub = extension.eq_ignore_ascii_case("epub");
                let pages = (is_epub)
                    .then(|| epub_spine_pages(&mut archive))
                    .flatten()
                    .filter(|p| !p.is_empty())
                    .unwrap_or_else(|| {
                        let mut list: Vec<(usize, String)> = (0..archive.len())
                            .filter_map(|i| {
                                let name = archive.name_for_index(i)?;
                                (!name.ends_with('/') && is_page(Path::new(name)))
                                    .then(|| (i, name.to_owned()))
                            })
                            .collect();
                        list.sort_by(|a, b| {
                            natord::compare_ignore_case(&a.1, &b.1).then_with(|| a.0.cmp(&b.0))
                        });
                        list.into_iter().map(|(i, _)| i).collect()
                    });
                Self::Zip(archive, pages, is_epub)
            }
            _ if extension.eq_ignore_ascii_case("cbt") || extension.eq_ignore_ascii_case("tar") => {
                // Store byte ranges so turning a page never rescans the tarball.
                let mut archive = tar::Archive::new(file);
                let mut pages = Vec::new();
                let mut comic_info = None;
                for entry in archive.entries_with_seek().map_err(message)? {
                    let entry = entry.map_err(message)?;
                    let name = entry.path().map_err(message)?;
                    if entry.header().entry_type().is_file() {
                        if is_page(&name) {
                            pages.push((
                                name.to_string_lossy().into_owned(),
                                (entry.raw_file_position(), entry.size()),
                            ));
                        } else if comic_info.is_none()
                            && name
                                .file_name()
                                .is_some_and(|f| f.eq_ignore_ascii_case("ComicInfo.xml"))
                        {
                            comic_info = Some((entry.raw_file_position(), entry.size()));
                        }
                    }
                }
                pages.sort_by(|a, b| natord::compare_ignore_case(&a.0, &b.0));
                Self::Tar(
                    archive.into_inner(),
                    pages.into_iter().map(|(_, range)| range).collect(),
                    comic_info,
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
            Self::Zip(_, pages, _) | Self::Rar(_, pages) => pages.len(),
            Self::SevenZip(_, names) => names.len(),
            Self::Tar(_, pages, _) => pages.len(),
        }
    }

    pub fn page(&mut self, index: usize) -> Result<Vec<u8>, String> {
        if index >= self.len() {
            return Err("Page out of range".into());
        }
        match self {
            Self::Rar(archive, pages) => archive.extract_to_vec(pages[index]).map_err(message),
            Self::SevenZip(archive, names) => archive.read_file(&names[index]).map_err(message),
            Self::Tar(file, pages, _) => {
                let (start, size) = pages[index];
                file.seek(SeekFrom::Start(start)).map_err(message)?;
                read_entry(file.take(size), size)
            }
            Self::Zip(archive, pages, _) => {
                let entry = archive.by_index(pages[index]).map_err(message)?;
                let size = entry.size();
                read_entry(entry, size)
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn comic_info(&mut self) -> Option<ComicInfo> {
        let is_comic_info = |name: &str| {
            Path::new(name)
                .file_name()
                .is_some_and(|f| f.eq_ignore_ascii_case("ComicInfo.xml"))
        };
        match self {
            Self::Zip(archive, _, is_epub) => {
                if let Some(index) = (0..archive.len())
                    .find(|&i| archive.name_for_index(i).is_some_and(is_comic_info))
                {
                    let text = read_zip_text(archive, index)?;
                    return parse_comic_info(&text);
                }
                if *is_epub {
                    return epub_comic_info(archive);
                }
                None
            }
            Self::Rar(archive, _) => {
                let index = archive
                    .entries()
                    .iter()
                    .position(|e| e.is_file() && is_comic_info(&e.name))?;
                let bytes = archive.extract_to_vec(index).ok()?;
                if bytes.len() as u64 > MAX_META {
                    return None;
                }
                parse_comic_info(std::str::from_utf8(&bytes).ok()?)
            }
            Self::SevenZip(archive, _) => {
                let name = archive
                    .archive()
                    .files
                    .iter()
                    .find(|e| !e.is_directory && e.size <= MAX_META && is_comic_info(&e.name))?
                    .name
                    .clone();
                let bytes = archive.read_file(&name).ok()?;
                parse_comic_info(std::str::from_utf8(&bytes).ok()?)
            }
            Self::Tar(file, _, Some((start, size))) if *size <= MAX_META => {
                file.seek(SeekFrom::Start(*start)).ok()?;
                let mut text = String::new();
                file.take(*size).read_to_string(&mut text).ok()?;
                parse_comic_info(&text)
            }
            Self::Tar(_, _, _) => None,
        }
    }
}

fn read_zip_text<R: Read + Seek>(archive: &mut ZipArchive<R>, index: usize) -> Option<String> {
    let entry = archive.by_index(index).ok()?;
    let mut text = String::new();
    entry.take(MAX_META).read_to_string(&mut text).ok()?;
    Some(text)
}

fn zip_lookup<R: Read + Seek>(archive: &ZipArchive<R>) -> HashMap<String, usize> {
    (0..archive.len())
        .filter_map(|i| {
            let name = archive.name_for_index(i)?;
            Some((normalize_zip_path(name), i))
        })
        .collect()
}

fn normalize_zip_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn resolve_relative(base_file: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or(href);
    let href = href.split('?').next().unwrap_or(href);
    let decoded = percent_decode(href);
    if decoded.starts_with('/') {
        return normalize_zip_path(&decoded);
    }
    let dir = base_file.rsplit_once('/').map_or("", |(d, _)| d);
    if dir.is_empty() {
        normalize_zip_path(&decoded)
    } else {
        normalize_zip_path(&format!("{dir}/{decoded}"))
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn xml_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(pos) = rest.find(name) {
        let before = pos == 0 || rest.as_bytes()[pos - 1].is_ascii_whitespace();
        let after = &rest[pos + name.len()..];
        if before {
            let trimmed = after.trim_start();
            if let Some(val) = trimmed.strip_prefix('=') {
                let val = val.trim_start();
                if let Some(quote) = val
                    .as_bytes()
                    .first()
                    .copied()
                    .filter(|&b| b == b'"' || b == b'\'')
                {
                    let inner = &val[1..];
                    let end = inner.find(quote as char)?;
                    return Some(&inner[..end]);
                }
            }
        }
        rest = &rest[pos + name.len()..];
    }
    None
}

fn opf_path<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    lookup: &HashMap<String, usize>,
) -> Option<String> {
    let &idx = lookup.get("META-INF/container.xml")?;
    let xml = read_zip_text(archive, idx)?;
    let mut rest = xml.as_str();
    while let Some(start) = rest.find("<rootfile") {
        let after = &rest[start..];
        let end = after.find('>')?;
        if let Some(path) = xml_attr(&after[..end], "full-path") {
            return Some(normalize_zip_path(&percent_decode(path)));
        }
        rest = &after[end + 1..];
    }
    None
}

fn epub_spine_pages<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Option<Vec<usize>> {
    let lookup = zip_lookup(archive);
    let opf_name = opf_path(archive, &lookup)?;
    let &opf_idx = lookup.get(&opf_name)?;
    let opf = read_zip_text(archive, opf_idx)?;

    let mut manifest: HashMap<String, String> = HashMap::new();
    let mut rest = opf.as_str();
    while let Some(pos) = rest.find("<item") {
        let after = &rest[pos + 5..];
        if after
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_whitespace())
            && let Some(end) = after.find('>')
        {
            let attrs = &after[..end];
            if let (Some(id), Some(href)) = (xml_attr(attrs, "id"), xml_attr(attrs, "href")) {
                manifest.insert(
                    unescape_xml(id),
                    resolve_relative(&opf_name, &unescape_xml(href)),
                );
            }
            rest = &after[end + 1..];
        } else {
            rest = after;
        }
    }

    let spine_start = opf.find("<spine")?;
    let spine_end = opf[spine_start..].find("</spine>")?;
    let spine = &opf[spine_start..spine_start + spine_end];

    let mut pages = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |idx: usize| {
        if seen.insert(idx) {
            pages.push(idx);
        }
    };
    let mut rest = spine;
    while let Some(pos) = rest.find("<itemref") {
        let after = &rest[pos + 8..];
        let Some(end) = after.find('>') else { break };
        if let Some(idref) = xml_attr(&after[..end], "idref")
            && let Some(item_path) = manifest.get(&unescape_xml(idref))
            && let Some(&item_idx) = lookup.get(item_path)
        {
            if is_page(Path::new(item_path)) {
                push(item_idx);
            } else if let Some(doc) = read_zip_text(archive, item_idx) {
                for img_ref in extract_image_refs(&doc) {
                    let resolved = resolve_relative(item_path, &img_ref);
                    if is_page(Path::new(&resolved))
                        && let Some(&img_idx) = lookup.get(&resolved)
                    {
                        push(img_idx);
                    }
                }
            }
        }
        rest = &after[end + 1..];
    }
    (!pages.is_empty()).then_some(pages)
}

fn extract_image_refs(xhtml: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let mut rest = xhtml;
    while let Some(lt) = rest.find('<') {
        let after = &rest[lt + 1..];
        let Some(gt) = after.find('>') else { break };
        let tag = &after[..gt];
        let name = tag
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        let local = name.rsplit(':').next().unwrap_or(name);
        if local.eq_ignore_ascii_case("img") {
            if let Some(src) = xml_attr(tag, "src") {
                refs.push(unescape_xml(src));
            }
        } else if local.eq_ignore_ascii_case("image")
            && let Some(href) = xml_attr(tag, "xlink:href").or_else(|| xml_attr(tag, "href"))
        {
            refs.push(unescape_xml(href));
        }
        rest = &after[gt + 1..];
    }
    refs
}

fn unescape_xml(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn epub_comic_info<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Option<ComicInfo> {
    let lookup = zip_lookup(archive);
    let opf_name = opf_path(archive, &lookup)?;
    let &opf_idx = lookup.get(&opf_name)?;
    let opf = read_zip_text(archive, opf_idx)?;
    let title = extract_xml_tag(&opf, "dc:title").or_else(|| extract_xml_tag(&opf, "title"));
    let manga_rtl = opf
        .find("<spine")
        .and_then(|s| opf[s..].find('>').map(|e| &opf[s..s + e]))
        .and_then(|tag| xml_attr(tag, "page-progression-direction"))
        .is_some_and(|dir| dir.eq_ignore_ascii_case("rtl"));
    (title.is_some() || manga_rtl).then_some(ComicInfo { title, manga_rtl })
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ComicInfo {
    pub title: Option<String>,
    pub manga_rtl: bool,
}

#[cfg(not(target_arch = "wasm32"))]
fn strip_xml_comments(xml: &str) -> String {
    if !xml.contains("<!--") {
        return xml.to_owned();
    }
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start + 4..].find("-->") else {
            return out;
        };
        rest = &rest[start + 4 + end + 3..];
    }
    out.push_str(rest);
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn extract_xml_tag(xml: &str, name: &str) -> Option<String> {
    let clean = strip_xml_comments(xml);
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut rest = clean.as_str();
    while let Some(pos) = rest.find(&open) {
        let after = &rest[pos + open.len()..];
        let next = after.as_bytes().first().copied();
        if matches!(next, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n')) {
            let gt = after.find('>')?;
            if after[..gt].ends_with('/') {
                rest = &after[gt + 1..];
                continue;
            }
            let body = &after[gt + 1..];
            let end = body.find(&close)?;
            let raw = body[..end].trim();
            let value = if let Some(cdata) = raw
                .strip_prefix("<![CDATA[")
                .and_then(|s| s.strip_suffix("]]>"))
            {
                cdata.trim().to_owned()
            } else {
                unescape_xml(raw)
            };
            return (!value.is_empty()).then_some(value);
        }
        rest = after;
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_comic_info(xml: &str) -> Option<ComicInfo> {
    let tag = |name: &str| extract_xml_tag(xml, name);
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
        let xml = "<ComicInfo><!-- <Series>Ignored</Series> --><Series xml:lang=\"en\">Dungeons &amp; Dragons</Series><Number>3</Number><Manga>YesAndRightToLeft</Manga></ComicInfo>";
        let info = parse_comic_info(xml).unwrap();
        assert_eq!(info.title.as_deref(), Some("Dungeons & Dragons #3"));
        assert!(info.manga_rtl);
        let cdata = "<ComicInfo><Title><![CDATA[JoJo's & Co]]></Title></ComicInfo>";
        assert_eq!(
            parse_comic_info(cdata).unwrap().title.as_deref(),
            Some("JoJo's & Co")
        );
        assert!(parse_comic_info("<ComicInfo></ComicInfo>").is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn tar_reads_comic_info() {
        let mut tar = tar::Builder::new(Vec::new());
        for (name, body) in [
            ("1.jpg", b"page1".as_slice()),
            (
                "ComicInfo.xml",
                b"<ComicInfo><Title>Tar &amp; Tale</Title><Manga>YesAndRightToLeft</Manga></ComicInfo>",
            ),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            tar.append_data(&mut header, name, body).unwrap();
        }
        let mut book = Archive::open(Cursor::new(tar.into_inner().unwrap()), "cbt").unwrap();
        let info = book.comic_info().unwrap();
        assert_eq!(info.title.as_deref(), Some("Tar & Tale"));
        assert!(info.manga_rtl);
    }

    #[test]
    fn epub_follows_spine_order_and_rtl_metadata() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let files: &[(&str, &[u8])] = &[
            (
                "META-INF/container.xml",
                br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
            ),
            (
                "OEBPS/content.opf",
                br#"<package>
                    <metadata><dc:title>Orbit &amp; Stars</dc:title></metadata>
                    <manifest>
                        <item id="p0" href="text/cover.xhtml" media-type="application/xhtml+xml"/>
                        <item id="p1" href="text/p1.xhtml" media-type="application/xhtml+xml"/>
                        <item id="img_cover" href="images/cover.jpg" media-type="image/jpeg"/>
                        <item id="img_1" href="images/001.jpg" media-type="image/jpeg"/>
                    </manifest>
                    <spine page-progression-direction="rtl">
                        <itemref idref="p0"/>
                        <itemref idref="p1"/>
                    </spine>
                </package>"#,
            ),
            (
                "OEBPS/text/cover.xhtml",
                br#"<html><body><img src="../images/cover.jpg"/></body></html>"#,
            ),
            (
                "OEBPS/text/p1.xhtml",
                br#"<html><body><svg><image xlink:href="../images/001.jpg"/></svg></body></html>"#,
            ),
            ("OEBPS/images/001.jpg", b"page-one"),
            ("OEBPS/images/cover.jpg", b"cover-art"),
        ];
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        let mut epub =
            Archive::open(Cursor::new(zip.finish().unwrap().into_inner()), "epub").unwrap();
        assert_eq!(epub.len(), 2);
        assert_eq!(epub.page(0).unwrap(), b"cover-art");
        assert_eq!(epub.page(1).unwrap(), b"page-one");
        #[cfg(not(target_arch = "wasm32"))]
        {
            let info = epub.comic_info().unwrap();
            assert_eq!(info.title.as_deref(), Some("Orbit & Stars"));
            assert!(info.manga_rtl);
        }
    }
}
