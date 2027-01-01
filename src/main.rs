#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod archive;
mod book;
mod bookmarks;
mod detect;
mod dialog;
mod editor;
mod export;
mod filmstrip;
mod home;
mod lens;
mod opening;
mod previews;
mod progress;
mod settings;
mod volume;
#[cfg(test)]
mod web_sample;
use previews::{Page, Resolution};
use progress::{Position, Progress};

use book::Book;
use dialog::Action;
use eframe::egui::{self, *};
use std::{path::PathBuf, time::Duration};

const APP_NAME: &str = if cfg!(feature = "ai") {
    "Panelight AI"
} else {
    "Panelight Lite"
};
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
const SAMPLE: &str = "sample/Last Train to Orbit.cbz";
const GOLD: Color32 = Color32::from_rgb(255, 205, 85);
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 8.;
const BAR: Color32 = Color32::from_rgb(24, 27, 35);
const LINE: Color32 = Color32::from_rgb(38, 43, 56);
const INK: Color32 = Color32::from_rgb(16, 18, 24);
const MUTED: Color32 = Color32::from_rgb(166, 175, 194);

fn asset(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let local = exe.with_file_name("assets");
    if local.is_dir() {
        return local.join(name);
    }
    // macOS .app bundle: Contents/MacOS/panelight -> Contents/Resources/assets
    if let Some(resources) = exe
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("Resources/assets"))
        && resources.is_dir()
    {
        return resources.join(name);
    }
    PathBuf::from("assets").join(name)
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1160., 800.])
            .with_min_inner_size([780., 480.]),
        ..Default::default()
    };
    eframe::run_native(
        "Panelight",
        options,
        Box::new(|cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_visuals(Visuals::dark());
            ctx.global_style_mut(|s| {
                s.scroll_animation = egui::style::ScrollAnimation::none();
                s.animation_time = 0.;
                s.spacing.button_padding = vec2(8., 5.);
                s.spacing.item_spacing = vec2(6., 6.);
                s.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                s.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                s.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(40, 45, 58);
                s.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                s.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(52, 58, 74);
                s.visuals.widgets.active.bg_stroke = Stroke::NONE;
                s.visuals.selection.bg_fill = GOLD;
                s.visuals.selection.stroke.color = INK;
                s.visuals.override_text_color = Some(Color32::from_gray(238));
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(14.));
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(14.));
            });
            let mut reader = Reader::new();
            if let Some(path) = std::env::args_os().nth(1) {
                reader.open(ctx, path.into());
            }
            Ok(Box::new(reader))
        }),
    )
}

type ExportProgress = std::sync::Arc<(
    std::sync::atomic::AtomicUsize,
    std::sync::atomic::AtomicUsize,
)>;
type ExportStatus = (
    ExportProgress,
    std::sync::mpsc::Receiver<Result<usize, String>>,
);

struct Reader {
    dialog: Option<dialog::Dialog>,
    opening: opening::Opening,
    home: Option<home::Home>,
    pending_recent: Option<PathBuf>,
    book: Option<previews::OpenBook>,
    progress: Option<Progress>,
    resume_failed: bool,
    bookmarks: Vec<Position>,
    layouts: progress::Layouts,
    editor: Option<editor::Editor>,
    volume: volume::Volume,
    before_jump: Option<(Position, f32, Vec2)>,
    bookmarks_open: bool,
    help_open: bool,
    sidebar_open: bool,
    focus_mode: bool,
    peek_at: Option<f64>,
    notice: Option<(&'static str, f64)>,
    filmstrip: Option<usize>,
    edge_scroll: Option<(bool, f64)>,
    pages_tab: bool,
    reveal_page: bool,
    reveal_panel: bool,
    #[cfg(target_os = "macos")]
    last_wheel_step: f64,
    wheel_delta: f32,
    jump: Option<String>,
    current_path: Option<PathBuf>,
    export_status: Option<ExportStatus>,
    title: String,
    page: usize,
    current: Page,
    ahead: Page,
    settings: settings::Settings,
    panel: usize,
    guided: bool,
    spread: bool,
    scroll_mode: bool,
    rtl: bool,
    ai: bool,
    zoom: f32,
    fit_width: bool,
    align_top: bool,
    scroll_offset: f32,
    zoom_edit: Option<String>,
    lens: lens::Lens,
    pan: Vec2,
    last_max_pan: Vec2,
    error: Option<String>,
}

impl Reader {
    fn new() -> Self {
        Self {
            dialog: None,
            opening: opening::Opening::default(),
            home: None,
            pending_recent: None,
            book: None,
            progress: None,
            resume_failed: false,
            bookmarks: Vec::new(),
            layouts: progress::Layouts::new(),
            editor: None,
            volume: volume::Volume::default(),
            before_jump: None,
            bookmarks_open: false,
            help_open: false,
            sidebar_open: true,
            focus_mode: false,
            peek_at: None,
            notice: None,
            filmstrip: None,
            edge_scroll: None,
            pages_tab: false,
            reveal_page: false,
            reveal_panel: true,
            #[cfg(target_os = "macos")]
            last_wheel_step: f64::NEG_INFINITY,
            wheel_delta: 0.,
            jump: None,
            current_path: None,
            export_status: None,
            title: String::new(),
            page: 0,
            current: Page::default(),
            ahead: Page::default(),
            settings: settings::Settings::default(),
            panel: 0,
            guided: true,
            spread: false,
            scroll_mode: false,
            rtl: false,
            ai: cfg!(feature = "ai") && asset("model/panels.onnx").is_file(),
            zoom: 1.,
            fit_width: false,
            align_top: false,
            scroll_offset: 0.,
            zoom_edit: None,
            lens: lens::Lens::default(),
            pan: Vec2::ZERO,
            last_max_pan: Vec2::ZERO,
            error: None,
        }
    }

    fn remember(&mut self) {
        if self.current.texture.is_none() {
            return;
        }
        // Opening the container alone doesn't mean its contents were readable.
        if let Some(path) = self.pending_recent.take()
            && let Err(e) = progress::record(&path)
        {
            self.error = Some(format!("Could not save recent comics. {e}"));
        }
        let Some(position) = self.position() else {
            return;
        };
        let Some(progress) = &mut self.progress else {
            return;
        };
        if !self.resume_failed
            && let Err(e) = progress.save(position)
        {
            self.error = Some(format!("Could not save reading position. {e}"));
            self.resume_failed = true;
        }
    }

    fn position(&self) -> Option<Position> {
        self.current.texture.as_ref()?;
        if self.current.error.is_some()
            || self.panel == usize::MAX
            || (self.guided && self.panel >= self.current.panels.len())
        {
            return None;
        }
        Some(Position {
            page: self.page,
            panel: self.panel,
            rtl: self.rtl,
            guided: self.guided,
        })
    }

    fn save_view(&mut self) {
        if let Some(position) = self.position() {
            self.before_jump = Some((position, self.zoom, self.pan));
        }
    }

    fn jump_to(&mut self, ctx: &Context, page: usize) {
        self.save_view();
        self.load(ctx, page, false);
    }

    fn return_to_view(&mut self, ctx: &Context) {
        if let Some((position, zoom, pan)) = self.before_jump.take() {
            self.restore_position(ctx, position);
            self.zoom = zoom;
            self.pan = pan;
        }
    }

    fn load(&mut self, ctx: &Context, page: usize, last: bool) {
        if self.book.as_ref().is_none_or(|book| page >= book.len) {
            return;
        }
        self.jump = None;
        self.filmstrip = None;
        self.error = None;
        self.reveal_page = true;
        self.reveal_panel = true;
        self.panel = if last { usize::MAX } else { 0 };
        self.recenter();

        // Promote the prepared page, including its texture. Going back one page
        // makes the previous selection the new lookahead.
        let current = if page == self.page + 1 {
            std::mem::take(&mut self.ahead)
        } else {
            Page::default()
        };
        self.current.detail = None;
        self.ahead = if page + 1 == self.page {
            std::mem::take(&mut self.current)
        } else {
            Page::default()
        };
        self.page = page;
        self.display(current);
        self.schedule();
        ctx.request_repaint();
    }

