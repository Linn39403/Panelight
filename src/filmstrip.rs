use super::*;
use std::time::Duration;

impl Reader {
    pub(super) fn toggle_strip(&mut self) {
        self.peek_at = None;
        self.edge_scroll = None;
        self.jump = None;
        self.wheel_delta = 0.;
        self.filmstrip = (self.book.is_some() && self.filmstrip.is_none()).then_some(self.page);
    }

    pub(super) fn browse(&mut self, next: bool) {
        self.edge_scroll = None;
        if let (Some(index), Some(book)) = (&mut self.filmstrip, &self.book) {
            let step = if next { 1 } else { -1 };
            *index = index.saturating_add_signed(step).min(book.len - 1);
        }
    }

    fn scroll_at_edge(&mut self, ui: &Ui, row: Rect) {
        let previous = self.edge_scroll.take();
        if Popup::is_any_open(ui.ctx()) || !ui.rect_contains_pointer(row) {
            return;
        }
        let Some((x, now, moved)) = ui.input(|i| {
            if !i.focused
                || i.pointer.any_down()
                || i.pointer.any_released()
                || i.events
                    .iter()
                    .any(|e| matches!(e, Event::MouseWheel { .. }))
            {
                return None;
            }
            let moved = i.events.iter().any(|e| matches!(e, Event::PointerMoved(_)));
            Some((i.pointer.hover_pos()?.x, i.time, moved))
        }) else {
            return;
        };
        let distance = (x - row.left()).min(row.right() - x);
        let width = (row.width() * 0.12).clamp(64., 148.);
        if distance > width {
            return;
        }
        let next = (x > row.center().x) != self.rtl;
        let Some(book) = &self.book else { return };
        let stop = if next { book.len - 1 } else { 0 };
        if self.filmstrip == Some(stop) {
            return;
        }
        // Give clicks time to land. A stationary cursor after a keypress stays idle.
        let deadline = match previous {
            Some((dir, time)) if dir == next => time,
            _ if moved => now + 0.32,
            _ => return,
        };
        let delay = if now >= deadline {
            self.browse(next);
            if self.filmstrip == Some(stop) {
                return;
            }
            0.14 + 0.16 * f64::from(distance / width)
        } else {
            deadline - now
        };
        self.edge_scroll = Some((next, now + delay));
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(delay));
    }

    pub(super) fn commit_preview(&mut self, ctx: &Context, page: usize) {
        self.wheel_delta = 0.;
        self.filmstrip = None;
        if page != self.page {
            self.load(ctx, page, false);
        }
    }

    pub(super) fn show_filmstrip(&mut self, ui: &mut Ui) {
        Panel::bottom("filmstrip")
            .exact_size((ui.available_height() * 0.38).clamp(145., 310.))
            .frame(Frame::NONE.fill(INK))
            .show(ui, |ui| {
                self.wheel(ui);
                let area = ui.max_rect();
                let height = (area.height() - 61.) * 0.86;
                let center = area.center_top() + vec2(0., 35. + height / 2.);
                self.scroll_at_edge(ui, Rect::from_center_size(center, vec2(area.width(), height)));
                let Some(book) = &mut self.book else { return };
                let painter = ui.painter();
                let track = Rect::from_center_size(
                    area.center_bottom() - vec2(0., 14.),
                    vec2(area.width() - 40., 4.),
                );
                let slider = ui
                    .interact(
                        track.expand(10.),
                        ui.id().with("scrub"),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                let last = book.len - 1;
                let direction = |t: f32| if self.rtl { 1. - t } else { t };
                if let Some(pos) = slider.interact_pointer_pos() {
                    let t = remap_clamp(pos.x, track.x_range(), 0.0..=1.0);
                    self.filmstrip = Some((direction(t) * last as f32).round() as usize);
                }
                let focus = self.filmstrip.unwrap();
                let t = direction(focus as f32 / last.max(1) as f32);
                painter.rect_filled(track, 2, BAR);
                painter.circle_filled(pos2(lerp(track.x_range(), t), track.center().y), 6., GOLD);
                painter.text(
                    area.left_top() + vec2(18., 17.),
                    Align2::LEFT_CENTER,
                    format!("Page {} / {}", focus + 1, book.len),
                    FontId::proportional(16.),
                    GOLD,
                );
                painter.text(
                    area.right_top() + vec2(-18., 17.),
                    Align2::RIGHT_CENTER,
                    "Hover at edges, scroll or use arrow keys     ·     Enter to open     ·     Esc to cancel",
                    FontId::proportional(14.),
                    MUTED,
                );

                let pitch = height * 0.76;
                let radius = (area.width() / (pitch * 2.)).ceil() as usize;
                let range = focus.saturating_sub(radius)..(focus + radius + 1).min(book.len);
                let cache = book.visible(range.clone(), Some(focus));
                let mut open = None;
                for i in range {
                    let offset = (i as f32 - focus as f32) * if self.rtl { -pitch } else { pitch };
                    let selected = i == focus;
                    let size = vec2(pitch - 6., height) * if selected { 1. } else { 0.88 };
                    let slot = Rect::from_center_size(center + vec2(offset, 0.), size);
                    let preview = cache.get(&i);
                    let failed = matches!(preview, Some(None));
                    let response = ui
                        .interact(slot, ui.id().with(i), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(if failed {
                            format!("Page {} · Preview unavailable", i + 1)
                        } else {
                            format!("Page {}", i + 1)
                        });
                    if response.clicked() {
                        open = Some(i);
                    }
                    let color = if selected || response.hovered() {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(178)
                    };
                    let frame = if let Some(Some(tex)) = preview {
                        let fit = (size / tex.size_vec2()).min_elem();
                        let dest = Rect::from_center_size(slot.center(), tex.size_vec2() * fit);
                        painter.image(
                            tex.id(),
                            dest,
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            color,
                        );
                        // Mirror the bottom edge with the same texture and fade its vertices.
                        let mut reflection = Mesh::with_texture(tex.id());
                        let mirror = Rect::from_min_size(
                            dest.left_bottom() + vec2(0., 3.),
                            dest.size() * vec2(1., 0.14),
                        );
                        let uv = Rect::from_min_max(pos2(0., 1.), pos2(1., 0.86));
                        reflection.add_rect_with_uv(mirror, uv, Color32::from_white_alpha(52));
                        for vertex in &mut reflection.vertices[2..] {
                            vertex.color = Color32::TRANSPARENT;
                        }
                        painter.add(Shape::mesh(reflection));
                        dest
                    } else {
                        painter.rect_filled(slot, 2, BAR);
                        painter.text(
                            slot.center(),
                            Align2::CENTER_CENTER,
                            if failed {
                                format!("{} !", i + 1)
                            } else {
                                (i + 1).to_string()
                            },
                            FontId::proportional(14.),
                            MUTED,
                        );
                        slot
                    };
                    if selected || response.hovered() {
                        painter.rect_stroke(
                            frame,
                            1,
                            (2., if selected { GOLD } else { MUTED }),
                            StrokeKind::Outside,
                        );
                    }
                }
                if let Some(page) = open {
                    self.commit_preview(ui.ctx(), page);
                }
            });
    }
}
