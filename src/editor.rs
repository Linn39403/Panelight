use super::*;

pub(super) struct Editor {
    panels: Vec<detect::Rect>,
    selected: usize,
    split_axis: Option<usize>,
    error: Option<String>,
}

impl Editor {
    fn select_at(&mut self, pixel: Pos2) {
        // A merged panel can enclose another one. Repeat clicks cycle through both.
        let count = self.panels.len();
        if let Some(i) = (1..=count)
            .map(|step| (self.selected + step) % count)
            .find(|&i| rect(self.panels[i]).contains(pixel))
        {
            self.selected = i;
        }
    }

    fn split(&mut self, axis: usize, at: u32, rtl: bool) {
        let i = self.selected;
        let mut other = self.panels[i];
        if at <= other[axis] || at >= other[axis + 2] {
            return;
        }
        other[axis] = at;
        self.panels[i][axis + 2] = at;
        self.panels
            .insert(if rtl && axis == 0 { i } else { i + 1 }, other);
        self.split_axis = None;
    }

    fn merge(&mut self) {
        let [l, t, r, b] = self.panels.remove(self.selected + 1);
        let [x, y, u, v] = self.panels[self.selected];
        self.panels[self.selected] = [l.min(x), t.min(y), r.max(u), b.max(v)];
        self.split_axis = None;
    }

    fn move_by(&mut self, delta: isize) {
        let i = self
            .selected
            .saturating_add_signed(delta)
            .min(self.panels.len() - 1);
        self.panels.swap(self.selected, i);
        self.selected = i;
    }

    fn preview(&mut self, ui: &mut Ui, texture: &TextureHandle, rtl: bool) {
        let size = texture.size_vec2();
        let view = ui.max_rect().shrink(18.);
        let dest = Rect::from_center_size(view.center(), size * (view.size() / size).min_elem());
        let map = emath::RectTransform::from_to(Rect::from_min_size(Pos2::ZERO, size), dest);
        let response = ui
            .interact(dest, ui.id().with("page"), Sense::click())
            .on_hover_cursor(if self.split_axis.is_some() {
                CursorIcon::Crosshair
            } else {
                CursorIcon::PointingHand
            });
        let paint = ui.painter();
        paint.image(
            texture.id(),
            dest,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        if let Some(point) = response.hover_pos() {
            let pixel = map.inverse() * point;
            if let Some(axis) = self.split_axis {
                let bounds = map.transform_rect(rect(self.panels[self.selected]));
                if bounds.contains(point) {
                    let mut line = [bounds.min, bounds.max];
                    for end in &mut line {
                        end[axis] = point[axis];
                    }
                    paint.line_segment(line, (5., INK));
                    paint.line_segment(line, (2., GOLD));
                    if response.clicked() {
                        self.split(axis, pixel[axis].round() as u32, rtl);
                    }
                }
            } else if response.clicked() {
                self.select_at(pixel);
            }
        }
        for (i, &panel) in self.panels.iter().enumerate() {
            let bounds = map.transform_rect(rect(panel));
            let color = if i == self.selected {
                GOLD
            } else {
                Color32::WHITE
            };
            if i == self.selected {
                paint.rect_filled(bounds, 0, GOLD.gamma_multiply(0.14));
            }
            paint.rect_stroke(bounds, 0, (5., INK), StrokeKind::Inside);
            paint.rect_stroke(bounds, 0, (2., color), StrokeKind::Inside);
            let center = bounds.min + vec2(15., 15.);
            paint.circle_filled(center, 12., color);
            paint.text(
                center,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::proportional(14.),
                INK,
            );
        }
    }
}

impl Reader {
    pub(super) fn begin_edit(&mut self) {
        if self.is_whole()
            || self.current.panels.is_empty()
            || self.position().is_none()
            || self.opening.target.is_some()
        {
            return;
        }
        self.peek_at = None;
        self.editor = Some(Editor {
            panels: self.current.panels.clone(),
            selected: self.panel.min(self.current.panels.len() - 1),
            split_axis: None,
            error: None,
        });
    }

