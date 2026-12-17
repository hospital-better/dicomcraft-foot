use super::*;
use egui::{Button, Frame, Margin, Ui};

const INK: Color32 = Color32::from_rgb(235, 242, 249);
const SUB: Color32 = Color32::from_rgb(163, 181, 201);
const TILE: Color32 = Color32::from_rgb(36, 45, 58);
const EDGE: Color32 = Color32::from_rgb(57, 72, 91);
const TEAL: Color32 = Color32::from_rgb(15, 109, 112);
const ACCENT: Color32 = Color32::from_rgb(95, 226, 204);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Side,
    Direction,
    Pick(Part),
    Done,
}
use Step::*;
const STEPS: [Step; 6] = [
    Side,
    Direction,
    Pick(Tibia),
    Pick(Hindfoot),
    Pick(Bottom),
    Pick(Width),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Metric {
    Angle,
    Arm,
    Ratio,
}
impl Metric {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Angle => "HAA",
            Self::Arm => "HMA",
            Self::Ratio => "HAR",
        }
    }
    pub(super) fn color(self) -> Color32 {
        match self {
            Self::Angle => GOLD,
            Self::Arm => PINK,
            Self::Ratio => Width.color(),
        }
    }
}
impl Card {
    pub(super) fn resume_step(&self) -> Step {
        STEPS
            .into_iter()
            .find(|s| !self.complete(*s))
            .unwrap_or(Done)
    }
    fn complete(&self, s: Step) -> bool {
        match s {
            Side => self.side != Laterality::Unset,
            Direction => self.right_on_right.is_some(),
            Pick(p) => self.points[p as usize].len() == p.count(),
            Done => true,
        }
    }
}
impl Step {
    fn title(self) -> &'static str {
        match self {
            Side => tr!("측정할 발을 선택하세요", "Choose a foot"),
            Direction => tr!(
                "환자의 오른쪽은 어디인가요?",
                "Where is the patient's right?"
            ),
            Pick(Tibia) => tr!("경골축 · Tibia", "Tibial axis"),
            Pick(Hindfoot) => tr!("후족부축 · Hindfoot", "Hindfoot axis"),
            Pick(Bottom) => tr!("발꿈치 최하점", "Lowest heel point"),
            Pick(Width) => tr!("종골 최대폭", "Greatest calcaneal width"),
            Done => tr!("측정 완료", "Measurement complete"),
        }
    }
}
impl State {
    pub(in crate::app) fn reset_panel(&mut self) {
        self.step = None;
        self.highlight = None;
        self.ask_width = false;
        self.replace_next = false;
        self.draft.clear();
    }
}

fn block() -> Frame {
    Frame::none()
        .fill(TILE)
        .stroke(Stroke::new(1_f32, EDGE))
        .rounding(10.)
        .inner_margin(Margin::same(13.))
}
fn button(ui: &mut Ui, label: &str, primary: bool, w: f32) -> bool {
    ui.add_sized(
        [w, 34.],
        Button::new(RichText::new(label).size(13.).strong().color(INK))
            .fill(if primary {
                TEAL
            } else {
                Color32::from_rgb(48, 62, 79)
            })
            .stroke(Stroke::new(
                1_f32,
                if primary {
                    Color32::from_rgb(27, 144, 145)
                } else {
                    EDGE
                },
            ))
            .rounding(6.),
    )
    .clicked()
}
fn wide(ui: &mut Ui, label: &str) -> bool {
    button(ui, label, true, ui.available_width())
}
fn muted(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(12.).color(SUB));
}
fn choice(ui: &mut Ui, a: &str, b: &str, selected: Option<bool>) -> Option<bool> {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
        if button(ui, a, selected == Some(false), w) {
            Some(false)
        } else if button(ui, b, selected == Some(true), w) {
            Some(true)
        } else {
            None
        }
    })
    .inner
}
fn progress(ui: &mut Ui, card: &Card, step: Step) -> Option<Step> {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 31.), Sense::hover());
    let gap = (rect.width() - 30.) / 5.;
    let mut enabled = true;
    let mut pick = None;
    for (n, s) in STEPS.into_iter().enumerate() {
        let center = rect.left_center() + Vec2::new(15. + n as f32 * gap, 0.);
        let current = step == s;
        let done = card.complete(s);
        if n > 0 {
            ui.painter().line_segment(
                [
                    center - Vec2::new(gap - 14., 0.),
                    center - Vec2::new(14., 0.),
                ],
                Stroke::new(1.5_f32, if enabled { TEAL } else { EDGE }),
            );
        }
        let hit = ui
            .interact(
                Rect::from_center_size(center, Vec2::splat(29.)),
                ui.id().with(("step", n)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            )
            .on_hover_text(s.title());
        if enabled && hit.clicked() {
            pick = Some(s);
        }
        let fill = if current {
            ACCENT
        } else if done {
            TEAL
        } else {
            EDGE
        };
        ui.painter().circle_filled(center, 12., fill);
        if enabled && hit.hovered() {
            ui.painter()
                .circle_stroke(center, 14., Stroke::new(1_f32, ACCENT));
        }
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            (n + 1).to_string(),
            FontId::proportional(13.),
            if current {
                TILE
            } else if enabled || done {
                INK
            } else {
                SUB
            },
        );
        enabled &= done;
    }
    pick
}

