use super::*;

impl ViewerApp {
    pub(super) fn ribbon_foot(&mut self, ui: &mut Ui) {
        group(ui, "Heel", |ui| {
            if big(
                ui,
                "◎",
                tr!("Heel 측정", "Heel"),
                self.hip.panel == Some(WorkPanel::Heel),
                tr!("오른쪽에 Heel 측정 패널을 엽니다.", "Open the Heel measurement panel"),
            )
            .clicked()
            {
                self.toggle_heel();
            }
        });
        group(ui, tr!("Foot 측정", "Foot measurements"), |ui| {
            self.linear_measurements(ui);
        });
        self.edit_and_units(ui);
    }
}
