use super::*;
pub(super) enum Mark {
    Line(Pos2, Pos2, Color32, f32),
    Dot(Pos2, Color32),
    Label(Pos2, String, Color32),
}
use Mark::*;
fn dashed(out: &mut Vec<Mark>, a: Pos2, b: Pos2, color: Color32, scale: f32) {
    let n = ((a.distance(b) / (9. * scale)).ceil() as usize).clamp(1, 500);
    for i in 0..n {
        out.push(Line(
            a.lerp(b, i as f32 / n as f32),
            a.lerp(b, (i as f32 + 0.55) / n as f32),
            color,
            1.4,
        ));
    }
}
pub(super) fn marks(
    c: &Card,
    r: &Results,
    focus: Option<Metric>,
    pos: impl Fn(Point) -> Pos2,
    scale: f32,
) -> Vec<Mark> {
    let mut out = vec![];
    let all = focus.is_none();
    let angle = all || focus == Some(Metric::Angle);
    let arm = all || focus == Some(Metric::Arm);
    let ratio = all || focus == Some(Metric::Ratio);
    let heel = c.hindfoot();
    let tib = axis(&c.points[0]);
    let weight = if all { 2. } else { 3. };
    for part in [Tibia, Hindfoot] {
        if part == Hindfoot && !angle {
            continue;
        }
        let pts = if part == Tibia { &c.points[0] } else { &heel };
        let color = part.color();
        if let Some([a, b]) = axis(pts) {
            if angle {
                for pair in pts.chunks_exact(2) {
                    out.push(Line(pos(pair[0]), pos(pair[1]), color, 1.));
                    for &pt in pair {
                        out.push(Dot(pos(pt), color));
                    }
                }
            }
            let base = pos(a);
            let axis_end = pos(b);
            let dir = (axis_end - base).normalized();
            if part == Tibia {
                let mut end = axis_end;
                for q in r
                    .projection
                    .filter(|_| arm)
                    .into_iter()
                    .chain(r.crossing.filter(|_| ratio))
                    .chain(axis(&heel).filter(|_| angle).map(|p| p[1]))
                {
                    let d = (pos(q) - base).dot(dir);
                    if d > base.distance(end) {
                        end = base + dir * d;
                    }
                }
                out.push(Line(base, end + dir * 10. * scale, color, weight));
                if let Some(lat) = c.lateral() {
                    let side = if lat > 0. { pts[0] } else { pts[1] };
                    out.push(Label(
                        pos(side) + Vec2::new(0., -12.) * scale,
                        format!("{}  M", c.side.label()),
                        color,
                    ));
                }
            } else {
                out.push(Line(
                    base,
                    axis_end + dir * (0.35 * base.distance(axis_end)),
                    color,
                    weight,
                ));
                if let (Some([t1, t2]), Some(deg)) = (tib, r.angle_deg) {
                    let reference = (pos(t2) - pos(t1)).normalized();
                    let radius = (base.distance(axis_end) * 0.78).clamp(25. * scale, 110. * scale);
                    {
                        dashed(
                            &mut out,
                            base,
                            base + reference * (radius + 14. * scale),
                            MINT,
                            scale,
                        );
                        let delta =
                            (reference.x * dir.y - reference.y * dir.x).atan2(reference.dot(dir));
                        let mut prev = base + reference * radius;
                        for n in 1..=30 {
                            let q = base
                                + Vec2::angled(reference.angle() + delta * n as f32 / 30.) * radius;
                            out.push(Line(prev, q, Color32::WHITE, if all { 2.5 } else { 4. }));
                            prev = q;
                        }
                    }
                    out.push(Label(
                        base + Vec2::new(14., -10.) * scale,
                        format!("HAA  {deg:+.2}°"),
                        GOLD,
                    ));
                }
            }
            for q in [a, b] {
                out.push(Dot(pos(q), Color32::WHITE));
            }
        }
    }
    if ratio {
        if let Some([a, b]) = c.width() {
            let (mut a, mut b) = (pos(a), pos(b));
            if c.lateral() == Some(-1.) {
                std::mem::swap(&mut a, &mut b);
            }
            let col = Width.color();
            out.push(Line(a, b, col, weight));
            if let (Some(q), Some(value)) = (r.crossing, r.ratio) {
                let q = pos(q);
                out.push(Line(a, q, Color32::WHITE, weight + 0.5));
                if !all {
                    let normal = (pos([0., 1.]) - pos([0., 0.])).normalized();
                    for (end, dy, caption, color) in
                        [(b, 26., "b", col), (q, -25., "a", Color32::WHITE)]
                    {
                        let off = normal * dy * scale;
                        for pt in [a, end] {
                            out.push(Line(pt, pt + off * 1.12, color, 1.2));
                        }
                        out.push(Line(a + off, end + off, color, 1.7));
                        out.push(Label(a.lerp(end, 0.5) + off, caption.into(), color));
                    }
                }
                out.push(Dot(q, Color32::WHITE));
                out.push(Label(
                    b + Vec2::new(12., -6.) * scale,
                    format!("HAR  {value:.3}"),
                    col,
                ));
            }
            out.push(Dot(a, col));
            out.push(Dot(b, col));
        }
    }
    if arm {
        if let Some(&bottom) = c.points[2].first() {
            let at = pos(bottom);
            if let Some(q) = r.projection {
                let q = pos(q);
                out.push(Line(q, at, PINK, weight + 0.8));
                if !all && q.distance(at) > 6. * scale {
                    let [a, b] = tib.unwrap();
                    let d = scale * 9_f32.min(q.distance(at) / scale * 0.5);
                    let u = (at - q).normalized() * d;
                    let v = (pos(a) - pos(b)).normalized() * d;
                    out.push(Line(q + u, q + u + v, Color32::WHITE, 1.5));
                    out.push(Line(q + v, q + u + v, Color32::WHITE, 1.5));
                }
                out.push(Dot(q, PINK));
                if let Some(mm) = r.moment_mm {
                    out.push(Label(
                        at + Vec2::new(10., 26.) * scale,
                        format!("HMA  {mm:+.2} mm"),
                        PINK,
                    ));
                }
            }
            out.push(Dot(at, PINK));
        }
    }
    out
}

