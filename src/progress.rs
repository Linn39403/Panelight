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
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub page: usize,
    pub panel: usize,
    pub guided: bool,
    pub rtl: bool,
    pub ai: Option<bool>,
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

pub(super) fn app_dir(xdg: &str, windows: &str, fallback: &str) -> Option<PathBuf> {
    let base = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if let Some(path) = base(xdg) {
        return Some(path.join("panelight"));
    }
    let legacy = env::home_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join(fallback).join("panelight"));
    if cfg!(windows)
        && let Some(root) = base(windows)
    {
        return Some(windows_dir(root.join("panelight"), legacy));
    }
    legacy
}

fn windows_dir(native: PathBuf, legacy: Option<PathBuf>) -> PathBuf {
    // Keep using existing data from older Windows releases.
    legacy
        .filter(|old| !native.is_dir() && old.is_dir())
        .unwrap_or(native)
}

fn state_dir() -> io::Result<PathBuf> {
    app_dir("XDG_STATE_HOME", "LOCALAPPDATA", ".local/state")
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

pub(crate) fn replace(file: &Path, data: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let counter = NEXT.fetch_add(1, Ordering::Relaxed);
    let nonce = RandomState::new().hash_one(std::process::id());
    let temp = file.with_extension(format!("{nonce:x}-{counter:x}.tmp"));
    let mut output = writer().create_new(true).open(&temp)?;
    let written = output.write_all(data);
    drop(output);
    if let Err(err) = written.and_then(|_| fs::rename(&temp, file)) {
        let _ = fs::remove_file(temp);
        return Err(err);
    }
    Ok(())
}

const HISTORY_LEN: usize = 36;
const LIST_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub size: [usize; 2],
    pub panels: Vec<crate::detect::Rect>,
}

impl Layout {
    pub fn scaled_to(&self, target: [usize; 2]) -> Option<Vec<crate::detect::Rect>> {
        if self.size == target {
            return Some(self.panels.clone());
        }
        let [sw, sh] = self.size;
        let [tw, th] = target;
        if sw == 0 || sh == 0 || tw == 0 || th == 0 {
            return None;
        }
        // Aspect ratios must match within rounding error from resizing.
        let lhs = (sw as u128) * (th as u128);
        let rhs = (tw as u128) * (sh as u128);
        let tol = (sw.max(tw) as u128 + sh.max(th) as u128) * 2;
        if lhs.abs_diff(rhs) > tol {
            return None;
        }
        let scale = |v: u32, from: usize, to: usize| -> u32 {
            ((u64::from(v) * to as u64 + from as u64 / 2) / from as u64).min(to as u64) as u32
        };
        let mut panels = Vec::with_capacity(self.panels.len());
        for &[l, t, r, b] in &self.panels {
            let nl = scale(l, sw, tw);
            let nt = scale(t, sh, th);
            let nr = scale(r, sw, tw);
            let nb = scale(b, sh, th);
            if nl >= nr || nt >= nb {
                return None;
            }
            panels.push([nl, nt, nr, nb]);
        }
        (!panels.is_empty()).then_some(panels)
    }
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
        return match fs::remove_file(file) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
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
    // A file link supplies both the format extension and the folder for Next volume.
    if path.is_symlink() && path.is_file() {
        return std::path::absolute(path);
    }
    path.canonicalize()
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
    match p.ai {
        Some(ai) => format!("{} {} {} {} {ai}\n", p.page, p.panel, p.guided, p.rtl),
        None => format!("{} {} {} {}\n", p.page, p.panel, p.guided, p.rtl),
    }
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
        ai: match fields.next() {
            Some(tok) => Some(tok.parse().ok()?),
            None => None,
        },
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

    pub fn replace_layouts(&self, layouts: &Layouts) -> io::Result<()> {
        use std::fmt::Write;
        let file = self.list_file("layouts")?;
        let _lock = lock_list(file.parent().unwrap().parent().unwrap(), "layouts.lock")?;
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
        )
    }
}

pub fn export_layouts_json(layouts: &Layouts) -> String {
    use std::fmt::Write;
    let mut out = String::from("{\n  \"pages\": {\n");
    for (idx, (page, layout)) in layouts.iter().enumerate() {
        let [w, h] = layout.size;
        write!(out, "    \"{page}\": {{\"size\": [{w}, {h}], \"panels\": [").unwrap();
        for (pi, [l, t, r, b]) in layout.panels.iter().enumerate() {
            if pi > 0 {
                out.push_str(", ");
            }
            write!(out, "[{l}, {t}, {r}, {b}]").unwrap();
        }
        out.push_str(if idx + 1 < layouts.len() {
            "]},\n"
        } else {
            "]}\n"
        });
    }
    out.push_str("  }\n}\n");
    out
}

const MAX_IMPORT_BYTES: u64 = 512 * 1024;

