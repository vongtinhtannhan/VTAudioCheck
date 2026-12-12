use super::super::theme::*;
use eframe::egui::{self, Color32, FontId, Pos2, Response, Stroke, Ui, Vec2};

pub fn knurled_knob(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    radius: f32,
    label: &str,
    unit: &str,
) -> Response {
    let diameter = radius * 2.0;
    let font = FontId::proportional(11.0);
    let label_width = ui
        .painter()
        .layout_no_wrap(format!("{label}: 100%"), font.clone(), TEXT_PRIMARY)
        .size()
        .x;
    let desired_size = Vec2::new((diameter + 16.0).max(label_width + 12.0), diameter + 36.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click_and_drag());

    let min_val = *range.start();
    let max_val = *range.end();

    // Handle mouse drag & scroll
    if response.dragged() {
        let delta = -response.drag_delta().y + response.drag_delta().x;
        let change = delta * (max_val - min_val) / 120.0;
        *value = (*value + change).clamp(min_val, max_val);
        response.mark_changed();
    }
    if response.clicked() {
        response.request_focus();
    }
    if response.has_focus() {
        let step = ui.input(|i| {
            i.key_pressed(egui::Key::ArrowUp) as i32 + i.key_pressed(egui::Key::ArrowRight) as i32
                - i.key_pressed(egui::Key::ArrowDown) as i32
                - i.key_pressed(egui::Key::ArrowLeft) as i32
        });
        if step != 0 {
            *value = (*value + step as f32 * (max_val - min_val) / 100.0).clamp(min_val, max_val);
            response.mark_changed();
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, ui.is_enabled(), label));

    let knob_center = Pos2::new(rect.center().x, rect.top() + radius + 6.0);
    let painter = ui.painter();

    // 1. Knob outer mounting well (recessed ring)
    painter.circle_filled(knob_center, radius + 4.0, CHAMBER_BG);
    painter.circle_stroke(knob_center, radius + 4.0, Stroke::new(1.0, BEZEL_STROKE));

    // 2. Knurling grip ticks around perimeter
    let teeth = 24;
    for i in 0..teeth {
        let angle = i as f32 * std::f32::consts::TAU / teeth as f32;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let p_inner = knob_center + dir * (radius - 2.5);
        let p_outer = knob_center + dir * (radius + 1.0);
        painter.line_segment(
            [p_inner, p_outer],
            Stroke::new(1.2, Color32::from_rgb(45, 55, 70)),
        );
    }

    // 3. Knob Faceplate (Brushed Dark Slate / Anodized Aluminum)
    painter.circle_filled(knob_center, radius - 1.5, Color32::from_rgb(32, 38, 48));
    painter.circle_stroke(knob_center, radius - 1.5, Stroke::new(1.0, GOLD_MUTED));

    // 4. Value Pointer Indicator Notch
    let norm = ((*value - min_val) / (max_val - min_val)).clamp(0.0, 1.0);
    // Standard 270-degree audio pot travel (-135 deg to +135 deg)
    let pot_angle = -2.356 + norm * 4.712 - std::f32::consts::FRAC_PI_2;
    let ptr_dir = Vec2::new(pot_angle.cos(), pot_angle.sin());
    let ptr_inner = knob_center + ptr_dir * (radius * 0.35);
    let ptr_outer = knob_center + ptr_dir * (radius * 0.85);

    // Indicator line (Amber / Gold)
    painter.line_segment([ptr_inner, ptr_outer], Stroke::new(2.2, AMBER_WARM));

    // Brass center cap
    painter.circle_filled(knob_center, radius * 0.25, Color32::from_rgb(50, 58, 72));
    painter.circle_stroke(knob_center, radius * 0.25, Stroke::new(0.8, GOLD_CHAMPAGNE));

    // 5. Value text below knob
    let val_str = if unit == "dB" {
        if *value <= -50.0 {
            "-∞ dB".to_string()
        } else {
            format!("{:.1} dB", *value)
        }
    } else {
        format!("{:.0}%", *value * 100.0)
    };

    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_BOTTOM,
        format!("{label}: {val_str}"),
        font,
        TEXT_PRIMARY,
    );

    response.on_hover_text("Kéo lên/xuống hoặc trái/phải để chỉnh; dùng phím mũi tên khi chọn nút.")
}
