use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct State {
    pub(super) scales: HashMap<AKey, f64>,
    pub(super) prompt: Option<(AKey, Tool)>,
    pub(super) pending: Option<Reference>,
}

pub(super) struct Reference {
    key: AKey,
    points: Vec<Pos2>,
    input: String,
    cm: bool,
    focus: bool,
    resume: Option<Tool>,
}

impl Reference {
    fn distance_mm(&self) -> Option<f64> {
        let value = self.input.trim().replace(',', ".").parse::<f64>().ok()?;
        let mm = if self.cm { value * 10. } else { value };
        (mm.is_finite() && mm > 0.).then_some(mm)
    }

    fn scale(&self) -> Option<f64> {
        let [a, b] = self.points.as_slice() else {
            return None;
        };
        let scale = self.distance_mm()? / a.distance(*b) as f64;
        ((scale as f32).is_finite() && scale as f32 > 0.).then_some(scale)
    }
}

impl State {
    pub(super) fn hint(&self) -> Option<&'static str> {
        Some(match self.pending.as_ref()?.points.len() {
            0 => tr!(
                "기준 거리의 첫 점을 찍으세요. Esc 취소",
                "Click the first point. Esc to cancel"
            ),
            1 => tr!(
                "두 번째 점을 찍으세요. Esc 취소",
                "Click the second point. Esc to cancel"
            ),
            _ => tr!(
                "실제 거리를 입력하고 확인을 누르세요.",
                "Enter the known distance and apply."
            ),
        })
    }

    pub(super) fn spacing(&self, key: &AKey) -> Option<(f64, f64)> {
        self.scales.get(key).map(|&s| (s, s))
    }

    pub(super) fn forget(&mut self, files: &HashSet<ImgKey>) {
        self.scales.retain(|k, _| !files.contains(&k.0));
        if self
            .prompt
            .as_ref()
            .is_some_and(|(k, _)| files.contains(&k.0))
        {
            self.prompt = None;
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|r| files.contains(&r.key.0))
        {
            self.pending = None;
        }
    }

    pub(super) fn pick(&mut self, key: &AKey, p: Pos2) {
        if let Some(r) = &mut self.pending {
            if &r.key == key && r.points.len() < 2 && r.points.iter().all(|a| a.distance(p) > 0.001)
            {
                r.points.push(p);
            }
        }
    }

    pub(super) fn paint(
        &self,
        key: &AKey,
        painter: &egui::Painter,
        cursor: Option<Pos2>,
        screen: impl Fn(Pos2) -> Pos2,
    ) {
        let Some(r) = self.pending.as_ref().filter(|r| &r.key == key) else {
            return;
        };
        let color = Color32::from_rgb(72, 232, 213);
        if let (Some(&a), Some(b)) = (r.points.first(), r.points.get(1).copied().or(cursor)) {
            let line = [screen(a), screen(b)];
            painter.line_segment(line, Stroke::new(4_f32, Color32::BLACK));
            painter.line_segment(line, Stroke::new(2_f32, color));
        }
        for &p in &r.points {
            painter.circle(screen(p), 5., color, Stroke::new(1.5_f32, Color32::BLACK));
        }
    }
}

impl ViewerApp {
    pub(super) fn calibration_target(&self, tool: Tool) -> Option<AKey> {
        if !matches!(
            tool,
            Tool::Annot(AnnTool::Line | AnnTool::Rect | AnnTool::Ellipse | AnnTool::Freehand)
                | Tool::Erase
                | Tool::Heel(heel::Part::Bottom)
                | Tool::Cup(_)
        ) {
            return None;
        }
        self.active_jpeg()
            .filter(|k| self.calibration.spacing(k).is_none())
    }

    pub(super) fn active_jpeg(&self) -> Option<AKey> {
        let view = &self.views[self.active];
        if self.nav.timeline || self.hip.review || view.modality != "JPEG" {
            return None;
        }
        if self.current_image(self.active)?.transfer_syntax != "JPEG" {
            return None;
        }
        self.current_akey(self.active)
    }

    pub(super) fn start_calibration(&mut self, key: AKey) {
        self.set_tool(Tool::Calibrate);
        self.views[self.active].playing = false;
        self.calibration.pending = Some(Reference {
            key,
            points: vec![],
            input: String::new(),
            cm: self.annots.cm,
            focus: true,
            resume: None,
        });
    }

