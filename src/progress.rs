#[cfg(unix)]
use std::os::unix::{
    ffi::OsStrExt,
    fs::{DirBuilderExt, OpenOptionsExt},
};
use std::{
    collections::BTreeMap,
    env, fs,
    hash::{BuildHasher, RandomState},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub page: usize,
    pub panel: usize,
    pub guided: bool,
    pub rtl: bool,
}

impl Position {
    pub fn same_place(self, other: Self) -> bool {
        self.page == other.page
            && self.guided == other.guided
            && (!self.guided || (self.panel == other.panel && self.rtl == other.rtl))
    }
}

pub struct Progress {
    file: Option<PathBuf>,
    last: Option<Position>,
}

fn state_dir() -> io::Result<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|p| p.join(".local/state")))
        .filter(|p| p.is_absolute())
        .map(|base| base.join("panelight"))
        .ok_or_else(|| io::Error::other("No state directory"))
}

fn private_dir(path: &Path) -> io::Result<()> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    dir.mode(0o700);
    dir.recursive(true).create(path)
}

fn writer() -> fs::OpenOptions {
    let mut options = fs::OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    options.mode(0o600);
    options
}

fn replace(file: &Path, data: &[u8]) -> io::Result<()> {
    let nonce = RandomState::new().hash_one(std::process::id());
    let temp = file.with_extension(format!("{nonce:x}.tmp"));
    let mut output = writer().create_new(true).open(&temp)?;
    let written = output.write_all(data);
    drop(output);
    if let Err(err) = written.and_then(|_| fs::rename(&temp, file)) {
        let _ = fs::remove_file(temp);
        return Err(err);
    }
    Ok(())
}

const HISTORY_LEN: usize = 12;
const LIST_BYTES: usize = 64 * 1024;

#[derive(Debug, PartialEq)]
pub struct Layout {
    pub size: [usize; 2],
    pub panels: Vec<crate::detect::Rect>,
}

pub type Layouts = BTreeMap<usize, Layout>;

fn parse_layout(line: &str) -> Option<(usize, Layout)> {
    let mut fields = line.split_whitespace();
    let page = fields.next()?.parse().ok()?;
    let size = [fields.next()?.parse().ok()?, fields.next()?.parse().ok()?];
    let mut panels = Vec::new();
    while let Some(left) = fields.next() {
        let [l, t, r, b]: crate::detect::Rect = [
            left.parse().ok()?,
            fields.next()?.parse().ok()?,
            fields.next()?.parse().ok()?,
            fields.next()?.parse().ok()?,
        ];
        if l >= r || t >= b || r as usize > size[0] || b as usize > size[1] {
            return None;
        }
        panels.push([l, t, r, b]);
    }
    (!panels.is_empty()).then_some((page, Layout { size, panels }))
}

fn read_list(file: &Path) -> io::Result<Vec<u8>> {
    let input = match fs::File::open(file) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        result => result?,
    };
    let mut bytes = Vec::new();
    input.take(LIST_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > LIST_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Saved list exceeds 64 KiB",
        ));
    }
    Ok(bytes)
}

fn write_list(file: &Path, lines: impl Iterator<Item = String>) -> io::Result<()> {
    let mut text = String::new();
    for line in lines {
        text.push_str(&line);
        if text.len() > LIST_BYTES {
            return Err(io::Error::other("Saved list exceeds 64 KiB"));
        }
    }
    if text.is_empty() {
        return fs::remove_file(file);
    }
    private_dir(file.parent().unwrap())?;
    replace(file, text.as_bytes())
}

