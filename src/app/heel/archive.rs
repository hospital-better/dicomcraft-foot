use super::*;
use crate::{dicom_load::Header, hip, hip_zip as zip, library::files, roi_file};
use std::{io::Read, path::Path};

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Patient {
    pub(super) name: String,
    pub(super) id: String,
    pub(super) birth: String,
    pub(super) age: String,
    pub(super) sex: String,
    pub(super) date: String,
}
impl Patient {
    fn from_header(h: &Header) -> Self {
        if h.transfer_syntax == "JPEG" {
            return Self::default();
        }
        let (date, age) = hip::shot(h);
        Self {
            name: h.patient_name.clone(),
            id: h.patient_id.clone(),
            birth: h.birth_date.clone(),
            age,
            sex: h.sex.clone(),
            date,
        }
    }
    fn name(&self, source: &str, sides: &str, frames: usize, count: usize) -> String {
        let stem = Path::new(source)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let name = if self.name.trim().is_empty() {
            &stem[..]
        } else {
            &self.name
        };
        let parts = [
            name,
            &self.id,
            &self.birth,
            &self.age,
            &self.sex,
            &self.date,
        ]
        .map(|s| hip::clean(s).chars().take(24).collect::<String>());
        format!(
            "{}-{sides}-Heel-{frames}img-{count}cards-{}.foot",
            parts.join("-"),
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        )
    }
}
#[derive(Serialize, Deserialize)]
struct Source {
    name: String,
    jpeg: bool,
    frames: u32,
}
#[derive(Serialize, Deserialize)]
struct Data {
    version: u8,
    patient: Patient,
    sources: Vec<Source>,
    view: hip::ViewState,
    cards: Vec<(usize, Card, Results)>,
    scales: Vec<(usize, f64)>,
    annotations: Vec<hip::Annotation>,
    convention: String,
}
fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut data = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() > limit {
        return Err("FOOT · 256 MiB limit".into());
    }
    Ok(data)
}
fn entry(i: usize, jpeg: bool) -> String {
    format!("images/{i:05}.{}", if jpeg { "jpg" } else { "dcm" })
}
fn identity(h: &Header) -> [String; 5] {
    [
        h.patient_id.clone(),
        h.patient_name.clone(),
        h.birth_date.clone(),
        h.study_uid.clone(),
        h.series_uid.clone(),
    ]
}