pub fn read_layouts_json_file(path: &Path) -> io::Result<Layouts> {
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_IMPORT_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Panel edits file exceeds 512 KiB",
        ));
    }
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid UTF-8 in panel edits"))?;
    import_layouts_json(text)
}

enum Json {
    Object(Vec<(String, Json)>),
    Array(Vec<Json>),
    Number(u64),
    Other,
}

struct JsonParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Some(())
        } else {
            None
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while self.pos < self.src.len() {
            let b = self.src[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    let esc = *self.src.get(self.pos)?;
                    self.pos += 1;
                    match esc {
                        b'"' | b'\\' | b'/' => out.push(esc as char),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex =
                                std::str::from_utf8(self.src.get(self.pos..self.pos + 4)?).ok()?;
                            let code = u32::from_str_radix(hex, 16).ok()?;
                            self.pos += 4;
                            out.push(char::from_u32(code)?);
                        }
                        _ => return None,
                    }
                }
                c if c < 0x20 => return None,
                _ => {
                    // Preserve UTF-8 multi-byte sequences cleanly.
                    let start = self.pos - 1;
                    let s = std::str::from_utf8(&self.src[start..]).ok()?;
                    let ch = s.chars().next()?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        None
    }

    fn parse_value(&mut self, depth: usize) -> Option<Json> {
        if depth > 16 {
            return None;
        }
        match self.peek()? {
            b'{' => {
                self.pos += 1;
                let mut entries = Vec::new();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Some(Json::Object(entries));
                }
                loop {
                    let key = self.parse_string()?;
                    self.expect(b':')?;
                    let value = self.parse_value(depth + 1)?;
                    entries.push((key, value));
                    match self.peek()? {
                        b',' => self.pos += 1,
                        b'}' => {
                            self.pos += 1;
                            return Some(Json::Object(entries));
                        }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                let mut items = Vec::new();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.parse_value(depth + 1)?);
                    match self.peek()? {
                        b',' => self.pos += 1,
                        b']' => {
                            self.pos += 1;
                            return Some(Json::Array(items));
                        }
                        _ => return None,
                    }
                }
            }
            b'"' => {
                self.parse_string()?;
                Some(Json::Other)
            }
            b'0'..=b'9' | b'-' => {
                let start = self.pos;
                if self.src[self.pos] == b'-' {
                    self.pos += 1;
                }
                let digits_start = self.pos;
                while self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
                    self.pos += 1;
                }
                if self.pos == digits_start {
                    return None;
                }
                let mut float = false;
                if self.src.get(self.pos) == Some(&b'.') {
                    float = true;
                    self.pos += 1;
                    let frac_start = self.pos;
                    while self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
                        self.pos += 1;
                    }
                    if self.pos == frac_start {
                        return None;
                    }
                }
                if matches!(self.src.get(self.pos), Some(b'e' | b'E')) {
                    float = true;
                    self.pos += 1;
                    if matches!(self.src.get(self.pos), Some(b'+' | b'-')) {
                        self.pos += 1;
                    }
                    let exp_start = self.pos;
                    while self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
                        self.pos += 1;
                    }
                    if self.pos == exp_start {
                        return None;
                    }
                }
                if float || self.src[start] == b'-' {
                    Some(Json::Other)
                } else {
                    let s = std::str::from_utf8(&self.src[start..self.pos]).ok()?;
                    Some(Json::Number(s.parse().ok()?))
                }
            }
            _ => {
                for lit in [b"true".as_slice(), b"false", b"null"] {
                    if self.src[self.pos..].starts_with(lit) {
                        self.pos += lit.len();
                        return Some(Json::Other);
                    }
                }
                None
            }
        }
    }
}

