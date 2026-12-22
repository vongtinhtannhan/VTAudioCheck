use super::super::{materials, theme::*};
use eframe::egui::{self, Color32, FontId, Pos2, Stroke, Vec2};

#[derive(Clone, Debug)]
pub struct VuMeterState {
    pub current_angle: f32, // in radians
    pub velocity: f32,
    pub peak_hold_db: f32,
    pub peak_timer: f32,
}

impl Default for VuMeterState {
    fn default() -> Self {
        Self {
            current_angle: -0.75, // minimum angle (corresponds to -20dB)
            velocity: 0.0,
            peak_hold_db: -60.0,
            peak_timer: 0.0,
        }
    }
}

impl VuMeterState {
    pub fn update(&mut self, current_db: f32, dt: f32) {
        // Map dB (-20 .. +3) to normalized range 0.0 .. 1.0 (with slight headroom to 1.15)
        let normalized = ((current_db + 20.0) / 23.0).clamp(0.0, 1.15);
        // Angle range: -0.75 rad (left, -20dB) to +0.75 rad (right, +3dB)
        let target_angle = -0.75 + normalized * 1.50;

        // Damped-spring needle smoothing (visual only). The input is a 20 ms sample peak of the
        // audio being played, so this is a peak meter with needle ballistics, not a VU meter.
        let spring = 110.0;
        let damping = 13.5;
        let force = (target_angle - self.current_angle) * spring;
        self.velocity += (force - self.velocity * damping) * dt;
        self.current_angle += self.velocity * dt;
        self.current_angle = self.current_angle.clamp(-0.82, 0.85);

        // Peak hold calculation
        if current_db > self.peak_hold_db {
            self.peak_hold_db = current_db;
            self.peak_timer = 1.2; // hold peak for 1.2 seconds
        } else {
            self.peak_timer -= dt;
            if self.peak_timer <= 0.0 {
                self.peak_hold_db -= dt * 15.0; // decay peak
            }
        }
    }
}

