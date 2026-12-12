use super::super::theme::*;
use eframe::egui::{self, Color32, FontId, Pos2, Stroke, Ui, Vec2};

pub fn vfd_panel(ui: &mut Ui, title: &str, content: &str, width: f32) {
    let height = 38.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let painter = ui.painter();

    // 1. Dark green-black recessed VFD tube glass (clean dark glass)
    painter.rect_filled(rect, 3.0, Color32::from_rgb(4, 12, 10));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_rgb(18, 45, 38)),
        egui::StrokeKind::Outside,
    );

    // 2. Tiny title label
    painter.text(
        Pos2::new(rect.left() + 6.0, rect.top() + 4.0),
        egui::Align2::LEFT_TOP,
        title,
        FontId::monospace(9.0),
        Color32::from_rgb(60, 120, 100),
    );

    // 4. Glowing VFD characters
    let glow_color = Color32::from_rgba_premultiplied(VFD_TEAL.r(), VFD_TEAL.g(), VFD_TEAL.b(), 60);
    let text_pos = Pos2::new(rect.right() - 8.0, rect.bottom() - 4.0);

    // Shadow glow
    painter.text(
        text_pos + Vec2::new(0.5, 0.5),
        egui::Align2::RIGHT_BOTTOM,
        content,
        FontId::monospace(14.0),
        glow_color,
    );
    // Sharp filament
    painter.text(
        text_pos,
        egui::Align2::RIGHT_BOTTOM,
        content,
        FontId::monospace(14.0),
        VFD_TEAL,
    );
}
