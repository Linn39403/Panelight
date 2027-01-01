use crate::{GOLD, INK};
use eframe::egui::{self, *};
use std::{fs, path::PathBuf};

pub struct Settings {
    pub background: Color32,
    pub dim: f32,
    pub warmth: f32,
    saved: (Color32, u8, u8),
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
        let (dim, warmth) = dir
            .as_ref()
            .and_then(|dir| fs::read_to_string(dir.join("tint")).ok())
            .and_then(|text| {
                let mut parts = text.split_whitespace();
                let d: f32 = parts.next()?.parse().ok()?;
                let w: f32 = parts.next()?.parse().ok()?;
                (d.is_finite() && w.is_finite()).then(|| (d.clamp(0., 0.65), w.clamp(0., 0.35)))
            })
            .unwrap_or((0., 0.));
        Self {
            background,
            dim,
            warmth,
            saved: (
                background,
                (dim * 100.).round() as u8,
                (warmth * 100.).round() as u8,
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
            if (self.dim > 0. || self.warmth > 0.) && ui.button("Reset tint").clicked() {
                self.dim = 0.;
                self.warmth = 0.;
            }
        });
    }

    pub fn persist(&mut self, ctx: &egui::Context) -> std::io::Result<()> {
        // Save once after a drag instead of writing on every frame.
        let current = (
            self.background,
            (self.dim * 100.).round() as u8,
            (self.warmth * 100.).round() as u8,
        );
        if current != self.saved && !ctx.input(|i| i.pointer.any_down()) {
            self.saved = current;
            if let Some(dir) = config_dir() {
                fs::create_dir_all(&dir)?;
                crate::progress::replace(
                    &dir.join("background"),
                    self.saved.0.to_hex().as_bytes(),
                )?;
                crate::progress::replace(
                    &dir.join("tint"),
                    format!("{:.2} {:.2}", self.dim, self.warmth).as_bytes(),
                )?;
            }
        }
        Ok(())
    }
}
