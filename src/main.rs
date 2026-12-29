mod book;
mod bookmarks;
mod detect;
mod editor;
mod filmstrip;
mod home;
mod lens;
mod opening;
mod previews;
mod progress;
mod settings;
mod volume;
use previews::{Page, Resolution};
use progress::{Position, Progress};

use book::Book;
use eframe::egui::{self, *};
use std::{path::PathBuf, time::Duration};

const GOLD: Color32 = Color32::from_rgb(255, 205, 85);
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 8.;
const BAR: Color32 = Color32::from_rgb(30, 33, 42);
const INK: Color32 = Color32::from_rgb(16, 18, 24);
const MUTED: Color32 = Color32::from_rgb(166, 175, 194);

fn asset(name: &str) -> PathBuf {
    let local = std::env::current_exe().unwrap().with_file_name("assets");
    if local.is_dir() {
        local.join(name)
    } else {
        PathBuf::from("assets").join(name)
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(if cfg!(feature = "ai") {
                "Panelight AI"
            } else {
                "Panelight Lite"
            })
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
                s.spacing.button_padding = vec2(12., 8.);
                s.spacing.item_spacing = vec2(9., 8.);
                s.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(47, 52, 65);
                s.visuals.selection.bg_fill = GOLD;
                s.visuals.selection.stroke.color = INK;
                s.visuals.override_text_color = Some(Color32::from_gray(238));
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(15.));
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(15.));
            });
            let mut reader = Reader::new();
            if let Some(path) = std::env::args_os().nth(1) {
                reader.open(ctx, path.into());
            }
            Ok(Box::new(reader))
        }),
    )
}

