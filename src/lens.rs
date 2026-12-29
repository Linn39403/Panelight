use crate::{GOLD, INK};
use eframe::egui::*;

pub struct Lens {
    pub enabled: bool,
    pub zoom: f32,
    width: f32,
    pending: [f32; 2],
}

impl Default for Lens {
    fn default() -> Self {
        Self {
            enabled: false,
            zoom: 2.,
            width: 320.,
            pending: [0.; 2],
        }
    }
}

impl Lens {
    pub fn reset(&mut self) {
        *self = Self {
            enabled: true,
            ..Self::default()
        };
    }

    pub fn wheel(&mut self, delta: f32, zoom: bool) {
        let pending = &mut self.pending[usize::from(zoom)];
        if delta * *pending < 0. {
            *pending = 0.;
        }
        *pending += delta;
        let steps = pending.trunc();
        *pending = pending.fract();
        self.adjust(steps, zoom);
    }

    pub fn adjust(&mut self, steps: f32, zoom: bool) {
        if zoom {
            self.zoom = (self.zoom + steps * 0.25).clamp(1.25, 6.);
        } else {
            self.width = (self.width + steps * 32.).clamp(128., 768.);
        }
    }

    pub fn button(&self, ui: &mut Ui) -> bool {
        let label = RichText::new("Lens").color(if self.enabled { INK } else { Color32::WHITE });
        let response = ui.add(Button::new(label).selected(self.enabled).corner_radius(7))
            .on_hover_text("Magnifier · Z or middle-click\nWheel to resize · Shift + wheel to zoom\n/ to reset · Esc to close");
        response.clicked()
    }

    fn region(&self, at: Pos2, bounds: Rect) -> (Rect, Rect) {
        let size = vec2(self.width, self.width * 0.6).min(bounds.size());
        let origin = (at - size * 0.5).max(bounds.min).min(bounds.max - size);
        let lens = Rect::from_min_size(origin, size);
        // Keep the pixel under the pointer fixed even at the edges of the artwork.
        let sample = Rect::from_min_size(at + (origin - at) / self.zoom, size / self.zoom);
        (lens, sample)
    }

    pub fn paint(&self, ui: &Ui, at: Pos2, id: TextureId, dest: Rect, uv: Rect) {
        let (lens, sample) = self.region(at, dest.intersect(ui.clip_rect()));
        let source = emath::RectTransform::from_to(dest, uv).transform_rect(sample);
        let painter = ui.painter();
        painter.image(id, lens, source, Color32::WHITE);
        painter.rect_stroke(lens, 2, (4., INK), StrokeKind::Outside);
        painter.rect_stroke(lens, 2, (2., GOLD), StrokeKind::Outside);
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnifier_keeps_the_target_aligned_at_the_corners() {
        let lens = Lens::default();
        let bounds = Rect::from_min_size(pos2(100., 50.), vec2(420., 140.));
        for at in [bounds.min, bounds.max, bounds.center(), pos2(120., 180.)] {
            let (area, sample) = lens.region(at, bounds);
            assert!(bounds.contains_rect(area) && area.contains_rect(sample));
            assert_eq!(area.size(), sample.size() * lens.zoom);
            let target = emath::RectTransform::from_to(area, sample).transform_pos(at);
            assert!(target.distance(at) < 0.001);
        }
    }

    #[test]
    fn trackpad_resize_and_shift_zoom_count_separate_notches() {
        let mut lens = Lens::default();
        lens.wheel(0.75, false);
        lens.wheel(0.25, true);
        assert_eq!((lens.width, lens.zoom), (320., 2.));
        lens.wheel(0.75, true);
        lens.wheel(0.25, false);
        assert_eq!((lens.width, lens.zoom), (352., 2.25));
    }
}
