use super::*;
use crate::cup::Laterality;
use serde::{Deserialize, Serialize};
mod archive;
mod export;
mod highlight;
pub(in crate::app) use export::Export;
mod insight;
mod markers;
mod panel;
use panel::{Metric, Step};

const MINT: Color32 = Color32::from_rgb(46, 183, 255);
const GOLD: Color32 = Color32::from_rgb(255, 210, 48);
const PINK: Color32 = Color32::from_rgb(255, 103, 88);
type Point = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Tibia,
    Hindfoot,
    Bottom,
    Width,
}
use Part::*;
const PARTS: [Part; 4] = [Tibia, Hindfoot, Bottom, Width];
impl Part {
    fn count(self) -> usize {
        match self {
            Tibia | Hindfoot => 4,
            Bottom => 1,
            Width => 2,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Tibia => tr!("Tibia 4점찍기", "Tibia · 4 points"),
            Hindfoot => tr!("Hindfoot 4점찍기", "Hindfoot · 4 points"),
            Bottom => tr!("발꿈치 가장 아래", "Lowest heel point"),
            Width => tr!("종골 최대폭 2점", "Greatest width · 2"),
        }
    }
    fn color(self) -> Color32 {
        match self {
            Tibia => MINT,
            Hindfoot => GOLD,
            Bottom => PINK,
            Width => Color32::from_rgb(65, 229, 177),
        }
    }
}