fn read_recent(file: &Path) -> io::Result<Vec<PathBuf>> {
    let bytes = read_list(file)?;
    // Unix filenames may contain newlines and arbitrary non-UTF-8 bytes, but never NUL.
    let mut paths = Vec::new();
    for raw in bytes.split(|&b| b == 0) {
        #[cfg(unix)]
        let path = Path::new(std::ffi::OsStr::from_bytes(raw));
        #[cfg(not(unix))]
        let path = Path::new(std::str::from_utf8(raw).map_err(io::Error::other)?);
        if path.is_absolute() && !paths.iter().any(|p| p == path) {
            paths.push(path.to_owned());
            if paths.len() == HISTORY_LEN {
                break;
            }
        }
    }
    Ok(paths)
}

fn lock_list(dir: &Path, name: &str) -> io::Result<fs::File> {
    private_dir(dir)?;
    // Lock a separate file because each atomic rename replaces the list inode.
    let lock = writer().create(true).truncate(false).open(dir.join(name))?;
    lock.lock()?;
    Ok(lock)
}

fn update_recent(dir: &Path, path: &Path, promote: bool) -> io::Result<()> {
    let _lock = lock_list(dir, "recent.lock")?;
    let file = dir.join("recent");
    let mut paths = read_recent(&file)?;
    match paths.iter().position(|p| p == path) {
        Some(0) if promote => return Ok(()),
        None if !promote => return Ok(()),
        Some(i) => {
            paths.remove(i);
        }
        None => {}
    }
    if promote {
        paths.insert(0, path.to_owned());
        paths.truncate(HISTORY_LEN);
    }
    let mut bytes = Vec::new();
    for path in paths {
        bytes.extend_from_slice(path.as_os_str().as_encoded_bytes());
        bytes.push(0);
    }
    if bytes.len() > LIST_BYTES {
        return Err(io::Error::other("Reading history exceeds 64 KiB"));
    }
    replace(&file, &bytes)
}

pub fn recent() -> io::Result<Vec<PathBuf>> {
    read_recent(&state_dir()?.join("recent"))
}

pub fn recent_path(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.canonicalize()?;
    // Format selection depends on the extension, which can belong to a symlink.
    if target.extension() != path.extension() && !target.is_dir() {
        target = std::path::absolute(path)?;
    }
    Ok(target)
}

pub fn record(path: &Path) -> io::Result<()> {
    update_recent(&state_dir()?, path, true)
}

pub fn forget(path: &Path) -> io::Result<()> {
    update_recent(&state_dir()?, path, false)
}

fn fingerprint(path: &Path) -> io::Result<String> {
    // FNV-1a gives a stable filename independent of Rust's default hasher.
    let path = path.canonicalize()?;
    let mut hash = 0xcbf29ce484222325u64;
    for &byte in path.as_os_str().as_encoded_bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    Ok(format!("{hash:016x}"))
}

fn read_position(file: &Path) -> Option<Position> {
    let mut text = String::new();
    fs::File::open(file)
        .ok()?
        .take(65)
        .read_to_string(&mut text)
        .ok()?;
    parse_position(&text)
}

fn position_line(p: Position) -> String {
    format!("{} {} {} {}\n", p.page, p.panel, p.guided, p.rtl)
}

fn parse_position(text: &str) -> Option<Position> {
    if text.len() > 64 {
        return None;
    }
    let mut fields = text.split_whitespace();
    let position = Position {
        page: fields.next()?.parse().ok()?,
        panel: fields.next()?.parse().ok()?,
        guided: fields.next()?.parse().ok()?,
        rtl: fields.next()?.parse().ok()?,
    };
    fields.next().is_none().then_some(position)
}

impl Progress {
    pub fn open(path: &Path) -> Self {
        let file = state_dir()
            .ok()
            .zip(fingerprint(path).ok())
            .map(|(dir, key)| dir.join("positions").join(key));
        let last = file.as_deref().and_then(read_position);
        Self { file, last }
    }

    pub fn read(&self) -> Option<Position> {
        self.last
    }

    fn file(&self) -> io::Result<&Path> {
        self.file
            .as_deref()
            .ok_or_else(|| io::Error::other("No progress path"))
    }