    pub(super) fn check_calibration_target(&mut self, ctx: &egui::Context) {
        if self.tool == Tool::Calibrate {
            let target = self.calibration.pending.as_ref().map(|r| &r.key);
            if target.is_none()
                || self.active_jpeg().as_ref() != target
                || ctx.input(|i| i.key_pressed(Key::Escape))
            {
                self.set_tool(Tool::Select);
            }
        }
    }

    pub(super) fn calibration_dialog(&mut self, ctx: &egui::Context) {
        if let Some((key, tool)) = self.calibration.prompt.clone() {
            if self.active_jpeg().as_ref() != Some(&key)
                || ctx.input(|i| i.key_pressed(Key::Escape))
            {
                self.calibration.prompt = None;
                return;
            }
            let mut start = false;
            let mut cancel = false;
            egui::Window::new(tr!("JPG 거리 보정 필요", "JPEG calibration required"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(tr!(
                        "이 JPG는 아직 보정되지 않았습니다.",
                        "This JPEG has not been calibrated."
                    ));
                    ui.label(tr!(
                        "길이와 면적을 측정하려면 실제 거리를 아는 두 점을 찍어 주세요.",
                        "To measure lengths and areas, select two points a known distance apart."
                    ));
                    ui.weak(tr!(
                        "각도와 Cobb 각은 보정 없이 측정할 수 있습니다.",
                        "Angle and Cobb measurements do not require calibration."
                    ));
                    ui.separator();
                    ui.horizontal(|ui| {
                        start = ui
                            .button(tr!("2점 보정 시작", "Start 2-point calibration"))
                            .clicked()
                            || ui.input(|i| i.key_pressed(Key::Enter));
                        cancel = ui.button(tr!("취소", "Cancel")).clicked();
                    });
                });
            if start {
                self.start_calibration(key);
                if let Some(r) = &mut self.calibration.pending {
                    r.resume = Some(tool);
                }
            } else if cancel {
                self.calibration.prompt = None;
            }
            return;
        }
        let Some(r) = &mut self.calibration.pending else {
            return;
        };
        let [a, b] = r.points.as_slice() else { return };
        let pixels = a.distance(*b);
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(tr!("JPG 거리 보정", "JPEG calibration"))
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.screen_rect().center() + Vec2::new(50., -100.))
            .show(ctx, |ui| {
                ui.label(trf!(
                    "두 점 사이의 실제 거리 ({pixels:.2} px)",
                    "Known distance ({pixels:.2} px)"
                ));
                ui.horizontal(|ui| {
                    let edit = ui.add(egui::TextEdit::singleline(&mut r.input).desired_width(125.));
                    if r.focus {
                        edit.request_focus();
                        r.focus = false;
                    }
                    let mm = r.distance_mm();
                    let old = r.cm;
                    ui.selectable_value(&mut r.cm, false, "mm");
                    ui.selectable_value(&mut r.cm, true, "cm");
                    if old != r.cm {
                        if let Some(mm) = mm {
                            r.input = (if r.cm { mm / 10. } else { mm }).to_string();
                        }
                    }
                });
                if let Some(mm) = r.distance_mm() {
                    ui.strong(format!("{} mm  =  {} cm", decimal(mm), decimal(mm / 10.)));
                } else {
                    ui.weak(tr!(
                        "0보다 큰 숫자를 입력하세요.",
                        "Enter a positive distance."
                    ));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let valid = r.scale().is_some();
                    apply = ui
                        .add_enabled(valid, egui::Button::new(tr!("확인", "Apply")))
                        .clicked()
                        || valid && ui.input(|i| i.key_pressed(Key::Enter));
                    cancel = ui.button(tr!("취소", "Cancel")).clicked();
                });
            });
        if apply {
            if let Some(scale) = r.scale() {
                self.calibration.scales.insert(r.key.clone(), scale);
                self.annots.calibrate_cups(&r.key, scale);
                self.message = trf!(
                    "JPG 보정 완료 · {scale:.6} mm/px",
                    "JPEG calibrated · {scale:.6} mm/px"
                );
            }
        }
        if apply || cancel {
            let next = if apply {
                r.resume.unwrap_or(Tool::Select)
            } else {
                Tool::Select
            };
            self.set_tool(next);
            ctx.request_repaint();
        }
    }
}

