use super::*;
use std::{path::Path, sync::mpsc};

struct Cover {
    title: String,
    image: Option<TextureHandle>,
    status: String,
    fraction: f32,
    percent: String,
    done: bool,
}

fn cover(ctx: &Context, path: &Path) -> Cover {
    if let Ok(book) = Book::open(path) {
        let title = book
            .comic_info()
            .and_then(|c| c.title)
            .unwrap_or_else(|| Book::title(path));
        let saved = Progress::open(path).read();
        let page = saved.map_or(0, |p| p.page).min(book.len() - 1) + 1;
        let done = page == book.len() && book.len() > 1;
        let mut status = format!("Page {page} / {}", book.len());
        if let Some(p) = saved.filter(|p| p.guided) {
            status.push_str(&format!("   ·   Panel {}", p.panel.saturating_add(1)));
        }
        return Cover {
            title,
            image: book
                .reader()
                .thumbnail(0)
                .ok()
                .map(|img| previews::texture(ctx, &img)),
            status,
            fraction: page as f32 / book.len() as f32,
            percent: format!("{}%", page * 100 / book.len()),
            done,
        };
    }
    Cover {
        title: Book::title(path),
        image: None,
        status: "File unavailable".into(),
        fraction: 0.,
        percent: String::new(),
        done: false,
    }
}

fn matches_filter(path: &Path, cover: Option<&Cover>, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    if filename.to_lowercase().contains(query) {
        return true;
    }
    cover.is_some_and(|c| c.title.to_lowercase().contains(query))
}

pub(super) struct Home {
    cards: Vec<(PathBuf, Option<Cover>)>,
    filter: String,
    sample: bool,
    request: mpsc::Sender<PathBuf>,
    results: mpsc::Receiver<(PathBuf, Cover)>,
    busy: bool,
}