    pub fn save(&mut self, position: Position) -> io::Result<()> {
        if self.last == Some(position) {
            return Ok(());
        }
        let file = self.file()?;
        private_dir(file.parent().unwrap())?;
        replace(file, position_line(position).as_bytes())?;
        self.last = Some(position);
        Ok(())
    }

    fn list_file(&self, name: &str) -> io::Result<PathBuf> {
        let file = self.file()?;
        Ok(file
            .parent()
            .unwrap()
            .with_file_name(name)
            .join(file.file_name().unwrap()))
    }

    pub fn bookmarks(&self) -> io::Result<Vec<Position>> {
        let bytes = read_list(&self.list_file("bookmarks")?)?;
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid bookmark data");
        std::str::from_utf8(&bytes)
            .map_err(|_| invalid())?
            .lines()
            .map(|line| parse_position(line).ok_or_else(invalid))
            .collect()
    }

    pub fn set_bookmark(&self, position: Position, present: bool) -> io::Result<Vec<Position>> {
        let file = self.list_file("bookmarks")?;
        let dir = file.parent().unwrap();
        let _lock = lock_list(dir.parent().unwrap(), "bookmarks.lock")?;
        let mut items = self.bookmarks()?;
        if items.iter().any(|p| p.same_place(position)) == present {
            return Ok(items);
        }
        if present {
            items.push(position);
        } else {
            items.retain(|p| !p.same_place(position));
        }
        write_list(&file, items.iter().copied().map(position_line))?;
        Ok(items)
    }

    pub fn whole_pages(&self) -> io::Result<Vec<usize>> {
        let bytes = read_list(&self.list_file("whole-pages")?)?;
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid whole-page data");
        let mut pages = std::str::from_utf8(&bytes)
            .map_err(|_| invalid())?
            .lines()
            .map(|line| line.parse().map_err(|_| invalid()))
            .collect::<io::Result<Vec<usize>>>()?;
        pages.sort_unstable();
        pages.dedup();
        Ok(pages)
    }

    pub fn layouts(&self) -> io::Result<Layouts> {
        let bytes = read_list(&self.list_file("layouts")?)?;
        std::str::from_utf8(&bytes)
            .map_err(io::Error::other)?
            .lines()
            .map(|line| parse_layout(line).ok_or_else(|| io::Error::other("Invalid panel layout")))
            .collect()
    }

    pub fn set_layout(&self, page: usize, layout: Option<Layout>) -> io::Result<Layouts> {
        use std::fmt::Write;
        let file = self.list_file("layouts")?;
        let _lock = lock_list(file.parent().unwrap().parent().unwrap(), "layouts.lock")?;
        let mut layouts = self.layouts()?;
        if let Some(layout) = layout {
            layouts.insert(page, layout);
        } else if layouts.remove(&page).is_none() {
            return Ok(layouts);
        }
        write_list(
            &file,
            layouts.iter().map(|(index, layout)| {
                let [w, h] = layout.size;
                let mut line = format!("{index} {w} {h}");
                for [l, t, r, b] in &layout.panels {
                    write!(line, " {l} {t} {r} {b}").unwrap();
                }
                line.push('\n');
                line
            }),
        )?;
        Ok(layouts)
    }

