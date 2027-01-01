use super::*;

const MAX_UNDO: usize = 64;
const MIN_PANEL: u32 = 8;
const HANDLE_SIZE: f32 = 8.;
const EDGE_TOL: f32 = 10.;
const EDGE_LEFT: u8 = 1;
const EDGE_TOP: u8 = 2;
const EDGE_RIGHT: u8 = 4;
const EDGE_BOTTOM: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
enum DragState {
    Resize { mask: u8 },
    Draw { start: Pos2, current: Pos2 },
}

pub(super) struct Editor {
    panels: Vec<detect::Rect>,
    selected: usize,
    split_axis: Option<usize>,
    add_mode: bool,
    drag: Option<DragState>,
    undo: Vec<(Vec<detect::Rect>, usize)>,
    redo: Vec<(Vec<detect::Rect>, usize)>,
    error: Option<String>,
}

fn normalize_rect([l, t, r, b]: detect::Rect) -> detect::Rect {
    [l.min(r), t.min(b), l.max(r), t.max(b)]
}

fn clamped_norm_rect(start: Pos2, end: Pos2, width: u32, height: u32) -> detect::Rect {
    let x0 = start.x.round().clamp(0., width as f32) as u32;
    let y0 = start.y.round().clamp(0., height as f32) as u32;
    let x1 = end.x.round().clamp(0., width as f32) as u32;
    let y1 = end.y.round().clamp(0., height as f32) as u32;
    normalize_rect([x0, y0, x1, y1])
}

fn hit_mask(bounds: Rect, point: Pos2, tol: f32) -> u8 {
    if !bounds.expand(tol).contains(point) {
        return 0;
    }
    let dl = (point.x - bounds.min.x).abs();
    let dr = (point.x - bounds.max.x).abs();
    let dt = (point.y - bounds.min.y).abs();
    let db = (point.y - bounds.max.y).abs();
    let mut mask = 0;
    if dl <= tol && dl <= dr {
        mask |= EDGE_LEFT;
    } else if dr <= tol {
        mask |= EDGE_RIGHT;
    }
    if dt <= tol && dt <= db {
        mask |= EDGE_TOP;
    } else if db <= tol {
        mask |= EDGE_BOTTOM;
    }
    mask
}

fn resize_cursor(mask: u8) -> CursorIcon {
    match mask {
        m if m == (EDGE_LEFT | EDGE_TOP) || m == (EDGE_RIGHT | EDGE_BOTTOM) => {
            CursorIcon::ResizeNwSe
        }
        m if m == (EDGE_RIGHT | EDGE_TOP) || m == (EDGE_LEFT | EDGE_BOTTOM) => {
            CursorIcon::ResizeNeSw
        }
        m if m & (EDGE_LEFT | EDGE_RIGHT) != 0 => CursorIcon::ResizeHorizontal,
        _ => CursorIcon::ResizeVertical,
    }
}

impl Editor {
    fn push_undo(&mut self) {
        self.undo.push((self.panels.clone(), self.selected));
        if self.undo.len() > MAX_UNDO {
            let excess = self.undo.len() - MAX_UNDO;
            self.undo.drain(..excess);
        }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some((panels, selected)) = self.undo.pop() {
            let current = (std::mem::replace(&mut self.panels, panels), self.selected);
            self.redo.push(current);
            self.selected = selected.min(self.panels.len().saturating_sub(1));
            self.split_axis = None;
            self.add_mode = false;
            self.drag = None;
        }
    }

