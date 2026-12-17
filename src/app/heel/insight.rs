//! Reviews live with the source card. Comparisons are derived, never cached in FOOT.
use super::*;
use egui::{RichText, Ui};
use export::Record;
use std::collections::HashSet;
const TEAL: Color32 = Color32::from_rgb(94, 221, 201);
const METRICS: [Metric; 3] = [Metric::Angle, Metric::Arm, Metric::Ratio];

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
struct Link {
    patient: String,
    visit: String,
    date: String,
    protocol: String,
    load: String,
    reader: String,
    repeat: bool,
    event: String,
    outcome: String,
}
impl Link {
    fn clean(&mut self) {
        for s in [
            &mut self.patient,
            &mut self.visit,
            &mut self.protocol,
            &mut self.reader,
            &mut self.date,
            &mut self.event,
            &mut self.outcome,
        ] {
            *s = s.trim().to_owned();
        }
        self.date = self.date.replace('-', "");
    }
    fn valid(&self) -> bool {
        [&self.patient, &self.visit, &self.protocol, &self.reader]
            .iter()
            .all(|s| !s.trim().is_empty())
            && matches!(self.load.as_str(), "WB" | "NWB")
            && self.date.len() == 8
            && self.date.bytes().all(|b| b.is_ascii_digit())
            && chrono::NaiveDate::parse_from_str(&self.date, "%Y%m%d").is_ok()
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Review {
    id: String,
    at: String,
    formula: u8,
    link: Link,
    side: Laterality,
    right: Option<bool>,
    basis: Basis,
    scale: Option<(f64, f64)>,
    points: [Vec<Point>; 4],
    replace_lower: bool,
    values: [Option<f64>; 3],
}
fn values(c: &Card, scale: Option<(f64, f64)>) -> [Option<f64>; 3] {
    let r = c.results(scale);
    [r.angle_deg, r.moment_mm, r.ratio]
}
impl Review {
    fn new(c: &Card, scale: Option<(f64, f64)>, link: Link) -> Self {
        let now = chrono::Utc::now();
        Self {
            id: c.reviews.first().map(|r| r.id.clone()).unwrap_or_else(|| {
                format!(
                    "{}-{}",
                    std::process::id(),
                    now.timestamp_nanos_opt().unwrap_or_default()
                )
            }),
            at: now.to_rfc3339(),
            formula: 1,
            link,
            side: c.side,
            right: c.right_on_right,
            basis: c.basis,
            scale,
            points: c.points.clone(),
            replace_lower: c.replace_lower,
            values: values(c, scale),
        }
    }
    fn matches(&self, c: &Card, scale: Option<(f64, f64)>) -> bool {
        self.formula == 1
            && self.link.valid()
            && self.side == c.side
            && self.right == c.right_on_right
            && self.basis == c.basis
            && self.points == c.points
            && self.replace_lower == c.replace_lower
            && match (self.scale, scale) {
                (Some((a, b)), Some((x, y))) => {
                    (a - x).abs() <= 1e-9 * x && (b - y).abs() <= 1e-9 * y
                }
                (None, None) => true,
                _ => false,
            }
    }
}
fn eligible(c: &Card) -> bool {
    c.lateral().is_some()
        && c.points[0].len() == 4
        && c.points[1].len() == 4
        && (c.points[3].len() == 2 || (c.points[3].is_empty() && !c.replace_lower))
}
fn current(r: &Record) -> Option<&Link> {
    r.card
        .reviews
        .last()
        .filter(|v| eligible(&r.card) && v.matches(&r.card, r.scale))
        .map(|v| &v.link)
}
fn same_exam(a: &Link, b: &Link) -> bool {
    a.patient == b.patient && a.visit == b.visit && a.date == b.date
}
fn same_protocol(a: &Link, b: &Link) -> bool {
    a.protocol == b.protocol && a.load == b.load
}
fn issues_for(rows: &[Record]) -> Vec<Option<&'static str>> {
    let mut versions = HashMap::new();
    let mut primary = HashMap::new();
    let mut dates = HashMap::new();
    let mut identities = HashMap::new();
    let mut conflicting_people = HashSet::new();
    let mut conflicting_dates = HashSet::new();
    let links: Vec<_> = rows.iter().map(current).collect();
    let key = |r: &Record, l: &Link| {
        (
            l.patient.clone(),
            l.visit.clone(),
            l.protocol.clone(),
            l.load.clone(),
            r.card.side == Laterality::Rt,
        )
    };
    for (r, l) in rows.iter().zip(&links) {
        let Some(l) = l else { continue };
        *versions
            .entry(&r.card.reviews.last().unwrap().id)
            .or_insert(0) += 1;
        if !l.repeat {
            *primary.entry(key(r, l)).or_insert(0) += 1;
        }
        let exam = (&l.patient, &l.visit);
        if dates.insert(exam, &l.date).is_some_and(|d| d != &l.date) {
            conflicting_dates.insert(exam);
        }
        for (j, value) in [&r.patient.id, &r.patient.birth].into_iter().enumerate() {
            if !value.is_empty()
                && identities
                    .insert((&l.patient, j), value)
                    .is_some_and(|old| old != value)
            {
                conflicting_people.insert(&l.patient);
            }
        }
    }
    rows.iter()
        .zip(&links)
        .map(|(r, l)| {
            let Some(l) = l else {
                return Some(if r.card.reviews.is_empty() {
                    tr!("연결 대기", "Unlinked")
                } else {
                    tr!("재확인 필요", "Recheck")
                });
            };
            if versions[&r.card.reviews.last().unwrap().id] > 1 {
                return Some(tr!("동일 카드 중복", "Duplicate card"));
            }
            if conflicting_people.contains(&l.patient) {
                return Some(tr!("환자정보 충돌", "Identity conflict"));
            }
            if conflicting_dates.contains(&(&l.patient, &l.visit)) {
                return Some(tr!("검사일 충돌", "Date conflict"));
            }
            if !l.repeat && primary[&key(r, l)] > 1 {
                return Some(tr!("대표 중복", "Multiple primary cards"));
            }
            None
        })
        .collect()
}
fn delta(a: &Record, b: &Record) -> [Result<f64, &'static str>; 3] {
    let (Some(x), Some(y)) = (current(a), current(b)) else {
        return [Err(tr!("미확인", "Unverified")); 3];
    };
    if !same_protocol(x, y) {
        return [Err(tr!("촬영 조건 다름", "Protocol mismatch")); 3];
    }
    let (u, v) = (values(&a.card, a.scale), values(&b.card, b.scale));
    std::array::from_fn(|i| {
        if i == 0 && a.card.replace_lower != b.card.replace_lower {
            return Err(tr!("축 기준 다름", "Axis mismatch"));
        }
        if i == 2 && a.card.points[3].is_empty() != b.card.points[3].is_empty() {
            return Err(tr!("폭 기준 다름", "Width mismatch"));
        }
        match (u[i], v[i]) {
            (Some(l), Some(r)) => Ok(l - r),
            _ => Err(if i == 1 && (a.scale.is_none() || b.scale.is_none()) {
                tr!("보정 필요", "No scale")
            } else {
                tr!("점 누락", "Missing point")
            }),
        }
    })
}
fn fmt(n: f64, i: usize, diff: bool) -> String {
    match (i, diff) {
        (0, _) => format!("{n:+.2}°"),
        (1, _) => format!("{n:+.2} mm"),
        (_, true) => format!("{n:+.3}"),
        _ => format!("{n:.3}"),
    }
}
fn caption(r: &Record) -> String {
    let code = r
        .card
        .reviews
        .last()
        .map(|v| format!("{} · {} · {}", v.link.patient, v.link.date, v.link.visit))
        .unwrap_or_else(|| format!("{}  {}", r.patient.name, r.patient.date));
    format!(
        "{}   {}   {}  #{} / {:02}",
        r.card.side.label(),
        code,
        r.source,
        r.frame + 1,
        r.n + 1
    )
}
#[derive(Default)]
pub(super) struct Dashboard {
    open: bool,
    page: usize,
    selection: Option<(AKey, usize)>,
    link: Link,
    confirmed: bool,
    checked: Option<Review>,
    filter: String,
    metric: usize,
    tolerance: String,
    notice: String,
    other_side: bool,
}
fn pages() -> [&'static str; 6] {
    [
        tr!("환자 연결", "Patient"),
        tr!("좌우 비교", "Bilateral"),
        tr!("추적 변화", "Timeline"),
        tr!("유사 사례", "Cohort"),
        tr!("측정 품질", "Quality"),
        tr!("연구 자료", "Research"),
    ]
}
fn field(ui: &mut Ui, title: &str, s: &mut String, hint: &str) {
    ui.label(title);
    ui.add_sized(
        [205., 26.],
        egui::TextEdit::singleline(s)
            .hint_text(hint)
            .desired_width(197.)
            .char_limit(96),
    );
}
impl Dashboard {
    fn select(&mut self, r: &Record) {
        self.selection = Some((r.key.clone(), r.n));
        self.checked = None;
        self.confirmed = false;
        self.notice.clear();
        self.link = r
            .card
            .reviews
            .last()
            .map(|v| v.link.clone())
            .unwrap_or_else(|| Link {
                date: r.patient.date.clone(),
                ..Default::default()
            });
    }
    fn form(&mut self, ui: &mut Ui, r: &Record) -> bool {
        if self
            .checked
            .as_ref()
            .is_some_and(|v| v.link.valid() && !v.matches(&r.card, r.scale))
        {
            self.confirmed = false;
            self.checked = None;
        }
        let old = self.link.clone();
        let l = &mut self.link;
        ui.label(tr!("양발은 같은 환자 코드와 검사 코드를 사용하세요. 추적 검사에는 새 검사 코드를 입력하세요.","Use the same patient and visit codes for both feet. Use a new visit code for follow-up."));
        egui::Grid::new("patient_fields")
            .num_columns(4)
            .spacing([15., 9.])
            .show(ui, |ui| {
                field(
                    ui,
                    tr!("환자 가명 코드", "Patient code"),
                    &mut l.patient,
                    "SITE-P001",
                );
                field(ui, tr!("검사 코드", "Visit"), &mut l.visit, "V01");
                ui.end_row();
                field(ui, tr!("검사일", "Date"), &mut l.date, "YYYYMMDD");
                field(ui, tr!("측정자 코드", "Reader"), &mut l.reader, "R01");
                ui.end_row();
                field(
                    ui,
                    tr!("촬영법", "Protocol"),
                    &mut l.protocol,
                    "Hindfoot alignment view",
                );
                ui.label(tr!("체중부하", "Load"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut l.load, "WB".into(), tr!("부하", "WB"));
                    ui.selectable_value(&mut l.load, "NWB".into(), tr!("비부하", "NWB"));
                });
                ui.end_row();
                field(
                    ui,
                    tr!("시술·시점", "Event"),
                    &mut l.event,
                    tr!("선택 · 수술 후 6주", "Optional"),
                );
                field(
                    ui,
                    tr!("기능·통증", "Outcome"),
                    &mut l.outcome,
                    tr!("선택 · 척도와 점수", "Optional"),
                );
                ui.end_row();
            });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut l.repeat, false, tr!("대표 측정", "Primary"));
            ui.selectable_value(
                &mut l.repeat,
                true,
                tr!("반복 측정 · 품질 검토용", "Repeat · quality only"),
            );
        });

        if old != *l {
            self.confirmed = false;
        }
        let mut test = l.clone();
        test.clean();
        if !eligible(&r.card) {
            ui.colored_label(
                GOLD,
                tr!(
                    "좌우 방향과 경골·종골 마커를 먼저 완성하세요.",
                    "Finish side, direction and both axes."
                ),
            );
        } else if !test.valid() {
            ui.colored_label(
                GOLD,
                tr!(
                    "필수 항목 6개와 유효한 검사일을 확인하세요.",
                    "Complete all six fields and check the date."
                ),
            );
        }
        ui.checkbox(&mut self.confirmed,tr!("환자, 검사, 좌우 표식 및 거리 보정 상태를 원본과 대조했습니다.","I verified identity, visit, side, orientation and scale status against the source."));
        ui.add_enabled(
            self.confirmed && eligible(&r.card) && test.valid(),
            egui::Button::new(tr!("확인한 측정판 등록", "Register reviewed version"))
                .fill(Color32::from_rgb(13, 108, 114))
                .min_size(Vec2::new(198., 34.)),
        )
        .clicked()
    }
}