    fn modal_open(&self) -> bool {
        self.dialog.is_some()
            || self.volume.visible
            || self.editor.is_some()
            || self.bookmarks_open
            || self.help_open
    }

    fn showing_spread(&self) -> bool {
        if self.guided || !self.spread {
            return false;
        }
        let Some(cur) = &self.current.texture else {
            return false;
        };
        let Some(next) = &self.ahead.texture else {
            return false;
        };
        let cs = cur.size_vec2();
        let ns = next.size_vec2();
        cs.x <= cs.y * 1.2 && ns.x <= ns.y * 1.2
    }

    fn display(&mut self, mut page: Page) {
        if !page.panels.is_empty() {
            if let Some(original) = page.automatic.take() {
                page.panels = original;
            }
            detect::order(&mut page.panels, self.rtl);
            if let Some(saved) = self.layouts.get(&self.page)
                && let Some(texture) = &page.texture
                && let Some(scaled) = saved.scaled_to(texture.size())
            {
                page.automatic = Some(std::mem::replace(&mut page.panels, scaled));
            }
            self.panel = self.panel.min(page.panels.len() - 1);
        }
        if page.error.is_some() {
            self.error = page.error.clone();
        }
        self.current = page;
    }

    fn order_automatic(&mut self) {
        let page = &mut self.current;
        detect::order(
            page.automatic.as_mut().unwrap_or(&mut page.panels),
            self.rtl,
        );
    }

    fn at_end(&self) -> bool {
        self.volume.available()
            && self
                .book
                .as_ref()
                .is_some_and(|book| self.page + 1 == book.len)
            && self.position().is_some()
            && (!self.guided || self.panel + 1 == self.current.panels.len())
    }

    fn schedule(&mut self) {
        let Some(book) = &mut self.book else { return };
        if !self.current.ready() {
            book.request(self.page, Resolution::Base);
        } else if !self.ahead.ready() {
            book.request(self.page + 1, Resolution::Base);
        }
    }

    fn receive(&mut self) {
        while let Some((index, resolution, page)) = self
            .book
            .as_ref()
            .and_then(|book| book.pages.try_recv().ok())
        {
            let ready = resolution == Resolution::Detail || page.ready();
            if resolution == Resolution::Detail {
                if index == self.page {
                    // On failure keep the readable base page without retrying each frame.
                    self.current.can_sharpen = page.detail.is_some();
                    self.current.detail = page.detail;
                }
            } else if index == self.page {
                self.display(page);
            } else if index == self.page + 1 {
                self.ahead = page;
            }
            if ready {
                self.book.as_mut().unwrap().loading = false;
                self.schedule();
            }
        }
    }

    fn recenter(&mut self) {
        self.peek_at = None;
        self.zoom_edit = None;
        self.pan = Vec2::ZERO;
        self.last_max_pan = Vec2::ZERO;
        self.align_top = self.fit_width;
        self.scroll_offset = 0.;
    }

    fn fit(&mut self) {
        self.fit_width = false;
        self.zoom = 1.;
        self.recenter();
    }

    fn set_fit_width(&mut self) {
        self.fit_width = true;
        self.zoom = 1.;
        self.recenter();
    }

    fn pan_by(&mut self, delta: Vec2) -> bool {
        let next = (self.pan + delta).clamp(-self.last_max_pan, self.last_max_pan);
        let moved = next != self.pan;
        self.pan = next;
        moved
    }

    fn zoom_in(&mut self) {
        self.zoom = (self.zoom * 1.25).min(MAX_ZOOM);
    }

    fn zoom_out(&mut self) {
        self.zoom = (self.zoom / 1.25).max(MIN_ZOOM);
    }

    fn select(&mut self, index: usize) {
        self.guided = true;
        self.reveal_panel = true;
        self.panel = index;
        self.recenter();
    }

    fn step(&mut self, ctx: &Context, next: bool, by_page: bool) {
        if self.guided && !by_page && self.book.is_some() && !self.current.ready() {
            return;
        }
        if self.guided && !by_page && !self.current.panels.is_empty() {
            let i = self.panel.wrapping_add_signed(if next { 1 } else { -1 });
            if i < self.current.panels.len() {
                self.select(i);
                return;
            }
        }
        let showing_spread = self.showing_spread();
        let step_size = if !self.guided && self.spread && (!next || showing_spread) {
            2
        } else {
            1
        };
        let index = if next {
            self.page.saturating_add(step_size)
        } else {
            self.page.saturating_sub(step_size)
        };
        if index == self.page && !next && self.page == 0 {
            return;
        }
        if next
            && showing_spread
            && self
                .book
                .as_ref()
                .is_some_and(|book| self.page + 1 < book.len && index >= book.len)
        {
            return;
        }
        self.load(ctx, index, self.guided && !next && !by_page);
    }