    pub(super) fn edit_panels(&mut self, ui: &mut Ui) {
        let mut draft = self.editor.take().unwrap();
        let automatic = self
            .current
            .automatic
            .as_ref()
            .unwrap_or(&self.current.panels);
        let Some(texture) = self.current.texture.as_ref() else {
            return;
        };
        let mut save = false;
        let mut cancel = ui.input(|i| i.key_pressed(Key::Escape));
        Panel::left("edit-controls")
            .exact_size(208.)
            .frame(Frame::NONE.fill(BAR).inner_margin(16))
            .show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Page {} · Panels", self.page + 1))
                            .strong()
                            .size(20.),
                    );
                    ui.label(format!(
                        "Selected {} of {}",
                        draft.selected + 1,
                        draft.panels.len()
                    ));
                    ui.separator();
                    for (axis, label) in ["Split vertically", "Split horizontally"]
                        .into_iter()
                        .enumerate()
                    {
                        let active = draft.split_axis == Some(axis);
                        if mode(ui, label, active) {
                            draft.split_axis = (!active).then_some(axis);
                        }
                    }
                    let next = draft.selected + 1 < draft.panels.len();
                    if ui
                        .add_enabled(next, Button::new("Merge with next"))
                        .clicked()
                    {
                        draft.merge();
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(draft.selected > 0, Button::new("Earlier"))
                            .clicked()
                        {
                            draft.move_by(-1);
                        }
                        if ui.add_enabled(next, Button::new("Later")).clicked() {
                            draft.move_by(1);
                        }
                    });
                    ui.label(
                        RichText::new(if draft.split_axis.is_some() {
                            "Click inside the gold panel to place the cut."
                        } else {
                            "Click a panel to select it. Numbers show reading order."
                        })
                        .color(MUTED),
                    );
                    if ui.button("Reset to automatic").clicked() {
                        draft.panels.clone_from(automatic);
                        draft.selected = 0;
                        draft.split_axis = None;
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        save = mode(ui, "Save", true);
                        cancel |= ui.button("Cancel").clicked();
                    });
                    if let Some(err) = &draft.error {
                        ui.colored_label(GOLD, err);
                    }
                });
            });
        CentralPanel::default()
            .frame(Frame::NONE.fill(INK))
            .show(ui, |ui| draft.preview(ui, texture, self.rtl));
        if cancel {
            return;
        }
        if save && let Some(progress) = &self.progress {
            let layout = (draft.panels != *automatic).then(|| progress::Layout {
                size: texture.size(),
                panels: draft.panels.clone(),
            });
            match progress.set_layout(self.page, layout) {
                Ok(layouts) => {
                    self.layouts = layouts;
                    let page = std::mem::take(&mut self.current);
                    self.display(page);
                    self.select(draft.selected);
                    return;
                }
                Err(e) => draft.error = Some(format!("Could not save panels. {e}")),
            }
        }
        self.editor = Some(draft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_merge_and_reorder_with_rtl() {
        let mut draft = Editor {
            panels: vec![[0, 0, 100, 80]],
            selected: 0,
            split_axis: None,
            error: None,
        };
        draft.split(0, 0, true);
        draft.split(0, 100, true);
        assert_eq!(draft.panels.len(), 1);
        draft.split(0, 40, true);
        assert_eq!(draft.panels, [[40, 0, 100, 80], [0, 0, 40, 80]]);
        draft.split(1, 50, true);
        assert_eq!(draft.panels[1], [40, 50, 100, 80]);
        draft.merge();
        draft.move_by(1);
        assert_eq!(draft.panels[0], [0, 0, 40, 80]);
        draft.selected = 0;
        draft.merge();
        assert_eq!(draft.panels, [[0, 0, 100, 80]]);
        draft.panels.push([20, 20, 40, 40]);
        draft.select_at(pos2(30., 30.));
        assert_eq!(draft.selected, 1);
        draft.select_at(pos2(30., 30.));
        assert_eq!(draft.selected, 0);
    }
}
