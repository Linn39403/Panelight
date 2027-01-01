use crate::{GOLD, INK, LINE, MUTED, section_label};
use eframe::egui::{self, *};
use std::{fs, path::PathBuf};

pub struct Settings {
    pub background: Color32,
    pub dim: f32,
    pub warmth: f32,
    pub invert: bool,
    pub sidebar_open: bool,
    pub window_size: [f32; 2],
    custom_open: bool,
    saved: (Color32, u8, u8, bool),
    saved_ui: (bool, [u32; 2]),
}

fn config_dir() -> Option<PathBuf> {
    crate::progress::app_dir("XDG_CONFIG_HOME", "APPDATA", ".config")
}

impl Default for Settings {
    fn default() -> Self {
        let dir = config_dir();
        let background = dir
            .as_ref()
            .and_then(|dir| fs::read_to_string(dir.join("background")).ok())
            .and_then(|text| Color32::from_hex(text.trim()).ok())
            .filter(|c| c.is_opaque())
            .unwrap_or(INK);
        let (dim, warmth, invert) = dir
            .as_ref()
            .and_then(|dir| fs::read_to_string(dir.join("tint")).ok())
            .and_then(|text| {
                let mut parts = text.split_whitespace();
                let d: f32 = parts.next()?.parse().ok()?;
                let w: f32 = parts.next()?.parse().ok()?;
                let inv: bool = match parts.next() {
                    Some(tok) => tok.parse().ok()?,
                    None => false,
                };
                (d.is_finite() && w.is_finite())
                    .then(|| (d.clamp(0., 0.65), w.clamp(0., 0.35), inv))
            })
            .unwrap_or((0., 0., false));
        let (sidebar_open, window_size) = dir
            .as_ref()
            .and_then(|dir| fs::read_to_string(dir.join("ui")).ok())
            .and_then(|text| {
                let mut parts = text.split_whitespace();
                let sidebar: bool = parts.next()?.parse().ok()?;
                let w: f32 = parts.next()?.parse().ok()?;
                let h: f32 = parts.next()?.parse().ok()?;
                (w.is_finite() && h.is_finite())
                    .then(|| (sidebar, [w.clamp(780., 3840.), h.clamp(480., 2160.)]))
            })
            .unwrap_or((true, [1160., 800.]));
        Self {
            background,
            dim,
            warmth,
            invert,
            sidebar_open,
            window_size,
            custom_open: false,
            saved: (
                background,
                (dim * 100.).round() as u8,
                (warmth * 100.).round() as u8,
                invert,
            ),
            saved_ui: (
                sidebar_open,
                [window_size[0].round() as u32, window_size[1].round() as u32],
            ),
        }
    }
}