    fn space(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        if once(ctx, Key::Space, Modifiers::NONE) {
            self.peek_at = Some(now + 0.22);
        }
        ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space));
        let Some(deadline) = self.peek_at else { return };
        if ctx.input(|i| i.key_released(Key::Space)) {
            self.peek_at = None;
            if now < deadline {
                self.step(ctx, true, false);
            }
        } else if now < deadline {
            ctx.request_repaint_after(Duration::from_secs_f64(deadline - now));
        }
    }

    fn toggle_focus(&mut self) {
        self.zoom_edit = None;
        self.focus_mode = !self.focus_mode;
        self.notice = None;
        self.filmstrip = None;
        self.peek_at = None;
        self.reveal_panel = true;
        self.reveal_page = true;
        self.wheel_delta = 0.;
    }

    fn export_cbz(&mut self, ctx: &Context, out: PathBuf) {
        let Some(src) = self.current_path.clone() else {
            return;
        };
        let layouts = self.layouts.clone();
        let rtl = self.rtl;
        let ai = self.ai;
        let total = self.book.as_ref().map_or(0, |b| b.len);
        let progress = std::sync::Arc::new((
            std::sync::atomic::AtomicUsize::new(0),
            std::sync::atomic::AtomicUsize::new(total),
        ));
        let worker_progress = progress.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_status = Some((progress, rx));
        let repaint_ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = Book::open(&src).and_then(|book| {
                worker_progress
                    .1
                    .store(book.len(), std::sync::atomic::Ordering::Relaxed);
                export::panels_to_cbz(&book, &layouts, rtl, ai, &out, Some(&worker_progress.0))
            });
            let _ = tx.send(result);
            repaint_ctx.request_repaint();
        });
    }

    fn import_edits(&mut self, path: PathBuf) {
        let Some(progress) = &self.progress else {
            return;
        };
        match progress::read_layouts_json_file(&path).and_then(|layouts| {
            progress.replace_layouts(&layouts)?;
            Ok(layouts)
        }) {
            Ok(layouts) => {
                self.layouts = layouts;
                let page = std::mem::take(&mut self.current);
                self.display(page);
            }
            Err(e) => self.error = Some(format!("Could not import panel edits. {e}")),
        }
    }

    fn shortcut_sheet(&mut self, ctx: &Context) {
        let cmd = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let modal = Modal::new(Id::new("shortcuts"))
            .frame(Frame::NONE.fill(BAR).inner_margin(20).corner_radius(12))
            .show(ctx, |ui| {
                ui.set_width(380.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Keyboard shortcuts").size(20.).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").on_hover_text("Esc").clicked() {
                            ui.close();
                        }
                    });
                });
                ui.separator();
                Grid::new("shortcut-grid")
                    .num_columns(2)
                    .spacing([18., 6.])
                    .show(ui, |ui| {
                        let jump_key = format!("T / {cmd}+G");
                        let bookmark_key = format!("B / {cmd}+B");
                        let open_key = format!("{cmd}+O / {cmd}+H");
                        for (key, desc) in [
                            ("Left / Right / Wheel", "Step panels or pan when zoomed"),
                            ("Up / Down", "Pan vertically when zoomed"),
                            ("Space", "Tap to advance · Hold to peek"),
                            ("PgUp / PgDn", "Previous / next page"),
                            ("G / Esc", "Toggle Guided & Full page"),
                            ("S / V", "Spread / Vertical scroll (Full page)"),
                            ("Tab / P", "Toggle sidebar / Switch Panels & Pages"),
                            ("F / F11", "Focus mode / Fullscreen"),
                            (jump_key.as_str(), "Preview strip / Jump to page"),
                            ("Backspace", "Return after jump"),
                            (bookmark_key.as_str(), "Toggle / show bookmarks"),
                            ("E / N", "Edit panels / Next volume"),
                            ("+ − / 0 1 2", "Zoom / Fit / Fit width"),
                            ("Z / [ ] / /", "Lens / resize / reset"),
                            (open_key.as_str(), "Open file / Home"),
                            ("?", "Show this shortcut list"),
                        ] {
                            ui.label(RichText::new(key).color(GOLD).strong());
                            ui.label(desc);
                            ui.end_row();
                        }
                    });
            });
        if modal.should_close() {
            self.help_open = false;
        }
    }

    fn keys(&mut self, ctx: &Context) {
        if self.volume.visible || self.editor.is_some() {
            return;
        }
        // Digits, arrows and Escape belong to the inline editors while they are open.
        if self.zoom_edit.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.zoom_edit = None;
            }
            return;
        }
        if self.jump.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.jump = None;
            }
            return;
        }
        if Popup::is_any_open(ctx) {
            self.peek_at = None;
            return;
        }
        if self.help_open {
            if ctx.input(|i| i.key_pressed(Key::Escape))
                || ctx.input(|i| i.key_pressed(Key::Questionmark))
            {
                self.help_open = false;
            }
            return;
        }
        if self.bookmarks_open {
            if once(ctx, Key::B, Modifiers::COMMAND) {
                self.bookmarks_open = false;
            }
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Questionmark)) {
            self.help_open = true;
            return;
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key));
        if self.opening.target.is_some() && pressed(Key::Escape) {
            self.opening.cancel();
            return;
        }
        if let Some(path) = ctx.input(|i| Some(i.raw.dropped_files.first()?.path().to_owned())) {
            self.open(ctx, path);
        }
        if !ctx.input(|i| i.focused) {
            self.peek_at = None;
            return;
        }
        if pressed(Key::O) && ctx.input(|i| i.modifiers.command) {
            self.choose(if ctx.input(|i| i.modifiers.shift) {
                Action::OpenFolder
            } else {
                Action::OpenFile
            });
            return;
        }
        if pressed(Key::F11) {
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or_default());
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::H)) {
            self.go_home();
        }
        if self.book.is_none() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::G)) {
            self.begin_jump(ctx);
            return;
        }
        if once(ctx, Key::F, Modifiers::NONE) {
            self.toggle_focus();
            return;
        }
        if once(ctx, Key::B, Modifiers::COMMAND) {
            self.open_bookmarks();
            return;
        }
        let shortcut = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if shortcut(Key::T) {
            self.toggle_strip();
            return;
        }
        if let Some(focus) = self.filmstrip {
            if shortcut(Key::Escape) {
                self.toggle_strip();
            } else if shortcut(Key::Enter) || once(ctx, Key::Space, Modifiers::NONE) {
                self.commit_preview(ctx, focus);
            } else if shortcut(Key::ArrowRight) {
                self.browse(!self.rtl);
            } else if shortcut(Key::ArrowLeft) {
                self.browse(self.rtl);
            } else if pressed(Key::PageDown) || pressed(Key::PageUp) {
                self.browse(pressed(Key::PageDown));
            }
            return;
        }
        if once(ctx, Key::Z, Modifiers::NONE) || (self.lens.enabled && shortcut(Key::Escape)) {
            self.toggle_lens();
            return;
        }
        if self.lens.enabled {
            if shortcut(Key::OpenBracket) {
                self.lens.adjust(-1., false);
            } else if shortcut(Key::CloseBracket) {
                self.lens.adjust(1., false);
            } else if shortcut(Key::Slash) {
                self.lens.reset();
            }
        }
        if self.focus_mode && shortcut(Key::Escape) {
            self.toggle_focus();
            return;
        }
        if once(ctx, Key::B, Modifiers::NONE) {
            self.peek_at = None;
            if let Some(place) = self.position() {
                self.toggle_bookmark(ctx, place);
            }
            return;
        }
        self.space(ctx);
        if self.peek_at.is_some() {
            return;
        }
        if once(ctx, Key::E, Modifiers::NONE) {
            self.begin_edit();
            return;
        }
        if once(ctx, Key::N, Modifiers::NONE) && self.at_end() {
            self.next_volume(ctx);
            return;
        }
        if once(ctx, Key::Backspace, Modifiers::NONE) {
            self.return_to_view(ctx);
        }
        if shortcut(Key::Tab) {
            self.focus_mode = false;
            self.sidebar_open = !self.sidebar_open;
        }
        if shortcut(Key::P) {
            self.focus_mode = false;
            self.sidebar_open = true;
            self.pages_tab = !self.pages_tab;
            self.reveal_page = true;
            self.reveal_panel = true;
        }
        if shortcut(Key::S) && !self.guided {
            self.spread = !self.spread;
            if self.spread {
                self.scroll_mode = false;
            }
            self.recenter();
        }
        if shortcut(Key::V) && !self.guided {
            self.scroll_mode = !self.scroll_mode;
            if self.scroll_mode {
                self.spread = false;
                self.set_fit_width();
            } else {
                self.fit();
            }
        }
        if shortcut(Key::ArrowUp) {
            if self.last_max_pan.y > 0.5 {
                self.pan_by(vec2(0., 120.));
            }
        } else if shortcut(Key::ArrowDown) && self.last_max_pan.y > 0.5 {
            self.pan_by(vec2(0., -120.));
        }
        if shortcut(Key::ArrowRight) {
            if self.last_max_pan.x <= 0.5 || !self.pan_by(vec2(-120., 0.)) {
                self.step(ctx, !self.rtl, false);
            }
        } else if shortcut(Key::ArrowLeft)
            && (self.last_max_pan.x <= 0.5 || !self.pan_by(vec2(120., 0.)))
        {
            self.step(ctx, self.rtl, false);
        }
        if pressed(Key::PageDown) || pressed(Key::PageUp) {
            self.step(ctx, pressed(Key::PageDown), true);
        }
        if pressed(Key::Escape) || pressed(Key::G) {
            self.guided = !pressed(Key::Escape) && !self.guided;
            self.recenter();
        }
        if shortcut(Key::Plus) || shortcut(Key::Equals) {
            self.zoom_in();
        } else if shortcut(Key::Minus) {
            self.zoom_out();
        } else if pressed(Key::Num0) || pressed(Key::Num1) {
            self.fit()
        } else if pressed(Key::Num2) {
            self.set_fit_width()
        }
    }

    fn begin_jump(&mut self, ctx: &Context) {
        self.notice = None;
        self.focus_mode = false;
        self.peek_at = None;
        self.filmstrip = None;
        self.jump = Some(String::new());
        ctx.memory_mut(|m| m.request_focus(Id::new("jump")));
        ctx.request_repaint();
    }

    fn toggle_lens(&mut self) {
        self.lens.enabled = !self.lens.enabled;
        self.wheel_delta = 0.;
    }

    fn wheel(&mut self, ui: &Ui) {
        if self.modal_open()
            || Popup::is_any_open(ui.ctx())
            || self.peek_at.is_some()
            || self.jump.is_some()
            || self.zoom_edit.is_some()
            || !ui.rect_contains_pointer(ui.max_rect())
        {
            return;
        }
        // Raw wheel events count each notch once. Smoothed deltas span several frames.
        let lens = self.lens.enabled && self.filmstrip.is_none();
        let continuous_scroll =
            !self.guided && self.scroll_mode && !lens && self.filmstrip.is_none();
        let mut scroll_px = 0.;
        let delta = ui.input(|i| {
            let mut scroll = 0.;
            for event in &i.events {
                let Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                let shift = lens && *modifiers == Modifiers::SHIFT;
                if !modifiers.is_none() && !shift {
                    continue;
                }
                let movement =
                    if (self.filmstrip.is_some() || shift) && delta.x.abs() > delta.y.abs() {
                        delta.x
                    } else {
                        delta.y
                    };
                if continuous_scroll {
                    scroll_px += match unit {
                        MouseWheelUnit::Point => movement,
                        MouseWheelUnit::Line => movement * 48.,
                        MouseWheelUnit::Page => movement * 240.,
                    };
                    continue;
                }
                let steps = match unit {
                    MouseWheelUnit::Point => movement / 60.,
                    // AppKit can report a fraction of a line for a physical notch.
                    MouseWheelUnit::Line if cfg!(target_os = "macos") && movement != 0. => {
                        movement.signum()
                    }
                    MouseWheelUnit::Line | MouseWheelUnit::Page => movement,
                };
                if lens {
                    self.lens.wheel(steps, shift);
                } else {
                    scroll += steps;
                }
            }
            scroll
        });
        if continuous_scroll {
            if scroll_px != 0. {
                if scroll_px > 0. && self.pan.y >= self.last_max_pan.y - 0.5 && self.page > 0 {
                    self.load(ui.ctx(), self.page - 1, false);
                } else {
                    self.pan.y =
                        (self.pan.y + scroll_px).clamp(-self.last_max_pan.y, self.last_max_pan.y);
                    ui.ctx().request_repaint();
                }
            }
            return;
        }
        if delta * self.wheel_delta < 0. {
            self.wheel_delta = 0.;
        }
        self.wheel_delta += delta;
        // Respond to a short precise scroll on macOS, then require the usual
        // distance for repeats. Never advance on a repaint without wheel input.
        #[cfg(target_os = "macos")]
        let threshold = if ui.input(|i| i.time) - self.last_wheel_step > 0.25 {
            0.2
        } else {
            1.
        };
        #[cfg(not(target_os = "macos"))]
        let threshold = 1.;
        if delta != 0. && self.wheel_delta.abs() >= threshold {
            let right = self.wheel_delta < 0.;
            #[cfg(not(target_os = "macos"))]
            {
                self.wheel_delta = self.wheel_delta.fract();
            }
            #[cfg(target_os = "macos")]
            {
                self.last_wheel_step = ui.input(|i| i.time);
                self.wheel_delta = 0.;
            }
            if self.filmstrip.is_some() {
                self.browse(right != self.rtl);
            } else {
                self.step(ui.ctx(), right != self.rtl, false);
            }
            ui.ctx().request_repaint();
        }
    }
}