fn research(rows: &[Record], ids: &[usize]) -> String {
    let mut csv=String::from("\u{feff}PatientCode,Visit,Date,Protocol,Load,Reader,Side,CardID,Version,ReviewedUTC,Formula,Axis,Width,RowMM,ColumnMM,HAA_deg,HMA_mm,HAR,HMA_status,PatientRight,Frame,Card\r\n");
    for &i in ids {
        let r = &rows[i];
        let Some(l) = current(r) else { continue };
        if l.repeat {
            continue;
        }
        let v = r.card.reviews.last().unwrap();
        let [a, m, h] =
            values(&r.card, r.scale).map(|n| n.map(|v| v.to_string()).unwrap_or_default());
        let fields = [
            l.patient.clone(),
            l.visit.clone(),
            l.date.clone(),
            l.protocol.clone(),
            l.load.clone(),
            l.reader.clone(),
            r.card.side.label().into(),
            v.id.clone(),
            r.card.reviews.len().to_string(),
            v.at.clone(),
            v.formula.to_string(),
            if r.card.replace_lower {
                "maximum"
            } else {
                "original"
            }
            .into(),
            if r.card.points[3].is_empty() {
                "estimated"
            } else {
                "maximum"
            }
            .into(),
            r.scale.map(|s| s.0.to_string()).unwrap_or_default(),
            r.scale.map(|s| s.1.to_string()).unwrap_or_default(),
            a,
            m,
            h,
            if r.card.points[2].is_empty() {
                "missing_point"
            } else if r.scale.is_none() {
                "missing_scale"
            } else {
                "ok"
            }
            .into(),
            if r.card.right_on_right == Some(true) {
                "right"
            } else {
                "left"
            }
            .into(),
            (r.frame + 1).to_string(),
            (r.n + 1).to_string(),
        ];
        csv.push_str(
            &fields
                .iter()
                .map(|s| export::csv_field(s))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push_str("\r\n");
    }
    csv
}
fn show_values(ui: &mut Ui, r: &Record, idx: usize, go: &mut Option<(usize, Option<Metric>)>) {
    ui.horizontal_wrapped(|ui| {
        for (j, n) in values(&r.card, r.scale).into_iter().enumerate() {
            let m = METRICS[j];
            let text = n.map(|v| fmt(v, j, false)).unwrap_or_else(|| "—".into());
            if ui
                .add_sized(
                    [144., 35.],
                    egui::Button::new(
                        RichText::new(format!("{}   {}", m.code(), text))
                            .strong()
                            .color(m.color()),
                    ),
                )
                .clicked()
            {
                *go = Some((idx, Some(m)));
            }
        }
        if ui.button(tr!("원본 영상", "Source")).clicked() {
            *go = Some((idx, None));
        }
    });
}
fn compare(
    ui: &mut Ui,
    rows: &[Record],
    a: usize,
    b: usize,
    target: usize,
    go: &mut Option<(usize, Option<Metric>)>,
) {
    let r = &rows[target];
    let Some(l) = current(r) else { return };
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(format!(
                "{}   ·   {}   {}   {}   {}",
                caption(r),
                l.protocol,
                l.load,
                l.event,
                l.outcome
            ))
            .strong(),
        );
        show_values(ui, r, target, go);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(TEAL, "Δ");
            for (i, n) in delta(&rows[a], &rows[b]).into_iter().enumerate() {
                let s = n.map(|v| fmt(v, i, true)).unwrap_or_else(str::to_owned);
                ui.add_sized(
                    [157., 23.],
                    egui::Label::new(format!("{}   {}", METRICS[i].code(), s)),
                );
            }
        });
    });
}
impl Dashboard {
    fn comparisons(
        &mut self,
        ui: &mut Ui,
        rows: &[Record],
        ids: &[usize],
        i: usize,
        go: &mut Option<(usize, Option<Metric>)>,
    ) {
        let r = &rows[i];
        let Some(l) = current(r).filter(|l| !l.repeat && ids.contains(&i)) else {
            ui.colored_label(
                GOLD,
                tr!(
                    "환자 연결에서 충돌 없는 대표 측정을 등록하세요.",
                    "Register a verified primary record first."
                ),
            );
            return;
        };
        let mut candidates: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&j| j != i && current(&rows[j]).is_some_and(|b| !b.repeat))
            .collect();
        match self.page {
            1 => {
                ui.heading(tr!("좌우 차이   ·   Rt − Lt", "Bilateral   ·   Rt − Lt"));
                candidates.retain(|&j| {
                    same_exam(l, current(&rows[j]).unwrap()) && rows[j].card.side != r.card.side
                });
            }
            2 => {
                ui.heading(tr!(
                    "같은 발의 변화   ·   추적 − 선택한 기준 검사",
                    "Same foot   ·   follow-up − selected baseline"
                ));
                candidates.retain(|&j| {
                    let b = current(&rows[j]).unwrap();
                    b.patient == l.patient && b.date > l.date && r.card.side == rows[j].card.side
                });
                candidates.sort_by_key(|&j| &current(&rows[j]).unwrap().date);
            }
            _ => {
                ui.heading(tr!(
                    "다른 환자의 유사 사례   ·   사례 − 기준",
                    "Other patients   ·   case − reference"
                ));
                ui.horizontal_wrapped(|ui| {
                    for (j, m) in METRICS.iter().enumerate() {
                        ui.selectable_value(&mut self.metric, j, m.code());
                    }
                    ui.label(tr!("허용 차이", "Tolerance"));
                    ui.add(egui::TextEdit::singleline(&mut self.tolerance).desired_width(70.));
                    ui.label(["°", "mm", tr!("비율", "ratio")][self.metric]);
                    ui.checkbox(&mut self.other_side, tr!("반대 발 포함", "Both sides"));
                });
                let Some(t) = self
                    .tolerance
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite() && *x >= 0.)
                else {
                    ui.label(tr!(
                        "0 이상의 허용 차이를 입력하세요.",
                        "Enter a nonnegative tolerance."
                    ));
                    return;
                };
                let d = |j: usize| {
                    delta(&rows[j], r)[self.metric]
                        .map(f64::abs)
                        .unwrap_or(f64::INFINITY)
                };
                candidates.retain(|&j| {
                    current(&rows[j]).unwrap().patient != l.patient
                        && (self.other_side || rows[j].card.side == r.card.side)
                        && d(j) <= t
                });
                candidates.sort_by(|&a, &b| d(a).total_cmp(&d(b)));
            }
        }
        ui.label(tr!(
            "같은 촬영법과 부하 조건에서만 차이를 계산합니다. HAR은 비율 차이입니다.",
            "Deltas require matching protocol and loading. HAR is a ratio difference."
        ));
        if candidates.is_empty() {
            ui.colored_label(
                GOLD,
                tr!(
                    "조건에 맞는 대표 측정이 없습니다. 다른 검사 파일과 연결 상태를 확인하세요.",
                    "No matching primary records. Check files and links."
                ),
            );
            return;
        }
        ui.label(trf!(
            "{}건 · 수치를 누르면 영상에서 강조됩니다.",
            "{} records · Click values to highlight.",
            candidates.len()
        ));
        if self.page == 2 {
            trend(ui, rows, i, &candidates, go);
        }
        for j in candidates {
            let (a, b) = if self.page == 1 && r.card.side == Laterality::Rt {
                (i, j)
            } else {
                (j, i)
            };
            compare(ui, rows, a, b, j, go);
        }
    }
    fn quality(
        &self,
        ui: &mut Ui,
        rows: &[Record],
        ids: &[usize],
        i: usize,
        go: &mut Option<(usize, Option<Metric>)>,
    ) {
        let r = &rows[i];
        ui.heading(tr!("확인 이력과 반복 측정", "Review history and repeats"));
        if r.card.reviews.is_empty() {
            ui.label(tr!("아직 확인 이력이 없습니다.", "No reviews yet."));
        }
        for (idx, v) in r.card.reviews.iter().enumerate().rev() {
            let line = v
                .values
                .into_iter()
                .enumerate()
                .map(|(j, n)| n.map(|x| fmt(x, j, false)).unwrap_or_else(|| "—".into()))
                .collect::<Vec<_>>()
                .join("    ");
            ui.collapsing(
                format!(
                    "v{}   {}   {}   {}   {}",
                    idx + 1,
                    v.at,
                    v.link.reader,
                    v.side.label(),
                    line
                ),
                |ui| {
                    ui.label(format!(
                        "{} · {} · {} · {} · {} · {}",
                        v.link.patient,
                        v.link.visit,
                        v.link.date,
                        v.link.protocol,
                        v.link.load,
                        v.link.event
                    ));
                    ui.label(format!(
                        "{}   ·   mm/px {:?}   ·   R → {}   ·   {}",
                        v.link.outcome,
                        v.scale,
                        if v.right == Some(true) { "R" } else { "L" },
                        if v.replace_lower {
                            "HAA + HAR"
                        } else {
                            "Original axis"
                        }
                    ));
                    for p in PARTS {
                        ui.label(format!("{}  {:?}", p.label(), v.points[p as usize]));
                    }
                },
            );
        }
        if !ids.contains(&i) {
            return;
        }
        let Some(l) = current(r) else { return };
        ui.separator();
        ui.label(tr!(
            "동일 검사·같은 발   |   다른 측정 − 선택 측정",
            "Same exam and foot   |   other − selected"
        ));
        let mut n = 0;
        for &j in ids {
            let Some(b) = current(&rows[j]) else { continue };
            if i == j
                || !same_exam(l, b)
                || !same_protocol(l, b)
                || r.card.side != rows[j].card.side
            {
                continue;
            }
            n += 1;
            ui.label(format!(
                "{}  ·  {}",
                b.reader,
                if b.reader == l.reader {
                    tr!("동일 측정자", "Same reader")
                } else {
                    tr!("다른 측정자", "Other reader")
                }
            ));
            compare(ui, rows, j, i, j, go);
        }
        if n == 0 {
            ui.label(tr!(
                "같은 조건의 반복 측정이 없습니다.",
                "No matching repeats."
            ));
        }
    }
    fn research_ui(&mut self, ui: &mut Ui, rows: &[Record], ids: &[usize]) {
        let primary: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&j| !current(&rows[j]).unwrap().repeat)
            .collect();
        let patients = primary
            .iter()
            .map(|&j| &current(&rows[j]).unwrap().patient)
            .collect::<HashSet<_>>();
        ui.heading(tr!(
            "열린 전체 검사 · 연구용 CSV",
            "Research CSV · all open studies"
        ));
        ui.label(trf!(
            "환자 {}명   ·   대표 측정 {}건   ·   반복·미확인·충돌 제외 {}건",
            "{} patients   ·   {} primary records   ·   {} excluded",
            patients.len(),
            primary.len(),
            rows.len() - primary.len()
        ));
        for (j, m) in METRICS.iter().enumerate() {
            let n = primary
                .iter()
                .filter(|&&i| values(&rows[i].card, rows[i].scale)[j].is_some())
                .count();
            ui.label(format!("{}    {}/{}", m.code(), n, primary.len()));
        }
        ui.label(tr!("이름, 병원 ID, 파일명, 자유기록은 제외합니다. 가명 코드와 검사일은 포함되므로 파일을 보호하세요.","Excludes names, hospital IDs, filenames and free text. Protect codes and dates."));
        if ui
            .add_enabled(
                !primary.is_empty(),
                egui::Button::new(tr!("대표 측정 CSV 저장", "Export primary records")),
            )
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("CSV", &["csv"])
                .set_file_name("Foot-research.csv")
                .save_file()
            {
                self.notice = match crate::hip::atomic(&path, research(rows, &primary).as_bytes()) {
                    Ok(()) => tr!("CSV 저장 완료", "CSV saved").into(),
                    Err(e) => e,
                };
            }
        }
    }
}

