use super::super::theme::*;
use eframe::egui::{self, FontId, Pos2, Response, Stroke, Ui, Vec2};

pub fn toggle_switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let color = if *value { TEXT_PRIMARY } else { TEXT_MUTED };
    let galley = ui.painter().layout(
        label.to_owned(),
        FontId::proportional(13.0),
        color,
        (ui.max_rect().width() - 44.0).max(40.0),
    );
    let size = Vec2::new(
        if label.is_empty() {
            36.0
        } else {
            44.0 + galley.size().x
        },
        20.0_f32.max(galley.size().y),
    );
    let (full_rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    let rect = egui::Rect::from_min_size(
        full_rect.left_center() - Vec2::new(0.0, 10.0),
        Vec2::new(36.0, 20.0),
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::CheckBox, ui.is_enabled(), label));

    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    let painter = ui.painter();

    // 1. Recessed switch plate slot
    painter.rect_filled(rect, 10.0, CHAMBER_BG);
    painter.rect_stroke(
        rect,
        10.0,
        Stroke::new(1.0, BEZEL_STROKE),
        egui::StrokeKind::Outside,
    );

    // 2. Toggle Bat Position
    let t = if *value { 1.0 } else { 0.0 };
    let bat_x = egui::lerp((rect.left() + 9.0)..=(rect.right() - 9.0), t);
    let bat_center = Pos2::new(bat_x, rect.center().y);

    // 3. Bat appearance (brushed chrome / nickel toggle knob)
    let bat_radius = 7.0;
    // Drop shadow
    painter.circle_filled(
        bat_center + Vec2::new(1.0, 1.5),
        bat_radius,
        egui::Color32::from_black_alpha(120),
    );
    // Metal head
    let bat_color = if *value {
        GOLD_CHAMPAGNE
    } else {
        egui::Color32::from_rgb(120, 130, 145)
    };
    painter.circle_filled(bat_center, bat_radius, bat_color);
    painter.circle_stroke(
        bat_center,
        bat_radius,
        Stroke::new(1.0, egui::Color32::from_rgb(200, 210, 225)),
    );
    // Top highlight reflection
    painter.circle_filled(
        bat_center - Vec2::new(2.0, 2.0),
        2.5,
        egui::Color32::from_white_alpha(150),
    );

    // 4. Label next to switch if non-empty
    if !label.is_empty() {
        let text_pos = Pos2::new(
            rect.right() + 8.0,
            full_rect.center().y - galley.size().y / 2.0,
        );
        painter.galley(text_pos, galley, color);
    }

    response
}