fn once(ctx: &Context, key: Key, modifiers: Modifiers) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(e, Event::Key {
        key: k, pressed: true, repeat: false, modifiers: m, ..
    } if *k == key && m.matches_exact(modifiers))
        })
    })
}

fn rect([l, t, r, b]: detect::Rect) -> egui::Rect {
    egui::Rect::from_min_max(pos2(l as f32, t as f32), pos2(r as f32, b as f32))
}

fn thumbnail(
    ui: &mut Ui,
    height: f32,
    index: usize,
    selected: bool,
    texture: Option<&TextureHandle>,
    crop: Rect,
) -> Response {
    let (slot, response) = ui.allocate_exact_size(vec2(128., height), Sense::click());
    let painter = ui.painter();
    if let Some(tex) = texture {
        let size = tex.size_vec2();
        let crop = if crop == Rect::ZERO {
            Rect::from_min_size(Pos2::ZERO, size)
        } else {
            crop
        };
        let uv = Rect::from_min_max(
            (crop.min.to_vec2() / size).to_pos2(),
            (crop.max.to_vec2() / size).to_pos2(),
        );
        let scale = (slot.shrink(2.).size() / crop.size()).min_elem();
        painter.image(
            tex.id(),
            Rect::from_center_size(slot.center(), crop.size() * scale),
            uv,
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(slot, 4, Color32::from_rgb(20, 23, 30));
    }
    if response.hovered() || selected {
        painter.rect_stroke(
            slot,
            4,
            (
                if selected { 2. } else { 1. },
                if selected { GOLD } else { MUTED },
            ),
            StrokeKind::Inside,
        );
    }
    let label = (index + 1).to_string();
    let tag = Rect::from_min_size(
        slot.min + vec2(6., 6.),
        vec2((12. + label.len() as f32 * 8.).max(24.), 21.),
    );
    painter.rect_filled(tag, 4, if selected { GOLD } else { BAR });
    painter.text(
        tag.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.),
        if selected { INK } else { Color32::WHITE },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

// &Focus underlines the initial. A trailing hint such as "Home &Ctrl+H"
// underlines the entire combination so its modifier is unambiguous.
fn key_label(ui: &Ui, label: &str, active: bool) -> WidgetText {
    let color = if active { INK } else { Color32::WHITE };
    let Some((prefix, rest)) = label.split_once('&') else {
        return RichText::new(label).color(color).into();
    };
    let (key, suffix) = if prefix.is_empty() {
        rest.split_at(rest.chars().next().map_or(0, char::len_utf8))
    } else {
        (rest, "")
    };
    let mut job = text::LayoutJob::default();
    let format = TextFormat::simple(TextStyle::Button.resolve(ui.style()), color);
    job.append(prefix, 0., format.clone());
    let mut hint = format.clone();
    if key.len() > 1 {
        hint.font_id.size = 12.;
        if !active {
            hint.color = MUTED;
        }
    }
    hint.underline = Stroke::new(1., hint.color);
    job.append(key, 0., hint);
    job.append(suffix, 0., format);
    job.into()
}

fn mode(ui: &mut Ui, label: &str, active: bool) -> bool {
    let mut button = Button::new(key_label(ui, label, active)).corner_radius(6);
    if active {
        button = button.fill(GOLD)
    }
    ui.add(button).clicked()
}

// Draw symbols directly because egui's bundled font lacks several toolbar glyphs.
fn icon_button(ui: &mut Ui, label: &str, paint: impl FnOnce(&Painter, Pos2, Color32)) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(30., 28.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), label));
    let style = ui.style().interact(&response);
    ui.painter().rect_filled(rect, 6, style.weak_bg_fill);
    paint(ui.painter(), rect.center(), style.fg_stroke.color);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn segmented(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(INK)
        .stroke((1., LINE))
        .corner_radius(7)
        .inner_margin(2)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding = vec2(8., 3.);
                add_contents(ui);
            });
        });
}