pub fn import_layouts_json(text: &str) -> io::Result<Layouts> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid panel edits JSON");
    let mut parser = JsonParser {
        src: text.as_bytes(),
        pos: 0,
    };
    let root = parser.parse_value(0).ok_or_else(invalid)?;
    if parser.peek().is_some() {
        return Err(invalid());
    }
    let Json::Object(root_entries) = root else {
        return Err(invalid());
    };
    let pages_obj = root_entries
        .into_iter()
        .find_map(|(k, v)| (k == "pages").then_some(v))
        .ok_or_else(invalid)?;
    let Json::Object(page_entries) = pages_obj else {
        return Err(invalid());
    };
    let mut layouts = Layouts::new();
    for (key, value) in page_entries {
        let page: usize = key.parse().map_err(|_| invalid())?;
        let Json::Object(fields) = value else {
            return Err(invalid());
        };
        let mut size = None;
        let mut raw_panels = None;
        for (k, v) in fields {
            match k.as_str() {
                "size" => size = Some(v),
                "panels" => raw_panels = Some(v),
                _ => {}
            }
        }
        let Some(Json::Array(dims)) = size else {
            return Err(invalid());
        };
        let [Json::Number(w), Json::Number(h)] = dims.as_slice() else {
            return Err(invalid());
        };
        let (w, h) = (usize::try_from(*w).ok(), usize::try_from(*h).ok());
        let (Some(w), Some(h)) = (w, h) else {
            return Err(invalid());
        };
        if w == 0 || h == 0 {
            return Err(invalid());
        }
        let Some(Json::Array(panel_items)) = raw_panels else {
            return Err(invalid());
        };
        let mut panels = Vec::with_capacity(panel_items.len());
        for item in panel_items {
            let Json::Array(coords) = item else {
                return Err(invalid());
            };
            let [
                Json::Number(l),
                Json::Number(t),
                Json::Number(r),
                Json::Number(b),
            ] = coords.as_slice()
            else {
                return Err(invalid());
            };
            let (Ok(l), Ok(t), Ok(r), Ok(b)) = (
                u32::try_from(*l),
                u32::try_from(*t),
                u32::try_from(*r),
                u32::try_from(*b),
            ) else {
                return Err(invalid());
            };
            if l >= r || t >= b || r as usize > w || b as usize > h {
                return Err(invalid());
            }
            panels.push([l, t, r, b]);
        }
        if panels.is_empty() {
            return Err(invalid());
        }
        layouts.insert(
            page,
            Layout {
                size: [w, h],
                panels,
            },
        );
    }
    Ok(layouts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_prefers_appdata_without_hiding_legacy_saves() {
        let root = env::temp_dir().join(format!("panelight-appdata-{}", std::process::id()));
        let native = root.join("AppData/panelight");
        let legacy = root.join(".config/panelight");
        let choose = || windows_dir(native.clone(), Some(legacy.clone()));
        assert_eq!(choose(), native);
        fs::create_dir_all(&legacy).unwrap();
        assert_eq!(choose(), legacy);
        fs::create_dir_all(&native).unwrap();
        assert_eq!(choose(), native);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn concurrent_replacements_leave_one_complete_record() {
        let dir = env::temp_dir().join(format!("panelight-replace-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("position");
        std::thread::scope(|scope| {
            let file = &file;
            for n in 0..8 {
                scope.spawn(move || replace(file, &[n; 64]).unwrap());
            }
        });
        let bytes = fs::read(file).unwrap();
        assert_eq!(bytes, [bytes[0]; 64]);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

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
        // Replacing with an empty layout map when no file exists must succeed.
        book.replace_layouts(&Layouts::new()).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn layout_scales_across_resolutions_and_rejects_mismatched_aspect() {
        let layout = Layout {
            size: [1365, 2048],
            panels: vec![[0, 0, 1365, 1024], [0, 1024, 1365, 2048]],
        };
        let scaled = layout.scaled_to([2400, 3600]).unwrap();
        assert_eq!(scaled, [[0, 0, 2400, 1800], [0, 1800, 2400, 3600]]);
        assert!(layout.scaled_to([3600, 2400]).is_none());
    }

    #[test]
    fn import_json_handles_key_order_and_rejects_malformed_arrays() {
        let reordered =
            r#"{"pages":{"2":{"panels":[[0,0,50,100],[50,0,100,100]],"size":[100,100]}}}"#;
        let parsed = import_layouts_json(reordered).unwrap();
        assert_eq!(parsed[&2].size, [100, 100]);
        assert_eq!(parsed[&2].panels.len(), 2);
        assert!(import_layouts_json(r#"{"pages":{}}"#).unwrap().is_empty());
        for bad in [
            r#"{"pages":{"0":{"size":[100,"x",100],"panels":[[0,0,50,50]]}}}"#,
            r#"{"pages":{"0":{"size":[100,100],"panels":[[0,"bad",0,50,50]]}}}"#,
            r#"{"pages":"not-an-object"}"#,
            r#"{"pages":{}} trailing"#,
        ] {
            assert!(
                import_layouts_json(bad).is_err(),
                "expected error for {bad}"
            );
        }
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
            ai: None,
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
            ai: None,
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
        for i in 0..37 {
            update_recent(&dir, &dir.join(i.to_string()), true).unwrap();
        }
        let first = dir.join("1");
        update_recent(&dir, &first, true).unwrap();
        let paths = read_recent(&file).unwrap();
        assert_eq!(paths.len(), 36);
        assert_eq!(paths[0], first);
        assert_eq!(paths[1], dir.join("36"));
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
            ai: Some(true),
        };
        let next = Position {
            page: 14,
            panel: 0,
            guided: false,
            rtl: true,
            ai: None,
        };
        reader.save(first).unwrap();
        let mut idle = Progress {
            file: Some(file.clone()),
            last: read_position(&file),
        };
        assert_eq!(idle.read(), Some(first));
        // Backward compatibility with legacy 4-field position files.
        fs::write(&file, "13 4 true false\n").unwrap();
        assert_eq!(read_position(&file), Some(Position { ai: None, ..first }));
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
