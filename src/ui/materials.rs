use super::theme::*;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, Vec2};

pub fn paint_chassis_panel(
    painter: &Painter,
    rect: Rect,
    corner_radius: f32,
    base_color: Color32,
    with_screws: bool,
) {
    // 1. Base metal surface (smooth matte anodized finish)
    painter.rect_filled(rect, corner_radius, base_color);

    // 2. Chamfered bevel: light on top/left, deep shadow on bottom/right
    painter.line_segment(
        [
            rect.left_top() + Vec2::new(corner_radius, 0.0),
            rect.right_top() - Vec2::new(corner_radius, 0.0),
        ],
        Stroke::new(1.0, BEZEL_LIGHT),
    );
    painter.line_segment(
        [
            rect.left_bottom() + Vec2::new(corner_radius, 0.0),
            rect.right_bottom() - Vec2::new(corner_radius, 0.0),
        ],
        Stroke::new(1.0, BEZEL_DARK),
    );

    // 4. Outer boundary stroke
    painter.rect_stroke(
        rect,
        corner_radius,
        Stroke::new(1.0, BEZEL_STROKE),
        egui::StrokeKind::Outside,
    );

    // 5. Corner hex screws if requested
    if with_screws && rect.width() > 80.0 && rect.height() > 80.0 {
        let margin = 10.0;
        paint_screw(painter, rect.left_top() + Vec2::new(margin, margin), 3.5);
        paint_screw(painter, rect.right_top() + Vec2::new(-margin, margin), 3.5);
        paint_screw(
            painter,
            rect.left_bottom() + Vec2::new(margin, -margin),
            3.5,
        );
        paint_screw(
            painter,
            rect.right_bottom() + Vec2::new(-margin, -margin),
            3.5,
        );
    }
}

pub fn paint_screw(painter: &Painter, center: Pos2, radius: f32) {
    // Outer recessed shadow
    painter.circle_filled(center, radius + 1.2, Color32::from_black_alpha(140));
    // Screw head (brushed silver / titanium)
    painter.circle_filled(center, radius, Color32::from_rgb(55, 65, 78));
    // Rim highlight
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(0.8, Color32::from_rgb(90, 105, 125)),
    );
    // Slot indentation (slotted angle 45 deg)
    let dir = Vec2::new(0.707, 0.707) * (radius * 0.75);
    painter.line_segment(
        [center - dir, center + dir],
        Stroke::new(1.2, Color32::from_rgb(18, 22, 28)),
    );
}

pub fn paint_recessed_chamber(painter: &Painter, rect: Rect, corner_radius: f32) {
    // 1. Deep optical well
    painter.rect_filled(rect, corner_radius, CHAMBER_BG);

    // 2. Inset shadow on top and left inside the chamber
    painter.line_segment(
        [
            rect.left_top() + Vec2::new(1.0, 1.0),
            rect.right_top() + Vec2::new(-1.0, 1.0),
        ],
        Stroke::new(1.5, Color32::from_black_alpha(180)),
    );
    painter.line_segment(
        [
            rect.left_top() + Vec2::new(1.0, 1.0),
            rect.left_bottom() + Vec2::new(1.0, -1.0),
        ],
        Stroke::new(1.5, Color32::from_black_alpha(180)),
    );

    // 3. Inner bottom highlight (light reflecting on lower inner bezel)
    painter.line_segment(
        [
            rect.left_bottom() + Vec2::new(2.0, -1.0),
            rect.right_bottom() + Vec2::new(-2.0, -1.0),
        ],
        Stroke::new(1.0, Color32::from_rgba_premultiplied(255, 255, 255, 20)),
    );

    // 4. Chamber border frame
    painter.rect_stroke(
        rect,
        corner_radius,
        Stroke::new(1.0, BEZEL_STROKE),
        egui::StrokeKind::Outside,
    );
}

/// A lit LED whose lamp breathes with `glow` (0..1) while work is running.
pub fn paint_working_led(painter: &Painter, center: Pos2, radius: f32, color: Color32, glow: f32) {
    let lamp = Color32::from_rgb(color.r() / 4, color.g() / 4, color.b() / 4)
        .lerp_to_gamma(color, 0.25 + 0.75 * glow);
    painter.circle_filled(
        center,
        radius + 3.0 + 4.0 * glow,
        color.gamma_multiply(0.22 * glow),
    );
    paint_jewel_led(painter, center, radius, lamp, true);
}

pub fn paint_jewel_led(painter: &Painter, center: Pos2, radius: f32, color: Color32, active: bool) {
    // Metallic bezel ring
    painter.circle_filled(center, radius + 2.0, Color32::from_rgb(45, 55, 70));
    painter.circle_stroke(
        center,
        radius + 2.0,
        Stroke::new(0.8, Color32::from_rgb(85, 100, 120)),
    );

    if active {
        // Glowing halo
        let halo_color = Color32::from_rgba_premultiplied(color.r(), color.g(), color.b(), 60);
        painter.circle_filled(center, radius + 5.0, halo_color);
        // Bright jewel lens
        painter.circle_filled(center, radius, color);
        // Lens specular highlight (light reflecting on top-left of glass lens)
        painter.circle_filled(
            center - Vec2::new(radius * 0.35, radius * 0.35),
            radius * 0.35,
            Color32::WHITE,
        );
    } else {
        // Unlit dark lens
        let dark_color = Color32::from_rgb(color.r() / 4, color.g() / 4, color.b() / 4);
        painter.circle_filled(center, radius, dark_color);
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(0.5, Color32::from_black_alpha(100)),
        );
    }
}