impl Reader {
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let cmd = if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            };
            let compact = ui.available_width() < 920. && self.book.is_some();
            if self.book.is_some() {
                let back = icon_button(ui, "Back to Home", |p, c, color| {
                    let stroke = Stroke::new(1.8, color);
                    let tip = c - vec2(8., 0.);
                    p.line_segment([tip, c + vec2(8., 0.)], stroke);
                    for y in [-6., 6.] {
                        p.line_segment([tip, tip + vec2(6., y)], stroke);
                    }
                });
                if back
                    .on_hover_text(format!("Back to recently opened · {cmd}+H"))
                    .clicked()
                {
                    self.go_home();
                }
                let label = if self.sidebar_open {
                    "Hide sidebar"
                } else {
                    "Show sidebar"
                };
                let sidebar = icon_button(ui, label, |p, c, color| {
                    let frame = Rect::from_center_size(c, vec2(18., 15.));
                    p.rect_stroke(frame, 3, (1.5, color), StrokeKind::Inside);
                    p.line_segment([c + vec2(-3., -7.), c + vec2(-3., 7.)], (1.5, color));
                    if self.sidebar_open {
                        p.rect_filled(
                            Rect::from_center_size(c - vec2(6., 0.), vec2(4., 12.)),
                            1,
                            color,
                        );
                    }
                });
                if sidebar.on_hover_text(format!("{label} · Tab")).clicked() {
                    self.sidebar_open = !self.sidebar_open;
                }
            }
            let (icon, _) = ui.allocate_exact_size(vec2(24., 20.), Sense::hover());
            for (x, y, w, h) in [(4., 1., 8., 18.), (14., 1., 8., 8.), (12., 11., 8., 8.)] {
                let pts = [
                    (x, y),
                    (x + w, y),
                    (x + w - h * 0.22, y + h),
                    (x - h * 0.22, y + h),
                ];
                ui.painter().add(Shape::convex_polygon(
                    pts.map(|(x, y)| icon.min + vec2(x, y)).to_vec(),
                    GOLD,
                    Stroke::NONE,
                ));
            }
            if self.book.is_none() {
                ui.label(RichText::new("Panelight").size(18.).strong());
                ui.label(
                    RichText::new(if self.ai { "AI" } else { "LITE" })
                        .color(GOLD)
                        .size(11.)
                        .strong(),
                );
                ui.label(RichText::new(VERSION).color(MUTED).size(12.));
                ui.add_space(10.);
                if ui
                    .button("Open file")
                    .on_hover_text(format!("Open a comic or image · {cmd}+O"))
                    .clicked()
                {
                    self.choose(Action::OpenFile);
                }
                if ui
                    .button("Folder")
                    .on_hover_text(format!("Open an image folder · {cmd}+Shift+O"))
                    .clicked()
                {
                    self.choose(Action::OpenFolder);
                }
            } else if !compact {
                ui.add(
                    Label::new(RichText::new(&self.title).strong().color(Color32::WHITE))
                        .truncate(),
                );
                ui.label(
                    RichText::new(if self.ai { "AI" } else { "LITE" })
                        .color(GOLD)
                        .size(11.)
                        .strong(),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Err(e) = self.settings.ui(ui) {
                    self.error = Some(format!("Could not save settings. {e}"));
                }
                if self.book.is_none() {
                    return;
                }
                let more = icon_button(ui, "More actions", |p, c, color| {
                    for x in [-6., 0., 6.] {
                        p.circle_filled(c + vec2(x, 0.), 1.8, color);
                    }
                })
                .on_hover_text("Open file, folder & actions");
                Popup::from_toggle_button_response(&more)
                    .align(RectAlign::BOTTOM_END)
                    .gap(6.)
                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_min_width(170.);
                        if ui
                            .button(format!("Open file…   {cmd}+O"))
                            .on_hover_text("Open a comic archive, PDF or image")
                            .clicked()
                        {
                            self.choose(Action::OpenFile);
                            ui.close();
                        }
                        if ui
                            .button(format!("Open folder…   {cmd}+Shift+O"))
                            .on_hover_text("Open a folder of comic images")
                            .clicked()
                        {
                            self.choose(Action::OpenFolder);
                            ui.close();
                        }
                        ui.separator();
                        if !self.current.panels.is_empty()
                            && ui
                                .button("Edit panels   E")
                                .on_hover_text("Split, merge or reorder panels")
                                .clicked()
                        {
                            self.begin_edit();
                            ui.close();
                        }
                        if ui
                            .button(format!("Bookmarks   {cmd}+B"))
                            .on_hover_text("Show saved bookmarks")
                            .clicked()
                        {
                            self.open_bookmarks();
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button("Export panel edits…")
                            .on_hover_text("Save custom panel crops to a JSON file")
                            .clicked()
                        {
                            self.choose(Action::ExportEdits);
                            ui.close();
                        }
                        if ui
                            .button("Export panels as CBZ…")
                            .on_hover_text("Save all detected/edited panels as a CBZ for e-readers")
                            .clicked()
                        {
                            self.choose(Action::ExportCbz);
                            ui.close();
                        }
                        if ui
                            .button("Import panel edits…")
                            .on_hover_text("Load custom panel crops from a JSON file")
                            .clicked()
                        {
                            self.choose(Action::ImportEdits);
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button("Shortcuts   ?")
                            .on_hover_text("Show all keyboard shortcuts")
                            .clicked()
                        {
                            self.help_open = true;
                            ui.close();
                        }
                    });
                if ui
                    .button("Focus")
                    .on_hover_text("Hide controls · F\nEsc or right-click to return")
                    .clicked()
                {
                    self.toggle_focus();
                }
                if ui
                    .button(if self.rtl { "RTL" } else { "LTR" })
                    .on_hover_text(if self.rtl {
                        "Right-to-left reading order · click to switch to LTR"
                    } else {
                        "Left-to-right reading order · click to switch to RTL"
                    })
                    .clicked()
                {
                    self.rtl = !self.rtl;
                    self.order_automatic();
                    self.panel = 0;
                    self.recenter();
                }
                segmented(ui, |ui| {
                    let full_clicked = ui
                        .add(
                            Button::new(RichText::new("Page").color(if !self.guided {
                                INK
                            } else {
                                MUTED
                            }))
                            .fill(if !self.guided {
                                GOLD
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(5),
                        )
                        .on_hover_text("Full page view · Esc or G")
                        .clicked();
                    let guided_clicked = ui
                        .add(
                            Button::new(RichText::new("Guided").color(if self.guided {
                                INK
                            } else {
                                MUTED
                            }))
                            .fill(if self.guided {
                                GOLD
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(5),
                        )
                        .on_hover_text("Guided panel view · G or double-click a panel")
                        .clicked();
                    if full_clicked {
                        self.guided = false;
                        self.recenter();
                    }
                    if guided_clicked {
                        self.select(self.panel);
                    }
                });
            });
        });
    }

    fn strip(&mut self, ui: &mut Ui) {
        segmented(ui, |ui| {
            let panels_clicked = ui
                .add(
                    Button::new(RichText::new("Panels").color(if !self.pages_tab {
                        INK
                    } else {
                        MUTED
                    }))
                    .fill(if !self.pages_tab {
                        GOLD
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(5),
                )
                .on_hover_text("Show detected panels · P")
                .clicked();
            let pages_clicked = ui
                .add(
                    Button::new(RichText::new("Pages").color(if self.pages_tab {
                        INK
                    } else {
                        MUTED
                    }))
                    .fill(if self.pages_tab {
                        GOLD
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(5),
                )
                .on_hover_text("Show page thumbnails · P")
                .clicked();
            if panels_clicked {
                self.pages_tab = false;
                self.reveal_panel = true;
            }
            if pages_clicked {
                self.pages_tab = true;
                self.reveal_page = true;
            }
        });
        ui.horizontal(|ui| {
            self.bookmark_controls(ui);
            if !self.pages_tab
                && self.filmstrip.is_none()
                && !self.current.panels.is_empty()
                && ui
                    .add_sized([34., 26.], Button::new("Edit"))
                    .on_hover_text("Split, merge or reorder panels · E")
                    .clicked()
            {
                self.begin_edit();
            }
        });
        if self.at_end() && self.filmstrip.is_none() {
            self.volume_controls(ui);
        }
        if self.before_jump.is_some()
            && self.filmstrip.is_none()
            && ui
                .add_sized([128., 28.], Button::new("Back to reading"))
                .on_hover_text("Return to the view before your last jump · Backspace")
                .clicked()
        {
            self.return_to_view(ui.ctx());
        }
        ui.add_space(4.);
        if self.pages_tab {
            let Some(book) = &mut self.book else { return };
            let height = 148.;
            let mut area = ScrollArea::vertical().id_salt("pages");
            if std::mem::take(&mut self.reveal_page) {
                let top = self.page as f32 * (height + ui.spacing().item_spacing.y);
                area = area
                    .vertical_scroll_offset((top - (ui.available_height() - height) * 0.5).max(0.));
            }
            let mut target = None;
            area.show_rows(ui, height, book.len, |ui, rows| {
                let cache = book.visible(rows.clone(), None);
                for i in rows {
                    let preview = cache.get(&i);
                    let texture = preview.and_then(Option::as_ref);
                    let response = thumbnail(ui, height, i, i == self.page, texture, Rect::ZERO)
                        .on_hover_text(format!("Go to page {}", i + 1));
                    if response.clicked() {
                        target = Some(i);
                    }
                    if matches!(preview, Some(None)) {
                        ui.painter().text(
                            response.rect.center(),
                            Align2::CENTER_CENTER,
                            "Unavailable",
                            FontId::proportional(13.),
                            MUTED,
                        );
                    }
                }
            });
            if let Some(page) = target
                && page != self.page
            {
                self.jump_to(ui.ctx(), page);
                self.reveal_page = false;
            }
            return;
        }
        let Some(texture) = &self.current.texture else {
            return;
        };
        let mut target = None;
        ScrollArea::vertical().id_salt("panels").show(ui, |ui| {
            for (i, &panel) in self.current.panels.iter().enumerate() {
                let selected = self.guided && i == self.panel;
                let response = thumbnail(ui, 88., i, selected, Some(texture), rect(panel))
                    .on_hover_text(format!("Panel {}", i + 1));
                if response.clicked() {
                    target = Some(i)
                }
                if selected && std::mem::take(&mut self.reveal_panel) {
                    response.scroll_to_me(None);
                }
            }
        });
        if let Some(i) = target {
            self.select(i);
        }
    }

    fn page_counter(&mut self, ui: &mut Ui, current: usize, count: usize) {
        let Some(text) = &mut self.jump else {
            if ui
                .add_enabled(count > 0, Button::new(format!("Page {current} / {count}")))
                .on_hover_text("Jump to page · Ctrl+G")
                .clicked()
            {
                self.begin_jump(ui.ctx());
            }
            return;
        };
        let field = ui.add(
            TextEdit::singleline(text)
                .id(Id::new("jump"))
                .desired_width(58.)
                .hint_text(format!("1–{count}"))
                .char_limit(9),
        );
        let target = text
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=count).contains(n));
        let go = ui.add_enabled(target.is_some(), Button::new("Go"));
        if go.clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
            if let Some(n) = target {
                self.jump = None;
                if n != current {
                    self.jump_to(ui.ctx(), n - 1);
                }
            } else {
                field.request_focus();
            }
        } else if field.clicked_elsewhere() && !go.hovered() {
            self.jump = None;
        }
    }

    fn zoom_control(&mut self, ui: &mut Ui) {
        let label = format!("{:.0}%", self.zoom * 100.);
        let id = Id::new("zoom-percent");
        let Some(text) = &mut self.zoom_edit else {
            if ui
                .add_sized([56., 34.], Button::new(label))
                .on_hover_text("Enter zoom · 25%–800%")
                .clicked()
            {
                self.peek_at = None;
                self.zoom_edit = Some(String::new());
                ui.memory_mut(|m| m.request_focus(id));
            }
            return;
        };
        let field = ui.add(
            TextEdit::singleline(text)
                .id(id)
                .hint_text(label)
                .horizontal_align(Align::Center)
                .desired_width(47.)
                .char_limit(8),
        );
        let input = text.trim();
        let value = input
            .strip_suffix('%')
            .unwrap_or(input)
            .trim()
            .parse::<u16>()
            .ok()
            .map(|n| f32::from(n) / 100.)
            .filter(|n| (MIN_ZOOM..=MAX_ZOOM).contains(n));
        let submit = ui.input(|i| i.key_pressed(Key::Enter));
        if value.is_none() && (submit || input.len() >= 3) {
            ui.painter()
                .rect_stroke(field.rect, 3, (1., Color32::LIGHT_RED), StrokeKind::Inside);
            field.show_tooltip_text("Enter a whole number from 25 to 800");
        }
        if submit && value.is_none() {
            field.request_focus();
        } else if field.lost_focus() || field.clicked_elsewhere() {
            if let Some(zoom) = value {
                self.zoom = zoom;
            }
            self.zoom_edit = None;
        }
    }

    fn footer(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let count = self.book.as_ref().map_or(0, |book| book.len);
        let p = (self.page + 1).min(count);
        ui.horizontal_centered(|ui| {
            if ui
                .add_enabled(p > 1, Button::new("‹"))
                .on_hover_text("Previous page · PgUp")
                .clicked()
            {
                self.step(&ctx, false, true)
            }
            self.page_counter(ui, p, count);
            if ui
                .add_enabled(p < count, Button::new("›"))
                .on_hover_text("Next page · PgDn")
                .clicked()
            {
                self.step(&ctx, true, true)
            }
            if ui
                .add(Button::new("Preview").selected(self.filmstrip.is_some()))
                .on_hover_text("Browse page strip · T")
                .clicked()
            {
                self.toggle_strip();
            }
            let n = self.current.panels.len();
            let current = (self.panel.saturating_add(1)).min(n);
            if self.guided && n > 0 {
                if ui
                    .add_enabled(current > 1 || p > 1, Button::new("‹"))
                    .on_hover_text(if self.rtl {
                        "Previous panel · Right arrow"
                    } else {
                        "Previous panel · Left arrow"
                    })
                    .clicked()
                {
                    self.step(&ctx, false, false)
                }
                ui.label(
                    RichText::new(format!("{current} / {n}"))
                        .color(GOLD)
                        .strong(),
                )
                .on_hover_text(format!("Panel {current} of {n}"));
                if ui
                    .add_enabled(current < n || p < count, Button::new("›"))
                    .on_hover_text(if self.rtl {
                        "Next panel · Left arrow or tap Space · Hold Space to peek"
                    } else {
                        "Next panel · Right arrow or tap Space · Hold Space to peek"
                    })
                    .clicked()
                {
                    self.step(&ctx, true, false)
                }
            } else if !self.guided {
                if ui
                    .add(Button::new("Spread").selected(self.spread))
                    .on_hover_text("Two-page spread · S")
                    .clicked()
                {
                    self.spread = !self.spread;
                    if self.spread {
                        self.scroll_mode = false;
                    }
                    self.recenter();
                }
                if ui
                    .add(Button::new("Scroll").selected(self.scroll_mode))
                    .on_hover_text("Continuous vertical scroll · V")
                    .clicked()
                {
                    self.scroll_mode = !self.scroll_mode;
                    if self.scroll_mode {
                        self.spread = false;
                        self.set_fit_width();
                    } else {
                        self.fit();
                    }
                }
            }
            // Interactive page scrubber fills the middle gap when wide enough.
            if count > 1 && ui.available_width() > 360. {
                let scrub_w = (ui.available_width() - 250.).clamp(80., 280.);
                let (track_area, scrub) =
                    ui.allocate_exact_size(vec2(scrub_w, 22.), Sense::click_and_drag());
                let scrub = scrub
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Jump to page (1–{count})"));
                let track = Rect::from_center_size(track_area.center(), vec2(scrub_w, 4.));
                let direction = |v: f32| if self.rtl { 1. - v } else { v };
                let t = direction((p - 1) as f32 / (count - 1) as f32);
                let painter = ui.painter();
                painter.rect_filled(track, 2, LINE);
                let fill = if self.rtl {
                    Rect::from_min_max(
                        pos2(track.left() + track.width() * t, track.top()),
                        track.max,
                    )
                } else {
                    Rect::from_min_size(track.min, vec2(track.width() * t, 4.))
                };
                painter.rect_filled(fill, 2, GOLD);
                painter.circle_filled(
                    pos2(track.left() + track.width() * t, track.center().y),
                    if scrub.hovered() || scrub.dragged() {
                        6.
                    } else {
                        4.5
                    },
                    GOLD,
                );
                if (scrub.clicked() || scrub.dragged())
                    && let Some(pos) = scrub.interact_pointer_pos()
                {
                    let ratio = direction(remap_clamp(pos.x, track.x_range(), 0.0..=1.0));
                    let target = (ratio * (count - 1) as f32).round() as usize;
                    if target != self.page {
                        if scrub.clicked() || scrub.drag_started() {
                            self.save_view();
                        }
                        self.load(&ctx, target, false);
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button("Fit")
                    .on_hover_text("Fit to view · 0 or 1\nFit width · 2")
                    .clicked()
                {
                    self.fit()
                }
                if ui
                    .add_enabled(self.zoom < MAX_ZOOM, Button::new("+"))
                    .on_hover_text("Zoom in · + or =")
                    .clicked()
                {
                    self.zoom_in();
                }
                self.zoom_control(ui);
                if ui
                    .add_enabled(self.zoom > MIN_ZOOM, Button::new("−"))
                    .on_hover_text("Zoom out · −")
                    .clicked()
                {
                    self.zoom_out();
                }
                if self.lens.button(ui) {
                    self.toggle_lens();
                }
            });
        });
    }

    fn canvas(&mut self, ui: &mut Ui) {
        if self.focus_mode
            && !self.modal_open()
            && ui.rect_contains_pointer(ui.max_rect())
            && ui.input(|i| i.pointer.secondary_clicked())
        {
            self.toggle_focus();
        }
        ui.visuals_mut().override_text_color =
            Some(if self.settings.background.intensity() > 0.46 {
                INK
            } else {
                Color32::WHITE
            });
        self.wheel(ui);
        let Some(tex) = &self.current.texture else {
            ui.centered_and_justified(|ui| {
                ui.label(if self.book.is_some() && !self.current.ready() {
                    "Loading page…"
                } else {
                    "Open a comic or drop a file here."
                })
            });
            return;
        };
        let (id, size) = (tex.id(), tex.size_vec2());
        let page = egui::Rect::from_min_size(Pos2::ZERO, size);
        if self
            .peek_at
            .is_some_and(|deadline| ui.input(|i| i.time) >= deadline)
        {
            // Draw the current texture at page scale without changing the reading transform.
            let view = ui.available_rect_before_wrap();
            let scale = (view.shrink(24.).size() / size).min_elem();
            let dest = Rect::from_center_size(view.center(), size * scale);
            ui.painter().image(
                id,
                dest,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            if self.guided
                && let Some(&panel) = self.current.panels.get(self.panel)
            {
                let outline = emath::RectTransform::from_to(page, dest).transform_rect(rect(panel));
                ui.painter()
                    .rect_stroke(outline, 2, (5., INK), StrokeKind::Outside);
                ui.painter()
                    .rect_stroke(outline, 2, (3., GOLD), StrokeKind::Outside);
            }
            return;
        }
        let focus = if self.guided {
            let Some(&panel) = self.current.panels.get(self.panel) else {
                // Avoid flashing a full page before switching to the selected panel.
                ui.centered_and_justified(|ui| ui.label("Finding panels…"));
                return;
            };
            rect(panel)
        } else {
            page
        };
        let (view, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if response.middle_clicked() {
            self.toggle_lens();
        }
        self.zoom = self.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let pinch = ui
            .input(|i| i.multi_touch())
            .filter(|_| response.hovered() || response.dragged());
        self.pan += pinch.map_or_else(|| response.drag_delta(), |t| t.translation_delta);
        if let Some(at) = pinch.map(|t| t.center_pos).or_else(|| response.hover_pos()) {
            let zoom = (self.zoom * ui.input(|i| i.zoom_delta())).clamp(MIN_ZOOM, MAX_ZOOM);
            // Scale around the pointer using the actual change after zoom limits.
            self.pan += (at - view.center() - self.pan) * (1. - zoom / self.zoom);
            self.zoom = zoom;
        }
        // Automatically keep landscape double-page images as single spreads.
        let spread_tex = (!self.guided && self.spread && size.x <= size.y * 1.2)
            .then_some(self.ahead.texture.as_ref())
            .flatten()
            .filter(|next_tex| {
                let ns = next_tex.size_vec2();
                ns.x <= ns.y * 1.2
            });
        let scroll_tex = (!self.guided && self.scroll_mode)
            .then_some(self.ahead.texture.as_ref())
            .flatten();
        let spread_gap = 4.;
        let scroll_gap = 2.;
        let content_size = if let Some(next_tex) = spread_tex {
            let ns = next_tex.size_vec2();
            vec2(size.x + ns.x * (size.y / ns.y), size.y)
        } else if let Some(next_tex) = scroll_tex {
            let ns = next_tex.size_vec2();
            vec2(size.x, size.y + ns.y * (size.x / ns.x))
        } else {
            focus.size()
        };
        let inner = view.shrink(24.).size();
        let base_scale = if self.fit_width {
            inner.x / content_size.x
        } else {
            (inner / content_size).min_elem()
        };
        let scale = base_scale * self.zoom;
        let extra_gap = if spread_tex.is_some() {
            vec2(spread_gap, 0.)
        } else if scroll_tex.is_some() {
            vec2(0., scroll_gap)
        } else {
            Vec2::ZERO
        };
        let rendered_size = content_size * scale + extra_gap;
        let overflow = (rendered_size - inner).max(Vec2::ZERO) * 0.5;
        // Let zoomed views pull text near page or panel boundaries inward from the window edge.
        let edge_pad = if self.zoom > 1. {
            (inner * 0.2).min(rendered_size * 0.5)
        } else {
            Vec2::ZERO
        };
        let max_pan = overflow + edge_pad;
        self.last_max_pan = max_pan;
        let aligned_now = std::mem::take(&mut self.align_top) && self.fit_width;
        if aligned_now {
            let offset = std::mem::take(&mut self.scroll_offset);
            self.pan.y = max_pan.y - offset;
        }
        self.pan = self.pan.clamp(-max_pan, max_pan);
        let dest = egui::Rect::from_center_size(view.center() + self.pan, rendered_size);
        let lens_at = response.hover_pos().filter(|p| {
            spread_tex.is_none()
                && scroll_tex.is_none()
                && self.lens.enabled
                && dest.contains(*p)
                && !self.modal_open()
                && self.filmstrip.is_none()
                && self.jump.is_none()
                && !Popup::is_any_open(ui.ctx())
        });
        // Keep panel coordinates and UVs on the base page when finer pixels arrive.
        let pixels = scale * ui.ctx().pixels_per_point();
        let needs_detail = spread_tex.is_none()
            && scroll_tex.is_none()
            && (((focus != page || self.zoom > 1.) && pixels > 1.)
                || (lens_at.is_some() && pixels * self.lens.zoom > 1.));
        if !needs_detail {
            // Crossing the margin with the lens should not decode the same page again.
            if !self.lens.enabled {
                self.current.detail = None;
            }
        } else if self.current.can_sharpen
            && self.current.detail.is_none()
            && let Some(book) = &mut self.book
        {
            book.request(self.page, Resolution::Detail);
        }
        let id = self.current.detail.as_ref().map_or(id, TextureHandle::id);
        let uv = egui::Rect::from_min_max(
            (focus.min.to_vec2() / size).to_pos2(),
            (focus.max.to_vec2() / size).to_pos2(),
        );
        let mut current_rect = dest;
        let mut scroll_advance = None;
        if let Some(next_tex) = spread_tex {
            let full_uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
            let cur_w = size.x * scale;
            let next_w = dest.width() - cur_w - spread_gap;
            let (left_rect, right_rect) = (
                Rect::from_min_size(
                    dest.min,
                    vec2(if self.rtl { next_w } else { cur_w }, dest.height()),
                ),
                Rect::from_min_size(
                    pos2(
                        dest.min.x + if self.rtl { next_w } else { cur_w } + spread_gap,
                        dest.min.y,
                    ),
                    vec2(if self.rtl { cur_w } else { next_w }, dest.height()),
                ),
            );
            current_rect = if self.rtl { right_rect } else { left_rect };
            let (left_id, right_id) = if self.rtl {
                (next_tex.id(), id)
            } else {
                (id, next_tex.id())
            };
            ui.painter()
                .image(left_id, left_rect, full_uv, Color32::WHITE);
            ui.painter()
                .image(right_id, right_rect, full_uv, Color32::WHITE);
        } else if let Some(next_tex) = scroll_tex {
            let full_uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
            let cur_h = size.y * scale;
            let top_rect = Rect::from_min_size(dest.min, vec2(dest.width(), cur_h));
            let bot_rect = Rect::from_min_size(
                pos2(dest.min.x, dest.min.y + cur_h + scroll_gap),
                vec2(dest.width(), (dest.height() - cur_h - scroll_gap).max(0.)),
            );
            current_rect = top_rect;
            ui.painter().image(id, top_rect, full_uv, Color32::WHITE);
            ui.painter()
                .image(next_tex.id(), bot_rect, full_uv, Color32::WHITE);
            // Seamlessly hand off to the next page once the current page scrolls past the top.
            let top_edge = view.top() + 12.;
            if !aligned_now && max_pan.y > 0. && bot_rect.top() <= top_edge {
                scroll_advance = Some((top_edge - bot_rect.top()).max(0.));
            }
        } else {
            ui.painter().image(id, dest, uv, Color32::WHITE);
            if let Some(at) = lens_at {
                self.lens.paint(ui, at, id, dest, uv);
            }
        }
        // Subtle reading comfort dim / warm night tint overlay.
        if self.settings.dim > 0. {
            let alpha = (self.settings.dim * 255.).round() as u8;
            ui.painter()
                .rect_filled(view, 0, Color32::from_rgba_unmultiplied(0, 0, 0, alpha));
        }
        if self.settings.warmth > 0. {
            let alpha = (self.settings.warmth * 255.).round() as u8;
            ui.painter().rect_filled(
                view,
                0,
                Color32::from_rgba_unmultiplied(255, 168, 64, alpha),
            );
        }
        if let Some(overshoot) = scroll_advance {
            self.load(ui.ctx(), self.page + 1, false);
            self.scroll_offset = overshoot;
            return;
        }
        if response.double_clicked() {
            if self.guided {
                self.guided = false;
                self.recenter();
            } else if let Some(point) = response.interact_pointer_pos()
                && current_rect.contains(point)
            {
                let at = focus.min + (point - current_rect.min) / scale;
                if let Some(i) = self
                    .current
                    .panels
                    .iter()
                    .position(|b| rect(*b).contains(at))
                {
                    self.select(i)
                }
            }
        }
    }

    fn draw_overlays(&mut self, ui: &Ui) {
        if let Some((progress, _)) = &self.export_status {
            let done = progress.0.load(std::sync::atomic::Ordering::Relaxed);
            let total = progress.1.load(std::sync::atomic::Ordering::Relaxed).max(1);
            let frac = (done as f32 / total as f32).clamp(0., 1.);
            let y_off = if self.focus_mode { 42. } else { 62. };
            let bounds = Rect::from_center_size(
                ui.ctx().content_rect().center_bottom() - vec2(0., y_off),
                vec2(260., 44.),
            );
            let painter = ui
                .ctx()
                .layer_painter(LayerId::new(Order::Foreground, Id::new("export-progress")));
            painter.rect_filled(bounds, 8, INK);
            painter.rect_stroke(bounds, 8, (1., LINE), StrokeKind::Inside);
            painter.text(
                pos2(bounds.center().x, bounds.top() + 14.),
                Align2::CENTER_CENTER,
                format!("Exporting panels… {done} / {total}"),
                FontId::proportional(13.),
                GOLD,
            );
            let track = Rect::from_center_size(
                pos2(bounds.center().x, bounds.bottom() - 11.),
                vec2(bounds.width() - 28., 4.),
            );
            painter.rect_filled(track, 2, LINE);
            painter.rect_filled(
                Rect::from_min_size(track.min, vec2(track.width() * frac, 4.)),
                2,
                GOLD,
            );
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
        if let Some((message, until)) = self.notice {
            let remaining = until - ui.input(|i| i.time);
            if remaining > 0. {
                let y_off = if self.focus_mode { 42. } else { 62. };
                let bounds = Rect::from_center_size(
                    ui.ctx().content_rect().center_bottom() - vec2(0., y_off),
                    vec2(196., 36.),
                );
                let painter = ui
                    .ctx()
                    .layer_painter(LayerId::new(Order::Foreground, Id::new("notice")));
                painter.rect_filled(bounds, 8, INK);
                painter.rect_stroke(bounds, 8, (1., LINE), StrokeKind::Inside);
                painter.text(
                    bounds.center(),
                    Align2::CENTER_CENTER,
                    message,
                    FontId::proportional(14.),
                    GOLD,
                );
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(remaining));
            } else {
                self.notice = None;
            }
        }
    }
}

impl eframe::App for Reader {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.receive();
        if let Some((_, rx)) = &self.export_status
            && let Ok(result) = rx.try_recv()
        {
            self.export_status = None;
            match result {
                Ok(_) => self.notice = Some(("Export complete", ui.input(|i| i.time) + 3.0)),
                Err(e) => self.error = Some(format!("Could not export panels. {e}")),
            }
        }
        if self.dialog.is_none() {
            self.keys(ui.ctx());
        }
        // Keep imports and exports tied to the book that opened the sheet.
        if self.dialog.is_none() {
            self.poll_open(ui.ctx());
        } else {
            ui.disable();
        }
        if self.editor.is_some() {
            self.edit_panels(ui);
            return;
        }
        if !self.focus_mode {
            Panel::top("header")
                .exact_size(44.)
                .frame(
                    Frame::NONE
                        .fill(BAR)
                        .stroke((1., LINE))
                        .inner_margin(Margin::symmetric(14, 0)),
                )
                .show(ui, |ui| self.header(ui));
        }
        self.poll_dialog(ui.ctx(), frame);
        if let Some(e) = self.error.clone() {
            Panel::top("error").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Dismiss").clicked() {
                        self.error = None
                    }
                    ui.colored_label(GOLD, e);
                });
            });
        }
        self.opening_status(ui.ctx());
        if self.book.is_none() {
            if self.opening.target.is_some() && self.home.is_none() {
                CentralPanel::default()
                    .frame(Frame::NONE.fill(INK))
                    .show(ui, |_| {});
            } else {
                self.show_home(ui);
            }
            if self.help_open {
                self.shortcut_sheet(ui.ctx());
            }
            self.draw_overlays(ui);
            return;
        }
        if !self.focus_mode {
            Panel::bottom("footer")
                .exact_size(40.)
                .frame(
                    Frame::NONE
                        .fill(BAR)
                        .stroke((1., LINE))
                        .inner_margin(Margin::symmetric(14, 0)),
                )
                .show(ui, |ui| self.footer(ui));
        }
        if self.filmstrip.is_some() {
            self.show_filmstrip(ui);
        } else if let Some(book) = &mut self.book {
            book.clear_visible(1);
        }
        if !self.focus_mode && self.sidebar_open {
            Panel::left("panels")
                .exact_size(152.)
                .frame(
                    Frame::NONE
                        .fill(Color32::from_rgb(20, 23, 30))
                        .stroke((1., LINE))
                        .inner_margin(12),
                )
                .show(ui, |ui| self.strip(ui));
        }
        if (self.focus_mode || !self.sidebar_open || !self.pages_tab)
            && let Some(book) = &mut self.book
        {
            book.clear_visible(0);
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(self.settings.background))
            .show(ui, |ui| self.canvas(ui));
        if self.bookmarks_open {
            self.bookmark_list(ui.ctx());
        }
        if self.help_open {
            self.shortcut_sheet(ui.ctx());
        }
        if self.volume.visible {
            self.volume_prompt(ui.ctx());
        }
        if self.focus_mode
            && self.filmstrip.is_none()
            && let Some(book) = &self.book
            && book.len > 0
        {
            let frac = if self.guided && !self.current.panels.is_empty() {
                (self.panel + 1) as f32 / self.current.panels.len() as f32
            } else {
                1.
            };
            let progress = ((self.page as f32 + frac) / book.len as f32).clamp(0., 1.);
            let screen = ui.ctx().content_rect();
            let bar = Rect::from_min_max(pos2(screen.left(), screen.bottom() - 3.), screen.max);
            let painter = ui
                .ctx()
                .layer_painter(LayerId::new(Order::Foreground, Id::new("focus-progress")));
            painter.rect_filled(bar, 0, BAR.gamma_multiply(0.5));
            let fill = Rect::from_min_size(bar.min, vec2(bar.width() * progress, bar.height()));
            painter.rect_filled(fill, 0, GOLD.gamma_multiply(0.75));
        }
        self.draw_overlays(ui);
        self.remember();
    }
}

#[cfg(test)]
mod tests;