    pub fn set_whole_page(&self, page: usize, whole: bool) -> io::Result<Vec<usize>> {
        let file = self.list_file("whole-pages")?;
        let dir = file.parent().unwrap();
        let _lock = lock_list(dir.parent().unwrap(), "whole-pages.lock")?;
        let mut pages = self.whole_pages()?;
        match pages.binary_search(&page) {
            Err(i) if whole => pages.insert(i, page),
            Ok(i) if !whole => {
                pages.remove(i);
            }
            _ => return Ok(pages),
        }
        write_list(&file, pages.iter().map(|p| format!("{p}\n")))?;
        Ok(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_layouts_preserve_order_and_reject_invalid_bounds() {
        for bad in ["0 8 8", "0 8 8 0 0 9 8", "0 8 8 2 2 2 6", "0 8 8 0 0 6"] {
            assert!(parse_layout(bad).is_none());
        }
        let dir = env::temp_dir().join(format!("panelight-layout-{}", std::process::id()));
        let book = Progress {
            file: Some(dir.join("positions/first")),
            last: None,
        };
        let (_, layout) = parse_layout("4 8 8 4 0 8 8 0 0 4 8").unwrap();
        let saved = book.set_layout(4, Some(layout)).unwrap();
        assert_eq!(saved, book.layouts().unwrap());
        assert_eq!(saved[&4].panels[0], [4, 0, 8, 8]);
        assert!(book.set_layout(4, None).unwrap().is_empty());
        assert!(book.layouts().unwrap().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn whole_pages_are_per_comic_and_reversible_across_readers() {
        let dir = env::temp_dir().join(format!("panelight-whole-{}", std::process::id()));
        let reader = |key| Progress {
            file: Some(dir.join("positions").join(key)),
            last: None,
        };
        let book = reader("first");
        let other = reader("first");
        assert!(book.whole_pages().unwrap().is_empty());
        assert_eq!(book.set_whole_page(718, true).unwrap(), [718]);
        assert_eq!(other.set_whole_page(0, true).unwrap(), [0, 718]);
        assert_eq!(book.set_whole_page(718, true).unwrap(), [0, 718]);
        assert_eq!(reader("first").whole_pages().unwrap(), [0, 718]);
        assert!(reader("second").whole_pages().unwrap().is_empty());
        assert!(book.bookmarks().unwrap().is_empty());
        assert_eq!(book.set_whole_page(718, false).unwrap(), [0]);
        assert_eq!(other.set_whole_page(718, false).unwrap(), [0]);
        assert!(other.set_whole_page(0, false).unwrap().is_empty());
        let file = dir.join("whole-pages/first");
        assert!(!file.exists());
        for bad in [b"0\nbroken\n".to_vec(), vec![0; LIST_BYTES + 1]] {
            fs::write(&file, &bad).unwrap();
            assert!(book.set_whole_page(0, false).is_err());
            assert_eq!(fs::read(&file).unwrap(), bad);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bookmarks_are_independent_of_resume_and_distinct_by_reading_mode() {
        let dir = env::temp_dir().join(format!("panelight-bookmarks-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut book = Progress {
            file: Some(dir.join("positions/key")),
            last: None,
        };
        let a = Position {
            page: 3,
            panel: 1,
            guided: true,
            rtl: false,
        };
        let b = Position { rtl: true, ..a };
        let full = Position { guided: false, ..a };
        book.save(a).unwrap();
        assert!(book.bookmarks().unwrap().is_empty());
        assert_eq!(book.set_bookmark(a, true).unwrap(), [a]);
        assert_eq!(book.set_bookmark(b, true).unwrap(), [a, b]);
        assert_eq!(book.set_bookmark(full, true).unwrap(), [a, b, full]);
        let same_page = Position {
            panel: 7,
            rtl: true,
            ..full
        };
        assert_eq!(book.set_bookmark(same_page, true).unwrap(), [a, b, full]);
        assert_eq!(book.set_bookmark(same_page, false).unwrap(), [a, b]);
        assert_eq!(book.set_bookmark(a, false).unwrap(), [b]);
        assert!(book.set_bookmark(b, false).unwrap().is_empty());
        let file = dir.join("bookmarks/key");
        assert!(!file.exists());
        assert_eq!(read_position(&dir.join("positions/key")), Some(a));
        for bad in [b"broken".to_vec(), vec![0; LIST_BYTES + 1]] {
            fs::write(&file, &bad).unwrap();
            assert!(book.set_bookmark(a, true).is_err());
            assert_eq!(fs::read(&file).unwrap(), bad);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stale_remove_does_not_recreate_or_rewrite_bookmarks() {
        let dir = env::temp_dir().join(format!("panelight-stale-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let book = Progress {
            file: Some(dir.join("positions/key")),
            last: None,
        };
        let a = Position {
            page: 1,
            panel: 0,
            guided: false,
            rtl: false,
        };
        let b = Position { page: 2, ..a };
        let stale = book.set_bookmark(a, true).unwrap()[0];
        let file = book.list_file("bookmarks").unwrap();
        // Another reader removed a and saved b. Preserve even its whitespace.
        let other = "2  0 false false\n";
        fs::write(&file, other).unwrap();
        assert_eq!(book.set_bookmark(stale, false).unwrap(), [b]);
        assert_eq!(book.set_bookmark(b, true).unwrap(), [b]);
        assert_eq!(fs::read_to_string(&file).unwrap(), other);
        book.set_bookmark(b, false).unwrap();
        assert!(book.set_bookmark(b, false).unwrap().is_empty());
        assert!(!file.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn recents_limit_promote_and_forget_missing() {
        let dir = env::temp_dir().join(format!("panelight-recent-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("recent");
        assert!(read_recent(&file).unwrap().is_empty());
        for i in 0..13 {
            update_recent(&dir, &dir.join(i.to_string()), true).unwrap();
        }
        let first = dir.join("1");
        update_recent(&dir, &first, true).unwrap();
        let paths = read_recent(&file).unwrap();
        assert_eq!(paths.len(), 12);
        assert_eq!(paths[0], first);
        assert_eq!(paths[1], dir.join("12"));
        assert!(!paths.contains(&dir.join("0")));
        update_recent(&dir, &first, false).unwrap();
        assert_eq!(read_recent(&file).unwrap(), paths[1..]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn progress_is_private_and_idle_writers_do_not_overwrite() {
        let root = env::temp_dir().join(format!("panelight-position-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("positions/test");
        let mut reader = Progress {
            file: Some(file.clone()),
            last: None,
        };
        let first = Position {
            page: 13,
            panel: 4,
            guided: true,
            rtl: false,
        };
        let next = Position {
            page: 14,
            panel: 0,
            guided: false,
            rtl: true,
        };
        reader.save(first).unwrap();
        let mut idle = Progress {
            file: Some(file.clone()),
            last: read_position(&file),
        };
        assert_eq!(idle.read(), Some(first));
        reader.save(next).unwrap();
        idle.save(first).unwrap();
        assert_eq!(read_position(&file), Some(next));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        for bad in ["", "1 2 false", "3 0 no true", "1 2 true false extra"] {
            fs::write(&file, bad).unwrap();
            assert_eq!(read_position(&file), None);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn identity_uses_canonical_path_bytes() {
        use std::os::unix::fs::symlink;
        let dir = env::temp_dir().join(format!("panelight-path-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        // APFS requires valid UTF-8 filenames. Exercise raw bytes on Linux.
        #[cfg(target_os = "linux")]
        let names = [b"a\n\xff".as_slice(), b"a\n\xfe".as_slice()];
        #[cfg(not(target_os = "linux"))]
        let names = ["a\n甲".as_bytes(), "a\n乙".as_bytes()];
        let [a, b] = names.map(|name| {
            dir.join(std::ffi::OsStr::from_bytes(name))
                .join("comic.cbz")
        });
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        symlink(&a, dir.join("link")).unwrap();
        assert_eq!(
            fingerprint(&a).unwrap(),
            fingerprint(&dir.join("link")).unwrap()
        );
        assert_ne!(fingerprint(&a).unwrap(), fingerprint(&b).unwrap());
        update_recent(&dir, &a, true).unwrap();
        update_recent(&dir, &b, true).unwrap();
        assert_eq!(read_recent(&dir.join("recent")).unwrap(), [b, a]);
        fs::remove_dir_all(dir).unwrap();
    }
}