impl ViewerApp {
    pub(in crate::app) fn open_insight(&mut self, page: usize) {
        self.heel.insight.open = true;
        self.heel.insight.page = page;
        self.heel.list_open = false;
        self.views[self.active].playing = false;
        if let Some(sel) = self.heel.focus.clone() {
            if self.heel.insight.selection.as_ref() != Some(&sel) {
                if let Some(r) = self
                    .collect_records(true)
                    .iter()
                    .find(|r| r.key == sel.0 && r.n == sel.1)
                {
                    self.heel.insight.select(r);
                }
            }
        }
    }
    pub(in crate::app) fn insight_window(&mut self, ctx: &egui::Context) {
        if !self.heel.insight.open {
            return;
        }
        let rows = self.collect_records(true);
        let mut open = true;
        let mut go = None;
        let mut approve = None;
        let mut save = None;
        let mut pick = false;
        let d = &mut self.heel.insight;
        let mut i = rows
            .iter()
            .position(|r| {
                d.selection
                    .as_ref()
                    .is_some_and(|(k, n)| *k == r.key && *n == r.n)
            })
            .unwrap_or_else(|| {
                if let Some(r) = rows.first() {
                    d.select(r);
                }
                0
            });
        let issues = issues_for(&rows);
        let ids: Vec<_> = (0..rows.len()).filter(|&j| issues[j].is_none()).collect();
        egui::Window::new("Foot   /   Insight").id("foot_insight".into()).open(&mut open)
        .default_width(798.).min_width(360.).default_pos(Pos2::new(205.,135.)).show(ctx,|ui|{
            ui.visuals_mut().override_text_color=Some(Color32::from_rgb(217,228,238));
            ui.spacing_mut().item_spacing=Vec2::new(9.,7.);
            ui.horizontal_wrapped(|ui|{
                for (j,title) in pages().iter().enumerate(){
                    if ui.selectable_value(&mut d.page,j,RichText::new(*title).strong().size(15.)).clicked(){d.notice.clear();}
                }
            });
            ui.separator();
            if rows.is_empty(){
                ui.label(tr!("Heel 측정 카드를 만들거나, 비교할 FOOT 파일들을 함께 여세요.","Measure a heel or open one or more FOOT archives."));
                pick=ui.button(tr!("FOOT 파일 열기","Open FOOT")).clicked();
                return
            }
            egui::ScrollArea::both().id_salt(("insight",d.page)).max_height((ctx.screen_rect().height()-265.).max(180.)).show(ui,|ui|{
                ui.set_min_width(650.);
                ui.horizontal(|ui|{
                    ui.label(tr!("기준 카드","Reference"));
                    egui::ComboBox::from_id_salt("reference").width(470.).selected_text(caption(&rows[i])).show_ui(ui,|ui|{
                        ui.add(egui::TextEdit::singleline(&mut d.filter).hint_text(tr!("환자·검사·파일 검색","Filter records")));
                        for (j,r) in rows.iter().enumerate(){
                            let name=format!("{}   |   {}",caption(r),issues[j].unwrap_or(if current(r).is_some_and(|l|l.repeat){tr!("반복","Repeat")}else{tr!("대표","Primary")}));
                            if name.to_lowercase().contains(&d.filter.trim().to_lowercase()) && ui.selectable_label(i==j,name).clicked(){
                                d.select(r);i=j;d.filter.clear();
                            }
                        }
                    });
                    if ui.button("◀").clicked(){i=(i+rows.len()-1)%rows.len();d.select(&rows[i]);}
                    if ui.button("▶").clicked(){i=(i+1)%rows.len();d.select(&rows[i]);}
                    ui.label(format!("{} / {}",i+1,rows.len()));
                });
                let r=&rows[i];
                ui.horizontal_wrapped(|ui|{
                    ui.colored_label(if issues[i].is_some(){GOLD}else{TEAL},issues[i].unwrap_or(if current(r).is_some_and(|l|l.repeat){tr!("반복 측정","Repeat")}else{tr!("대표 측정","Primary")}));
                    ui.strong(format!("{}  {}  {}   ·   {}",r.patient.name,r.patient.id,r.patient.date,r.card.side.label()));
                    if let Some(l)=current(r){ui.label(format!("{}   {}   {}   {}   {}",l.protocol,l.load,l.reader,l.event,l.outcome));}
                });
                show_values(ui,r,i,&mut go);
                ui.horizontal_wrapped(|ui|{
                    ui.label(if r.card.replace_lower{tr!("종골축 · 최대폭","Axis · maximum")}else{tr!("종골축 · 원래 두 점","Axis · original")});
                    ui.label(if r.card.points[3].is_empty(){tr!("HAR · 추정","HAR · estimated")}else{tr!("HAR · 최대폭","HAR · maximum")});
                    if let Some((y,x))=r.scale{ui.label(format!("mm/px   {:.5} × {:.5}",y,x));}else{ui.colored_label(GOLD,tr!("거리 보정 없음","No scale"));}
                });
                ui.separator();
                match d.page{
                    0=>{
                        let peer=rows.iter().enumerate().find(|(j,b)|*j!=i && ids.contains(j) && b.key==r.key && b.card.side!=r.card.side && current(b).is_some_and(|l|!l.repeat));
                        if let Some((_,peer))=peer{
                            let link=current(peer).unwrap();
                            if ui.button(trf!("같은 영상 반대 발에서 가져오기   ·   {}   /   {}","Use other foot on this image   ·   {}   /   {}",link.patient,link.visit)).clicked(){
                                d.link=Link{event:String::new(),outcome:String::new(),..link.clone()};
                                d.confirmed=false;
                            }
                        }
                        if d.form(ui,r){approve=Some(i);}
                        if d.confirmed && d.checked.is_none(){
                            let mut link=d.link.clone(); link.clean();
                            d.checked=Some(Review::new(&r.card,r.scale,link));
                        } else if !d.confirmed{d.checked=None;}
                        ui.separator();
                        ui.horizontal_wrapped(|ui|{
                            if ui.button(tr!("이 시리즈 FOOT 저장","Save this series")).clicked(){save=Some(i);}
                            ui.label(tr!("등록 후 시리즈별로 저장하세요. 비교 시 저장한 파일을 함께 엽니다.","Save each series after review. Reopen files together to compare."));
                        });
                    }
                    1..=3=>d.comparisons(ui,&rows,&ids,i,&mut go),
                    4=>d.quality(ui,&rows,&ids,i,&mut go),
                    _=>d.research_ui(ui,&rows,&ids),
                }
                if !d.notice.is_empty(){ui.colored_label(TEAL,&d.notice);}
            });
        });
        d.open = open;
        if let Some(j) = approve {
            let r = &rows[j];
            d.link.clean();
            let v = Review::new(&r.card, r.scale, d.link.clone());
            if let Some(card) = self
                .heel
                .cards
                .get_mut(&r.key)
                .and_then(|cs| cs.get_mut(r.n))
            {
                if current(r) == Some(&v.link) {
                    d.notice = tr!("이미 같은 내용으로 확인했습니다.", "Already reviewed.").into();
                } else {
                    card.reviews.push(v);
                    d.notice = tr!(
                        "등록했습니다. FOOT 저장으로 이력을 보관하세요.",
                        "Registered. Save FOOT to preserve the history."
                    )
                    .into();
                }
            }
            d.confirmed = false;
        }
        if let Some((j, metric)) = go {
            self.heel.insight.open = false;
            self.reveal_heel(rows[j].clone());
            self.heel.highlight = metric;
        } else if let Some(j) = save {
            self.reveal_heel(rows[j].clone());
            self.heel.insight.notice = match self.write_foot(None) {
                Ok(Some(p)) => trf!("저장 완료 · {}", "Saved · {}", crate::hip::name(&p)),
                Ok(None) => tr!("저장 취소", "Save cancelled").into(),
                Err(e) => e,
            };
        } else if pick {
            self.heel.insight.open = false;
            self.pick_foot(ctx);
        }
    }
}

