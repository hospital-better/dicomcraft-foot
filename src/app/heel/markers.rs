use super::*;

#[derive(Default)]
pub(in crate::app) struct Editor {
    drag: Option<(Part, usize, Point)>,
    pub(super) missing: Vec<Part>,
    undo: Vec<(Card, Vec<Part>)>,
}
impl Editor {
    fn snapshot(&mut self, card: &Card) {
        if self.undo.len() >= 60 {
            self.undo.remove(0);
        }
        self.undo.push((card.clone(), self.missing.clone()));
    }
    fn remove(&mut self, c: &mut Card, part: Part, index: usize) {
        self.snapshot(c);
        c.points[part as usize].remove(index);
        if part == Width && c.points[3].is_empty() {
            c.replace_lower = false;
        }
        self.missing.push(part);
    }
    fn place(&mut self, c: &mut Card, part: Part, index: Option<usize>, point: Point) -> bool {
        let mut pts = c.points[part as usize].clone();
        if let Some(i) = index {
            pts[i] = point;
        } else {
            pts.push(point);
        }
        if pts.len() == part.count() {
            let Some(sorted) = ordered(part, pts) else {
                return false;
            };
            // Moving a marker through another pair must not silently swap upper and lower roles.
            if index.is_some_and(|i| sorted[i] != point) {
                return false;
            }
            pts = sorted;
        }
        if c.replace_lower {
            let h = if part == Hindfoot { &pts } else { &c.points[1] };
            let w = if part == Width { &pts } else { &c.points[3] };
            if h.len() == 4 && w.len() == 2 && !valid_lower(h, w) {
                return false;
            }
        }
        self.snapshot(c);
        c.points[part as usize] = pts;
        if index.is_none() {
            self.missing.pop();
        }
        true
    }
    pub(super) fn draw(&self, c: &Card, p: &egui::Painter, pos: &impl Fn(Point) -> Pos2) {
        for part in PARTS {
            for (index, &q) in c.points[part as usize].iter().enumerate() {
                if !visible(c, part, index) {
                    continue;
                }
                let drag = self.drag.filter(|(s, i, _)| *s == part && index == *i);
                let pt = pos(drag.map_or(q, |d| d.2));
                if drag.is_some() {
                    p.line_segment([pos(q), pt], Stroke::new(1.5_f32, Color32::WHITE));
                }
                p.circle(
                    pt,
                    if drag.is_some() { 8. } else { 5.5 },
                    part.color(),
                    Stroke::new(2_f32, Color32::BLACK),
                );
                p.circle_stroke(pt, 7., Stroke::new(1_f32, Color32::WHITE));
            }
        }
    }
}
fn visible(c: &Card, part: Part, i: usize) -> bool {
    !(c.replace_lower && part == Hindfoot && i >= 2)
}
impl ViewerApp {
    pub(in crate::app) fn undo_heel_marker(&mut self) {
        let Some((key, n)) = &self.heel.focus else {
            return;
        };
        if let Some(c) = self.heel.cards.get_mut(key).and_then(|cs| cs.get_mut(*n)) {
            let edit = &mut self.heel.editor;
            edit.drag = None;
            if let Some((old, missing)) = edit.undo.pop() {
                let memo = std::mem::take(&mut c.memo);
                *c = old;
                c.memo = memo;
                edit.missing = missing;
                self.heel.notice.clear();
            }
        }
    }
    pub(in crate::app) fn edit_heel_marker(
        &mut self,
        k: &AKey,
        resp: &egui::Response,
        rect: Rect,
        dims: (u32, u32),
        pointer: Option<Pos2>,
    ) {
        let Some(i) = self.heel.selected(k) else {
            return;
        };
        let Some(c) = self.heel.cards.get(k).and_then(|cs| cs.get(i)) else {
            return;
        };
        let primary = PointerButton::Primary;
        let basis = c.basis;
        let start = if resp.drag_started_by(primary) {
            resp.ctx.input(|i| i.pointer.press_origin())
        } else {
            resp.interact_pointer_pos().or(resp.hover_pos())
        };
        let hit = start.and_then(|at| {
            let mut best = 11.;
            let mut hit = None;
            for part in PARTS {
                for (j, &point) in c.points[part as usize].iter().enumerate() {
                    if !visible(c, part, j) {
                        continue;
                    }
                    let screen =
                        self.image_to_screen(self.active, rect, basis.raw(point), dims.0, dims.1);
                    let d = screen.distance(at);
                    if d <= best {
                        best = d;
                        hit = Some((part, j, point));
                    }
                }
            }
            hit
        });
        let inside = pointer
            .filter(|p| p.x >= 0. && p.y >= 0. && p.x < dims.0 as f32 && p.y < dims.1 as f32)
            .map(|p| basis.point(p));
        let edit = &mut self.heel.editor;
        let card = &mut self.heel.cards.get_mut(k).unwrap()[i];
        if resp.hovered() && hit.is_some() {
            resp.ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        if resp.secondary_clicked() {
            if let Some((part, index, _)) = hit {
                edit.remove(card, part, index);
                self.heel.notice.clear();
            }
            return;
        }
        if resp.drag_started_by(primary) {
            edit.drag = hit;
        }
        if let Some(drag) = edit.drag.as_mut() {
            resp.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some(q) = inside {
                drag.2 = q;
            }
        }
        let mut valid = true;
        if resp.drag_stopped_by(primary) {
            if let (Some((part, index, _)), Some(q)) = (edit.drag.take(), inside) {
                valid = edit.place(card, part, Some(index), q);
            }
        } else if resp.clicked_by(primary) && hit.is_none() {
            if let (Some(&part), Some(q)) = (edit.missing.last(), inside) {
                valid = edit.place(card, part, None, q);
            }
        } else {
            return;
        }
        self.heel.notice = if valid {
            String::new()
        } else {
            tr!(
                "점의 순서가 바뀌거나 폭이 0입니다. 원래 위치를 유지했습니다.",
                "Invalid marker order or zero width. Original retained."
            )
            .into()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_preserves_dependent_results_and_rejects_swaps() {
        let mut c = super::super::tests::sample();
        let mut e = Editor::default();
        let scale = Some((1., 1.));
        let r = c.results(scale);
        assert!(!e.place(&mut c, Tibia, Some(0), [35., 1.]));
        assert!(e.place(&mut c, Bottom, Some(0), [27., 40.]));
        assert_eq!(c.results(scale).moment_mm, Some(7.));
        e.remove(&mut c, Bottom, 0);
        let edited = c.results(scale);
        assert_eq!(edited.angle_deg, r.angle_deg);
        assert_eq!(edited.ratio, r.ratio);
        assert!(edited.moment_mm.is_none());
        assert!(e.place(&mut c, Bottom, None, [25., 40.]));
        assert!(e.missing.is_empty());
        e.remove(&mut c, Tibia, 0);
        let partial = c.results(scale);
        assert!(
            partial.angle_deg.is_none() && partial.moment_mm.is_none() && partial.ratio.is_none()
        );
        assert!(e.place(&mut c, Tibia, None, [10., 1.]));
        assert_eq!(c.results(scale).angle_deg, r.angle_deg);
    }
    #[test]
    fn width_override_can_revert_without_losing_lower_pair() {
        let mut c = super::super::tests::sample();
        let mut e = Editor::default();
        let a = c.results(None).angle_deg;
        c.points[3] = vec![[10., 32.], [40., 32.]];
        assert_eq!(c.results(None).angle_deg, a);
        c.replace_lower = true;
        assert_ne!(c.results(None).angle_deg, a);
        e.remove(&mut c, Width, 1);
        assert!(c.results(None).angle_deg.is_none());
        assert!(c.results(None).ratio.is_none());
        e.remove(&mut c, Width, 0);
        assert_eq!(c.results(None).angle_deg, a);
    }
}
