use super::*;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

// Only one archive is indexed at once. A newer choice replaces any queued path.
#[derive(Default)]
pub(super) struct Opening {
    pub target: Option<PathBuf>,
    default_rtl: bool,
    job: Option<Job>,
}

struct Job {
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<Prepared, String>>,
}

struct Prepared {
    book: previews::OpenBook,
    path: PathBuf,
    title: String,
    position: Position,
    ai: bool,
    progress: Progress,
    bookmarks: std::io::Result<Vec<Position>>,
    layouts: std::io::Result<progress::Layouts>,
    volume: volume::Volume,
    recent: std::io::Result<PathBuf>,
    first: Page,
}

impl Prepared {
    fn read(
        ctx: Context,
        path: &Path,
        ai_available: bool,
        default_ai: bool,
        invert: bool,
        default_rtl: bool,
        cancelled: &AtomicBool,
    ) -> Result<Self, String> {
        let book = Book::open(path)?;
        if cancelled.load(Ordering::Relaxed) {
            return Err("Opening cancelled".into());
        }
        let info = book.comic_info();
        let title = info
            .as_ref()
            .and_then(|c| c.title.clone())
            .unwrap_or_else(|| Book::title(path));
        let recent = progress::recent_path(path);
        let volume = if matches!(book, Book::Images(_)) {
            volume::Volume::default()
        } else {
            volume::Volume::new(recent.as_deref().unwrap_or(path))
        };
        let progress = Progress::open(path);
        let bookmarks = progress.bookmarks();
        let layouts = progress.layouts();
        let rtl_default = default_rtl || info.is_some_and(|c| c.manga_rtl);
        let mut position = progress.read().unwrap_or(Position {
            page: 0,
            panel: 0,
            rtl: rtl_default,
            guided: true,
            ai: None,
        });
        position.page = position.page.min(book.len() - 1);
        let ai = if ai_available {
            position.ai.unwrap_or(default_ai)
        } else {
            false
        };

        // Wait here, never in the UI. Full-page readers can start before detection.
        let mut book = previews::OpenBook::new(book, ctx);
        book.request(position.page, Resolution::Base, ai, invert);
        let first = loop {
            let (_, _, page) = book.pages.recv().map_err(|_| "Page loader stopped")?;
            // Retain the one-job limit until an already-started detector is done.
            if page.ready() || (!position.guided && !cancelled.load(Ordering::Relaxed)) {
                book.loading = !page.ready();
                break page;
            }
        };
        if first.texture.is_none() && book.len == 1 {
            return Err(first.error.unwrap_or_else(|| "Unreadable image".into()));
        }
        Ok(Self {
            book,
            path: path.to_owned(),
            title,
            position,
            ai,
            progress,
            bookmarks,
            layouts,
            volume,
            recent,
            first,
        })
    }
}

impl Opening {
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.cancelled.store(true, Ordering::Relaxed);
        }
        self.target = None;
    }

    fn poll(
        &mut self,
        ctx: &Context,
        ai_available: bool,
        default_ai: bool,
        invert: bool,
    ) -> Option<Result<Prepared, String>> {
        if let Some(job) = &self.job {
            let result = match job.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => Err("Opening worker stopped".into()),
            };
            let cancelled = job.cancelled.load(Ordering::Relaxed);
            self.job = None;
            if !cancelled {
                let path = self.target.take()?;
                return Some(result.map_err(|e| format!("Could not open {}. {e}", path.display())));
            }
        }
        let path = self.target.clone()?;
        let default_rtl = self.default_rtl;
        let ctx = ctx.clone();
        let (send, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        self.job = Some(Job { cancelled, result });
        std::thread::spawn(move || {
            let prepared = Prepared::read(
                ctx.clone(),
                &path,
                ai_available,
                default_ai,
                invert,
                default_rtl,
                &flag,
            );
            let _ = send.send(prepared);
            ctx.request_repaint();
        });
        None
    }
}

impl Reader {
    pub(super) fn open(&mut self, ctx: &Context, path: PathBuf) {
        self.open_with_rtl(ctx, path, false);
    }

