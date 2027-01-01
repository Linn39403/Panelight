use crate::{GOLD, INK};
use eframe::egui::*;

pub struct Lens {
    pub enabled: bool,
    pub zoom: f32,
    diameter: f32,
    pending: [f32; 2],
}

impl Default for Lens {
    fn default() -> Self {
        Self {
            enabled: false,
            zoom: 2.,
            diameter: 320.,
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
            self.diameter = (self.diameter + steps * 32.).clamp(128., 768.);
        }
    }

    pub fn button(&self, ui: &mut Ui) -> bool {
        let response = ui
            .add(Button::new("Lens").selected(self.enabled).corner_radius(6))
            .on_hover_text("Magnifier · Z or middle-click\nWheel to resize · Shift + wheel to zoom\n/ to reset · Esc to close");
        response.clicked()
    }

    fn mesh(&self, at: Pos2, radius: f32, id: TextureId, dest: Rect, uv: Rect) -> Mesh {
        let to_uv = emath::RectTransform::from_to(dest, uv);
        let mut circle = epaint::tessellator::Path::default();
        circle.add_circle(at, radius);
        let mut mesh = Mesh::with_texture(id);
        circle.fill_with_uv(
            0.,
            Color32::WHITE,
            id,
            |p| to_uv.transform_pos(at + (p - at) / self.zoom),
            &mut mesh,
        );
        mesh
    }

    fn magnified_rect(&self, at: Pos2, dest: Rect) -> Rect {
        Rect::from_min_max(
            at + (dest.min - at) * self.zoom,
            at + (dest.max - at) * self.zoom,
        )
    }

    pub fn paint(
        &self,
        ui: &Ui,
        at: Pos2,
        id: TextureId,
        dest: Rect,
        uv: Rect,
        background: Color32,
    ) {
        let painter = ui.painter();
        let radius = self.diameter.min(ui.clip_rect().size().min_elem()) * 0.5;
        let magnified = self.magnified_rect(at, dest);
        // Fill behind the rim so areas past the magnified panel edge match the reading background.
        painter.circle_filled(at, radius, background);
        // Clip to the magnified bounds, not unmagnified `dest`, so edge text stays visible with no UV bleed.
        painter
            .with_clip_rect(magnified.intersect(ui.clip_rect()))
            .add(self.mesh(at, radius, id, dest, uv));
        painter.circle_stroke(at, radius, (5., INK));
        painter.circle_stroke(at, radius, (2., GOLD));
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circular_lens_scales_around_the_pointer_in_panel_coordinates() {
        let lens = Lens::default();
        let dest = Rect::from_min_size(pos2(100., 50.), vec2(420., 140.));
        let uv = Rect::from_min_max(pos2(0.2, 0.3), pos2(0.7, 0.9));
        let to_screen = emath::RectTransform::from_to(uv, dest);
        for at in [dest.min, dest.center(), dest.max] {
            let mesh = lens.mesh(at, 160., TextureId::User(42), dest, uv);
            assert!(!mesh.is_empty() && mesh.is_valid());
            for vertex in mesh.vertices {
                let offset = vertex.pos - at;
                assert!((offset.length() - 160.).abs() < 0.01);
                assert!(
                    to_screen
                        .transform_pos(vertex.uv)
                        .distance(at + offset / 2.)
                        < 0.001
                );
            }
        }
    }

    #[test]
    fn magnified_clip_rect_extends_past_dest_and_maps_edges_to_uv_bounds() {
        let lens = Lens::default();
        let dest = Rect::from_min_size(pos2(100., 50.), vec2(420., 140.));
        let uv = Rect::from_min_max(pos2(0.2, 0.3), pos2(0.7, 0.9));
        let to_uv = emath::RectTransform::from_to(dest, uv);

        // Pointer near the top-left corner of `dest`.
        let at = pos2(110., 60.);
        let magnified = lens.magnified_rect(at, dest);
        assert!(magnified.min.x < dest.min.x);
        assert!(magnified.min.y < dest.min.y);
        assert!(magnified.max.x > dest.max.x);
        assert!(magnified.max.y > dest.max.y);

        let uv_min = to_uv.transform_pos(at + (magnified.min - at) / lens.zoom);
        let uv_max = to_uv.transform_pos(at + (magnified.max - at) / lens.zoom);
        assert!(uv_min.distance(uv.min) < 0.001);
        assert!(uv_max.distance(uv.max) < 0.001);
    }

    #[test]
    fn trackpad_resize_and_shift_zoom_count_separate_notches() {
        let mut lens = Lens::default();
        lens.wheel(0.75, false);
        lens.wheel(0.25, true);
        assert_eq!((lens.diameter, lens.zoom), (320., 2.));
        lens.wheel(0.75, true);
        lens.wheel(0.25, false);
        assert_eq!((lens.diameter, lens.zoom), (352., 2.25));
    }
}
