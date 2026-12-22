use super::super::{materials, motion, theme::*};
use eframe::egui::{self, Color32, RichText, Stroke, Ui, Vec2};
use vt_audio_check::i18n::t;

#[allow(clippy::too_many_arguments)]
pub fn render_status_annunciator(
    ui: &mut Ui,
    en: bool,
    active_status: Option<(&str, Option<f32>)>,
    is_detail_building: bool,
    is_playing: bool,
    is_exporting: bool,
    notice: &str,
    error: Option<&str>,
    on_stop_active: impl FnOnce(),
    on_stop_playback: impl FnOnce(),
) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(4.0);

        // VFD Status Readout
        if let Some((status, progress)) = active_status {
            // Refined compact pulsing amber indicator
            materials::paint_working_led(
                ui.painter(),
                ui.cursor().left_top() + Vec2::new(6.0, 10.0),
                3.2,
                AMBER_WARM,
                motion::pulse(ui.ctx()),
            );
            ui.add_space(14.0);
            ui.add_space(14.0);
            ui.label(
                RichText::new(format!("BUSY // {status}"))
                    .size(11.5)
                    .strong()
                    .color(AMBER_WARM),
            );

            if let Some(p) = progress {
                // Sleek, slim custom progress bar
                let p_clamped = p.clamp(0.0, 1.0);
                let (p_rect, _) =
                    ui.allocate_exact_size(Vec2::new(110.0, 7.0), egui::Sense::hover());
                // Chamber trough
                ui.painter().rect_filled(p_rect, 2.0, CHAMBER_BG);
                ui.painter().rect_stroke(
                    p_rect,
                    2.0,
                    Stroke::new(0.8, BEZEL_STROKE),
                    egui::StrokeKind::Outside,
                );
                // Active fill bar
                let shown = motion::eased_progress(
                    ui.ctx(),
                    egui::Id::unique("status_progress"),
                    p_clamped,
                );
                if shown > 0.01 {
                    let fill_rect = egui::Rect::from_min_size(
                        p_rect.min,
                        Vec2::new(p_rect.width() * shown, p_rect.height()),
                    );
                    ui.painter().rect_filled(fill_rect, 2.0, AMBER_WARM);
                }
                // Compact percentage label
                ui.label(
                    RichText::new(format!("{:.0}%", p_clamped * 100.0))
                        .size(11.0)
                        .monospace()
                        .color(AMBER_WARM),
                );
            }

            if ui
                .add(
                    egui::Button::new(
                        RichText::new(if en { "Cancel" } else { "Dừng" })
                            .size(11.0)
                            .color(SIGNAL_RUBY),
                    )
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0, SIGNAL_RUBY)),
                )
                .clicked()
            {
                on_stop_active();
            }
        } else {
            materials::paint_jewel_led(
                ui.painter(),
                ui.cursor().left_top() + Vec2::new(6.0, 10.0),
                3.0,
                VFD_TEAL,
                true,
            );
            ui.add_space(14.0);
            ui.add_space(14.0);
            ui.label(RichText::new(t("SẴN SÀNG", en)).strong().color(VFD_TEAL));
        }

        if is_detail_building {
            ui.add_space(10.0);
            materials::paint_working_led(
                ui.painter(),
                ui.cursor().left_top() + Vec2::new(6.0, 10.0),
                2.8,
                PHOSPHOR_CYAN,
                motion::pulse(ui.ctx()),
            );
            ui.add_space(14.0);
            ui.add_space(12.0);
            ui.label(
                RichText::new(if en {
                    "DECK // RENDERING HIGH-RES SPECTRUM…"
                } else {
                    "QUANG HỌC // ĐANG TẠO PHỔ CHI TIẾT…"
                })
                .size(11.0)
                .color(PHOSPHOR_CYAN),
            );
        }

        if is_playing {
            ui.add_space(8.0);
            materials::paint_jewel_led(
                ui.painter(),
                ui.cursor().left_top() + Vec2::new(6.0, 10.0),
                3.0,
                GOLD_CHAMPAGNE,
                true,
            );
            ui.add_space(14.0);
            ui.add_space(14.0);
            ui.label(RichText::new("MONITORING LIVE").color(GOLD_CHAMPAGNE));
            if ui
                .button(RichText::new("Dừng nghe").color(TEXT_PRIMARY))
                .clicked()
            {
                on_stop_playback();
            }
        }

        if is_exporting {
            ui.add_space(8.0);
            materials::paint_working_led(
                ui.painter(),
                ui.cursor().left_top() + Vec2::new(6.0, 10.0),
                2.8,
                GOLD_CHAMPAGNE,
                motion::pulse(ui.ctx()),
            );
            ui.add_space(14.0);
            ui.add_space(12.0);
            ui.label(
                RichText::new(t("Đang xuất…", en))
                    .size(11.0)
                    .color(GOLD_CHAMPAGNE),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(err) = error {
                ui.label(
                    RichText::new(err.chars().take(120).collect::<String>()).color(SIGNAL_RUBY),
                );
            } else if !notice.is_empty() {
                ui.label(RichText::new(notice).small().color(TEXT_MUTED));
            } else {
                ui.label(
                    RichText::new("VT-AUDIO-CORE // Glow / OpenGL")
                        .monospace()
                        .size(10.0)
                        .color(Color32::from_rgb(70, 85, 105)),
                );
            }
        });
    });
}