// Store landmarks in the upright coordinate system at card creation.
// Translation is immaterial. View changes only affect projection back to the screen.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
struct Basis {
    turn: u8,
    flip_x: bool,
    flip_y: bool,
}
impl Basis {
    fn of(v: &View) -> Self {
        Self {
            turn: v.rotate % 4,
            flip_x: v.flip_h,
            flip_y: v.flip_v,
        }
    }
    fn point(self, p: Pos2) -> Point {
        let (mut x, mut y) = match self.turn {
            1 => (-p.y, p.x),
            2 => (-p.x, -p.y),
            3 => (p.y, -p.x),
            _ => (p.x, p.y),
        };
        if self.flip_x {
            x = -x;
        }
        if self.flip_y {
            y = -y;
        }
        [x, y]
    }
    fn raw(self, [mut x, mut y]: Point) -> Pos2 {
        if self.flip_x {
            x = -x;
        }
        if self.flip_y {
            y = -y;
        }
        match self.turn {
            1 => Pos2::new(y, -x),
            2 => Pos2::new(-x, -y),
            3 => Pos2::new(-y, x),
            _ => Pos2::new(x, y),
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Card {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reviews: Vec<insight::Review>,
    side: Laterality,
    // True if the patient's right points to the right in the original card view.
    right_on_right: Option<bool>,
    basis: Basis,
    memo: String,
    created: String,
    points: [Vec<Point>; 4],
    // Keep the initial lower landmarks so an override can be undone after reopening.
    #[serde(default)]
    replace_lower: bool,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Results {
    angle_deg: Option<f64>,
    moment_mm: Option<f64>,
    ratio: Option<f64>,
    greatest_width: bool,
    #[serde(skip)]
    projection: Option<Point>,
    #[serde(skip)]
    crossing: Option<Point>,
}
fn mid(a: Point, b: Point) -> Point {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
}
fn axis(p: &[Point]) -> Option<[Point; 2]> {
    let [a, b, c, d] = p else { return None };
    let top = mid(*a, *b);
    let low = mid(*c, *d);
    (low[1] - top[1] > 0.001).then_some([top, low])
}
fn ordered(part: Part, mut p: Vec<Point>) -> Option<Vec<Point>> {
    if p.len() != part.count() || p.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1e7) {
        return None;
    }
    if p.len() == 4 {
        p.sort_by(|a, b| a[1].total_cmp(&b[1]));
        if p[2][1] - p[1][1] <= 0.001 {
            return None;
        }
    }
    for pair in p.chunks_exact_mut(2) {
        pair.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if pair[1][0] - pair[0][0] <= 0.001 {
            return None;
        }
    }
    Some(p)
}
impl Card {
    fn lateral(&self) -> Option<f64> {
        let right = self.right_on_right?;
        match self.side {
            Laterality::Unset => None,
            side => Some(if (side == Laterality::Rt) == right {
                1.
            } else {
                -1.
            }),
        }
    }
    fn hindfoot(&self) -> Vec<Point> {
        let mut p = self.points[1].clone();
        if self.replace_lower && self.points[3].len() != 2 {
            return vec![];
        }
        if self.replace_lower && p.len() == 4 && self.points[3].len() == 2 {
            p[2..].copy_from_slice(&self.points[3]);
        }
        p
    }
    fn width(&self) -> Option<[Point; 2]> {
        let pair = if self.points[3].is_empty() {
            self.points[1].get(2..4)?
        } else {
            &self.points[3]
        };
        let [a, b] = pair else { return None };
        let y = mid(*a, *b)[1];
        Some([[a[0], y], [b[0], y]])
    }
    fn results(&self, spacing: Option<(f64, f64)>) -> Results {
        let mut r = Results {
            greatest_width: !self.points[3].is_empty(),
            ..Default::default()
        };
        let Some([a, b]) = axis(&self.points[0]) else {
            return r;
        };
        let spacing = spacing.filter(|(y, x)| *x > 0. && *y > 0. && x.is_finite() && y.is_finite());
        let (mut sy, mut sx) = spacing.unwrap_or((1., 1.));
        if self.basis.turn % 2 == 1 {
            std::mem::swap(&mut sx, &mut sy);
        }
        let delta = |a: Point, b: Point| ((b[0] - a[0]) as f64 * sx, (b[1] - a[1]) as f64 * sy);
        let (x, y) = delta(a, b);
        let lat = self.lateral();
        if let Some([c, d]) = axis(&self.hindfoot()) {
            let (u, v) = delta(c, d);
            // x right, y down. Distal deviation toward the lateral cortex is positive.
            r.angle_deg = lat.map(|sign| sign * (y * u - x * v).atan2(x * u + y * v).to_degrees());
        }
        if let Some(&p) = self.points[2].first() {
            let (u, v) = delta(a, p);
            let t = (x * u + y * v) / (x * x + y * y);
            r.projection = Some([a[0] + (t * x / sx) as f32, a[1] + (t * y / sy) as f32]);
            if spacing.is_some() {
                r.moment_mm = lat.map(|sign| sign * (y * u - x * v) / x.hypot(y));
            }
        }
        if let Some([l, h]) = self.width() {
            let at = a[0] as f64 + (l[1] - a[1]) as f64 * sy * x / y / sx;
            r.crossing = Some([at as f32, l[1]]);
            // Directed fraction from medial to lateral; do not clamp outside the cortex.
            r.ratio = lat.map(|sign| {
                let medial = if sign > 0. { l[0] } else { h[0] };
                (at - f64::from(medial)) * sign / f64::from(h[0] - l[0])
            });
        }
        // A neutral result must have no orientation-dependent negative zero.
        for value in [&mut r.angle_deg, &mut r.moment_mm, &mut r.ratio]
            .into_iter()
            .flatten()
        {
            if value.abs() < 1e-10 {
                *value = 0.;
            }
        }
        r
    }
}
#[derive(Default)]
pub(super) struct State {
    pub(super) editor: markers::Editor,
    insight: insight::Dashboard,
    pub(super) sweep: Option<(usize, usize, usize, AKey, f64)>,
    step: Option<Step>,
    highlight: Option<Metric>,
    pub(super) ask_width: bool,
    replace_next: bool,
    cards: HashMap<AKey, Vec<Card>>,
    focus: Option<(AKey, usize)>,
    pub(super) draft: Vec<Point>,
    pub(super) notice: String,
    sessions: Vec<tempfile::TempDir>,
    views: HashMap<String, crate::hip::ViewState>,
    pub(super) list_open: bool,
    patients: HashMap<String, archive::Patient>,
    sources: HashMap<PathBuf, String>,
}
impl State {
    fn selected(&self, k: &AKey) -> Option<usize> {
        self.focus
            .as_ref()
            .filter(|(key, _)| key == k)
            .map(|(_, i)| *i)
    }
    pub(super) fn forget(&mut self, files: &std::collections::HashSet<ImgKey>) {
        self.cards.retain(|k, _| !files.contains(&k.0));
        if self
            .focus
            .as_ref()
            .is_some_and(|(k, _)| files.contains(&k.0))
        {
            self.reset_panel();
            self.focus = None;
            self.draft.clear();
        }
    }
    pub(super) fn paint(
        &self,
        key: &AKey,
        p: &egui::Painter,
        spacing: Option<(f64, f64)>,
        screen: &impl Fn(Pos2) -> Pos2,
        tool: Tool,
    ) {
        let Some(cards) = self.cards.get(key) else {
            return;
        };
        let focus = self.selected(key);
        for (i, c) in cards.iter().enumerate() {
            if focus.is_some_and(|f| f != i) {
                continue;
            }
            let pos = |a: Point| screen(c.basis.raw(a));
            let label = |at: Point, text: String, color: Color32| {
                shadow_text(
                    p,
                    pos(at) + Vec2::new(9., -7.),
                    Align2::LEFT_BOTTOM,
                    &text,
                    13.,
                    color,
                )
            };
            let results = c.results(spacing);
            let metric = self.highlight.filter(|_| focus == Some(i));
            highlight::draw(p, highlight::marks(c, &results, metric, pos, 1.));
            if metric == Some(Metric::Angle) {
                highlight::angle_detail(p, c, &results, pos);
            }
            if focus == Some(i) {
                if tool == Tool::HeelEdit {
                    self.editor.draw(c, p, &pos);
                }
                if let Tool::Heel(part) = tool {
                    for (j, &q) in self.draft.iter().enumerate() {
                        p.circle(
                            pos(q),
                            5.,
                            part.color(),
                            Stroke::new(1.5_f32, Color32::WHITE),
                        );
                        label(q, (j + 1).to_string(), part.color());
                    }
                }
            }
        }
    }
}

impl ViewerApp {
    fn heel_spacing(&self, key: &AKey) -> Option<(f64, f64)> {
        self.calibration
            .spacing(key)
            .or_else(|| match self.dec.peek(&key.0) {
                Some(Entry::Ready(img)) => img.pixel_spacing,
                _ => None,
            })
            .or_else(|| {
                let v = &self.views[self.active];
                let i = v.stack.iter().position(|x| x == key)?;
                v.geoms.get(i)?.as_ref().map(|g| (g.row_sp, g.col_sp))
            })
    }
    pub(super) fn check_heel_target(&mut self) {
        if matches!(self.tool, Tool::Heel(_) | Tool::HeelEdit)
            && (self.hip.panel != Some(WorkPanel::Heel)
                || self.nav.timeline
                || self
                    .current_akey(self.active)
                    .and_then(|k| self.heel.cards.get(&k)?.get(self.heel.selected(&k)?))
                    .filter(|c| c.basis == Basis::of(&self.views[self.active]))
                    .is_none())
        {
            self.set_tool(Tool::Select);
        }
    }
    pub(super) fn heel_pick(&mut self, k: &AKey, part: Part, p: Pos2) {
        let Some(i) = self.heel.selected(k) else {
            return;
        };
        let Some(c) = self.heel.cards.get_mut(k).and_then(|v| v.get_mut(i)) else {
            return;
        };
        self.heel.highlight = None;
        if c.basis != Basis::of(&self.views[self.active]) {
            return;
        }
        let point = c.basis.point(p);
        let taken = &self.heel.draft;
        if taken
            .iter()
            .any(|q| Pos2::from(*q).distance(Pos2::from(point)) < 0.01)
        {
            self.heel.notice = tr!(
                "같은 점을 두 번 찍었습니다. 다른 위치를 선택하세요.",
                "Duplicate point. Choose a different position."
            )
            .into();
            return;
        }
        if taken.len() >= 2 && point[1] <= taken[0][1].max(taken[1][1]) + 0.001 {
            self.heel.notice = tr!(
                "위쪽 두 점보다 아래에 있는 경계를 찍으세요.",
                "Choose a point below both upper markers."
            )
            .into();
            return;
        }
        if taken.len() % 2 == 1 && (taken.last().unwrap()[0] - point[0]).abs() < 0.001 {
            self.heel.notice = tr!(
                "반대편 경계를 찍어 폭을 지정하세요.",
                "Click the opposite edge to define the width."
            )
            .into();
            return;
        }
        self.heel.draft.push(point);
        self.heel.notice.clear();
        if self.heel.draft.len() == part.count() {
            if let Some(points) = ordered(part, self.heel.draft.clone()) {
                if part == Width && self.heel.replace_next && !valid_lower(&c.points[1], &points) {
                    self.heel.draft.pop();
                    self.heel.notice = tr!(
                        "최대폭 두 점은 위쪽 두 점보다 아래에 있어야 합니다.",
                        "Both endpoints must be below the upper pair."
                    )
                    .into();
                    return;
                }
                if part == Width {
                    c.replace_lower = self.heel.replace_next;
                } else if part == Hindfoot {
                    c.replace_lower = false;
                }
                c.points[part as usize] = points;
                let next = c.resume_step();
                self.set_tool(Tool::Select);
                self.heel.step = Some(next);
                if let Step::Pick(Tibia | Hindfoot | Bottom) = next {
                    self.begin_heel_step(next);
                }
            } else {
                self.heel.draft.pop();
                self.heel.notice = tr!(
                    "높이와 폭을 확인하고 다시 찍으세요.",
                    "Check height and width, then retry."
                )
                .into();
            }
        }
    }
    fn new_heel(&mut self, k: AKey) {
        self.set_tool(Tool::Select);
        self.show_annots = true;
        self.views[self.active].playing = false;
        let cards = self.heel.cards.entry(k.clone()).or_default();
        let basis = Basis::of(&self.views[self.active]);
        if let Some(i) = cards
            .iter()
            .position(|c| c.points.iter().all(Vec::is_empty))
        {
            self.heel.focus = Some((k, i));
            self.heel.step = Some(cards[i].resume_step());
            self.heel.notice = tr!(
                "진행 중인 빈 카드에서 계속하세요.",
                "Continue the empty card."
            )
            .into();
            return;
        }
        self.heel.focus = Some((k, cards.len()));
        self.heel.step = Some(Step::Side);
        self.heel.highlight = None;
        cards.push(Card {
            basis,
            right_on_right: None,
            created: chrono::Local::now().format("%Y%m%d-%H%M%S").to_string(),
            ..Default::default()
        });
        self.heel.notice.clear();
    }
}
fn valid_lower(axis: &[Point], width: &[Point]) -> bool {
    axis.len() == 4
        && width.len() == 2
        && axis[0][1].max(axis[1][1]) + 0.001 < width[0][1].min(width[1][1])
}
#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn sample() -> Card {
        Card {
            side: Laterality::Rt,
            right_on_right: Some(true),
            memo: "검사".into(),
            points: [
                vec![[10., 1.], [30., 1.], [10., 10.], [30., 10.]],
                vec![[10., 20.], [30., 20.], [15., 30.], [35., 30.]],
                vec![[25., 40.]],
                vec![],
            ],
            ..Default::default()
        }
    }
    fn near(v: Option<f64>, expected: f64) {
        assert!((v.unwrap() - expected).abs() < 1e-6, "{v:?} vs {expected}");
    }
    #[test]
    fn mirrored_anatomy_and_projection() {
        let mut c = sample();
        let scale = Some((0.5, 1.));
        for (side, right, sign) in [
            (Laterality::Rt, true, 1.),
            (Laterality::Lt, true, -1.),
            (Laterality::Rt, false, -1.),
            (Laterality::Lt, false, 1.),
        ] {
            c.side = side;
            c.right_on_right = Some(right);
            let r = c.results(scale);
            near(r.angle_deg, 45. * sign);
            near(r.moment_mm, 5. * sign);
            near(r.ratio, 0.5 - 0.25 * sign);
        }
        c.right_on_right = Some(true);
        for part in PARTS {
            let ps = &mut c.points[part as usize];
            if ps.is_empty() {
                continue;
            }
            for p in ps.iter_mut() {
                p[0] = 40. - p[0];
            }
            *ps = ordered(part, ps.clone()).unwrap();
        }
        let r = c.results(scale);
        near(r.angle_deg, 45.);
        near(r.moment_mm, 5.);
        near(r.ratio, 0.25);
        c.side = Laterality::Unset;
        let r = c.results(scale);
        assert!(r.angle_deg.is_none() && r.moment_mm.is_none() && r.ratio.is_none());
        c.side = Laterality::Rt;
        c.right_on_right = None;
        assert!(c.results(scale).angle_deg.is_none());
    }
    #[test]
    fn ratio_is_directed_and_not_clamped() {
        let mut c = sample();
        near(c.results(None).ratio, 0.25);
        assert!(c.results(None).moment_mm.is_none());
        c.points[3] = vec![[25., 30.], [45., 30.]];
        let r = c.results(None);
        assert!(r.greatest_width);
        near(r.ratio, -0.25);
        c.side = Laterality::Lt;
        near(c.results(None).ratio, 1.25);
        c.points[3] = vec![[10., 30.], [30., 30.]];
        near(c.results(None).ratio, 0.5);
        assert!(ordered(Width, vec![[1., 2.], [1., 3.]]).is_none());
        assert!(ordered(Tibia, vec![[1., 1.]; 4]).is_none());
    }
    #[test]
    fn oblique_projection_and_view_changes() {
        let mut c = sample();
        c.points[0] = vec![[0., 0.], [2., 0.], [3., 4.], [5., 4.]];
        c.points[2] = vec![[11., 5.]];
        let r = c.results(Some((1., 1.)));
        near(r.moment_mm, 5.);
        assert_eq!(r.projection, Some([7., 8.]));
        for turn in 0..4 {
            for flip_x in [false, true] {
                for flip_y in [false, true] {
                    let basis = Basis {
                        turn,
                        flip_x,
                        flip_y,
                    };
                    let pos = Pos2::new(35., 62.);
                    assert_eq!(basis.raw(basis.point(pos)), pos);
                }
            }
        }
    }
    #[test]
    fn archive_roundtrip_jpeg_and_dicom() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        for jpeg in [true, false] {
            let file = dir.path().join(if jpeg { "뒷발.JPG" } else { "study.dcm" });
            if jpeg {
                image::GrayImage::new(64, 64).save(&file).unwrap();
            } else {
                std::fs::write(&file, include_bytes!("../../tests/synthetic.dcm")).unwrap();
            }
            let mut app = ViewerApp::new(ctx.clone(), None, vec![], None, (1, 1), 0);
            let header = crate::library::files::read_header(&file).unwrap();
            app.lib.insert(header);
            let series = app.lib.all_series()[0];
            app.assign(0, series);
            let key = app.current_akey(0).unwrap();
            if jpeg {
                app.calibration.scales.insert(key.clone(), 0.4);
            }
            app.new_heel(key.clone());
            for part in [Tibia, Hindfoot, Bottom, Width] {
                let mut c = sample();
                c.points[3] = vec![[10., 28.], [40., 28.]];
                app.set_tool(Tool::Heel(part));
                for pt in &c.points[part as usize] {
                    app.heel_pick(&key, part, Pos2::from(*pt));
                }
            }
            let path = dir.path().join("test.foot");
            assert!(app.write_foot(Some(path.clone())).is_err());
            let c = &mut app.heel.cards.get_mut(&key).unwrap()[0];
            c.side = Laterality::Rt;
            c.right_on_right = Some(true);
            c.memo = "테스트".into();
            app.new_heel(key.clone());
            let mut other = sample();
            other.side = Laterality::Lt;
            app.heel.cards.get_mut(&key).unwrap()[1] = other;
            app.annots
                .add(key.clone(), Shape::Line(Pos2::ZERO, Pos2::new(1., 1.)));
            app.write_foot(Some(path.clone())).unwrap();
            app.cmd_close_all();
            app.open_foot(&path).unwrap();
            let k = app.current_akey(0).unwrap();
            let cards = &app.heel.cards[&k];
            assert_eq!(cards.len(), 2);
            assert_eq!(cards[0].memo, "테스트");
            assert_eq!(cards[1].side, Laterality::Lt);
            assert_eq!(app.heel.selected(&k), Some(1));
            assert_eq!(app.annots.list(&k).len(), 1);
            if jpeg {
                near(cards[0].results(app.calibration.spacing(&k)).moment_mm, 2.);
            }
            near(cards[0].results(None).ratio, 1. / 3.);
            let ImgKey::File(restored) = &k.0 else {
                panic!()
            };
            assert_eq!(
                std::fs::read(restored).unwrap(),
                std::fs::read(&file).unwrap()
            );
            app.write_foot(Some(dir.path().join("resaved.foot")))
                .unwrap();
            let mut broken = std::fs::read(&path).unwrap();
            broken[55] ^= 1;
            std::fs::write(&path, broken).unwrap();
            assert!(app.open_foot(&path).is_err());
        }
    }
}