impl Settings {
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        const PRESETS: [(&str, Color32); 5] = [
            ("Black", Color32::BLACK),
            ("Ink", INK),
            ("Dark gray", Color32::from_gray(58)),
            ("Sepia", Color32::from_rgb(232, 216, 186)),
            ("White", Color32::WHITE),
        ];
        ui.scope(|ui| {
            section_label(ui, "APPEARANCE");
            let is_preset = PRESETS.iter().any(|&(_, c)| c == self.background);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                for (name, color) in PRESETS {
                    let (rect, resp) = ui.allocate_exact_size(vec2(36., 24.), Sense::click());
                    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
                    let stroke = if self.background == color {
                        Stroke::new(2., GOLD)
                    } else if resp.hovered() {
                        Stroke::new(1., MUTED)
                    } else {
                        Stroke::new(1., LINE)
                    };
                    ui.painter()
                        .rect(rect, 6, color, stroke, StrokeKind::Inside);
                    if resp
                        .on_hover_text(name)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.background = color;
                    }
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(36., 24.), Sense::click());
                resp.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::Button, true, "Custom background color")
                });
                let stroke = if !is_preset || self.custom_open {
                    Stroke::new(2., GOLD)
                } else if resp.hovered() {
                    Stroke::new(1., MUTED)
                } else {
                    Stroke::new(1., LINE)
                };
                ui.painter()
                    .rect(rect, 6, self.background, stroke, StrokeKind::Inside);
                let plus_color = if self.background.intensity() > 0.46 {
                    INK
                } else {
                    Color32::WHITE
                };
                let c = rect.center();
                ui.painter()
                    .line_segment([c - vec2(5., 0.), c + vec2(5., 0.)], (1.6, plus_color));
                ui.painter()
                    .line_segment([c - vec2(0., 5.), c + vec2(0., 5.)], (1.6, plus_color));
                if resp
                    .on_hover_text("Custom background color")
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.custom_open = !self.custom_open;
                }
            });
            if self.custom_open {
                ui.add_space(4.);
                ui.spacing_mut().slider_width = ui.available_width();
                color_picker::color_picker_color32(
                    ui,
                    &mut self.background,
                    color_picker::Alpha::Opaque,
                );
            }
            ui.add_space(2.);
            ui.separator();
            let has_tint = self.dim > 0. || self.warmth > 0. || self.invert;
            ui.horizontal(|ui| {
                ui.set_min_height(18.);
                ui.label(RichText::new("COMFORT").size(11.).color(MUTED).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if has_tint
                        && ui
                            .add(
                                Button::new(RichText::new("Reset").size(12.).color(GOLD))
                                    .frame(false),
                            )
                            .on_hover_text("Reset dim, warmth and Night Ink")
                            .clicked()
                    {
                        self.dim = 0.;
                        self.warmth = 0.;
                        self.invert = false;
                    }
                });
            });
            for (label, value, range) in [
                ("Dim", &mut self.dim, 0.0..=0.65),
                ("Warmth", &mut self.warmth, 0.0..=0.35),
            ] {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(label)
                            .size(13.)
                            .color(Color32::from_gray(225)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let color = if *value > 0. { GOLD } else { MUTED };
                        ui.label(
                            RichText::new(format!("{:.0}%", *value * 100.))
                                .size(12.)
                                .color(color),
                        );
                    });
                });
                ui.spacing_mut().slider_width = ui.available_width();
                ui.add(Slider::new(value, range).show_value(false));
                ui.add_space(2.);
            }
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::click());
            resp.widget_info(|| {
                WidgetInfo::selected(WidgetType::Checkbox, true, self.invert, "Night Ink")
            });
            let style = ui.style().interact(&resp);
            ui.painter().rect_filled(rect, 6, style.weak_bg_fill);
            ui.painter().text(
                pos2(rect.left() + 6., rect.center().y),
                Align2::LEFT_CENTER,
                "Night Ink",
                FontId::proportional(13.5),
                Color32::WHITE,
            );
            let switch =
                Rect::from_center_size(pos2(rect.right() - 21., rect.center().y), vec2(34., 18.));
            ui.painter().text(
                pos2(switch.left() - 10., rect.center().y),
                Align2::RIGHT_CENTER,
                "I",
                FontId::proportional(12.),
                MUTED,
            );
            let track = if self.invert { GOLD } else { LINE };
            ui.painter().rect_filled(switch, 9, track);
            let thumb_x = if self.invert {
                switch.right() - 9.
            } else {
                switch.left() + 9.
            };
            ui.painter()
                .circle_filled(pos2(thumb_x, switch.center().y), 7., Color32::WHITE);
            if resp
                .on_hover_text("Invert page colors for dark reading · I")
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.invert = !self.invert;
            }
        });
    }

    pub fn persist(&mut self, ctx: &egui::Context) -> std::io::Result<()> {
        // Save once after a drag instead of writing on every frame.
        let current = (
            self.background,
            (self.dim * 100.).round() as u8,
            (self.warmth * 100.).round() as u8,
            self.invert,
        );
        let current_ui = (
            self.sidebar_open,
            [
                self.window_size[0].clamp(780., 3840.).round() as u32,
                self.window_size[1].clamp(480., 2160.).round() as u32,
            ],
        );
        let dragging = ctx.input(|i| i.pointer.any_down());
        if (current != self.saved || current_ui != self.saved_ui) && !dragging {
            if let Some(dir) = config_dir() {
                fs::create_dir_all(&dir)?;
                if current != self.saved {
                    crate::progress::replace(
                        &dir.join("background"),
                        current.0.to_hex().as_bytes(),
                    )?;
                    crate::progress::replace(
                        &dir.join("tint"),
                        format!("{:.2} {:.2} {}", self.dim, self.warmth, self.invert).as_bytes(),
                    )?;
                }
                if current_ui != self.saved_ui {
                    crate::progress::replace(
                        &dir.join("ui"),
                        format!("{} {} {}", current_ui.0, current_ui.1[0], current_ui.1[1])
                            .as_bytes(),
                    )?;
                }
            }
            self.saved = current;
            self.saved_ui = current_ui;
        }
        Ok(())
    }
}
