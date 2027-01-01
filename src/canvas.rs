use super::*;

impl Reader {
    pub(super) fn showing_spread(&self) -> bool {
        if self.guided || !self.spread || (self.spread_offset && self.page == 0) {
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

    pub(super) fn canvas(&mut self, ui: &mut Ui) {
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
        let spread_tex = (!self.guided
            && self.spread
            && !(self.spread_offset && self.page == 0)
            && size.x <= size.y * 1.2)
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
                && dest.expand(48.).intersect(view).contains(*p)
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
            book.request(self.page, Resolution::Detail, self.ai, self.settings.invert);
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
                self.lens
                    .paint(ui, at, id, dest, uv, self.settings.background);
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
}
