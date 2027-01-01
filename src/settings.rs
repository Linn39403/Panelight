use crate::{GOLD, INK};
use eframe::egui::{self, *};
use std::{fs, path::PathBuf};

pub struct Settings {
    pub background: Color32,
    pub dim: f32,
    pub warmth: f32,
    pub invert: bool,
    pub sidebar_open: bool,
    pub window_size: [f32; 2],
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
        ui.scope(|ui| {
            ui.spacing_mut().button_padding = vec2(7., 6.);
            ui.spacing_mut().item_spacing.x = 5.;
            ui.strong("Reading background");
            ui.horizontal(|ui| {
                for (name, color, text) in [
                    ("Black", Color32::BLACK, Color32::WHITE),
                    ("Ink", INK, Color32::WHITE),
                    ("Dark gray", Color32::from_gray(58), Color32::WHITE),
                    ("Sepia", Color32::from_rgb(232, 216, 186), INK),
                    ("White", Color32::WHITE, INK),
                ] {
                    let border = if self.background == color {
                        GOLD
                    } else {
                        color
                    };
                    let button = Button::new(RichText::new(name).color(text))
                        .fill(color)
                        .stroke((2., border));
                    if ui.add(button).clicked() {
                        self.background = color;
                    }
                }
            });
            ui.collapsing("Custom color", |ui| {
                ui.spacing_mut().slider_width = 190.;
                color_picker::color_picker_color32(
                    ui,
                    &mut self.background,
                    color_picker::Alpha::Opaque,
                );
            });
            ui.separator();
            ui.strong("Reading comfort");
            ui.spacing_mut().slider_width = 180.;
            ui.add(
                Slider::new(&mut self.dim, 0.0..=0.65)
                    .text("Dim")
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.)),
            );
            ui.add(
                Slider::new(&mut self.warmth, 0.0..=0.35)
                    .text("Warmth")
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.)),
            );
            ui.checkbox(&mut self.invert, "Night Ink (invert)")
                .on_hover_text("Invert page colors for dark reading · I");
            if (self.dim > 0. || self.warmth > 0. || self.invert)
                && ui.button("Reset tint").clicked()
            {
                self.dim = 0.;
                self.warmth = 0.;
                self.invert = false;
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
