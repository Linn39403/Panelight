use super::*;

impl Reader {
    pub(super) fn space(&mut self, ctx: &Context) {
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

    pub(super) fn shortcut_sheet(&mut self, ctx: &Context) {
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
                            (
                                "S / Shift+S / V",
                                "Spread / Cover offset / Vertical scroll (Full page)",
                            ),
                            ("Tab / P", "Toggle sidebar / Switch Panels & Pages"),
                            ("F / F11", "Focus mode / Fullscreen"),
                            ("I", "Night Ink (invert)"),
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

    pub(super) fn keys(&mut self, ctx: &Context) {
        if self.volume.visible || self.editor.is_some() {
            return;
        }
        if self.export_dialog.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.export_dialog = None;
            }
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
        if once(ctx, Key::I, Modifiers::NONE) {
            self.settings.invert = !self.settings.invert;
            self.apply_invert(ctx);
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
        if once(ctx, Key::S, Modifiers::SHIFT) {
            ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::S));
            if !self.guided && self.spread {
                self.spread_offset = !self.spread_offset;
                self.recenter();
            }
        } else if !ctx.input(|i| i.modifiers.shift) && shortcut(Key::S) && !self.guided {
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

    pub(super) fn wheel(&mut self, ui: &Ui) {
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

pub(super) fn once(ctx: &Context, key: Key, modifiers: Modifiers) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(e, Event::Key {
        key: k, pressed: true, repeat: false, modifiers: m, ..
    } if *k == key && m.matches_exact(modifiers))
        })
    })
}