pub(super) fn draw(p: &egui::Painter, marks: Vec<Mark>) {
    let ink = Color32::from_black_alpha(215);
    for m in &marks {
        match *m {
            Line(a, b, col, w) => {
                p.line_segment([a, b], Stroke::new(w + 1.8, ink));
                p.line_segment([a, b], Stroke::new(w, col));
            }
            Dot(pt, col) => {
                p.circle(pt, 3.7, col, Stroke::new(1.3_f32, ink));
            }
            _ => {}
        }
    }
    for m in marks {
        if let Label(pt, s, col) = m {
            let galley = p.layout_no_wrap(s, FontId::proportional(13.), col);
            let r = Rect::from_min_size(pt - galley.size() * Vec2::new(0., 1.), galley.size());
            let clip = p.clip_rect().shrink(6.);
            let at = Pos2::new(
                r.min.x.max(clip.left()).min(clip.right() - r.width()),
                r.min.y.max(clip.top()).min(clip.bottom() - r.height()),
            );
            p.rect_filled(
                Rect::from_min_size(at, galley.size()).expand2(Vec2::new(4., 2.)),
                3.,
                ink,
            );
            p.galley(at, galley, col);
        }
    }
}
// Magnify the distal part of the two rays, preserving the measured angle.
// Cropping the apex of a narrow wedge avoids exaggerating the angle.
pub(super) fn angle_detail(p: &egui::Painter, c: &Card, r: &Results, pos: impl Fn(Point) -> Pos2) {
    let (Some([a, b]), Some([x, y]), Some(deg)) =
        (axis(&c.points[0]), axis(&c.hindfoot()), r.angle_deg)
    else {
        return;
    };
    let clip = p.clip_rect();
    if clip.width() < 285. || clip.height() < 205. {
        return;
    }
    let origin = pos(x);
    let u = (pos(b) - pos(a)).normalized();
    let v = (pos(y) - origin).normalized();
    let delta = (u.x * v.y - u.y * v.x).atan2(u.dot(v));
    let size = Vec2::new(202., 164.);
    let left = if origin.x > clip.center().x {
        clip.left() + 14.
    } else {
        clip.right() - size.x - 14.
    };
    let rect = Rect::from_min_size(Pos2::new(left, clip.bottom() - size.y - 40.), size);
    p.rect(
        rect,
        9.,
        Color32::from_rgb(15, 23, 34),
        Stroke::new(1_f32, GOLD),
    );
    p.text(
        rect.min + Vec2::new(13., 11.),
        Align2::LEFT_TOP,
        format!("HAA    {deg:+.2}°"),
        FontId::proportional(18.),
        GOLD,
    );
    let region = Rect::from_min_max(
        rect.min + Vec2::new(10., 39.),
        rect.max - Vec2::new(10., 27.),
    );
    let pen = p.with_clip_rect(region);
    let mid = (u + v).normalized();
    let radius = (35. / (0.5 * delta.abs()).sin().max(0.01)).clamp(46., 1400.);
    let center = region.center() - mid * (radius - 24.);
    let mut fan = vec![center];
    for i in 0..=64 {
        fan.push(center + Vec2::angled(u.angle() + delta * i as f32 / 64.) * radius);
    }
    let arc = fan[1..].to_vec();
    pen.add(egui::Shape::convex_polygon(
        fan,
        Color32::from_rgba_unmultiplied(255, 210, 48, 48),
        Stroke::NONE,
    ));
    for (dir, col) in [(u, MINT), (v, GOLD)] {
        pen.line_segment(
            [center, center + dir * (radius + 70.)],
            Stroke::new(2.5_f32, col),
        );
    }
    pen.add(egui::Shape::line(arc, Stroke::new(3.5_f32, Color32::WHITE)));
    for (dir, col) in [(u, MINT), (v, GOLD)] {
        pen.circle_filled(center + dir * radius, 4., col);
    }
    p.text(
        rect.left_bottom() + Vec2::new(12., -8.),
        Align2::LEFT_BOTTOM,
        "Tibia",
        FontId::proportional(12.),
        MINT,
    );
    p.text(
        rect.right_bottom() - Vec2::new(12., 8.),
        Align2::RIGHT_BOTTOM,
        "Hindfoot",
        FontId::proportional(12.),
        GOLD,
    );
}
