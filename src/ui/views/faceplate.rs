use super::super::{materials, theme::*, widgets};
use eframe::egui::{self, Color32, Pos2, RichText, Stroke, Ui, Vec2};
use vt_audio_check::i18n::t;

#[allow(clippy::too_many_arguments)]
pub fn render_faceplate(
    ui: &mut Ui,
    logo_id: egui::TextureId,
    en: bool,
    auto_deep: &mut bool,
    on_open_file: impl FnOnce(),
    on_open_folder: impl FnOnce(),
    on_open_history: impl FnOnce(),
    on_open_table: impl FnOnce(),
    on_open_albums: impl FnOnce(),
    on_open_duplicates: impl FnOnce(),
    on_open_settings: impl FnOnce(),
    mut export_ui: impl FnMut(&mut Ui),
    mut help_ui: impl FnMut(&mut Ui),
) {
    let rect = ui.available_rect_before_wrap();
    materials::paint_chassis_panel(ui.painter(), rect, 0.0, FACEPLATE_BG, false);

    ui.horizontal_wrapped(|ui| {
        // 1. Embossed Master Branding Crest, on the same row as the buttons.
        let crest_rect = ui
            .allocate_exact_size(Vec2::new(28.0, 28.0), egui::Sense::hover())
            .0;
        materials::paint_recessed_chamber(ui.painter(), crest_rect, 4.0);
        ui.painter().image(
            logo_id,
            crest_rect.shrink(2.0),
            egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        ui.label(
            RichText::new("VT AUDIO CHECK")
                .size(15.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.label(
            RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                .size(11.0)
                .color(AMBER_WARM),
        );
        ui.add_space(12.0);

        // 2. Primary Brushed Action Buttons
        if ui
            .add(
                egui::Button::new(RichText::new(t("Mở file", en)).strong().color(TEXT_DARK))
                    .fill(AMBER_WARM)
                    .stroke(Stroke::new(1.0, GOLD_CHAMPAGNE)),
            )
            .on_hover_text("Ctrl+O")
            .clicked()
        {
            on_open_file();
        }

        if ui
            .button(RichText::new(t("Thêm thư mục", en)).color(TEXT_PRIMARY))
            .clicked()
        {
            on_open_folder();
        }

        if ui
            .button(RichText::new(t("Lịch sử", en)).color(TEXT_PRIMARY))
            .clicked()
        {
            on_open_history();
        }

        if ui
            .button(
                RichText::new(if en {
                    "Summary table"
                } else {
                    "Bảng tổng hợp"
                })
                .color(TEXT_PRIMARY),
            )
            .clicked()
        {
            on_open_table();
        }

        if ui
            .button(RichText::new("Album").color(TEXT_PRIMARY))
            .clicked()
        {
            on_open_albums();
        }

        if ui
            .button(RichText::new(if en { "Duplicates" } else { "Bài trùng" }).color(TEXT_PRIMARY))
            .clicked()
        {
            on_open_duplicates();
        }

        if ui
            .button(RichText::new(t("Cấu hình", en)).color(TEXT_PRIMARY))
            .clicked()
        {
            on_open_settings();
        }

        ui.menu_button(
            RichText::new(t("Xuất kết quả", en)).color(TEXT_PRIMARY),
            |ui| {
                export_ui(ui);
            },
        );

        ui.menu_button(
            RichText::new(if en { "Help" } else { "Trợ giúp" }).color(TEXT_PRIMARY),
            |ui| {
                help_ui(ui);
            },
        );

        widgets::toggle_switch(ui, auto_deep, t("Tự kiểm tra sâu", en));
    });
}
