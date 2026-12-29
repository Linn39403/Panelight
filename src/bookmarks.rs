use super::*;

impl Reader {
    pub(super) fn set_bookmarks(&mut self, result: std::io::Result<Vec<Position>>) {
        match result {
            Ok(mut items) => {
                items.sort_unstable_by_key(|p| (p.page, p.guided, p.panel, p.rtl));
                self.bookmarks = items;
            }
            Err(e) => self.error = Some(format!("Could not update bookmarks. {e}")),
        }
    }

    pub(super) fn refresh_bookmarks(&mut self) {
        self.bookmarks.clear();
        if let Some(progress) = &self.progress {
            self.set_bookmarks(progress.bookmarks());
        }
    }

    pub(super) fn open_bookmarks(&mut self) {
        self.peek_at = None;
        self.notice = None;
        self.filmstrip = None;
        self.refresh_bookmarks();
        self.bookmarks_open = true;
    }

    pub(super) fn bookmark_position(&self) -> Option<Position> {
        let mut position = self.position()?;
        if self.current.automatic.is_some() {
            position.guided = false;
        }
        Some(position)
    }

    fn marked(&self, position: Position) -> bool {
        self.bookmarks.iter().any(|p| p.same_place(position))
    }

    pub(super) fn toggle_bookmark(&mut self, ctx: &Context, position: Position) {
        let Some(progress) = &self.progress else {
            return;
        };
        let added = !self.marked(position);
        let result = progress.set_bookmark(position, added);
        if result.is_ok() && self.focus_mode && !self.bookmarks_open {
            let msg = if added {
                "Bookmark saved"
            } else {
                "Bookmark removed"
            };
            self.notice = Some((msg, ctx.input(|i| i.time) + 1.2));
        }
        self.set_bookmarks(result);
    }

    pub(super) fn visit_bookmark(&mut self, ctx: &Context, mark: Position) {
        self.bookmarks_open = false;
        if self.position() != Some(mark) {
            self.save_view();
        }
        self.restore_position(ctx, mark);
    }

    pub(super) fn restore_position(&mut self, ctx: &Context, mark: Position) {
        self.rtl = mark.rtl;
        self.guided = mark.guided;
        if self.page != mark.page {
            self.load(ctx, mark.page, false);
        } else {
            self.recenter();
            detect::order(&mut self.current.panels, self.rtl);
            self.reveal_panel = true;
        }
        // A prepared page is ready now. Otherwise display() clamps after detection.
        self.panel = match self.current.panels.len() {
            0 => mark.panel,
            n => mark.panel.min(n - 1),
        };
        ctx.request_repaint();
    }

    pub(super) fn bookmark_controls(&mut self, ui: &mut Ui) {
        let position = self.bookmark_position();
        let active = position.is_some_and(|p| self.marked(p));
        ui.horizontal(|ui| {
            let label = if active {
                "Remove bookmark"
            } else {
                "Add bookmark"
            };
            let response = ui
                .add_enabled(position.is_some(), Button::new("").min_size(vec2(34., 32.)))
                .on_hover_text(format!("{label} · B"));
            response
                .widget_info(|| WidgetInfo::labeled(WidgetType::Button, position.is_some(), label));
            let c = response.rect.center();
            let points =
                [(-6., -8.), (6., -8.), (6., 8.), (0., 4.), (-6., 8.)].map(|(x, y)| c + vec2(x, y));
            let color = if active {
                GOLD
            } else if position.is_some() {
                Color32::WHITE
            } else {
                MUTED
            };
            if active {
                for indices in [[0, 1, 3], [1, 2, 3], [3, 4, 0]] {
                    ui.painter().add(Shape::convex_polygon(
                        indices.map(|i| points[i]).to_vec(),
                        color,
                        Stroke::NONE,
                    ));
                }
            }
            ui.painter()
                .add(Shape::closed_line(points.to_vec(), (1.7, color)));
            if response.clicked()
                && let Some(p) = position
            {
                self.toggle_bookmark(ui.ctx(), p);
            }
            if ui
                .add_sized([101., 32.], Button::new("Bookmarks"))
                .on_hover_text("Show bookmarks · Ctrl+B")
                .clicked()
            {
                self.open_bookmarks();
            }
        });
    }

    pub(super) fn bookmark_list(&mut self, ctx: &Context) {
        let mut jump = None;
        let mut remove = None;
        let count = self.book.as_ref().map_or(0, |b| b.len);
        let current = self.bookmark_position();
        let modal = Modal::new(Id::new("bookmarks"))
            .frame(Frame::NONE.fill(BAR).inner_margin(20).corner_radius(12))
            .show(ctx, |ui| {
                ui.set_width(388.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Bookmarks").size(23.).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").on_hover_text("Esc").clicked() {
                            ui.close();
                        }
                    });
                });
                ui.add(Label::new(RichText::new(&self.title).color(MUTED)).truncate());
                ui.add_space(4.);
                ui.separator();
                if self.bookmarks.is_empty() {
                    ui.add_space(8.);
                    ui.label("Press B while reading to bookmark a page or panel.");
                    ui.add_space(8.);
                }
                ScrollArea::vertical().max_height(260.).show_rows(
                    ui,
                    36.,
                    self.bookmarks.len(),
                    |ui, rows| {
                        for index in rows {
                            let mark = self.bookmarks[index];
                            let active = current.is_some_and(|p| mark.same_place(p));
                            let mode = if mark.guided {
                                format!("Panel {}", mark.panel.saturating_add(1))
                            } else {
                                "Full page".into()
                            };
                            let label = format!(
                                "Page {}   ·   {mode}{}",
                                mark.page.saturating_add(1),
                                if mark.rtl { "   ·   RTL" } else { "" }
                            );
                            ui.horizontal(|ui| {
                                let button = Button::new(RichText::new(label).color(if active {
                                    GOLD
                                } else {
                                    Color32::WHITE
                                }))
                                .min_size(vec2(272., 36.));
                                if ui
                                    .add_enabled(mark.page < count, button)
                                    .on_disabled_hover_text("Page no longer available")
                                    .clicked()
                                {
                                    jump = Some(mark);
                                }
                                if ui.button("Remove").clicked() {
                                    remove = Some(mark);
                                }
                            });
                        }
                    },
                );
            });
        if modal.should_close() {
            self.bookmarks_open = false;
        }
        if let Some(p) = remove
            && let Some(progress) = &self.progress
        {
            self.set_bookmarks(progress.set_bookmark(p, false));
        }
        if let Some(p) = jump {
            self.visit_bookmark(ctx, p);
        }
    }
}
