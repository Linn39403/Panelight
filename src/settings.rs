use crate::{GOLD, INK};
use eframe::egui::{self, *};
use std::{env, fs, path::PathBuf};

pub struct Settings {
    pub background: Color32,
    pub low_memory: bool,
    saved: Color32,
}

fn config_dir() -> Option<PathBuf> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|p| p.join(".config")))?;
    Some(base.join("panelight"))
}

impl Default for Settings {
    fn default() -> Self {
        let background = config_dir()
            .and_then(|dir| fs::read_to_string(dir.join("background")).ok())
            .and_then(|text| Color32::from_hex(text.trim()).ok())
            .filter(|c| c.is_opaque())
            .unwrap_or(INK);
        Self {
            background,
            low_memory: config_dir()
                .and_then(|dir| fs::read_to_string(dir.join("low-memory")).ok())
                .is_some_and(|text| text.trim() == "true"),
            saved: background,
        }
    }
}

impl Settings {
    pub fn ui(&mut self, ui: &mut egui::Ui) -> std::io::Result<()> {
        let previous = self.low_memory;
        let (rect, gear) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
        gear.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), "Settings"));
        let gear = gear
            .on_hover_text("Settings")
            .on_hover_cursor(CursorIcon::PointingHand);
        let popup = Popup::from_toggle_button_response(&gear);
        let style = ui.style().interact_selectable(&gear, popup.is_open());
        let painter = ui.painter();
        let center = rect.center();
        let color = style.fg_stroke.color;
        painter.rect_filled(rect, 7, style.weak_bg_fill);
        painter.circle_stroke(center, 6.9, (2.5, color));
        painter.circle_stroke(center, 2.7, (1.6, color));
        for i in 0..8 {
            let dir = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
            painter.line_segment([center + dir * 6.8, center + dir * 10.], (3.3, color));
        }

        popup
            .align(RectAlign::BOTTOM_END)
            .gap(7.)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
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
                ui.checkbox(&mut self.low_memory, "Low memory");
                ui.small("Limit pages to 2,048 px. Fine detail may soften when zoomed.");
            });

        if previous != self.low_memory {
            let dir =
                config_dir().ok_or_else(|| std::io::Error::other("No configuration directory"))?;
            fs::create_dir_all(&dir)?;
            fs::write(dir.join("low-memory"), self.low_memory.to_string())?;
        }
        // Save once after a drag instead of writing on every frame.
        if self.background != self.saved && !ui.input(|i| i.pointer.any_down()) {
            self.saved = self.background;
            if let Some(dir) = config_dir() {
                fs::create_dir_all(&dir)?;
                fs::write(dir.join("background"), self.saved.to_hex())?;
            }
        }
        Ok(())
    }
}