// Dates are spaced by elapsed days. A missing or incompatible observation breaks the line.
fn trend(
    ui: &mut Ui,
    rows: &[Record],
    base: usize,
    followups: &[usize],
    go: &mut Option<(usize, Option<Metric>)>,
) {
    let day = |j: usize| {
        chrono::NaiveDate::parse_from_str(&current(&rows[j]).unwrap().date, "%Y%m%d").unwrap()
    };
    let start = day(base);
    let days = (day(*followups.last().unwrap()) - start).num_days().max(1) as f32;
    ui.label(tr!(
        "기준 검사 대비 변화 · 가로축은 경과일입니다. 점을 누르면 원본으로 이동합니다.",
        "Change from baseline by elapsed day. Click a point to review its source."
    ));
    for (k, m) in METRICS.into_iter().enumerate() {
        let pts: Vec<_> = std::iter::once(base)
            .chain(followups.iter().copied())
            .map(|j| (j, delta(&rows[j], &rows[base])[k].ok()))
            .collect();
        if pts.iter().skip(1).all(|(_, x)| x.is_none()) {
            continue;
        }
        let extent = pts
            .iter()
            .filter_map(|p| p.1)
            .map(f64::abs)
            .fold(0.001, f64::max);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 70.), egui::Sense::click());
        let p = ui.painter();
        p.rect_filled(rect, 5., Color32::from_rgb(22, 30, 40));
        let y = rect.center().y;
        let left = rect.left() + 110.;
        let right = rect.right() - 102.;
        p.text(
            Pos2::new(rect.left() + 9., y),
            egui::Align2::LEFT_CENTER,
            m.code(),
            FontId::proportional(15.),
            m.color(),
        );
        p.line_segment(
            [Pos2::new(left, y), Pos2::new(right, y)],
            Stroke::new(1_f32, Color32::GRAY),
        );
        let mut last = None;
        for (j, x) in pts {
            let Some(v) = x else {
                last = None;
                continue;
            };
            let elapsed = (day(j) - start).num_days();
            let q = Pos2::new(
                left + (right - left) * elapsed as f32 / days,
                y - 22. * (v / extent) as f32,
            );
            if let Some(prev) = last {
                p.line_segment([prev, q], Stroke::new(1.8_f32, m.color()));
            }
            p.circle_filled(q, 4., m.color());
            if response
                .hover_pos()
                .is_some_and(|pos| pos.distance(q) < 10.)
            {
                response.clone().on_hover_text(format!(
                    "{}  ·  +{} d   Δ {}",
                    caption(&rows[j]),
                    elapsed,
                    fmt(v, k, true)
                ));
                if response.clicked() {
                    *go = Some((j, Some(m)));
                }
            }
            if Some(&j) == followups.last() {
                p.text(
                    Pos2::new(right + 9., y),
                    egui::Align2::LEFT_CENTER,
                    fmt(v, k, true),
                    FontId::proportional(13.),
                    m.color(),
                );
            }
            last = Some(q);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(side: Laterality) -> Record {
        let mut card = super::super::tests::sample();
        card.side = side;
        let scale = Some((1., 1.));
        let l = Link {
            patient: "P01".into(),
            visit: "V01".into(),
            protocol: "A".into(),
            date: "20261217".into(),
            reader: "R1".into(),
            load: "WB".into(),
            ..Default::default()
        };
        let mut rev = Review::new(&card, scale, l);
        rev.id = side.label().into();
        card.reviews.push(rev);
        Record {
            uid: "UID".into(),
            frame: 0,
            key: (ImgKey::Demo(0), 0),
            n: 0,
            patient: archive::Patient {
                name: "PRIVATE".into(),
                id: "HOSPITAL".into(),
                ..Default::default()
            },
            card,
            source: "secret.jpg".into(),
            wl: None,
            invert: false,
            scale,
        }
    }
    #[test]
    fn bilateral_and_quality() {
        let r = example(Laterality::Rt);
        let mut l = example(Laterality::Lt);
        assert_eq!(issues_for(&[r.clone(), l.clone()]), vec![None, None]);
        assert_eq!(delta(&r, &l)[1], Ok(10.));
        assert_eq!(delta(&r, &l)[2], Ok(-0.5));
        l.card.reviews[0].link.load = "NWB".into();
        assert!(delta(&r, &l).iter().all(Result::is_err));
        l.card.reviews[0].link.load = "WB".into();
        l.scale = None;
        l.card.reviews[0].scale = None;
        assert!(delta(&r, &l)[0].is_ok() && delta(&r, &l)[1].is_err());
        l.card.points[3] = vec![[11., 29.], [35., 29.]];
        l.card.reviews[0].points = l.card.points.clone();
        assert!(delta(&r, &l)[2].is_err());
        l.card.replace_lower = true;
        l.card.reviews[0].replace_lower = true;
        assert!(delta(&r, &l)[0].is_err());
    }
    #[test]
    fn duplicate_and_invalid_review_excluded() {
        let r = example(Laterality::Rt);
        let mut b = r.clone();
        assert!(issues_for(&[r.clone(), b.clone()])
            .iter()
            .all(Option::is_some));
        b.card.reviews[0].id = "other".into();
        assert!(issues_for(&[r.clone(), b.clone()])
            .iter()
            .all(Option::is_some));
        b.card.reviews[0].link.repeat = true;
        assert!(issues_for(&[r.clone(), b.clone()])
            .iter()
            .all(Option::is_none));
        b.patient.id = "different".into();
        assert!(issues_for(&[r.clone(), b.clone()])
            .iter()
            .all(Option::is_some));
        b.patient.id.clear();
        b.card.reviews[0].link.date = "20260101".into();
        assert!(issues_for(&[r.clone(), b.clone()])
            .iter()
            .all(Option::is_some));
        b.card.reviews[0].link.date = "20260229".into();
        assert!(current(&b).is_none());
        let mut a = r.clone();
        a.card.points[2][0][0] += 1.;
        assert!(current(&a).is_none());
        a = r.clone();
        a.scale = Some((0.4, 0.4));
        assert!(current(&a).is_none());
        a = r.clone();
        a.card.right_on_right = Some(false);
        assert!(current(&a).is_none());
    }
    #[test]
    fn research_omits_identifiers_and_repeats() {
        let mut a = example(Laterality::Rt);
        a.card.reviews[0].link.event = "SECRET NOTE".into();
        let mut b = example(Laterality::Lt);
        b.card.reviews[0].link.repeat = true;
        let csv = research(&[a, b], &[0, 1]);
        assert_eq!(csv.lines().count(), 2);
        for needle in ["PRIVATE", "HOSPITAL", "secret.jpg", "SECRET NOTE"] {
            assert!(!csv.contains(needle))
        }
    }
    #[test]
    fn archived_reviews_reopen_and_render_all_pages() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        image::GrayImage::new(64, 64).save(&file).unwrap();
        let ctx = egui::Context::default();
        let mut app = ViewerApp::new(ctx.clone(), None, vec![], None, (1, 1), 0);
        app.lib
            .insert(crate::library::files::read_header(&file).unwrap());
        app.assign(0, app.lib.all_series()[0]);
        let k = app.current_akey(0).unwrap();
        app.calibration.scales.insert(k.clone(), 1.);
        let r = example(Laterality::Rt);
        let l = example(Laterality::Lt);
        let mut next = r.clone();
        next.card.reviews[0].id = "follow".into();
        next.card.reviews[0].link.date = "20270105".into();
        next.card.reviews[0].link.visit = "visit2".into();
        app.heel.cards.insert(k, vec![r.card, l.card, next.card]);
        let file = dir.path().join("archive.foot");
        app.write_foot(Some(file.clone())).unwrap();
        app.cmd_close_all();
        app.open_foot(&file).unwrap();
        let rows = app.collect_records(true);
        assert_eq!(issues_for(&rows), vec![None; 3]);
        for page in 0..6 {
            app.open_insight(page);
            app.heel.insight.select(&rows[0]);
            let _ = ctx.run(Default::default(), |ctx| app.insight_window(ctx));
        }
    }
}