    fn redo(&mut self) {
        if let Some((panels, selected)) = self.redo.pop() {
            let current = (std::mem::replace(&mut self.panels, panels), self.selected);
            self.undo.push(current);
            self.selected = selected.min(self.panels.len().saturating_sub(1));
            self.split_axis = None;
            self.add_mode = false;
            self.drag = None;
        }
    }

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
        self.push_undo();
        other[axis] = at;
        self.panels[i][axis + 2] = at;
        self.panels
            .insert(if rtl && axis == 0 { i } else { i + 1 }, other);
        self.split_axis = None;
    }

    fn merge(&mut self) {
        if self.selected + 1 >= self.panels.len() {
            return;
        }
        self.push_undo();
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
        if i == self.selected {
            return;
        }
        self.push_undo();
        self.panels.swap(self.selected, i);
        self.selected = i;
    }

    fn delete(&mut self) {
        if self.panels.len() <= 1 {
            return;
        }
        self.push_undo();
        self.panels.remove(self.selected);
        self.selected = self.selected.min(self.panels.len() - 1);
        self.split_axis = None;
        self.add_mode = false;
        self.drag = None;
    }

    fn add_panel(&mut self, rect: detect::Rect) {
        let [l, t, r, b] = normalize_rect(rect);
        if r - l < MIN_PANEL || b - t < MIN_PANEL {
            return;
        }
        self.push_undo();
        let at = (self.selected + 1).min(self.panels.len());
        self.panels.insert(at, [l, t, r, b]);
        self.selected = at;
        self.add_mode = false;
        self.drag = None;
    }

    fn resize_selected(&mut self, mask: u8, pixel: Pos2, width: u32, height: u32) {
        let Some(panel) = self.panels.get_mut(self.selected) else {
            return;
        };
        let [mut l, mut t, mut r, mut b] = *panel;
        let px = pixel.x.round().clamp(0., width as f32) as u32;
        let py = pixel.y.round().clamp(0., height as f32) as u32;
        if mask & EDGE_LEFT != 0 {
            l = px.min(r.saturating_sub(MIN_PANEL));
        }
        if mask & EDGE_RIGHT != 0 {
            r = px.max(l.saturating_add(MIN_PANEL).min(width));
        }
        if mask & EDGE_TOP != 0 {
            t = py.min(b.saturating_sub(MIN_PANEL));
        }
        if mask & EDGE_BOTTOM != 0 {
            b = py.max(t.saturating_add(MIN_PANEL).min(height));
        }
        *panel = [l, t, r, b];
    }

    fn preview(&mut self, ui: &mut Ui, texture: &TextureHandle, rtl: bool) {
        let size = texture.size_vec2();
        let [width, height] = texture.size().map(|n| n as u32);
        let view = ui.max_rect().shrink(18.);
        let dest = Rect::from_center_size(view.center(), size * (view.size() / size).min_elem());
        let map = emath::RectTransform::from_to(Rect::from_min_size(Pos2::ZERO, size), dest);
        let inv = map.inverse();
        let response = ui.interact(dest, ui.id().with("page"), Sense::click_and_drag());
        let paint = ui.painter();
        paint.image(
            texture.id(),
            dest,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );

        let selected_bounds = self
            .panels
            .get(self.selected)
            .map(|&p| map.transform_rect(rect(p)));
        let hover_mask = if self.split_axis.is_none() && !self.add_mode {
            response
                .hover_pos()
                .zip(selected_bounds)
                .map(|(point, bounds)| hit_mask(bounds, point, EDGE_TOL))
                .unwrap_or(0)
        } else {
            0
        };

        let cursor = if self.split_axis.is_some() || self.add_mode {
            CursorIcon::Crosshair
        } else if let Some(DragState::Resize { mask }) = self.drag {
            resize_cursor(mask)
        } else if hover_mask != 0 {
            resize_cursor(hover_mask)
        } else {
            CursorIcon::PointingHand
        };
        if response.hovered() || self.drag.is_some() {
            ui.ctx().set_cursor_icon(cursor);
        }

        if response.drag_started() {
            let origin = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| response.interact_pointer_pos())
                .or_else(|| response.hover_pos());
            if let Some(point) = origin {
                if self.add_mode {
                    let pixel = inv * point;
                    self.drag = Some(DragState::Draw {
                        start: pixel,
                        current: pixel,
                    });
                } else if self.split_axis.is_none()
                    && let Some(bounds) = selected_bounds
                {
                    let mask = hit_mask(bounds, point, EDGE_TOL);
                    if mask != 0 {
                        self.push_undo();
                        self.drag = Some(DragState::Resize { mask });
                    }
                }
            }
        }

        if response.dragged()
            && let Some(point) = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.latest_pos()))
        {
            let pixel = inv * point;
            match self.drag {
                Some(DragState::Resize { mask }) => {
                    self.resize_selected(mask, pixel, width, height);
                }
                Some(DragState::Draw {
                    ref mut current, ..
                }) => {
                    *current = pixel;
                }
                None => {}
            }
        }

        if response.drag_stopped() {
            let final_pixel = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.latest_pos()))
                .map(|point| inv * point);
            if let Some(DragState::Draw { start, current }) = self.drag.take() {
                let end = final_pixel.unwrap_or(current);
                let r = clamped_norm_rect(start, end, width, height);
                self.add_panel(r);
            }
        } else if self.drag.is_some() && !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }

        if let Some(point) = response.hover_pos() {
            let pixel = inv * point;
            if let Some(axis) = self.split_axis {
                if let Some(bounds) = selected_bounds
                    && bounds.contains(point)
                {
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
            } else if !self.add_mode && response.clicked() {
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

        if self.split_axis.is_none()
            && !self.add_mode
            && let Some(&panel) = self.panels.get(self.selected)
        {
            let bounds = map.transform_rect(rect(panel));
            for corner in [
                bounds.left_top(),
                bounds.right_top(),
                bounds.right_bottom(),
                bounds.left_bottom(),
            ] {
                let handle = Rect::from_center_size(corner, Vec2::splat(HANDLE_SIZE));
                paint.rect_filled(handle, 0, GOLD);
                paint.rect_stroke(handle, 0, (1.5, INK), StrokeKind::Outside);
            }
        }

        if let Some(DragState::Draw { start, current }) = self.drag {
            let preview =
                map.transform_rect(rect(clamped_norm_rect(start, current, width, height)));
            paint.rect_filled(preview, 0, GOLD.gamma_multiply(0.18));
            paint.rect_stroke(preview, 0, (4., INK), StrokeKind::Inside);
            paint.rect_stroke(preview, 0, (2., GOLD), StrokeKind::Inside);
        }
    }
}

impl Reader {
    pub(super) fn begin_edit(&mut self) {
        if self.current.panels.is_empty()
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
            add_mode: false,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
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
        let (do_undo, do_redo, do_delete) = ui.input(|i| {
            let mut undo = false;
            let mut redo = false;
            let mut delete = false;
            for event in &i.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    let cmd = modifiers.command || modifiers.ctrl;
                    if cmd && !modifiers.alt {
                        if (*key == Key::Z && modifiers.shift)
                            || (*key == Key::Y && !modifiers.shift)
                        {
                            redo = true;
                        } else if *key == Key::Z && !modifiers.shift {
                            undo = true;
                        }
                    } else if !cmd && !modifiers.alt && matches!(key, Key::Delete | Key::Backspace)
                    {
                        delete = true;
                    }
                }
            }
            (undo, redo, delete)
        });
        if do_redo {
            draft.redo();
        } else if do_undo {
            draft.undo();
        } else if do_delete && draft.panels.len() > 1 {
            draft.delete();
        }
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
                            if draft.split_axis.is_some() {
                                draft.add_mode = false;
                                draft.drag = None;
                            }
                        }
                    }
                    if mode(ui, "Add panel", draft.add_mode) {
                        draft.add_mode = !draft.add_mode;
                        if draft.add_mode {
                            draft.split_axis = None;
                            draft.drag = None;
                        }
                    }
                    let can_delete = draft.panels.len() > 1;
                    if ui
                        .add_enabled(can_delete, Button::new("Delete panel"))
                        .clicked()
                    {
                        draft.delete();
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
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!draft.undo.is_empty(), Button::new("Undo"))
                            .clicked()
                        {
                            draft.undo();
                        }
                        if ui
                            .add_enabled(!draft.redo.is_empty(), Button::new("Redo"))
                            .clicked()
                        {
                            draft.redo();
                        }
                    });
                    ui.label(
                        RichText::new(if draft.add_mode {
                            "Drag on the page to draw a new panel."
                        } else if draft.split_axis.is_some() {
                            "Click inside the gold panel to place the cut."
                        } else {
                            "Drag handles to resize. Click a panel to select it."
                        })
                        .color(MUTED),
                    );
                    if ui.button("Reset to automatic").clicked() {
                        if draft.panels != *automatic || draft.selected != 0 {
                            draft.push_undo();
                        }
                        draft.panels.clone_from(automatic);
                        draft.selected = 0;
                        draft.split_axis = None;
                        draft.add_mode = false;
                        draft.drag = None;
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

    fn editor(panels: Vec<detect::Rect>, selected: usize) -> Editor {
        Editor {
            panels,
            selected,
            split_axis: None,
            add_mode: false,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            error: None,
        }
    }

    #[test]
    fn split_merge_and_reorder_with_rtl() {
        let mut draft = editor(vec![[0, 0, 100, 80]], 0);
        draft.split(0, 0, true);
        draft.split(0, 100, true);
        assert_eq!(draft.panels.len(), 1);
        assert!(draft.undo.is_empty());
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

    #[test]
    fn resize_clamps_to_page_and_min_size() {
        let mut draft = editor(vec![[20, 20, 100, 80]], 0);
        draft.resize_selected(EDGE_LEFT | EDGE_TOP, pos2(-50., -30.), 200, 160);
        assert_eq!(draft.panels[0], [0, 0, 100, 80]);
        draft.resize_selected(EDGE_RIGHT | EDGE_BOTTOM, pos2(300., 250.), 200, 160);
        assert_eq!(draft.panels[0], [0, 0, 200, 160]);
        // Collapse from left/top stops at MIN_PANEL (8)
        draft.resize_selected(EDGE_LEFT | EDGE_TOP, pos2(250., 250.), 200, 160);
        assert_eq!(draft.panels[0], [192, 152, 200, 160]);
        // Collapse from right/bottom stops at MIN_PANEL (8)
        draft.resize_selected(EDGE_LEFT | EDGE_TOP, pos2(50., 40.), 200, 160);
        draft.resize_selected(EDGE_RIGHT | EDGE_BOTTOM, pos2(0., 0.), 200, 160);
        assert_eq!(draft.panels[0], [50, 40, 58, 48]);

        // Hit-testing corners & edges
        let bounds = Rect::from_min_max(pos2(100., 100.), pos2(200., 200.));
        assert_eq!(
            hit_mask(bounds, pos2(102., 102.), 10.),
            EDGE_LEFT | EDGE_TOP
        );
        assert_eq!(
            hit_mask(bounds, pos2(198., 102.), 10.),
            EDGE_RIGHT | EDGE_TOP
        );
        assert_eq!(hit_mask(bounds, pos2(150., 104.), 10.), EDGE_TOP);
        assert_eq!(hit_mask(bounds, pos2(150., 150.), 10.), 0);
        assert_eq!(resize_cursor(EDGE_LEFT | EDGE_TOP), CursorIcon::ResizeNwSe);
        assert_eq!(resize_cursor(EDGE_RIGHT | EDGE_TOP), CursorIcon::ResizeNeSw);
        assert_eq!(resize_cursor(EDGE_LEFT), CursorIcon::ResizeHorizontal);
        assert_eq!(resize_cursor(EDGE_BOTTOM), CursorIcon::ResizeVertical);
    }

    #[test]
    fn add_panel_normalizes_and_validates() {
        let mut draft = editor(vec![[0, 0, 100, 100]], 0);
        draft.add_mode = true;
        // Too small — rejected, stays in add_mode, no undo entry
        draft.add_panel([10, 10, 17, 30]);
        draft.add_panel([10, 10, 30, 17]);
        assert_eq!(draft.panels.len(), 1);
        assert!(draft.add_mode);
        assert!(draft.undo.is_empty());

        // Reversed coordinates — normalized, inserted after selected, selected, exits add_mode
        draft.add_panel([80, 60, 20, 10]);
        assert_eq!(draft.panels, [[0, 0, 100, 100], [20, 10, 80, 60]]);
        assert_eq!(draft.selected, 1);
        assert!(!draft.add_mode);
        assert_eq!(draft.undo.len(), 1);

        // Clamped normalized helper for drag-draw
        assert_eq!(
            clamped_norm_rect(pos2(120., -5.), pos2(40., 90.), 100, 80),
            [40, 0, 100, 80]
        );
    }

    #[test]
    fn delete_keeps_at_least_one_and_clamps_selection() {
        let mut draft = editor(vec![[0, 0, 40, 40], [40, 0, 80, 40], [80, 0, 120, 40]], 2);
        draft.split_axis = Some(0);
        draft.add_mode = true;
        draft.delete();
        assert_eq!(draft.panels.len(), 2);
        assert_eq!(draft.selected, 1);
        assert_eq!(draft.split_axis, None);
        assert!(!draft.add_mode);

        draft.delete();
        assert_eq!(draft.panels, [[0, 0, 40, 40]]);
        assert_eq!(draft.selected, 0);
        let undo_len = draft.undo.len();

        // Deleting last remaining panel is a no-op
        draft.delete();
        assert_eq!(draft.panels, [[0, 0, 40, 40]]);
        assert_eq!(draft.undo.len(), undo_len);
    }

    #[test]
    fn undo_redo_roundtrip_and_cap() {
        let mut draft = editor(vec![[0, 0, 100, 100]], 0);
        draft.add_panel([10, 10, 40, 40]);
        assert_eq!(draft.panels.len(), 2);
        draft.split_axis = Some(1);
        draft.add_mode = true;
        draft.drag = Some(DragState::Resize { mask: EDGE_RIGHT });

        draft.undo();
        assert_eq!(draft.panels, [[0, 0, 100, 100]]);
        assert_eq!(draft.selected, 0);
        assert_eq!(draft.split_axis, None);
        assert!(!draft.add_mode);
        assert_eq!(draft.drag, None);
        assert_eq!(draft.redo.len(), 1);

        draft.redo();
        assert_eq!(draft.panels, [[0, 0, 100, 100], [10, 10, 40, 40]]);
        assert_eq!(draft.selected, 1);
        assert!(draft.redo.is_empty());

        // New edit clears redo stack
        draft.undo();
        assert_eq!(draft.redo.len(), 1);
        draft.move_by(0); // no-op should not clear redo
        assert_eq!(draft.redo.len(), 1);
        draft.add_panel([20, 20, 60, 60]);
        assert!(draft.redo.is_empty());

        // Cap at MAX_UNDO (64), dropping oldest entries
        for step in 0..70u32 {
            draft.panels[0] = [step, 0, step + 50, 50];
            draft.push_undo();
        }
        assert_eq!(draft.undo.len(), MAX_UNDO);
        assert_eq!(draft.undo[0].0[0][0], 6);
        assert_eq!(draft.undo.last().unwrap().0[0][0], 69);
    }
}
