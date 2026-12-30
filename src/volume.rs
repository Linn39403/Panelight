use super::*;
use std::{
    ffi::{OsStr, OsString},
    fs, io,
    path::Path,
    sync::mpsc,
};

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| book::EXTENSIONS.iter().any(|s| s.eq_ignore_ascii_case(ext)))
        && image::ImageFormat::from_path(path).is_err()
}

// Retain only the nearest later filename, even in a large directory.
fn successor(current: &Path) -> io::Result<Option<PathBuf>> {
    let (Some(dir), Some(current)) = (current.parent(), current.file_name()) else {
        return Ok(None);
    };
    let mut next: Option<OsString> = None;
    let later = |a: &OsStr, b: &OsStr| {
        natord::compare_ignore_case(&a.to_string_lossy(), &b.to_string_lossy())
            .then_with(|| a.cmp(b))
            .is_gt()
    };
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.')
            || !supported(Path::new(&name))
            || !later(&name, current)
            || next.as_ref().is_some_and(|best| !later(best, &name))
            || !entry.path().is_file()
        {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_HIDDEN: u32 = 2;
            if entry.metadata()?.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0 {
                continue;
            }
        }
        next = Some(name);
    }
    Ok(next.map(|name| dir.join(name)))
}

#[derive(Default)]
pub(super) struct Volume {
    current: Option<PathBuf>,
    scan: Option<mpsc::Receiver<io::Result<Option<PathBuf>>>>,
    next: Option<PathBuf>,
    pub visible: bool,
}

impl Volume {
    pub fn new(path: &Path) -> Self {
        Self {
            current: supported(path).then(|| path.to_owned()),
            ..Self::default()
        }
    }

    pub fn available(&self) -> bool {
        self.current.is_some()
    }
}

impl Reader {
    pub(super) fn volume_controls(&mut self, ui: &mut Ui) {
        if ui
            .add_sized(
                [144., 32.],
                Button::new(key_label(ui, "&Next volume", false)),
            )
            .on_hover_text("Find the next comic in this folder · N")
            .clicked()
        {
            self.next_volume(ui.ctx());
        }
    }

    pub(super) fn next_volume(&mut self, ctx: &Context) {
        let Some(current) = self.volume.current.clone() else {
            return;
        };
        if self.opening.target.is_some() || self.volume.visible {
            return;
        }
        self.volume.visible = true;
        self.volume.next = None;
        // A dismissed scan can still be reading a slow folder. Reuse it.
        if self.volume.scan.is_none() {
            let (send, result) = mpsc::channel();
            self.volume.scan = Some(result);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(successor(&current));
                ctx.request_repaint();
            });
        }
    }

    pub(super) fn volume_prompt(&mut self, ctx: &Context) {
        let volume = &mut self.volume;
        let already_shown = volume.next.is_some();
        if let Some(scan) = &volume.scan
            && let result @ (Ok(_) | Err(mpsc::TryRecvError::Disconnected)) = scan.try_recv()
        {
            volume.scan = None;
            match result.unwrap_or_else(|_| Err(io::Error::other("Search stopped"))) {
                Ok(path) => volume.next = path,
                Err(e) => {
                    volume.visible = false;
                    self.error = Some(format!("Could not check this folder. {e}"));
                    ctx.request_repaint();
                    return;
                }
            }
        }
        let prompt = Modal::new(Id::new("next-volume"))
            .frame(Frame::NONE.fill(BAR).inner_margin(20).corner_radius(12))
            .show(ctx, |ui| {
                ui.set_width(360.);
                ui.heading("Next volume");
                if let Some(path) = &volume.next {
                    ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                } else if volume.scan.is_some() {
                    ui.label("Checking this folder…");
                } else {
                    ui.label("No later comic found in this folder.");
                }
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                    volume.next.is_some()
                        && (ui.button("Open").clicked()
                            || (already_shown && once(ctx, Key::Enter, Modifiers::NONE)))
                })
                .inner
            });
        if prompt.should_close() {
            volume.visible = false;
        } else if prompt.inner
            && let Some(path) = volume.next.take()
        {
            volume.visible = false;
            self.open_with_rtl(ctx, path, self.rtl);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_comics_in_natural_order() {
        let dir = std::env::temp_dir().join(format!("panelight-next-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("Book 3.cbz")).unwrap();
        for name in [
            "Book 1.cbz",
            "Book 2.CBR",
            "book 4.png",
            "Book 5.txt",
            "Book 10.PDF",
            ".other.pdf",
        ] {
            fs::write(dir.join(name), []).unwrap();
        }
        let next = |name: &str| successor(&dir.join(name)).unwrap();
        assert_eq!(next(".a.pdf"), Some(dir.join("Book 1.cbz")));
        assert_eq!(next("Book 1.cbz"), Some(dir.join("Book 2.CBR")));
        assert_eq!(next("Book 2.CBR"), Some(dir.join("Book 10.PDF")));
        assert_eq!(next("Book 10.PDF"), None);
        assert!(!Volume::new(&dir.join("book 4.png")).available());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink("missing", dir.join("Book 6.cbz")).unwrap();
            let link = dir.join("Book 7.PDF");
            let target = dir.join("Book 3.cbz/external.PDF");
            fs::write(&target, []).unwrap();
            symlink(target, &link).unwrap();
            assert_eq!(next("Book 2.CBR"), Some(link.clone()));
            let reopened = progress::recent_path(&link).unwrap();
            assert_eq!(successor(&reopened).unwrap(), Some(dir.join("Book 10.PDF")));
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