#[test]
fn suggested_foot_name_starts_with_patient() {
    let patient = Patient {
        name: "홍/길동".into(),
        id: "012".into(),
        sex: "F".into(),
        date: "20260305".into(),
        age: "25".into(),
        birth: "20010112".into(),
    };
    let name = patient.name("sample.dcm", "Rt", 3, 2);
    assert!(name.starts_with("홍_길동-012-20010112-25-F-20260305-Rt-Heel-3img-2cards-"));
    assert!(name.ends_with(".foot"));
    assert!(Patient::default()
        .name("heel.jpg", "Lt", 1, 1)
        .starts_with("heel-"));
}
impl ViewerApp {
    pub(in crate::app) fn pick_foot(&mut self, ctx: &egui::Context) {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter("DICOMcraft Foot", &["foot"])
            .pick_files()
        {
            let many = paths.len() > 1;
            self.open_paths(paths, ctx);
            self.heel.list_open = many;
        }
    }
    pub(super) fn patient(&self, uid: &str, k: &AKey) -> Patient {
        if let Some(p) = self.heel.patients.get(uid) {
            return p.clone();
        }
        if let ImgKey::File(path) = &k.0 {
            if let Ok(h) = files::read_header(path) {
                return Patient::from_header(&h);
            }
        }
        Patient::default()
    }
    pub(super) fn foot_patient_ui(&mut self, ui: &mut egui::Ui, uid: &str, k: &AKey) {
        ui.collapsing(
            tr!("파일명 · 환자정보", "Filename · Patient"),
            |ui| {
                let old = self.patient(uid, k);
                let p = self.heel.patients.entry(uid.into()).or_insert(old);
                for (label, value) in [
                    (tr!("이름", "Name"), &mut p.name),
                    ("ID", &mut p.id),
                    (tr!("생년월일", "Birth"), &mut p.birth),
                    (tr!("나이", "Age"), &mut p.age),
                    (tr!("성별", "Sex"), &mut p.sex),
                    (tr!("촬영일", "Date"), &mut p.date),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        ui.text_edit_singleline(value);
                    });
                }
                ui.weak(tr!(
                    "JPG는 직접 입력합니다. 원본 태그는 변경되지 않습니다.",
                    "Enter JPEG details manually. Original tags stay unchanged."
                ));
            },
        );
    }
    pub(in crate::app) fn save_foot(&mut self) {
        match self.write_foot(None) {
            Ok(Some(path)) => {
                self.heel.notice = trf!("저장 완료 · {}", "Saved · {}", hip::name(&path))
            }
            Ok(None) => return,
            Err(e) => self.heel.notice = trf!("FOOT 저장 실패 · {e}", "FOOT save failed · {e}"),
        }
        self.message = self.heel.notice.clone();
    }
    pub(super) fn write_foot(&self, dest: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
        let v = &self.views[self.active];
        let key = v.current().ok_or("No image")?;
        let uid = v.series_uid.as_ref().ok_or("No series")?;
        if !self.heel.draft.is_empty() {
            return Err(tr!(
                "점을 모두 찍거나 Esc로 취소하세요.",
                "Finish or cancel point entry."
            )
            .into());
        }
        if self.lib.scanning != 0 {
            return Err(tr!("영상 로딩 중입니다.", "Images are loading.").into());
        }
        let patient = self.patient(uid, key);
        let mut data = Data {
            version: 1,
            patient,
            sources: vec![],
            cards: vec![],
            scales: vec![],
            annotations: vec![],
            convention: concat!(
                "HAA degrees and HMA mm: lateral (valgus) positive; medial (varus) negative. ",
                "HAR: directed medial width / total width. Coordinates in upright card basis."
            )
            .into(),
            view: hip::ViewState {
                index: v.index,
                zoom: v.zoom,
                pan: v.pan.into(),
                rotate: v.rotate,
                flip_h: v.flip_h,
                flip_v: v.flip_v,
                wl: v.wl,
                invert: v.invert,
                focus: self.heel.selected(key).map(|x| x as u64),
                cm: self.annots.cm,
            },
        };
        let mut paths = vec![];
        let mut first = None;
        let mut sides = std::collections::BTreeSet::new();
        let mut spacing = None;
        for (i, k) in v.stack.iter().enumerate() {
            let ImgKey::File(path) = &k.0 else {
                return Err(tr!("연습 영상은 저장할 수 없습니다.", "Cannot save the demo.").into());
            };
            if k.1 == 0 {
                let h = files::read_header(path)?;
                let jpeg = h.transfer_syntax == "JPEG";
                let id = identity(&h);
                if first.as_ref().is_some_and(|x| x != &id) || h.frames == 0 {
                    return Err("Patient or series mismatch".into());
                }
                first = Some(id);
                let name = self
                    .heel
                    .sources
                    .get(path)
                    .cloned()
                    .unwrap_or_else(|| hip::name(path));
                data.sources.push(Source {
                    name,
                    jpeg,
                    frames: h.frames,
                });
                paths.push(path);
                spacing = h.geoms.first().map(|g| (g.row_sp, g.col_sp));
                if !jpeg && spacing.is_none() && self.heel.cards.keys().any(|card| card.0 == k.0) {
                    spacing = crate::dicom_load::decode_file(path)?.pixel_spacing;
                }
            }
            let sp = self
                .calibration
                .spacing(k)
                .or_else(|| {
                    self.dec.peek(&k.0).and_then(|e| match e {
                        Entry::Ready(im) => im.pixel_spacing,
                        _ => None,
                    })
                })
                .or(spacing);
            if let Some((s, _)) = self.calibration.spacing(k) {
                data.scales.push((i, s));
            }
            for c in self.heel.cards.get(k).into_iter().flatten() {
                if c.lateral().is_none() {
                    return Err(trf!(
                        "영상 {} · Rt/Lt와 R 방향을 확인하세요.",
                        "Image {} · Confirm side and R direction.",
                        i + 1
                    ));
                }
                if PARTS.iter().any(|&p| {
                    !c.points[p as usize].is_empty() && c.points[p as usize].len() != p.count()
                }) {
                    return Err(trf!(
                        "영상 {} · 삭제한 마커를 보충하거나 해당 단계를 다시 진행하세요.",
                        "Image {} · Replace missing markers or repeat the step.",
                        i + 1
                    ));
                }
                if c.points.iter().all(Vec::is_empty) {
                    return Err(tr!(
                        "빈 카드를 측정하거나 삭제하세요.",
                        "Measure or remove empty cards."
                    )
                    .into());
                }
                sides.insert(c.side.label());
                data.cards.push((i, c.clone(), c.results(sp)));
            }
            for a in self.annots.list(k) {
                data.annotations
                    .push((i, roi_file::to_s(&a.shape), roi_file::tag_to_s(&a.tag)));
            }
        }
        if data.cards.is_empty() {
            return Err(tr!("저장할 Heel 측정이 없습니다.", "No Heel measurements.").into());
        }
        if data
            .sources
            .iter()
            .map(|s| s.frames as usize)
            .sum::<usize>()
            != v.stack.len()
        {
            return Err(tr!(
                "원본 프레임 수가 변경되었습니다.",
                "Source frame count changed."
            )
            .into());
        }
        let name = data.patient.name(
            &data.sources[0].name,
            &sides.into_iter().collect::<Vec<_>>().join("+"),
            v.stack.len(),
            data.cards.len(),
        );
        let Some(path) = dest.or_else(|| cups::save_as("foot", &name)) else {
            return Ok(None);
        };
        let mut archive = zip::Files::new();
        let json = serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?;
        let mut left = zip::LIMIT.checked_sub(json.len()).ok_or("FOOT limit")?;
        archive.insert("manifest.json".into(), json);
        for (i, file) in paths.into_iter().enumerate() {
            let bytes = read(file, left)?;
            left -= bytes.len();
            archive.insert(entry(i, data.sources[i].jpeg), bytes);
        }
        hip::atomic(&path, &zip::encode(&archive)?)?;
        Ok(Some(path))
    }
    pub(in crate::app) fn open_foot(&mut self, path: &Path) -> Result<(), String> {
        let mut archive =
            zip::decode(&read(path, zip::LIMIT)?).map_err(|e| e.replace("HIP", "FOOT"))?;
        let bad = tr!("잘못된 FOOT 파일입니다.", "Invalid FOOT archive");
        let data: Data = serde_json::from_slice(&archive.remove("manifest.json").ok_or(bad)?)
            .map_err(|e| e.to_string())?;
        let state = data.view;
        if data.version != 1
            || data.sources.len() != archive.len()
            || data.cards.is_empty()
            || state.rotate > 3
            || !(0.001..=1000.).contains(&state.zoom)
        {
            return Err(bad.into());
        }
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let uid = format!("foot-session-{}", self.heel.sessions.len());
        let mut headers = vec![];
        let mut dimensions = vec![];
        let mut first = None;
        for (i, src) in data.sources.iter().enumerate() {
            let bytes = archive.remove(&entry(i, src.jpeg)).ok_or(bad)?;
            let file = dir
                .path()
                .join(format!("{i:05}.{}", if src.jpeg { "jpg" } else { "dcm" }));
            std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
            let mut h = files::read_header(&file)?;
            let id = identity(&h);
            if h.frames != src.frames
                || h.frames == 0
                || dimensions.len() + h.frames as usize > 200000
                || first.as_ref().is_some_and(|x| *x != id)
            {
                return Err(bad.into());
            }
            first = Some(id);
            for _ in 0..h.frames {
                dimensions.push((h.cols, h.rows, src.jpeg));
            }
            h.series_uid = uid.clone();
            h.instance_number = Some(i as i64);
            h.series_desc = format!("FOOT · {}", src.name);
            if src.jpeg {
                h.study_desc = "FOOT".into();
                if !data.patient.name.trim().is_empty() {
                    h.patient_name = data.patient.name.clone();
                }
                h.patient_id = data.patient.id.clone();
                h.birth_date = data.patient.birth.clone();
                h.sex = data.patient.sex.clone();
                h.study_date = data.patient.date.clone();
            }
            headers.push(h);
        }
        if state.index >= dimensions.len()
            || data.annotations.iter().any(|a| a.0 >= dimensions.len())
        {
            return Err(bad.into());
        }
        for &(i, s) in &data.scales {
            if !dimensions.get(i).is_some_and(|x| x.2) || !s.is_finite() || s <= 0. {
                return Err(bad.into());
            }
        }
        for (i, c, _) in &data.cards {
            let &(w, h, _) = dimensions.get(*i).ok_or(bad)?;
            if c.basis.turn > 3
                || c.lateral().is_none()
                || (c.replace_lower && !valid_lower(&c.points[1], &c.points[3]))
            {
                return Err(bad.into());
            }
            for part in PARTS {
                let pts = &c.points[part as usize];
                if !pts.is_empty() && ordered(part, pts.clone()).as_ref() != Some(pts) {
                    return Err(bad.into());
                }
                for &pt in pts {
                    let p = c.basis.raw(pt);
                    if p.x < 0. || p.y < 0. || p.x >= w as f32 || p.y >= h as f32 {
                        return Err(bad.into());
                    }
                }
            }
        }
        for (h, src) in headers.into_iter().zip(data.sources) {
            self.heel.sources.insert(h.path.clone(), src.name);
            self.lib.insert(h);
        }
        self.heel.views.insert(uid.clone(), state.clone());
        self.heel.sessions.push(dir);
        self.heel.patients.insert(uid.clone(), data.patient);
        let series = self.find_series(&uid).ok_or(bad)?;
        self.assign(self.active, series);
        let v = &mut self.views[self.active];
        v.index = state.index;
        v.zoom = state.zoom;
        v.pan = state.pan.into();
        v.flip_h = state.flip_h;
        v.flip_v = state.flip_v;
        v.rotate = state.rotate;
        v.invert = state.invert;
        v.wl = state.wl;
        self.annots.cm = state.cm;
        for (i, s) in data.scales {
            self.calibration.scales.insert(v.stack[i].clone(), s);
        }
        for (i, c, _) in data.cards {
            self.heel
                .cards
                .entry(v.stack[i].clone())
                .or_default()
                .push(c);
        }
        for (i, s, t) in data.annotations {
            if let Some(shape) = roi_file::from_s(s) {
                self.annots
                    .import(v.stack[i].clone(), vec![(shape, roi_file::tag_from_s(&t))]);
            }
        }
        let key = v.stack[state.index].clone();
        self.heel.reset_panel();
        self.heel.focus = state
            .focus
            .map(|n| n as usize)
            .filter(|&i| self.heel.cards.get(&key).is_some_and(|cs| i < cs.len()))
            .map(|i| (key, i));
        self.heel.notice.clear();
        self.hip.review = false;
        self.hip.panel = Some(WorkPanel::Heel);
        self.show_annots = true;
        self.nav.timeline = false;
        self.ribbon_collapsed = false;
        self.select_tab(RibbonTab::Foot);
        self.set_tool(Tool::Select);
        Ok(())
    }
}