    pub(super) fn open_with_rtl(&mut self, ctx: &Context, path: PathBuf, default_rtl: bool) {
        self.opening.cancel();
        self.opening.target = Some(path);
        self.opening.default_rtl = default_rtl;
        self.peek_at = None;
        self.error = None;
        ctx.request_repaint();
    }

    pub(super) fn poll_open(&mut self, ctx: &Context) {
        let Some(result) = self
            .opening
            .poll(ctx, self.ai_available, self.ai, self.settings.invert)
        else {
            return;
        };
        let ready = match result {
            Ok(ready) => ready,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        self.home = None;
        self.lens.enabled = false;
        self.bookmarks_open = false;
        self.notice = None;
        self.jump = None;
        self.filmstrip = None;
        self.error = None;
        self.fit();
        self.progress = Some(ready.progress);
        self.resume_failed = false;
        self.book = Some(ready.book);
        self.ahead = Page::default();
        self.page = ready.position.page;
        self.panel = ready.position.panel;
        self.rtl = ready.position.rtl;
        self.guided = ready.position.guided;
        self.ai = ready.ai;
        self.reveal_page = true;
        self.reveal_panel = true;
        self.title = ready.title;
        self.current_path = Some(ready.path);
        self.bookmarks.clear();
        self.set_bookmarks(ready.bookmarks);
        self.before_jump = None;
        self.volume = ready.volume;
        self.editor = None;
        self.layouts = ready.layouts.unwrap_or_else(|e| {
            self.error = Some(format!("Could not read custom panels. {e}"));
            progress::Layouts::new()
        });
        self.pending_recent = None;
        match ready.recent {
            Ok(path) => self.pending_recent = Some(path),
            Err(e) => self.error = Some(format!("Could not remember this comic. {e}")),
        }
        self.display(ready.first);
        self.schedule();
    }

    pub(super) fn opening_status(&mut self, ctx: &Context) {
        let Some(path) = &self.opening.target else {
            return;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let y = if self.focus_mode { 12. } else { 74. };
        let cancel = Area::new(Id::new("opening"))
            .order(Order::Foreground)
            .movable(false)
            .anchor(Align2::CENTER_TOP, vec2(0., y))
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(BAR)
                    .stroke((1., MUTED))
                    .inner_margin(9)
                    .corner_radius(8)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_max_width(440.);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let cancel = ui.button("Cancel").on_hover_text("Esc").clicked();
                                ui.add(
                                    Label::new(
                                        RichText::new(format!("Opening {name}…")).color(GOLD),
                                    )
                                    .truncate(),
                                );
                                cancel
                            })
                            .inner
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        if cancel {
            self.opening.cancel();
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(reader: &mut Reader, ctx: &Context) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while reader.opening.target.is_some() || reader.opening.job.is_some() {
            reader.poll_open(ctx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn cancelled_and_failed_opens_leave_the_active_comic_alone() {
        let ctx = Context::default();
        let mut reader = Reader::new();
        reader.ai = false;
        reader.open(&ctx, "tests/fixtures/pages.cbr".into());
        wait(&mut reader, &ctx);
        let texture = reader.current.texture.as_ref().unwrap().id();
        reader.open(&ctx, asset(SAMPLE));
        reader.poll_open(&ctx);
        reader.opening.cancel();
        wait(&mut reader, &ctx);
        assert!(reader.error.is_none());
        assert_eq!(reader.current.texture.as_ref().unwrap().id(), texture);
        reader.open(&ctx, "tests/fixtures/missing.cbz".into());
        wait(&mut reader, &ctx);
        assert!(reader.error.is_some());
        assert_eq!(reader.current.texture.as_ref().unwrap().id(), texture);
    }

    #[test]
    fn only_the_latest_choice_is_applied() {
        let ctx = Context::default();
        let mut reader = Reader::new();
        reader.ai = false;
        reader.open(&ctx, "tests/fixtures/missing.cbz".into());
        reader.poll_open(&ctx);
        reader.open(&ctx, "tests/fixtures/not-opened.zip".into());
        reader.open(&ctx, "tests/fixtures/pages.cbr".into());
        wait(&mut reader, &ctx);
        assert_eq!(reader.title, "pages");
        assert!(reader.error.is_none());
        assert!(reader.current.ready());
    }
}