struct Reader {
    opening: opening::Opening,
    home: Option<home::Home>,
    pending_recent: Option<PathBuf>,
    book: Option<previews::OpenBook>,
    progress: Option<Progress>,
    resume_failed: bool,
    bookmarks: Vec<Position>,
    whole_pages: Vec<usize>,
    layouts: progress::Layouts,
    editor: Option<editor::Editor>,
    volume: volume::Volume,
    before_jump: Option<(Position, f32, Vec2)>,
    bookmarks_open: bool,
    focus_mode: bool,
    peek_at: Option<f64>,
    notice: Option<(&'static str, f64)>,
    filmstrip: Option<usize>,
    edge_scroll: Option<(bool, f64)>,
    pages_tab: bool,
    reveal_page: bool,
    reveal_panel: bool,
    wheel_delta: f32,
    jump: Option<String>,
    title: String,
    page: usize,
    current: Page,
    ahead: Page,
    settings: settings::Settings,
    panel: usize,
    guided: bool,
    rtl: bool,
    ai: bool,
    zoom: f32,
    zoom_edit: Option<String>,
    lens: lens::Lens,
    pan: Vec2,
    error: Option<String>,
}

impl Reader {
    fn new() -> Self {
        Self {
            opening: opening::Opening::default(),
            home: None,
            pending_recent: None,
            book: None,
            progress: None,
            resume_failed: false,
            bookmarks: Vec::new(),
            whole_pages: Vec::new(),
            layouts: progress::Layouts::new(),
            editor: None,
            volume: volume::Volume::default(),
            before_jump: None,
            bookmarks_open: false,
            focus_mode: false,
            peek_at: None,
            notice: None,
            filmstrip: None,
            edge_scroll: None,
            pages_tab: false,
            reveal_page: false,
            reveal_panel: true,
            wheel_delta: 0.,
            jump: None,
            title: String::new(),
            page: 0,
            current: Page::default(),
            ahead: Page::default(),
            settings: settings::Settings::default(),
            panel: 0,
            guided: true,
            rtl: false,
            ai: cfg!(feature = "ai") && asset("model/panels.onnx").is_file(),
            zoom: 1.,
            zoom_edit: None,
            lens: lens::Lens::default(),
            pan: Vec2::ZERO,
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

    fn display(&mut self, mut page: Page) {
        if !page.panels.is_empty() {
            if let Some(original) = page.automatic.take() {
                page.panels = original;
            }
            detect::order(&mut page.panels, self.rtl);
            if let Some(texture) = &page.texture {
                let [w, h] = texture.size();
                let corrected = if self.is_whole() {
                    Some(vec![[0, 0, w as u32, h as u32]])
                } else {
                    self.layouts
                        .get(&self.page)
                        .filter(|saved| saved.size == [w, h])
                        .map(|saved| saved.panels.clone())
                };
                if let Some(panels) = corrected {
                    page.automatic = Some(std::mem::replace(&mut page.panels, panels));
                }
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

    fn is_whole(&self) -> bool {
        self.whole_pages.binary_search(&self.page).is_ok()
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

    fn toggle_whole_page(&mut self, ctx: &Context) {
        let whole = !self.is_whole();
        if self.current.panels.is_empty()
            || (whole && self.current.panels.len() < 2 && self.current.automatic.is_none())
        {
            return;
        }
        let Some(progress) = &self.progress else {
            return;
        };
        match progress.set_whole_page(self.page, whole) {
            Ok(pages) => {
                self.whole_pages = pages;
                let page = std::mem::take(&mut self.current);
                self.display(page);
                self.select(0);
                if self.focus_mode {
                    let text = if whole {
                        "Page kept whole"
                    } else {
                        "Panels restored"
                    };
                    self.notice = Some((text, ctx.input(|i| i.time) + 1.2));
                }
            }
            Err(e) => self.error = Some(format!("Could not save this page layout. {e}")),
        }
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
    }

    fn fit(&mut self) {
        self.recenter();
        self.zoom = 1.;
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
        let index = self.page.wrapping_add_signed(if next { 1 } else { -1 });
        self.load(ctx, index, self.guided && !next && !by_page);
    }

    fn pick(&mut self, ctx: &Context, folder: bool) {
        let dialog = rfd::FileDialog::new();
        let path = if folder {
            dialog.pick_folder()
        } else {
            let extensions: Vec<_> = book::EXTENSIONS
                .iter()
                .flat_map(|ext| [ext.to_string(), ext.to_ascii_uppercase()])
                .collect();
            dialog
                .add_filter("Comics and images", &extensions)
                .add_filter("All files", &["*"])
                .pick_file()
        };
        if let Some(path) = path {
            self.open(ctx, path)
        }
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

    fn keys(&mut self, ctx: &Context) {
        if self.volume.visible || self.editor.is_some() {
            return;
        }
        // Digits, arrows and Escape belong to the editor while it is open.
        if self.zoom_edit.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.zoom_edit = None;
            }
            return;
        }
        if Popup::is_any_open(ctx) {
            self.peek_at = None;
            return;
        }
        if self.bookmarks_open {
            if once(ctx, Key::B, Modifiers::COMMAND) {
                self.bookmarks_open = false;
            }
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
            self.pick(ctx, ctx.input(|i| i.modifiers.shift));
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
        }
        if self.jump.is_some() {
            if pressed(Key::Escape) {
                self.jump = None;
            }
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
            if let Some(place) = self.bookmark_position() {
                self.toggle_bookmark(ctx, place);
            }
            return;
        }
        self.space(ctx);
        if self.peek_at.is_some() {
            return;
        }
        if once(ctx, Key::W, Modifiers::NONE) {
            self.toggle_whole_page(ctx);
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
        if shortcut(Key::P) {
            self.focus_mode = false;
            self.pages_tab = !self.pages_tab;
            self.reveal_page = true;
            self.reveal_panel = true;
        }
        if shortcut(Key::ArrowRight) {
            self.step(ctx, !self.rtl, false);
        } else if shortcut(Key::ArrowLeft) {
            self.step(ctx, self.rtl, false);
        }
        if pressed(Key::PageDown) || pressed(Key::PageUp) {
            self.step(ctx, pressed(Key::PageDown), true);
        }
        if pressed(Key::Escape) || pressed(Key::G) {
            self.guided = !pressed(Key::Escape) && !self.guided;
            self.recenter();
        }
        if pressed(Key::Num0) {
            self.fit()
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
        if Popup::is_any_open(ui.ctx())
            || self.volume.visible
            || self.editor.is_some()
            || self.bookmarks_open
            || self.peek_at.is_some()
            || self.jump.is_some()
            || self.zoom_edit.is_some()
            || !ui.rect_contains_pointer(ui.max_rect())
        {
            return;
        }
        // Raw wheel events count each notch once. Smoothed deltas span several frames.
        let lens = self.lens.enabled && self.filmstrip.is_none();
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
                let steps = match unit {
                    MouseWheelUnit::Point => movement / 60.,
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
        if delta * self.wheel_delta < 0. {
            self.wheel_delta = 0.;
        }
        self.wheel_delta += delta;
        if self.wheel_delta.abs() >= 1. {
            let right = self.wheel_delta < 0.;
            self.wheel_delta = self.wheel_delta.fract();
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
    let (slot, response) = ui.allocate_exact_size(vec2(144., height), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(slot, 6, INK);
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
        let scale = (slot.shrink(5.).size() / crop.size()).min_elem();
        painter.image(
            tex.id(),
            Rect::from_center_size(slot.center(), crop.size() * scale),
            uv,
            Color32::WHITE,
        );
    }
    if response.hovered() || selected {
        painter.rect_stroke(
            slot,
            6,
            (2., if selected { GOLD } else { MUTED }),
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

fn mode(ui: &mut Ui, label: &str, active: bool) -> bool {
    let mut button =
        Button::new(RichText::new(label).color(if active { INK } else { Color32::WHITE }))
            .corner_radius(7);
    if active {
        button = button.fill(GOLD)
    }
    ui.add(button).clicked()
}

impl Reader {
    fn header(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_centered(|ui| {
            let compact = ui.available_width() < 900. && self.book.is_some();
            if compact {
                ui.spacing_mut().button_padding.x = 8.;
            }
            let (icon, _) = ui.allocate_exact_size(vec2(28., 24.), Sense::hover());
            for (x, y, w, h) in [(5., 1., 10., 22.), (18., 1., 10., 10.), (15., 14., 10., 9.)] {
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
            if !compact {
                ui.label(RichText::new("Panelight").size(21.).strong());
            }
            ui.label(
                RichText::new(if self.ai { "AI" } else { "LITE" })
                    .color(GOLD)
                    .size(12.)
                    .strong(),
            );
            ui.add_space(8.);
            if self.book.is_some()
                && ui
                    .button("Home")
                    .on_hover_text("Recently opened · Ctrl+H")
                    .clicked()
            {
                self.go_home();
            }
            if ui.button("Open file").on_hover_text("Ctrl+O").clicked() {
                self.pick(&ctx, false)
            }
            if ui.button("Folder").on_hover_text("Ctrl+Shift+O").clicked() {
                self.pick(&ctx, true)
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Err(e) = self.settings.ui(ui) {
                    self.error = Some(format!("Could not save settings. {e}"));
                }
                if self.book.is_none() {
                    return;
                }
                if ui
                    .button(if self.rtl {
                        "Right to left"
                    } else {
                        "Left to right"
                    })
                    .on_hover_text("Switch reading order")
                    .clicked()
                {
                    self.rtl = !self.rtl;
                    self.order_automatic();
                    self.panel = 0;
                    self.recenter();
                }
                ui.add_space(4.);
                if mode(ui, "Guided", self.guided) {
                    self.select(self.panel);
                }
                if mode(ui, "Full page", !self.guided) {
                    self.guided = false;
                    self.recenter();
                }
                if ui
                    .button("Focus")
                    .on_hover_text("Hide controls · F\nEsc or right-click to return")
                    .clicked()
                {
                    self.toggle_focus();
                }
                ui.add_space(14.);
                ui.add(Label::new(RichText::new(&self.title).color(MUTED)).truncate());
            });
        });
    }

    fn strip(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 10.;
            if mode(ui, "Panels", !self.pages_tab) {
                self.pages_tab = false;
                self.reveal_panel = true;
            }
            if mode(ui, "Pages", self.pages_tab) {
                self.pages_tab = true;
                self.reveal_page = true;
            }
        })
        .response
        .on_hover_text("Switch sidebar · P");
        self.bookmark_controls(ui);
        if self.at_end() && self.filmstrip.is_none() {
            self.volume_controls(ui);
        }
        if self.before_jump.is_some()
            && self.filmstrip.is_none()
            && ui
                .add_sized([144., 32.], Button::new("Back to reading"))
                .on_hover_text("Return to the view before your last jump · Backspace")
                .clicked()
        {
            self.return_to_view(ui.ctx());
        }
        ui.add_space(6.);
        if self.pages_tab {
            let Some(book) = &mut self.book else { return };
            let height = 154.;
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
                    let response = thumbnail(ui, height, i, i == self.page, texture, Rect::ZERO);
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
        let whole = self.is_whole();
        if self.filmstrip.is_none()
            && (self.current.automatic.is_some() || self.current.panels.len() > 1)
            && ui
                .add_sized(
                    [144., 32.],
                    Button::new(if whole {
                        "Restore panels"
                    } else {
                        "Keep page whole"
                    }),
                )
                .on_hover_text("Change Guided reading on this page only · W")
                .clicked()
        {
            self.toggle_whole_page(ui.ctx());
        }
        if !whole
            && self.filmstrip.is_none()
            && !self.current.panels.is_empty()
            && ui
                .add_sized([144., 32.], Button::new("Edit panels"))
                .on_hover_text("Split, merge or reorder panels · E")
                .clicked()
        {
            self.begin_edit();
        }
        let Some(texture) = &self.current.texture else {
            return;
        };
        let mut target = None;
        ScrollArea::vertical().id_salt("panels").show(ui, |ui| {
            for (i, &panel) in self.current.panels.iter().enumerate() {
                let selected = self.guided && i == self.panel;
                let response = thumbnail(ui, 94., i, selected, Some(texture), rect(panel));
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
                .add_enabled(p > 1, Button::new("<"))
                .on_hover_text("Previous page · PgUp")
                .clicked()
            {
                self.step(&ctx, false, true)
            }
            self.page_counter(ui, p, count);
            if ui
                .add_enabled(p < count, Button::new(">"))
                .on_hover_text("Next page · PgDn")
                .clicked()
            {
                self.step(&ctx, true, true)
            }
            if mode(ui, "Preview", self.filmstrip.is_some()) {
                self.toggle_strip();
            }
            let n = self.current.panels.len();
            let current = (self.panel.saturating_add(1)).min(n);
            ui.add_space((ui.max_rect().center().x - ui.cursor().min.x - 103.).max(0.));
            if self.guided && n > 0 {
                if ui
                    .add_enabled(current > 1 || p > 1, Button::new("Prev"))
                    .on_hover_text(if self.rtl {
                        "Right arrow"
                    } else {
                        "Left arrow"
                    })
                    .clicked()
                {
                    self.step(&ctx, false, false)
                }
                ui.label(
                    RichText::new(format!("Panel {current} / {n}"))
                        .color(GOLD)
                        .strong(),
                );
                if ui
                    .add_enabled(current < n || p < count, Button::new("Next"))
                    .on_hover_text(if self.rtl {
                        "Left arrow or tap Space · Hold Space to peek"
                    } else {
                        "Right arrow or tap Space · Hold Space to peek"
                    })
                    .clicked()
                {
                    self.step(&ctx, true, false)
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Fit").on_hover_text("Reset zoom · 0").clicked() {
                    self.fit()
                }
                if ui
                    .add_enabled(self.zoom < MAX_ZOOM, Button::new("+"))
                    .clicked()
                {
                    self.zoom = (self.zoom * 1.25).min(MAX_ZOOM);
                }
                self.zoom_control(ui);
                if ui
                    .add_enabled(self.zoom > MIN_ZOOM, Button::new("−"))
                    .clicked()
                {
                    self.zoom = (self.zoom / 1.25).max(MIN_ZOOM);
                }
                if self.lens.button(ui) {
                    self.toggle_lens();
                }
            });
        });
    }

    fn canvas(&mut self, ui: &mut Ui) {
        if self.focus_mode
            && !self.bookmarks_open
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
        let scale = (view.shrink(24.).size() / focus.size()).min_elem() * self.zoom;
        let max_pan = (focus.size() * scale - view.shrink(24.).size()).max(Vec2::ZERO) * 0.5;
        self.pan = self.pan.clamp(-max_pan, max_pan);
        let dest = egui::Rect::from_center_size(view.center() + self.pan, focus.size() * scale);
        let lens_at = response.hover_pos().filter(|p| {
            self.lens.enabled
                && dest.contains(*p)
                && !self.bookmarks_open
                && self.filmstrip.is_none()
                && self.jump.is_none()
                && !Popup::is_any_open(ui.ctx())
        });
        // Keep panel coordinates and UVs on the base page when finer pixels arrive.
        let pixels = scale * ui.ctx().pixels_per_point();
        let needs_detail = ((focus != page || self.zoom > 1.) && pixels > 1.)
            || (lens_at.is_some() && pixels * self.lens.zoom > 1.);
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
        ui.painter().image(id, dest, uv, Color32::WHITE);
        if let Some(at) = lens_at {
            self.lens.paint(ui, at, id, dest, uv);
        }
        if response.double_clicked() {
            if self.guided {
                self.guided = false;
                self.recenter();
            } else if let Some(point) = response.interact_pointer_pos() {
                let at = focus.min + (point - dest.min) / scale;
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
}

impl eframe::App for Reader {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.receive();
        self.keys(ui.ctx());
        self.poll_open(ui.ctx());
        if self.editor.is_some() {
            self.edit_panels(ui);
            return;
        }
        let bar = Frame::NONE.fill(BAR).inner_margin(Margin::symmetric(18, 0));
        if !self.focus_mode {
            Panel::top("header")
                .exact_size(62.)
                .frame(bar)
                .show(ui, |ui| self.header(ui));
        }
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
            return;
        }
        if !self.focus_mode {
            Panel::bottom("footer")
                .exact_size(62.)
                .frame(bar)
                .show(ui, |ui| self.footer(ui));
        }
        if self.filmstrip.is_some() {
            self.show_filmstrip(ui);
        }
        if !self.focus_mode {
            Panel::left("panels")
                .exact_size(176.)
                .frame(
                    Frame::NONE
                        .fill(Color32::from_rgb(24, 27, 35))
                        .inner_margin(16),
                )
                .show(ui, |ui| self.strip(ui));
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(self.settings.background))
            .show(ui, |ui| self.canvas(ui));
        if self.bookmarks_open {
            self.bookmark_list(ui.ctx());
        }
        if self.volume.visible {
            self.volume_prompt(ui.ctx());
        }
        if self.focus_mode
            && let Some((message, until)) = self.notice
        {
            let remaining = until - ui.input(|i| i.time);
            if remaining > 0. {
                let bounds = Rect::from_center_size(
                    ui.ctx().content_rect().center_bottom() - vec2(0., 42.),
                    vec2(188., 36.),
                );
                let painter = ui
                    .ctx()
                    .layer_painter(LayerId::new(Order::Foreground, Id::new("notice")));
                painter.rect_filled(bounds, 8, INK);
                painter.text(
                    bounds.center(),
                    Align2::CENTER_CENTER,
                    message,
                    FontId::proportional(15.),
                    GOLD,
                );
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(remaining));
            } else {
                self.notice = None;
            }
        }
        self.remember();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(ctx: &Context) -> Reader {
        let mut reader = Reader::new();
        let book = Book::open(std::path::Path::new("tests/fixtures/pages.cbr")).unwrap();
        reader.book = Some(previews::OpenBook::new(book, ctx.clone(), false));
        reader.load(ctx, 0, false);
        reader
    }

    #[test]
    fn space_tap_advances_but_hold_repeat_and_blur_do_not() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        reader.current.panels = vec![[0, 0, 20, 20], [20, 0, 40, 20], [40, 0, 60, 20]];
        let mut frame = |time, pressed: Option<bool>, focused, expected| {
            let mut input = RawInput {
                time: Some(time),
                focused,
                ..Default::default()
            };
            if let Some(pressed) = pressed {
                input.events.push(Event::Key {
                    key: Key::Space,
                    physical_key: Some(Key::Space),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
            }
            ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
                .drop_without_applying_deltas();
            assert_eq!(reader.panel, expected);
            reader.peek_at
        };
        frame(0., Some(true), true, 0);
        frame(0.10, Some(false), true, 1);
        let deadline = frame(0.2, Some(true), true, 1);
        assert_eq!(frame(0.7, Some(true), true, 1), deadline);
        assert_eq!(frame(0.75, Some(false), true, 1), None);
        frame(1., Some(true), true, 1);
        assert_eq!(frame(1.05, None, false, 1), None);
        frame(1.1, Some(false), true, 1);
    }

    #[test]
    fn bookmark_restores_direction_and_clamps_ready_or_pending_panels() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        let panels = vec![[0, 0, 20, 20], [20, 0, 40, 20]];
        reader.ahead.panels = panels.clone();
        let mark = Position {
            page: 1,
            panel: 4,
            rtl: true,
            guided: true,
        };
        reader.visit_bookmark(&ctx, mark);
        assert_eq!((reader.page, reader.panel), (1, 1));
        assert_eq!(reader.current.panels[0], panels[1]);
        reader.visit_bookmark(&ctx, Position { page: 0, ..mark });
        assert_eq!(reader.panel, 4);
        reader.display(Page {
            panels,
            ..Default::default()
        });
        assert_eq!(reader.panel, 1);
        reader.visit_bookmark(
            &ctx,
            Position {
                page: 0,
                guided: false,
                rtl: false,
                panel: 0,
            },
        );
        assert!(!reader.guided && !reader.rtl);
        assert_eq!(reader.current.panels[0], [0, 0, 20, 20]);
    }

    #[test]
    fn home_leaves_the_reader_and_ignores_late_pages() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        reader.toggle_strip();
        reader.go_home();
        reader.receive();
        assert!(reader.book.is_none());
        assert!(reader.filmstrip.is_none());
        assert!(reader.current.texture.is_none() && reader.ahead.texture.is_none());
    }

    #[test]
    fn preview_edge_scroll_waits_then_stops_on_exit_or_at_the_end() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        reader.toggle_strip();
        for (time, x, expected) in [
            (0.0, None, 0),
            (0.1, Some(990.), 0),
            (0.25, Some(500.), 0),
            (0.6, None, 0),
            (0.7, Some(990.), 0),
            (1.1, None, 1),
            (1.2, Some(10.), 1),
            (1.6, None, 0),
        ] {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.))),
                time: Some(time),
                focused: true,
                ..Default::default()
            };
            if let Some(x) = x {
                input.events.push(Event::PointerMoved(pos2(x, 490.)));
            }
            ctx.run_ui(input, |ui| reader.show_filmstrip(ui))
                .drop_without_applying_deltas();
            assert_eq!(reader.filmstrip, Some(expected), "at {time}");
            assert_eq!(reader.page, 0);
        }
        assert!(reader.edge_scroll.is_none());
    }

    #[test]
    fn preview_is_separate_from_the_reading_position() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        reader.rtl = true;
        reader.panel = 2;
        reader.toggle_strip();
        for (key, expected) in [
            (Key::ArrowRight, 0),
            (Key::ArrowLeft, 1),
            (Key::PageUp, 0),
            (Key::PageDown, 1),
        ] {
            let mut input = RawInput::default();
            input.events.push(Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
                .drop_without_applying_deltas();
            assert_eq!(reader.filmstrip, Some(expected));
        }
        reader.toggle_strip();
        assert_eq!((reader.page, reader.panel), (0, 2));
        reader.toggle_strip();
        reader.commit_preview(&ctx, 0);
        assert_eq!(reader.panel, 2);
        reader.toggle_strip();
        reader.commit_preview(&ctx, 1);
        assert_eq!((reader.page, reader.panel), (1, 0));
        assert_eq!(reader.filmstrip, None);
    }

    #[test]
    fn extra_detail_tracks_the_view_without_changing_panels_or_lookahead() {
        let ctx = Context::default();
        let frame = |reader: &mut Reader| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                max_texture_side: Some(4096),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| reader.canvas(ui))
                .drop_without_applying_deltas();
        };
        let settle = |reader: &mut Reader| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while reader.book.as_ref().unwrap().loading {
                reader.receive();
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let mut reader = Reader::new();
        frame(&mut reader);
        let path = std::env::temp_dir().join(format!("panelight-zoom-{}.bmp", std::process::id()));
        image::RgbImage::new(2560, 320).save(&path).unwrap();
        let book = Book::Images(vec![path.clone(), path.clone()]);
        reader.book = Some(previews::OpenBook::new(book, ctx.clone(), false));
        reader.load(&ctx, 0, false);
        settle(&mut reader);
        reader.guided = false;
        frame(&mut reader);
        assert_eq!(reader.current.texture.as_ref().unwrap().size(), [2048, 256]);
        assert!(!reader.book.as_ref().unwrap().loading);
        reader.zoom = 0.1;
        reader.pan = vec2(80., 50.);
        frame(&mut reader);
        assert_eq!((reader.zoom, reader.pan), (0.25, Vec2::ZERO));
        reader.fit();
        assert_eq!(reader.zoom, 1.);
        let ahead = reader.ahead.texture.as_ref().unwrap().id();
        let panels = reader.current.panels.clone();
        reader.zoom = 4.;
        frame(&mut reader);
        settle(&mut reader);
        assert_eq!(reader.current.detail.as_ref().unwrap().size(), [2560, 320]);
        assert_eq!(reader.current.panels, panels);
        assert_eq!(reader.ahead.texture.as_ref().unwrap().id(), ahead);
        reader.fit();
        frame(&mut reader);
        assert!(reader.current.detail.is_none());
        reader.load(&ctx, 1, false);
        reader.current.panels = vec![[0, 0, 200, 200]];
        reader.select(0);
        frame(&mut reader);
        settle(&mut reader);
        assert!(reader.current.detail.is_some());
        reader.load(&ctx, 0, false);
        settle(&mut reader);
        assert!(reader.ahead.detail.is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn typing_zoom_does_not_trigger_reader_shortcuts() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        reader.zoom = 1.5;
        reader.zoom_edit = Some(String::new());
        ctx.memory_mut(|m| m.request_focus(Id::new("zoom-percent")));
        for (key, text, expected) in [
            (Key::Num0, "80%", 1.5),
            (Key::Enter, "", 0.8),
            (Key::Escape, "", 0.8),
        ] {
            if key == Key::Escape {
                reader.zoom_edit = Some("200".into());
            }
            let mut input = RawInput::default();
            input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            if !text.is_empty() {
                input.events.push(Event::Text(text.into()));
            }
            ctx.run_ui(input, |ui| {
                reader.keys(ui.ctx());
                reader.zoom_control(ui);
            })
            .drop_without_applying_deltas();
            assert_eq!(reader.zoom, expected);
            assert!(reader.guided);
        }
        assert!(reader.zoom_edit.is_none());
    }

    #[test]
    fn navigation_preserves_zoom_and_recenters_the_art() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        reader.current.panels = vec![[0, 0, 20, 20], [20, 0, 40, 20]];
        for zoom in [0.8, 2.] {
            reader.zoom = zoom;
            reader.pan = vec2(10., 20.);
            reader.select(1);
            assert_eq!((reader.zoom, reader.pan), (zoom, Vec2::ZERO));
            reader.pan = vec2(-10., 20.);
            reader.step(&ctx, true, true);
            assert_eq!(
                (reader.page, reader.zoom, reader.pan),
                (1, zoom, Vec2::ZERO)
            );
            reader.step(&ctx, false, true);
            assert_eq!((reader.page, reader.zoom), (0, zoom));
        }
        reader.fit();
        assert_eq!(reader.zoom, 1.);
    }

    #[test]
    fn prepared_page_is_promoted_without_another_request() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !reader.ahead.ready() {
            reader.receive();
            assert!(std::time::Instant::now() < deadline, "lookahead timed out");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(reader.page, 0);
        let id = reader.ahead.texture.as_ref().unwrap().id();
        let panels = reader.ahead.panels.clone();
        assert!(!panels.is_empty());
        reader.zoom = 0.8;
        reader.step(&ctx, true, false);
        assert_eq!(reader.page, 1);
        assert_eq!(reader.zoom, 0.8);
        assert_eq!(reader.current.texture.as_ref().unwrap().id(), id);
        assert_eq!(reader.current.panels, panels);
        assert!(!reader.book.as_ref().unwrap().loading);
        assert!(reader.ahead.texture.is_none());
    }

    #[test]
    fn wheel_moves_one_panel_and_respects_zoom_and_direction() {
        let ctx = Context::default();
        let mut reader = Reader::new();
        reader.current.panels = vec![[0, 0, 40, 40], [40, 0, 80, 40], [80, 0, 120, 40]];
        ctx.run_ui(RawInput::default(), |_| {})
            .drop_without_applying_deltas();
        for (rtl, lines, modifiers, expected) in [
            (false, -1., Modifiers::NONE, 1),
            (false, 1., Modifiers::CTRL, 1),
            (false, 1., Modifiers::NONE, 0),
            (true, 1., Modifiers::NONE, 1),
            (true, -1., Modifiers::NONE, 0),
        ] {
            reader.rtl = rtl;
            let mut input = RawInput::default();
            input.events.push(Event::PointerMoved(pos2(100., 100.)));
            input.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0., lines),
                phase: TouchPhase::Move,
                modifiers,
            });
            ctx.run_ui(input, |ui| reader.wheel(ui))
                .drop_without_applying_deltas();
            assert_eq!(reader.panel, expected);
        }
    }

    #[test]
    fn arrow_keys_follow_reading_direction() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        reader.current.panels = vec![[0, 0, 50, 50], [55, 0, 100, 50]];
        for (rtl, key, expected) in [
            (false, Key::ArrowRight, 1),
            (false, Key::ArrowLeft, 0),
            (true, Key::ArrowLeft, 1),
            (true, Key::ArrowRight, 0),
        ] {
            reader.rtl = rtl;
            let mut input = RawInput::default();
            input.events.push(Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            ctx.run_ui(input, |ui| reader.keys(ui.ctx()))
                .drop_without_applying_deltas();
            assert_eq!(reader.panel, expected);
        }
    }

    #[test]
    fn manual_order_survives_direction_changes_and_whole_page_override() {
        let ctx = Context::default();
        let mut reader = Reader::new();
        let custom = vec![[10, 0, 20, 10], [0, 0, 10, 10], [0, 10, 20, 20]];
        reader.layouts.insert(
            0,
            progress::Layout {
                size: [20, 20],
                panels: custom.clone(),
            },
        );
        reader.display(Page {
            texture: Some(previews::texture(&ctx, &image::RgbImage::new(20, 20))),
            panels: vec![[0, 0, 10, 20], [10, 0, 20, 20]],
            ..Default::default()
        });
        assert_eq!(reader.current.panels, custom);
        reader.rtl = true;
        reader.order_automatic();
        assert_eq!(reader.current.panels, custom);
        assert_eq!(
            reader.current.automatic.as_ref().unwrap()[0],
            [10, 0, 20, 20]
        );
        reader.whole_pages.push(0);
        let page = std::mem::take(&mut reader.current);
        reader.display(page);
        assert_eq!(reader.current.panels, [[0, 0, 20, 20]]);
        reader.whole_pages.clear();
        let page = std::mem::take(&mut reader.current);
        reader.display(page);
        assert_eq!(reader.current.panels, custom);
    }

    #[test]
    fn whole_page_survives_lookahead_and_leaves_other_pages_guided() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        let panels = vec![[0, 0, 20, 20], [20, 0, 40, 20]];
        reader.whole_pages.push(1);
        reader.ahead = Page {
            texture: Some(previews::texture(&ctx, &image::RgbImage::new(40, 20))),
            panels: panels.clone(),
            ..Default::default()
        };
        reader.step(&ctx, true, true);
        assert_eq!(reader.current.panels, [[0, 0, 40, 20]]);
        reader.step(&ctx, false, false);
        reader.display(Page {
            panels: panels.clone(),
            ..Default::default()
        });
        assert!(reader.guided);
        assert_eq!(reader.panel, 1);
        reader.step(&ctx, true, false);
        assert_eq!(reader.current.panels, [[0, 0, 40, 20]]);
        reader.whole_pages.clear();
        let current = std::mem::take(&mut reader.current);
        reader.display(current);
        assert_eq!(reader.current.panels, panels);
    }

    #[test]
    fn return_restores_one_view_after_preview_or_bookmark() {
        let ctx = Context::default();
        let mut reader = fixture(&ctx);
        let page = || Page {
            texture: Some(previews::texture(&ctx, &image::RgbImage::new(40, 20))),
            panels: vec![[0, 0, 20, 20], [20, 0, 40, 20]],
            ..Default::default()
        };
        reader.display(page());
        reader.select(1);
        reader.zoom = 2.;
        reader.pan = vec2(5., -10.);
        let start = reader.position().unwrap();
        reader.commit_preview(&ctx, 1);
        reader.fit();
        reader.return_to_view(&ctx);
        reader.display(page());
        assert_eq!(reader.position(), Some(start));
        assert_eq!((reader.zoom, reader.pan), (2., vec2(5., -10.)));
        assert!(reader.before_jump.is_none());
        reader.visit_bookmark(
            &ctx,
            Position {
                panel: 0,
                rtl: true,
                guided: false,
                ..start
            },
        );
        reader.step(&ctx, true, true);
        reader.return_to_view(&ctx);
        reader.display(page());
        assert_eq!(reader.position(), Some(start));
    }

    #[test]
    fn panel_boundaries() {
        let ctx = Context::default();
        let mut reader = Reader::new();
        reader.panel = usize::MAX;
        reader.display(Page {
            panels: vec![[0, 0, 50, 50], [55, 0, 100, 50]],
            ..Default::default()
        });
        assert!(reader.error.is_none());
        assert_eq!(reader.panel, 1);
        reader.step(&ctx, true, false);
        assert_eq!(reader.panel, 1);
        reader.step(&ctx, false, false);
        assert_eq!(reader.panel, 0);
    }

    #[test]
    fn pointer_zoom_preserves_the_target_and_respects_limits() {
        let ctx = Context::default();
        let mut reader = Reader::new();
        reader.current.texture = Some(previews::texture(&ctx, &image::RgbImage::new(200, 100)));
        reader.current.panels = vec![[100, 0, 200, 100]];
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(600., 600.));
        let offset = vec2(60., -40.);
        let frame = |reader: &mut Reader, event| {
            let input = RawInput {
                screen_rect: Some(screen),
                events: vec![Event::PointerMoved(screen.center() + offset), event],
                ..Default::default()
            };
            ctx.run_ui(input, |ui| reader.canvas(ui))
                .drop_without_applying_deltas();
        };
        frame(&mut reader, Event::Zoom(1.));
        for (factor, zoom) in [(2., 2.), (10., MAX_ZOOM), (0.5, 4.)] {
            frame(&mut reader, Event::Zoom(factor));
            assert_eq!(reader.zoom, zoom);
            assert_eq!((offset - reader.pan) / zoom, offset);
        }
        frame(&mut reader, Event::Zoom(0.01));
        assert_eq!((reader.zoom, reader.pan), (MIN_ZOOM, Vec2::ZERO));
        reader.fit();
        frame(
            &mut reader,
            Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0., 1.),
                phase: TouchPhase::Move,
                modifiers: Modifiers::CTRL,
            },
        );
        assert!(reader.zoom > 1.);
        assert!(((offset - reader.pan) / reader.zoom - offset).length() < 0.001);
    }
}