fn decimal(x: f64) -> String {
    if !(1e-6..1e10).contains(&x) {
        return format!("{x:.6e}");
    }
    format!("{x:.8}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[test]
fn two_points_and_units() {
    let key = (ImgKey::File("a.jpg".into()), 0);
    let other = (ImgKey::File("b.jpg".into()), 0);
    let mut state = State::default();
    state.pending = Some(Reference {
        key: key.clone(),
        points: vec![],
        input: "25".into(),
        resume: None,
        cm: false,
        focus: false,
    });
    state.pick(&key, Pos2::ZERO);
    state.pick(&key, Pos2::ZERO);
    state.pick(&other, Pos2::new(30., 40.));
    assert!(state.pending.as_ref().unwrap().scale().is_none());
    state.pick(&key, Pos2::new(30., 40.));
    let r = state.pending.as_mut().unwrap();
    assert_eq!(r.scale(), Some(0.5));
    r.cm = true;
    r.input = "2.5".into();
    assert_eq!(r.scale(), Some(0.5));
    state.scales.insert(key.clone(), r.scale().unwrap());
    for bad in ["", "0", "-1", "NaN", "inf"] {
        r.input = bad.into();
        assert!(r.scale().is_none());
    }
    assert_eq!(state.spacing(&key), Some((0.5, 0.5)));
    assert!(state.spacing(&other).is_none());
    state.forget(&HashSet::from([key.0.clone()]));
    assert!(state.spacing(&key).is_none());
}

#[test]
fn jpeg_calibration_clicks_and_confirm() {
    use egui::{Event, PointerButton};
    let ctx = egui::Context::default();
    let mut app = ViewerApp::new(ctx.clone(), None, vec![], None, (1, 1), 0);
    assert!(app.active_jpeg().is_none());
    let length = Tool::Annot(AnnTool::Line);
    app.set_tool(length);
    assert!(app.tool == length && app.calibration.prompt.is_none());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ruler.jpg");
    image::RgbImage::new(400, 400).save(&path).unwrap();
    let key = (ImgKey::File(path), 0);
    app.views[0].stack = vec![key.clone()];
    app.views[0].index = 0;
    app.views[0].modality = "JPEG".into();
    let start = std::time::Instant::now();
    while !matches!(app.dec.get(&key.0, true), Entry::Ready(_)) {
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.active_jpeg(), Some(key.clone()));
    assert_eq!(
        app.calibration_target(Tool::Heel(heel::Part::Bottom)),
        Some(key.clone())
    );
    for part in [heel::Part::Tibia, heel::Part::Hindfoot, heel::Part::Width] {
        assert!(app.calibration_target(Tool::Heel(part)).is_none());
    }
    for tool in [
        AnnTool::Angle,
        AnnTool::Cobb,
        AnnTool::Arrow,
        AnnTool::Text,
        AnnTool::Point,
    ] {
        app.set_tool(Tool::Annot(tool));
        assert!(app.tool == Tool::Annot(tool) && app.calibration.prompt.is_none());
    }
    for tool in [
        AnnTool::Rect,
        AnnTool::Ellipse,
        AnnTool::Freehand,
        AnnTool::Line,
    ] {
        app.set_tool(Tool::Annot(tool));
        assert!(app.tool == Tool::Select);
        assert!(app.calibration.prompt == Some((key.clone(), Tool::Annot(tool))));
    }
    let mut frame = |events| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.check_calibration_target(ctx);
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    app.view_pane(ui, 0, ui.max_rect());
                });
            app.calibration_dialog(ctx);
        });
    };
    frame(vec![]);
    frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }]);
    frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Default::default(),
    }]);
    for pos in [Pos2::new(150., 200.), Pos2::new(350., 200.)] {
        frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]);
        }
    }
    frame(vec![]);
    frame(vec![Event::Text("25".into())]);
    frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }]);
    assert!(app.calibration.pending.is_none());
    assert!(app.tool == length && app.calibration.prompt.is_none());
    let scale = app.calibration.spacing(&key).unwrap().0;
    assert!((scale - 0.25).abs() < 0.001, "{scale}");
}