pub fn show_vu_meter(
    ui: &mut egui::Ui,
    state: &mut VuMeterState,
    channel_name: &str,
    current_db: f32,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    // Clipped: the needle's pivot lies below the dial and must not show under the meter.
    let painter = &ui
        .painter()
        .with_clip_rect(rect.expand(1.0).intersect(ui.clip_rect()));
    // Small dials have no room for the captions next to the channel name.
    let narrow = rect.width() < 160.0;

    // 1. Outer meter casing (brushed metal bezel with rounded edges)
    materials::paint_chassis_panel(painter, rect, 6.0, CARD_BG, false);

    // 2. Inset meter dial window (curved dial face)
    let dial_margin = 6.0;
    let dial_rect = rect.shrink(dial_margin);
    painter.rect_filled(dial_rect, 4.0, METER_BG);
    painter.rect_stroke(
        dial_rect,
        4.0,
        Stroke::new(1.0, Color32::from_rgb(180, 172, 155)),
        egui::StrokeKind::Inside,
    );

    // 3. Dial geometry
    let pivot = Pos2::new(
        dial_rect.center().x,
        dial_rect.bottom() + dial_rect.height() * 0.40,
    );
    let radius = dial_rect.height() * 1.05;

    // 4. Scale markings (-20 to +3 dB)
    let ticks = [
        (-20.0, "-20", false),
        (-10.0, "-10", false),
        (-7.0, "-7", false),
        (-5.0, "-5", false),
        (-3.0, "-3", false),
        (-1.0, "-1", false),
        (0.0, "0", true),
        (1.0, "+1", true),
        (2.0, "+2", true),
        (3.0, "+3", true),
    ];

    let angle_for_db = |db: f32| -> f32 {
        let norm = ((db + 20.0) / 23.0).clamp(0.0, 1.15);
        -0.75 + norm * 1.50
    };

    // Arc for normal zone (-20 to 0) in dark graphite
    let zero_angle = angle_for_db(0.0);
    let start_angle = angle_for_db(-20.0);
    let max_angle = angle_for_db(3.0);

    // Draw scale arc
    let steps = 40;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let a0 = start_angle + (max_angle - start_angle) * t0 - std::f32::consts::FRAC_PI_2;
        let a1 = start_angle + (max_angle - start_angle) * t1 - std::f32::consts::FRAC_PI_2;

        let is_overload = (a0 + std::f32::consts::FRAC_PI_2) >= zero_angle - 0.02;
        let arc_color = if is_overload {
            METER_OVERLOAD
        } else {
            TEXT_DARK
        };
        let arc_thickness = if is_overload { 2.5 } else { 1.5 };

        let p0 = pivot + Vec2::new(a0.cos(), a0.sin()) * (radius - 12.0);
        let p1 = pivot + Vec2::new(a1.cos(), a1.sin()) * (radius - 12.0);
        painter.line_segment([p0, p1], Stroke::new(arc_thickness, arc_color));
    }

    // Draw ticks & numbers
    for (db, label, is_red) in ticks {
        let ang = angle_for_db(db) - std::f32::consts::FRAC_PI_2;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let tick_len = if db == 0.0 || db == -20.0 || db == 3.0 {
            8.0
        } else {
            5.0
        };
        let tick_color = if is_red { METER_OVERLOAD } else { TEXT_DARK };

        let p_inner = pivot + dir * (radius - 12.0 - tick_len);
        let p_outer = pivot + dir * (radius - 12.0);
        painter.line_segment([p_inner, p_outer], Stroke::new(1.2, tick_color));

        // Label
        if dial_rect.width() > 140.0 {
            let p_text = pivot + dir * (radius - 26.0);
            painter.text(
                p_text,
                egui::Align2::CENTER_CENTER,
                label,
                FontId::proportional(9.0),
                tick_color,
            );
        }
    }

    // Dial branding text: peak scale and channel
    painter.text(
        Pos2::new(dial_rect.center().x, dial_rect.top() + 14.0),
        egui::Align2::CENTER_CENTER,
        if narrow {
            channel_name.to_string()
        } else {
            format!("PEAK // {channel_name}")
        },
        FontId::proportional(11.0),
        Color32::from_rgb(110, 102, 90),
    );

    // 5. Peak Indicator LED in upper right of dial
    let peak_led_pos = Pos2::new(dial_rect.right() - 14.0, dial_rect.top() + 14.0);
    let is_peaking = current_db >= -0.5 || state.peak_hold_db >= -0.5;
    materials::paint_jewel_led(painter, peak_led_pos, 3.5, SIGNAL_RUBY, is_peaking);
    painter.text(
        peak_led_pos - Vec2::new(14.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        if narrow { "" } else { "PEAK" },
        FontId::proportional(8.0),
        if is_peaking {
            SIGNAL_RUBY
        } else {
            Color32::from_rgb(130, 120, 105)
        },
    );

    // 6. Mechanical Needle
    let needle_angle = state.current_angle - std::f32::consts::FRAC_PI_2;
    let needle_dir = Vec2::new(needle_angle.cos(), needle_angle.sin());

    // Subtle needle drop shadow
    let shadow_offset = Vec2::new(2.0, 2.0);
    let shadow_tip = pivot + shadow_offset + needle_dir * (radius - 8.0);
    let shadow_base = pivot + shadow_offset - needle_dir * 8.0;
    painter.line_segment(
        [shadow_base, shadow_tip],
        Stroke::new(1.8, Color32::from_rgba_premultiplied(0, 0, 0, 50)),
    );

    // Needle body
    let needle_tip = pivot + needle_dir * (radius - 8.0);
    let needle_base = pivot - needle_dir * 8.0;
    let needle_color = if state.current_angle >= zero_angle {
        METER_OVERLOAD
    } else {
        Color32::from_rgb(22, 22, 26)
    };
    painter.line_segment([needle_base, needle_tip], Stroke::new(1.4, needle_color));

    // Needle pivot hub
    painter.circle_filled(pivot, 7.0, Color32::from_rgb(45, 45, 52));
    painter.circle_filled(pivot, 4.0, Color32::from_rgb(190, 160, 95));
    painter.circle_filled(pivot, 2.0, Color32::from_rgb(20, 20, 25));
}