impl Home {
    fn new(ctx: Context, mut paths: Vec<PathBuf>) -> Self {
        let sample = paths.is_empty();
        if sample {
            paths.push(asset(SAMPLE));
        }
        // One visible cover at a time, without a reader or panel detector per book.
        let (request, jobs) = mpsc::channel::<PathBuf>();
        let (done, results) = mpsc::channel();
        std::thread::spawn(move || {
            for path in jobs {
                let result = cover(&ctx, &path);
                if done.send((path, result)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            cards: paths.into_iter().map(|p| (p, None)).collect(),
            filter: String::new(),
            sample,
            request,
            results,
            busy: false,
        }
    }

    fn show(&mut self, ui: &mut Ui, opening: bool) -> Option<(PathBuf, bool)> {
        match self.results.try_recv() {
            Ok((path, cover)) => {
                self.busy = false;
                if let Some((_, slot)) = self.cards.iter_mut().find(|(p, _)| *p == path) {
                    *slot = Some(cover);
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => self.busy = false,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if self.sample {
            let (path, cover) = &self.cards[0];
            if !opening && !self.busy && cover.is_none() {
                self.busy = self.request.send(path.clone()).is_ok();
            }
            let center = ui.max_rect().center();
            let art = Rect::from_center_size(center - vec2(221., 0.), vec2(184., 276.));
            paint_cover(ui.painter(), art, cover.as_ref());
            let open = ui
                .interact(art, ui.id().with("sample"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let text = Rect::from_min_size(center - vec2(83., 94.), vec2(410., 200.));
            let read = ui.scope_builder(UiBuilder::new().max_rect(text), |ui| {
                ui.label(RichText::new("Welcome to Panelight").size(32.).strong());
                ui.add_space(4.);
                ui.label(RichText::new("Open a file or folder above, or drop a comic here.\nYour recent comics will appear here as you read.").color(MUTED).size(17.));
                ui.add_space(18.);
                ui.add(Button::new(RichText::new("Read sample").color(INK).strong()).fill(GOLD))
            }).inner;
            return (open.clicked() || read.clicked()).then(|| (path.clone(), false));
        }

        let mut action = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Recently opened").size(28.).strong());
                    ui.add_space(8.);
                    if ui.button("Read sample").clicked() {
                        action = Some((asset(SAMPLE), false));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !self.filter.is_empty()
                            && ui.button("×").on_hover_text("Clear filter").clicked()
                        {
                            self.filter.clear();
                        }
                        ui.add(
                            TextEdit::singleline(&mut self.filter)
                                .hint_text("Filter recents…")
                                .desired_width(200.),
                        );
                    });
                });
                ui.add_space(14.);
                let query = self.filter.trim().to_lowercase();
                let filtered: Vec<&(PathBuf, Option<Cover>)> = self
                    .cards
                    .iter()
                    .filter(|(path, cover)| matches_filter(path, cover.as_ref(), &query))
                    .collect();
                if !query.is_empty() && filtered.is_empty() {
                    ui.label(RichText::new("No matching comics.").color(MUTED).size(16.));
                    return;
                }
                let gap = 24.;
                let width = ui.available_width();
                let columns = ((width + gap) / (174. + gap)).floor().max(1.) as usize;
                let w = (width + gap) / columns as f32 - gap;
                let h = (w * 1.35).min(262.);
                let origin = ui.cursor().min;
                ui.allocate_exact_size(
                    vec2(width, filtered.len().div_ceil(columns) as f32 * (h + 86.)),
                    Sense::hover(),
                );
                for (i, (path, cover)) in filtered.into_iter().enumerate() {
                    let pos = origin
                        + vec2(
                            (i % columns) as f32 * (w + gap),
                            (i / columns) as f32 * (h + 86.),
                        );
                    let slot = Rect::from_min_size(pos, vec2(w, h + 58.));
                    if !ui.is_rect_visible(slot) {
                        continue;
                    }
                    if !opening && cover.is_none() && !self.busy {
                        self.busy = self.request.send(path.clone()).is_ok();
                    }
                    let art = Rect::from_min_size(pos, vec2(w, h));
                    let response = ui
                        .interact(slot, ui.id().with(path), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(path.to_string_lossy());
                    let filename = path.file_name().unwrap_or_default().to_string_lossy();
                    let title = cover
                        .as_ref()
                        .map_or(filename.as_ref(), |c| c.title.as_str());
                    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, title));
                    let painter = ui.painter();
                    paint_cover(painter, art, cover.as_ref());
                    let title = WidgetText::from(RichText::new(title).size(17.).strong())
                        .into_galley(ui, Some(TextWrapMode::Truncate), w, TextStyle::Body);
                    painter.galley(art.left_bottom() + vec2(0., 10.), title, Color32::WHITE);
                    if let Some(cover) = cover {
                        if cover.done {
                            let badge = Rect::from_min_size(
                                art.left_bottom() + vec2(8., -35.),
                                vec2(68., 24.),
                            );
                            painter.rect_filled(badge, 5, INK);
                            painter.text(
                                badge.center() - vec2(7., 0.),
                                Align2::CENTER_CENTER,
                                "100%",
                                FontId::proportional(14.),
                                GOLD,
                            );
                            // Default egui fonts lack U+2713; draw the checkmark directly in GOLD.
                            let c = badge.right_center() - vec2(12., 0.);
                            painter.line_segment(
                                [c + vec2(-4.5, 0.5), c + vec2(-1.5, 3.5)],
                                (1.8, GOLD),
                            );
                            painter.line_segment(
                                [c + vec2(-1.5, 3.5), c + vec2(4.5, -3.5)],
                                (1.8, GOLD),
                            );
                        } else if cover.fraction > 0. {
                            let badge = Rect::from_min_size(
                                art.left_bottom() + vec2(8., -35.),
                                vec2(54., 24.),
                            );
                            painter.rect_filled(badge, 5, INK);
                            painter.text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                &cover.percent,
                                FontId::proportional(14.),
                                GOLD,
                            );
                        }
                        painter.rect_filled(
                            Rect::from_min_size(art.left_bottom(), vec2(w * cover.fraction, 3.)),
                            1,
                            GOLD,
                        );
                        painter.text(
                            art.left_bottom() + vec2(0., 36.),
                            Align2::LEFT_TOP,
                            &cover.status,
                            FontId::proportional(14.),
                            MUTED,
                        );
                    }
                    if response.hovered() || response.has_focus() {
                        painter.rect_stroke(art, 6, (2., GOLD), StrokeKind::Outside);
                    }
                    let center = art.right_top() + vec2(-20., 20.);
                    let remove = ui
                        .interact(
                            Rect::from_center_size(center, Vec2::splat(30.)),
                            response.id.with("remove"),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Remove from recently opened");
                    remove.widget_info(|| {
                        WidgetInfo::labeled(WidgetType::Button, true, "Remove from recently opened")
                    });
                    if response.contains_pointer()
                        || remove.hovered()
                        || remove.has_focus()
                        || cover.as_ref().is_some_and(|c| c.image.is_none())
                    {
                        painter.circle_filled(center, 13., INK);
                        for x in [-5., 5.] {
                            let v = vec2(x, 5.);
                            painter.line_segment(
                                [center - v, center + v],
                                (
                                    1.8,
                                    if remove.hovered() || remove.has_focus() {
                                        GOLD
                                    } else {
                                        Color32::WHITE
                                    },
                                ),
                            );
                        }
                    }
                    if remove.clicked() || response.clicked() {
                        action = Some((path.clone(), remove.clicked()));
                    }
                }
            });
        action
    }
}

fn paint_cover(painter: &Painter, art: Rect, cover: Option<&Cover>) {
    painter.rect_filled(art, 6, BAR);
    if let Some(tex) = cover.and_then(|c| c.image.as_ref()) {
        let size = tex.size_vec2() * (art.size() / tex.size_vec2()).min_elem();
        painter.image(
            tex.id(),
            Rect::from_center_size(art.center(), size),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        painter.text(
            art.center(),
            Align2::CENTER_CENTER,
            if cover.is_some() {
                "No cover"
            } else {
                "Loading…"
            },
            FontId::proportional(15.),
            MUTED,
        );
    }
}

impl Reader {
    pub(super) fn go_home(&mut self) {
        self.opening.cancel();
        self.remember();
        self.book = None;
        self.current_path = None;
        self.title.clear();
        self.progress = None;
        self.layouts.clear();
        self.editor = None;
        self.volume = volume::Volume::default();
        self.before_jump = None;
        self.bookmarks.clear();
        self.bookmarks_open = false;
        self.focus_mode = false;
        self.lens.enabled = false;
        self.peek_at = None;
        self.notice = None;
        self.pending_recent = None;
        self.current = Page::default();
        self.ahead = Page::default();
        self.jump = None;
        self.zoom_edit = None;
        self.filmstrip = None;
        self.error = None;
        self.wheel_delta = 0.;
        self.home = None;
    }

    pub(super) fn show_home(&mut self, ui: &mut Ui) {
        let home = self.home.get_or_insert_with(|| {
            let paths = progress::recent().unwrap_or_else(|e| {
                self.error = Some(format!("Could not read recent comics. {e}"));
                ui.ctx().request_repaint();
                vec![]
            });
            Home::new(ui.ctx().clone(), paths)
        });
        let action = CentralPanel::default()
            .frame(Frame::NONE.fill(INK).inner_margin(32))
            .show(ui, |ui| home.show(ui, self.opening.target.is_some()))
            .inner;
        if let Some((path, remove)) = action {
            if remove {
                match progress::forget(&path) {
                    Ok(()) => {
                        home.cards.retain(|(p, _)| *p != path);
                        if home.cards.is_empty() {
                            self.home = None;
                        }
                    }
                    Err(e) => self.error = Some(format!("Could not update recent comics. {e}")),
                }
            } else {
                self.open(ui.ctx(), path);
            }
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_filter_by_filename_or_title() {
        let path = Path::new("/comics/Last_Train_to_Orbit.cbz");
        let cover = Cover {
            title: "Orbital Express".into(),
            image: None,
            status: "Page 10 / 10".into(),
            fraction: 1.,
            percent: "100%".into(),
            done: true,
        };
        assert!(matches_filter(path, None, ""));
        assert!(matches_filter(path, None, "train"));
        assert!(!matches_filter(path, None, "express"));
        assert!(matches_filter(path, Some(&cover), "express"));
        assert!(!matches_filter(path, Some(&cover), "missing"));
    }
}