enum Action {
    Markers,
    Go(Step),
    Side(Laterality),
    Direction(bool),
    Finish,
    Ask,
    Reset,
    Delete,
    Show(usize, usize, Option<Metric>),
    Restore(Basis),
}
fn edit(
    ui: &mut Ui,
    c: &mut Card,
    step: Step,
    tool: Tool,
    n: usize,
    basis: Basis,
    qty: usize,
    missing: Option<Part>,
) -> Option<Action> {
    let mut act = None;
    block().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("HEEL  {:02}", n + 1))
                    .color(ACCENT)
                    .strong()
                    .size(13.),
            );
            if c.side != Laterality::Unset {
                ui.strong(c.side.label());
            }
            if let Some(d) = c.lateral().filter(|_| basis == c.basis) {
                muted(
                    ui,
                    if d > 0. {
                        tr!("← 내측", "← Medial")
                    } else {
                        tr!("내측 →", "Medial →")
                    },
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr!("삭제", "Delete")).clicked() {
                    act = Some(Action::Delete);
                }
            });
        });
        if let Some(s) =
            progress(ui, c, step).filter(|_| basis == c.basis && tool != Tool::HeelEdit)
        {
            act = Some(if s == Pick(Width) {
                Action::Ask
            } else {
                Action::Go(s)
            });
        }
        ui.add_space(3.);
        if tool == Tool::HeelEdit {
            ui.label(
                RichText::new(tr!("마커 수정", "Edit markers"))
                    .strong()
                    .size(18.)
                    .color(INK),
            );
            muted(
                ui,
                tr!(
                    "왼쪽 드래그로 이동 · 오른쪽 클릭으로 삭제",
                    "Drag to move · Right-click to delete"
                ),
            );
            if let Some(part) = missing {
                ui.colored_label(
                    GOLD,
                    trf!(
                        "{} · 빈 곳을 클릭해 점을 다시 넣으세요.",
                        "{} · Click to replace the marker.",
                        part.label()
                    ),
                );
            }
            muted(
                ui,
                tr!("Ctrl+Z 되돌리기 · Esc 수정 종료", "Ctrl+Z undo · Esc exit"),
            );
            if wide(ui, tr!("수정 완료", "Finish editing")) {
                act = Some(Action::Markers);
            }
            return;
        }
        ui.label(RichText::new(step.title()).strong().size(18.).color(INK));
        if c.basis != basis {
            muted(
                ui,
                tr!(
                    "좌우 확인과 점 입력은 원래 방향에서 진행합니다.",
                    "Restore orientation before editing."
                ),
            );
            if wide(ui, tr!("카드 방향으로 보기", "Restore card orientation")) {
                act = Some(Action::Restore(c.basis));
            }
            return;
        }
        match step {
            Side => {
                muted(
                    ui,
                    tr!("환자를 기준으로 선택하세요.", "Use the patient's side."),
                );
                if let Some(right) = choice(
                    ui,
                    tr!("오른발   Rt", "Right   Rt"),
                    tr!("왼발   Lt", "Left   Lt"),
                    match c.side {
                        Laterality::Unset => None,
                        Laterality::Rt => Some(false),
                        Laterality::Lt => Some(true),
                    },
                ) {
                    act = Some(Action::Side(if right {
                        Laterality::Lt
                    } else {
                        Laterality::Rt
                    }));
                }
            }
            Direction => {
                muted(
                    ui,
                    tr!(
                        "영상의 R 표식을 확인한 뒤 선택하세요.",
                        "Check the R marker on the image."
                    ),
                );
                if let Some(right) = choice(
                    ui,
                    tr!("← 화면 왼쪽", "← Screen left"),
                    tr!("화면 오른쪽 →", "Screen right →"),
                    c.right_on_right,
                ) {
                    act = Some(Action::Direction(right));
                }
            }
            Pick(Width) if tool != Tool::Heel(Width) => {
                muted(
                    ui,
                    tr!(
                        "현재 HAR은 하단 두 점으로 계산한 추정값입니다.",
                        "HAR currently uses the lower pair."
                    ),
                );
                if wide(ui, tr!("종골 최대폭 2점 찍기", "Mark maximum width")) {
                    act = Some(Action::Ask);
                }
                if ui
                    .button(tr!("기존 두 점으로 완료", "Finish with lower pair"))
                    .clicked()
                {
                    act = Some(Action::Finish);
                }
            }
            Pick(part) => {
                if tool == Tool::Heel(part) {
                    let hint = match part {
                        Tibia | Hindfoot if qty < 2 => {
                            tr!("위쪽 좌우 경계를 찍으세요.", "Mark both upper edges.")
                        }
                        Tibia | Hindfoot => {
                            tr!("아래쪽 좌우 경계를 찍으세요.", "Mark both lower edges.")
                        }
                        Bottom => tr!(
                            "종골에서 가장 낮은 점을 찍으세요.",
                            "Mark the lowest calcaneal point."
                        ),
                        Width => tr!(
                            "가장 넓은 높이에서 양 끝을 찍으세요.",
                            "Mark both ends at the widest level."
                        ),
                    };
                    ui.label(
                        RichText::new(format!("{} / {}    {}", qty + 1, part.count(), hint))
                            .color(part.color())
                            .size(13.),
                    );
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.), Sense::hover());
                    let w = (rect.width() + 5.) / part.count() as f32;
                    for i in 0..part.count() {
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                rect.min + Vec2::new(w * i as f32, 0.),
                                Vec2::new(w - 5., 5.),
                            ),
                            2.,
                            if i < qty { part.color() } else { EDGE },
                        );
                    }
                    muted(
                        ui,
                        tr!(
                            "Ctrl+Z  한 점 취소     Esc  입력 취소",
                            "Ctrl+Z  Undo point     Esc  Cancel"
                        ),
                    );
                } else if tool == Tool::Calibrate {
                    muted(
                        ui,
                        tr!(
                            "거리 보정 후 자동으로 이어집니다.",
                            "Resume after calibration."
                        ),
                    );
                } else if wide(ui, part.label()) {
                    act = Some(if part == Width {
                        Action::Ask
                    } else {
                        Action::Go(step)
                    });
                }
            }
            Done => {
                if c.points[3].is_empty() {
                    if wide(ui, tr!("종골 최대폭 2점 찍기", "Mark maximum width")) {
                        act = Some(Action::Ask);
                    }
                } else {
                    muted(
                        ui,
                        if c.replace_lower {
                            tr!(
                                "최대폭 적용 · 후족부축 및 HAR",
                                "Width applied to axis and HAR"
                            )
                        } else {
                            tr!("최대폭 적용 · HAR만", "Width applied to HAR only")
                        },
                    );
                    if let Some(reset) = choice(
                        ui,
                        tr!("최대폭 다시 찍기", "Repeat width"),
                        tr!("하단 2점 복원", "Restore lower pair"),
                        None,
                    ) {
                        act = Some(if reset { Action::Reset } else { Action::Ask });
                    }
                }
            }
        }
        if step != Done && step != Side {
            ui.horizontal(|ui| {
                let index = STEPS.iter().position(|&s| s == step).unwrap_or(0);
                if ui.small_button(tr!("← 이전", "← Back")).clicked() {
                    act = Some(Action::Go(STEPS[index.saturating_sub(1)]));
                }
                if c.complete(step)
                    && ui
                        .small_button(tr!("기존 값 유지 →", "Keep existing →"))
                        .clicked()
                {
                    act = Some(Action::Finish);
                }
            });
        }
        ui.add_space(2.);
        if c.points.iter().any(|pts| !pts.is_empty())
            && button(
                ui,
                tr!("마커 수정", "Edit markers"),
                false,
                ui.available_width(),
            )
        {
            act = Some(Action::Markers);
        }
        ui.add(
            egui::TextEdit::singleline(&mut c.memo)
                .hint_text(tr!("메모 추가…", "Add a note…"))
                .desired_width(f32::INFINITY)
                .margin(Vec2::new(7., 5.)),
        );
    });
    act
}
fn metric(ui: &mut Ui, m: Metric, value: Option<String>, extra: &str, active: bool) -> bool {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(
        Vec2::new(w, 42.),
        if value.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    let color = m.color();
    p.rect_filled(
        r,
        6.,
        if active {
            Color32::from_rgb(53, 70, 86)
        } else if resp.hovered() && value.is_some() {
            EDGE
        } else {
            Color32::from_rgb(29, 37, 48)
        },
    );
    if active {
        p.rect_stroke(r, 6., Stroke::new(1_f32, color));
    }
    p.rect_filled(
        Rect::from_min_size(r.left_top() + Vec2::new(8., 10.), Vec2::new(3., 22.)),
        2.,
        color,
    );
    p.text(
        r.left_center() + Vec2::new(20., 0.),
        Align2::LEFT_CENTER,
        m.code(),
        FontId::proportional(14.),
        color,
    );
    p.text(
        r.left_center() + Vec2::new(70., 0.),
        Align2::LEFT_CENTER,
        value.as_deref().unwrap_or("—"),
        FontId::proportional(16.),
        INK,
    );
    p.text(
        r.right_center() - Vec2::new(10., 0.),
        Align2::RIGHT_CENTER,
        extra,
        FontId::proportional(12.),
        SUB,
    );
    resp.on_hover_text(match m {
        Metric::Angle => "Hindfoot alignment angle",
        Metric::Arm => "Hindfoot moment arm",
        Metric::Ratio => "Hindfoot alignment ratio",
    })
    .clicked()
        && value.is_some()
}
fn result_rows(ui: &mut Ui, r: &Results, highlight: Option<Metric>) -> Option<Metric> {
    let direction = |a: Option<f64>| match a {
        Some(v) if v > 0. => tr!("외반", "Valgus"),
        Some(v) if v < 0. => tr!("내반", "Varus"),
        _ => "",
    };
    let mut result = None;
    for (m, text, info) in [
        (
            Metric::Angle,
            r.angle_deg.map(|a| format!("{a:+.2}°")),
            direction(r.angle_deg).to_string(),
        ),
        (
            Metric::Arm,
            r.moment_mm.map(|v| format!("{v:+.2} mm")),
            r.moment_mm
                .map(|v| format!("{:+.3} cm", v / 10.))
                .unwrap_or_default(),
        ),
        (
            Metric::Ratio,
            r.ratio.map(|v| format!("{v:.3}")),
            if r.greatest_width {
                tr!("최대폭", "Max width")
            } else {
                tr!("하단 추정", "Lower pair")
            }
            .into(),
        ),
    ] {
        if metric(ui, m, text, &info, highlight == Some(m)) {
            result = Some(m);
        }
    }
    result
}
impl ViewerApp {
    pub(super) fn begin_heel_step(&mut self, s: Step) {
        self.heel.step = Some(s);
        self.heel.highlight = None;
        self.heel.notice.clear();
        self.show_annots = true;
        self.views[self.active].playing = false;
        self.set_tool(match s {
            Pick(p) if p != Width => Tool::Heel(p),
            _ => Tool::Select,
        });
    }
    fn heel_action(&mut self, k: &AKey, action: Action) {
        if let Action::Show(idx, n, metric) = action {
            let key = self.views[self.active].stack[idx].clone();
            let same = self.heel.selected(&key) == Some(n) && key == *k;
            let old = self.heel.highlight;
            if !same || self.tool == Tool::HeelEdit {
                self.set_tool(Tool::Select);
                self.heel.reset_panel();
                self.views[self.active].index = idx;
                self.heel.focus = Some((key, n));
            }
            self.views[self.active].playing = false;
            self.heel.highlight = if same && metric == old { None } else { metric };
            self.show_annots = true;
            return;
        }
        let Some(i) = self.heel.selected(k) else {
            return;
        };
        let Some(cards) = self.heel.cards.get_mut(k) else {
            return;
        };
        let Some(c) = cards.get_mut(i) else { return };
        let step = match action {
            Action::Markers => {
                self.heel.step = Some(c.resume_step());
                self.heel.highlight = None;
                self.heel.notice.clear();
                self.show_annots = true;
                self.views[self.active].playing = false;
                self.set_tool(if self.tool == Tool::HeelEdit {
                    Tool::Select
                } else {
                    Tool::HeelEdit
                });
                return;
            }
            Action::Go(s) => s,
            Action::Side(side) => {
                c.side = side;
                c.right_on_right = None;
                Direction
            }
            Action::Direction(right) => {
                c.right_on_right = Some(right);
                c.resume_step()
            }
            Action::Finish => {
                let next = c.resume_step();
                if next == Pick(Width) {
                    Done
                } else {
                    next
                }
            }
            Action::Ask => {
                self.set_tool(Tool::Select);
                self.heel.ask_width = true;
                self.heel.highlight = None;
                return;
            }
            Action::Delete => {
                if rfd::MessageDialog::new()
                    .set_title("Heel")
                    .set_description(tr!("측정 카드를 삭제할까요?", "Delete measurement?"))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
                {
                    cards.remove(i);
                    self.heel.focus = None;
                    self.heel.reset_panel();
                    self.set_tool(Tool::Select);
                }
                return;
            }
            Action::Reset => {
                c.points[3].clear();
                c.replace_lower = false;
                Done
            }
            Action::Restore(b) => {
                let v = &mut self.views[self.active];
                v.rotate = b.turn;
                v.flip_h = b.flip_x;
                v.flip_v = b.flip_y;
                return;
            }
            Action::Show(..) => return,
        };
        self.begin_heel_step(step);
    }
    pub(in crate::app) fn heel_width_dialog(&mut self, ctx: &egui::Context) {
        if !self.heel.ask_width {
            return;
        }
        if self.hip.panel != Some(WorkPanel::Heel)
            || self
                .current_akey(self.active)
                .and_then(|k| self.heel.selected(&k))
                .is_none()
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.heel.ask_width = false;
            return;
        }
        let mut choice = None;
        let mut cancel = false;
        egui::Area::new("heel_width_question".into()).order(egui::Order::Foreground).fixed_pos(ctx.screen_rect().min).movable(false).show(ctx,|ui|{
 let screen=ctx.screen_rect();
 ui.allocate_rect(screen,Sense::click_and_drag());
 ui.painter().rect_filled(screen,0.,Color32::from_black_alpha(148));
 let rect=Rect::from_center_size(screen.center(),Vec2::new(372.,230.));
 ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect),|ui|{
 block().show(ui,|ui|{
 ui.set_width(346.);ui.spacing_mut().item_spacing.y=10.;
 ui.label(RichText::new(tr!("기존 하단 두 점을 교체할까요?","Replace the lower pair?")).size(18.).strong().color(INK));
 muted(ui,tr!("새 두 점을 모두 찍은 뒤 적용됩니다. 원래 점은 복원할 수 있습니다.","Changes apply after both clicks. You can restore the original pair."));
 if wide(ui,tr!("교체하기  ·  HAA와 HAR 재계산","Replace points · Update HAA and HAR")){choice=Some(true);}
 if button(ui,tr!("기존 축 유지  ·  HAR만 재계산","Keep axis · Update HAR only"),false,346.){choice=Some(false);}
 cancel=ui.button(tr!("취소","Cancel")).clicked();
 });
 });
 });
        if let Some(replace) = choice {
            self.begin_heel_step(Pick(Width));
            self.heel.replace_next = replace;
            self.set_tool(Tool::Heel(Width));
        } else if cancel {
            self.heel.ask_width = false;
        }
    }
    pub(in crate::app) fn heel_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = Vec2::new(7., 7.);
        ui.spacing_mut().button_padding = Vec2::new(8., 5.);
        ui.add_space(7.);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr!("Heel 측정", "Heel measurements"))
                    .size(20.)
                    .strong()
                    .color(INK),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr!("닫기", "Close")).clicked() {
                    self.toggle_heel();
                }
            });
        });
        if self.hip.panel != Some(WorkPanel::Heel) {
            return;
        }
        let k = self.current_akey(self.active);
        let ready = self.current_image(self.active);
        let v = &self.views[self.active];
        let uid = v.series_uid.clone();
        let basis = Basis::of(v);
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "{} / {}    {}",
                    (v.index + 1).min(v.stack.len()),
                    v.stack.len(),
                    v.title
                ))
                .size(12.)
                .color(SUB),
            )
            .truncate(),
        );
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 14.) / 3.;
            ui.add_enabled_ui(ready.is_some(), |ui| {
                if button(ui, tr!("＋ 새 측정", "＋ New"), true, w) {
                    if let Some(key) = k.clone() {
                        self.new_heel(key.clone());
                        if self.rows * self.cols > 1 {
                            self.heel.sweep = Some((self.active, self.rows, self.cols, key, ui.input(|i| i.time)));
                        }
                    }
                }
            });
            if button(ui, tr!("FOOT 열기", "Open"), false, w) {
                self.pick_foot(ui.ctx());
            }
            if button(ui, tr!("FOOT 저장", "Save"), false, w) {
                self.save_foot();
            }
        });
        if !self.heel.notice.is_empty() {
            ui.colored_label(GOLD, &self.heel.notice);
        }
        let Some(k) = k else { return };
        if self.current_akey(self.active).as_ref() != Some(&k) {
            return;
        }
        let active = self.heel.selected(&k);
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt(("heel_controls", &k, active))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(i) = active {
                    if let Some(c) = self.heel.cards.get_mut(&k).and_then(|v| v.get_mut(i)) {
                        let step = self.heel.step.unwrap_or_else(|| c.resume_step());
                        action = edit(
                            ui,
                            c,
                            step,
                            self.tool,
                            i,
                            basis,
                            self.heel.draft.len(),
                            self.heel.editor.missing.last().copied(),
                        );
                    }
                }
                if active.is_none() {
                    block().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.strong(tr!("측정 순서", "Measurement steps"));
                        for (i, s) in STEPS.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{:02}", i + 1))
                                        .color(ACCENT)
                                        .strong(),
                                );
                                ui.label(match s {
                                    Side => tr!("측정할 발", "Foot"),
                                    Direction => tr!("환자 오른쪽 방향", "R orientation"),
                                    Pick(p) => p.label(),
                                    _ => "",
                                });
                            });
                        }
                    });
                }
                ui.add_space(3.);
                ui.label(
                    RichText::new(tr!("측정 결과", "Results"))
                        .strong()
                        .size(16.)
                        .color(INK),
                );
                muted(
                    ui,
                    tr!(
                        "항목을 누르면 영상에서 강조됩니다.  + 외반  /  − 내반",
                        "Click to highlight.  + valgus  /  − varus"
                    ),
                );
                let v = &self.views[self.active];
                let mut count = 0;
                for (idx, key) in v.stack.iter().enumerate() {
                    let Some(cards) = self.heel.cards.get(key) else {
                        continue;
                    };
                    for (n, c) in cards.iter().enumerate() {
                        count += 1;
                        let selected = *key == k && active == Some(n);
                        let r = c.results(self.heel_spacing(key));
                        let heading =
                            format!("{}   ·   Heel {:02}    {}", idx + 1, n + 1, c.side.label());
                        let group = Frame::none()
                            .rounding(9.)
                            .inner_margin(7.)
                            .fill(if selected {
                                TILE
                            } else {
                                Color32::from_rgb(32, 39, 49)
                            })
                            .stroke(Stroke::new(1_f32, if selected { TEAL } else { EDGE }))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(heading).color(INK).strong());
                                    if !c.memo.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&c.memo).color(SUB).small(),
                                            )
                                            .truncate(),
                                        );
                                    }
                                });
                                let metric = result_rows(
                                    ui,
                                    &r,
                                    if selected { self.heel.highlight } else { None },
                                );
                                if r.moment_mm.is_none()
                                    && !c.points[2].is_empty()
                                    && c.lateral().is_some()
                                {
                                    muted(
                                        ui,
                                        tr!(
                                            "HMA · 거리 정보가 필요합니다.",
                                            "HMA requires pixel spacing."
                                        ),
                                    );
                                }
                                metric
                            });
                        let card_rect = group.response.rect;
                        if ui.rect_contains_pointer(card_rect) {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            if group.inner.is_some() || ui.input(|i| i.pointer.primary_clicked()) {
                                action = Some(Action::Show(idx, n, group.inner));
                            }
                        }
                        ui.add_space(3.);
                    }
                }
                if count == 0 {
                    muted(
                        ui,
                        tr!("새 측정을 눌러 시작하세요.", "Choose New to get started."),
                    );
                }
                ui.separator();
                if let Some(uid) = uid {
                    self.foot_patient_ui(ui, &uid, &k);
                }
                muted(
                    ui,
                    tr!(
                        "FOOT에 원본 영상과 환자정보가 포함됩니다.",
                        "FOOT contains source images and patient details."
                    ),
                );
            });
        if let Some(a) = action {
            self.heel_action(&k, a);
        }
    }
}
