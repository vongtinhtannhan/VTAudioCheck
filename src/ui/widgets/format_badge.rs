use super::super::theme::*;
use eframe::egui::{self, Color32, FontId, Stroke, Ui, Vec2};
use vt_audio_check::model::Metadata;

pub fn format_badge(ui: &mut Ui, label: &str, is_hires: bool, is_lossy: bool) {
    let font_id = FontId::monospace(10.5);
    let padding = Vec2::new(8.0, 3.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), Color32::WHITE);
    let desired_size = galley.size() + padding * 2.0;
    let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());

    let painter = ui.painter();

    let (bg_color, stroke_color, text_color) = if is_hires {
        (
            Color32::from_rgb(38, 32, 18),
            GOLD_CHAMPAGNE,
            GOLD_CHAMPAGNE,
        )
    } else if is_lossy {
        (
            Color32::from_rgb(32, 24, 20),
            Color32::from_rgb(180, 110, 60),
            Color32::from_rgb(220, 140, 90),
        )
    } else {
        (
            Color32::from_rgb(22, 28, 38),
            Color32::from_rgb(80, 110, 145),
            TEXT_PRIMARY,
        )
    };

    // Embossed pill plate
    painter.rect_filled(rect, 3.0, bg_color);
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, stroke_color),
        egui::StrokeKind::Outside,
    );

    // Centered label text
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_id,
        text_color,
    );
}

pub fn render_meta_badges(ui: &mut Ui, meta: &Metadata) {
    ui.horizontal_wrapped(|ui| {
        let is_lossy = vt_audio_check::assessment::encoding(&meta.codec)
            == vt_audio_check::assessment::Encoding::Lossy;
        let is_hires = vt_audio_check::assessment::hi_res(meta);

        let res_label = if let Some(bits) = meta.bit_depth {
            format!("{} / {}b", meta.codec.to_uppercase(), bits)
        } else {
            meta.codec.to_uppercase()
        };
        format_badge(ui, &res_label, is_hires, is_lossy);

        let rate_khz = meta.sample_rate as f32 / 1000.0;
        let rate_label = if rate_khz.fract() == 0.0 {
            format!("{:.0} kHz", rate_khz)
        } else {
            format!("{:.1} kHz", rate_khz)
        };
        format_badge(ui, &rate_label, is_hires, false);

        let ch_label = match meta.channels {
            1 => "MONO".to_string(),
            2 => "STEREO".to_string(),
            5 => "5.0 SURROUND".to_string(),
            6 => "5.1 SURROUND".to_string(),
            8 => "7.1 SURROUND".to_string(),
            n => format!("{n} CHANNELS"),
        };
        format_badge(ui, &ch_label, false, false);

        if let Some(br) = meta.bit_rate {
            format_badge(ui, &format!("{} kbps", br / 1000), false, is_lossy);
        }
    });
}
