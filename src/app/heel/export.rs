use super::*;
use crate::{hip, library::files};
use highlight::Mark;
use image::RgbImage;
use rust_xlsxwriter::{Format, Image as SheetImage, Workbook};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum Export {
    Csv,
    Excel,
    Jpeg,
    Tiff,
}
#[derive(Clone)]
pub(super) struct Record {
    pub(super) uid: String,
    pub(super) frame: usize,
    pub(super) key: AKey,
    pub(super) n: usize,
    pub(super) patient: archive::Patient,
    pub(super) card: Card,
    pub(super) source: String,
    pub(super) wl: Option<(f64, f64)>,
    pub(super) invert: bool,
    pub(super) scale: Option<(f64, f64)>,
}
const COLUMNS: [&str; 17] = [
    "Name",
    "Patient ID",
    "Birth",
    "Age",
    "Sex",
    "Exam date",
    "Source",
    "Image",
    "Card",
    "Side",
    "R direction",
    "HAA (deg)",
    "HMA (mm)",
    "HMA (cm)",
    "HAR",
    "Width",
    "Memo",
];
impl Record {
    fn fields(&self, r: &Results) -> Vec<String> {
        let p = &self.patient;
        let value = |v: Option<f64>| v.map(|x| format!("{x:.6}")).unwrap_or_default();
        vec![
            p.name.clone(),
            p.id.clone(),
            p.birth.clone(),
            p.age.clone(),
            p.sex.clone(),
            p.date.clone(),
            self.source.clone(),
            (self.frame + 1).to_string(),
            (self.n + 1).to_string(),
            self.card.side.label().into(),
            match self.card.right_on_right {
                Some(true) => "Right",
                Some(false) => "Left",
                None => "",
            }
            .into(),
            value(r.angle_deg),
            value(r.moment_mm),
            value(r.moment_mm.map(|x| x / 10.)),
            value(r.ratio),
            if r.greatest_width {
                "Greatest"
            } else {
                "Lower pair"
            }
            .into(),
            self.card.memo.clone(),
        ]
    }
    fn render(&self) -> Result<(Results, RgbImage), String> {
        let ImgKey::File(path) = &self.key.0 else {
            return Err("No file".into());
        };
        let img = files::decode(path)?;
        let f = img
            .frames
            .get(self.key.1 as usize)
            .ok_or("Frame unavailable")?;
        if f.partial {
            return Err(tr!("불완전한 영상입니다.", "Incomplete frame.").into());
        }
        let sp = self.scale.or(img.pixel_spacing);
        let result = self.card.results(sp);
        let (wc, ww) = self
            .wl
            .or(img.window)
            .unwrap_or_else(|| render::auto_window(f));
        let rgb = render::render(f, wc, ww, img.monochrome1 ^ self.invert);
        let mut base = RgbImage::from_raw(
            f.width,
            f.height,
            rgb.pixels
                .iter()
                .flat_map(|c| [c.r(), c.g(), c.b()])
                .collect(),
        )
        .ok_or("RGB conversion")?;
        drop(rgb);
        let aspect = sp
            .filter(|(y, x)| *y > 0. && *x > 0.)
            .map_or(1., |(y, x)| (y / x) as f32);
        let height = (f.height as f32 * aspect).round() as u32;
        if height == 0 || height as u64 * f.width as u64 > 80_000_000 {
            return Err("Invalid image proportions".into());
        }
        if height != f.height {
            base = image::imageops::resize(
                &base,
                f.width,
                height,
                image::imageops::FilterType::Lanczos3,
            );
        }
        let basis = self.card.basis;
        use image::imageops::*;
        let mut image = match basis.turn {
            1 => rotate90(&base),
            2 => rotate180(&base),
            3 => rotate270(&base),
            _ => base,
        };
        if basis.flip_x {
            flip_horizontal_in_place(&mut image);
        }
        if basis.flip_y {
            flip_vertical_in_place(&mut image);
        }
        let corners = [
            [0., 0.],
            [f.width as f32, 0.],
            [0., f.height as f32],
            [f.width as f32, f.height as f32],
        ];
        let project = |pt: Point| {
            let raw = basis.raw(pt);
            Pos2::from(basis.point(Pos2::new(raw.x, raw.y * aspect)))
        };
        let origin = corners
            .into_iter()
            .map(|q| project(basis.point(Pos2::from(q))))
            .fold(Pos2::new(f32::MAX, f32::MAX), |o, q| o.min(q));
        let s = (image.width().max(image.height()) as f32 / 850.).clamp(0.8, 6.);
        let pos = |pt| Pos2::ZERO + (project(pt) - origin);
        let marks = highlight::marks(&self.card, &result, None, pos, s);
        annotate(&mut image, marks, s)?;
        Ok((result, image))
    }
}
fn annotate(img: &mut RgbImage, marks: Vec<Mark>, s: f32) -> Result<(), String> {
    let font = ab_glyph::FontRef::try_from_slice(epaint_default_fonts::HACK_REGULAR)
        .map_err(|e| e.to_string())?;
    for m in &marks {
        let (a, b, color, w) = match *m {
            Mark::Line(a, b, color, w) => (a, b, color, w),
            Mark::Dot(pt, color) => (pt, pt, color, 7.),
            _ => continue,
        };
        let n = (a.distance(b).ceil() as usize).clamp(1, 65536);
        for (w, c) in [
            (w + 1.8, [12, 19, 27]),
            (w, [color.r(), color.g(), color.b()]),
        ] {
            for i in 0..=n {
                let pt = a.lerp(b, i as f32 / n as f32);
                if pt.x.abs() < 1e7 && pt.y.abs() < 1e7 {
                    hip::dot(img, pt, (s * w * 0.5).round() as i32, c);
                }
            }
        }
    }
    let mut used: Vec<Rect> = vec![];
    for m in marks {
        if let Mark::Label(at, text, col) = m {
            let size =
                (14. * s).min(img.width() as f32 / (text.chars().count() as f32 * 0.62 + 1.));
            let w = (size * (text.chars().count() as f32 * 0.56 + 1.)).ceil();
            let h = (size * 1.4).ceil();
            let top = Pos2::new(
                at.x.min(img.width() as f32 - w).max(0.),
                (at.y - h).min(img.height() as f32 - h).max(0.),
            );
            let mut rect = Rect::from_min_size(top, Vec2::new(w, h));
            for j in [1., -1., 2., -2., 3., -3.] {
                if used.iter().all(|u| !u.intersects(rect)) {
                    break;
                }
                let y = (top.y + j * (h + 2.)).min(img.height() as f32 - h).max(0.);
                rect = Rect::from_min_size(Pos2::new(top.x, y), Vec2::new(w, h));
            }
            used.push(rect);
            for y in rect.top() as u32..(rect.bottom() as u32).min(img.height()) {
                for x in rect.left() as u32..(rect.right() as u32).min(img.width()) {
                    img.put_pixel(
                        x,
                        y,
                        if x < rect.left() as u32 + 2 {
                            image::Rgb([col.r(), col.g(), col.b()])
                        } else {
                            image::Rgb([13, 22, 31])
                        },
                    );
                }
            }
            hip::text(
                img,
                &font,
                rect.min + Vec2::new(size * 0.4, size),
                &text,
                size,
            );
        }
    }
    Ok(())
}
// Baseline uncompressed RGB TIFF. Keep source resolution; a DPI tag does not add details.
fn tiff(image: &RgbImage) -> Vec<u8> {
    let count = 13u16;
    let bits = 8 + 2 + 12 * count as u32 + 4;
    let dpi = bits + 6;
    let pixels = dpi + 8;
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend(count.to_le_bytes());
    for (tag, kind, n, value) in [
        (256u16, 4u16, 1u32, image.width()),
        (257, 4, 1, image.height()),
        (258, 3, 3, bits),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, 1, pixels),
        (277, 3, 1, 3),
        (278, 4, 1, image.height()),
        (279, 4, 1, image.as_raw().len() as u32),
        (282, 5, 1, dpi),
        (283, 5, 1, dpi),
        (284, 3, 1, 1),
        (296, 3, 1, 2),
    ] {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(n.to_le_bytes());
        out.extend(value.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    out.extend([8, 0, 8, 0, 8, 0]);
    out.extend(300u32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    debug_assert_eq!(out.len(), pixels as usize);
    out.extend(image.as_raw());
    out
}
pub(super) fn csv_field(s: &str) -> String {
    let protect = if s.trim_start().starts_with(['=', '+', '-', '@']) && s.parse::<f64>().is_err() {
        "'"
    } else {
        ""
    };
    format!("\"{}{}\"", protect, s.replace('"', "\"\""))
}
fn write(records: &[Record], format: Export, path: &Path) -> Result<usize, String> {
    let mut csv = format!("\u{feff}{}\r\n", COLUMNS.join(","));
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let mut small = 0;
    let mut table = Vec::new();
    for (i, rec) in records.iter().enumerate() {
        let (results, img) = if format == Export::Csv {
            let scale = if rec.scale.is_none() {
                let ImgKey::File(path) = &rec.key.0 else {
                    return Err("No source".into());
                };
                files::decode(path)?.pixel_spacing
            } else {
                rec.scale
            };
            (rec.card.results(scale), None)
        } else {
            let (r, img) = rec.render()?;
            (r, Some(img))
        };
        let fields = rec.fields(&results);
        csv.push_str(
            &fields
                .iter()
                .map(|v| csv_field(v))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push_str("\r\n");
        if let Some(img) = img {
            let stem = format!("Fig_{:03}_{}", i + 1, rec.card.side.label());
            match format {
                Export::Jpeg => hip::atomic(&path.join(format!("{stem}.jpg")), &hip::jpg(&img)?)?,
                Export::Tiff => {
                    if img.width().max(img.height()) < 1500 {
                        small += 1;
                    }
                    hip::atomic(&path.join(format!("{stem}.tif")), &tiff(&img))?;
                }
                Export::Excel => {
                    let factor = 850. / img.width().max(img.height()).max(850) as f32;
                    let preview = image::imageops::thumbnail(
                        &img,
                        ((img.width() as f32 * factor) as u32).max(1),
                        ((img.height() as f32 * factor) as u32).max(1),
                    );
                    table.push((fields, hip::jpg(&preview)?));
                }
                _ => {}
            }
        }
    }
    match format {
        Export::Csv => hip::atomic(path, csv.as_bytes())?,
        Export::Jpeg => hip::atomic(&path.join("Measurements.csv"), csv.as_bytes())?,
        Export::Tiff => {}
        Export::Excel => {
            workbook(sheet, table).map_err(|e| e.to_string())?;
            hip::atomic(path, &book.save_to_buffer().map_err(|e| e.to_string())?)?;
        }
    }
    Ok(small)
}
fn workbook(
    sheet: &mut rust_xlsxwriter::Worksheet,
    table: Vec<(Vec<String>, Vec<u8>)>,
) -> Result<(), rust_xlsxwriter::XlsxError> {
    sheet
        .set_name("Heel")?
        .set_freeze_panes(1, 2)?
        .set_row_height_pixels(0, 34)?;
    let header = Format::new()
        .set_bold()
        .set_background_color(0x15334Bu32)
        .set_font_color(0xffffffu32);
    sheet
        .set_column_width_pixels(0, 302)?
        .write_string_with_format(0, 0, "DICOMcraft Foot", &header)?;
    for (i, label) in COLUMNS.iter().enumerate() {
        let col = i as u16 + 1;
        sheet
            .set_column_width_pixels(col, if i == 16 || i == 6 { 240 } else { 123 })?
            .write_string_with_format(0, col, *label, &header)?;
    }
    for (i, (cells, bytes)) in table.iter().enumerate() {
        let row = i as u32 + 1;
        sheet.set_row_height_pixels(row, 248)?;
        let pic = SheetImage::new_from_buffer(bytes)?.set_scale_to_size(286u32, 232u32, true);
        sheet.insert_image_with_offset(row, 0, &pic, 8, 8)?;
        for (j, val) in cells.iter().enumerate() {
            let col = j as u16 + 1;
            if (11..=14).contains(&j) && !val.is_empty() {
                sheet.write_number(row, col, val.parse::<f64>().unwrap())?;
            } else {
                sheet.write_string(row, col, val.as_str())?;
            }
        }
    }
    Ok(())
}
impl ViewerApp {
    pub(in crate::app) fn has_heel_results(&self) -> bool {
        self.heel
            .cards
            .iter()
            .any(|(k, c)| matches!(k.0, ImgKey::File(_)) && !c.is_empty())
    }
    pub(super) fn records(&self) -> Vec<Record> {
        self.collect_records(false)
    }
    pub(super) fn collect_records(&self, insight: bool) -> Vec<Record> {
        let mut out = vec![];
        for sr in self.lib.all_series() {
            let Some(series) = self.lib.series(sr) else {
                continue;
            };
            let uid = &series.uid;
            let state = self.heel.views.get(uid);
            let geoms = series.stack_geoms();
            let v = self
                .views
                .iter()
                .find(|v| v.series_uid.as_ref() == Some(uid));
            for (frame, key) in series.stack().into_iter().enumerate() {
                let ImgKey::File(path) = &key.0 else { continue };
                let Some(cards) = self.heel.cards.get(&key) else {
                    continue;
                };
                for (n, card) in cards.iter().enumerate() {
                    out.push(Record {
                        uid: uid.clone(),
                        frame,
                        key: key.clone(),
                        n,
                        patient: if insight {
                            self.heel.patients.get(uid).cloned().unwrap_or_else(|| {
                                let mut p = archive::Patient::default();
                                if let Some(person) = self.lib.patient(sr) {
                                    p.name = person.name.clone();
                                    p.birth = person.birth.clone();
                                    p.id = person.id.clone();
                                }
                                if let Some(st) = self.lib.study(sr) {
                                    p.date = st.date.clone();
                                }
                                p
                            })
                        } else {
                            self.patient(uid, &key)
                        },
                        card: card.clone(),
                        source: self
                            .heel
                            .sources
                            .get(path)
                            .cloned()
                            .unwrap_or_else(|| hip::name(path)),
                        wl: v.map(|v| v.wl).unwrap_or_else(|| state.and_then(|s| s.wl)),
                        invert: v
                            .map(|v| v.invert)
                            .unwrap_or_else(|| state.is_some_and(|s| s.invert)),
                        scale: self
                            .heel_spacing(&key)
                            .or_else(|| geoms.get(frame)?.as_ref().map(|g| (g.row_sp, g.col_sp))),
                    });
                }
            }
        }
        out
    }
    pub(in crate::app) fn export_heel(&mut self, format: Export) {
        let rows = self.records();
        if rows.is_empty() {
            return;
        }
        if rows
            .iter()
            .any(|r| r.card.lateral().is_none() || r.card.points.iter().all(Vec::is_empty))
            || !self.heel.draft.is_empty()
        {
            self.message = tr!(
                "미완성 카드가 있습니다. 발과 방향을 확인하고 점 입력을 마쳐 주세요.",
                "Finish incomplete cards and check laterality before exporting."
            )
            .into();
            self.heel.list_open = true;
            return;
        }
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let warning = match format {
            Export::Tiff => tr!(
                "원본에 새겨진 환자 정보는 지워지지 않습니다. 제출 전 영상과 해상도를 확인하세요.",
                "Check burned-in identifiers and resolution before submission."
            ),
            _ => tr!(
                "환자 식별정보가 포함됩니다. 저장 위치를 확인하세요.",
                "Includes patient identifiers. Check the destination."
            ),
        };
        if rfd::MessageDialog::new()
            .set_title("DICOMcraft Foot")
            .set_description(trf!(
                "열린 전체 시리즈의 Heel 카드 {}개를 내보냅니다.\n{}",
                "Export {} Heel cards from all open series.\n{}",
                rows.len(),
                warning
            ))
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show()
            != rfd::MessageDialogResult::Ok
        {
            return;
        }
        let path = match format {
            Export::Excel => cups::save_as("xlsx", &format!("Heel-{stamp}.xlsx")),
            Export::Csv => cups::save_as("csv", &format!("Heel-{stamp}.csv")),
            _ => rfd::FileDialog::new()
                .pick_folder()
                .map(|d| d.join(format!("Heel-{stamp}"))),
        };
        let Some(path) = path else { return };
        let result = if matches!(format, Export::Jpeg | Export::Tiff) {
            std::fs::create_dir(&path).map_err(|e| e.to_string())
        } else {
            Ok(())
        }
        .and_then(|_| write(&rows, format, &path));
        self.message = match result {
            Ok(0) => trf!(
                "Heel 카드 {}개 저장 · {}",
                "Saved {} Heel cards · {}",
                rows.len(),
                path.display()
            ),
            Ok(n) => trf!(
                "TIFF 저장 완료 · {n}개는 긴 변이 1500px 미만입니다. 원본 해상도를 확인하세요.",
                "Saved TIFFs. {n} below 1500 px on the long edge. Check source resolution."
            ),
            Err(e) => trf!("내보내기 오류 · {e}", "Export failed · {e}"),
        };
    }
    pub(in crate::app) fn heel_list(&mut self, ctx: &egui::Context) {
        if !self.heel.list_open {
            return;
        }
        let mut pick = None;
        let mut open = true;
        egui::Window::new(tr!("FOOT 측정 목록", "FOOT measurements"))
            .id("foot_records".into())
            .open(&mut open)
            .default_width(550.)
            .show(ctx, |ui| {
                ui.label(tr!(
                    "카드를 선택하면 해당 영상과 측정점을 엽니다.",
                    "Select a card to review its image and landmarks."
                ));
                egui::ScrollArea::vertical()
                    .max_height(440.)
                    .show(ui, |ui| {
                        for rec in self.records() {
                            let name = if rec.patient.name.is_empty() {
                                &rec.source
                            } else {
                                &rec.patient.name
                            };
                            let title = format!(
                                "{}    {}    {}    ·    {} / Heel {:02}   {}",
                                name,
                                rec.patient.id,
                                rec.patient.date,
                                rec.frame + 1,
                                rec.n + 1,
                                rec.card.side.label()
                            );
                            if ui
                                .add_sized([ui.available_width(), 42.], egui::Button::new(title))
                                .clicked()
                            {
                                pick = Some(rec);
                            }
                        }
                    });
            });
        self.heel.list_open = open;
        if let Some(rec) = pick {
            self.reveal_heel(rec);
        }
    }
    pub(super) fn reveal_heel(&mut self, rec: Record) {
        if let Some(sr) = self.find_series(&rec.uid) {
            self.assign(self.active, sr);
            let v = &mut self.views[self.active];
            v.index = rec.frame;
            v.playing = false;
            if let Some(saved) = self.heel.views.get(&rec.uid) {
                v.wl = saved.wl;
                v.invert = saved.invert;
                v.pan = saved.pan.into();
                v.zoom = saved.zoom;
            }
            v.rotate = rec.card.basis.turn;
            v.flip_h = rec.card.basis.flip_x;
            v.flip_v = rec.card.basis.flip_y;
            self.heel.focus = Some((rec.key, rec.n));
            self.heel.reset_panel();
            self.hip.panel = Some(WorkPanel::Heel);
            self.heel.list_open = false;
            self.nav.timeline = false;
            self.show_annots = true;
            self.select_tab(RibbonTab::Foot);
            self.set_tool(Tool::Select);
        }
    }
}
