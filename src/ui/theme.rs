use eframe::egui::{self, Color32, Stroke, Vec2};

pub const CHASSIS_BG: Color32 = Color32::from_rgb(11, 13, 17);
pub const FACEPLATE_BG: Color32 = Color32::from_rgb(20, 24, 32);
pub const CARD_BG: Color32 = Color32::from_rgb(27, 33, 45);
pub const CARD_HOVER: Color32 = Color32::from_rgb(34, 43, 58);
pub const CHAMBER_BG: Color32 = Color32::from_rgb(8, 10, 14);

pub const BEZEL_STROKE: Color32 = Color32::from_rgb(46, 56, 74);
pub const BEZEL_LIGHT: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 25);
pub const BEZEL_DARK: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 120);

pub const AMBER_WARM: Color32 = Color32::from_rgb(255, 176, 59);
pub const AMBER_GLOW: Color32 = Color32::from_rgba_premultiplied(255, 176, 59, 40);
pub const GOLD_CHAMPAGNE: Color32 = Color32::from_rgb(229, 195, 120);
pub const GOLD_MUTED: Color32 = Color32::from_rgb(175, 148, 92);
pub const PHOSPHOR_CYAN: Color32 = Color32::from_rgb(56, 217, 217);
pub const SIGNAL_RUBY: Color32 = Color32::from_rgb(255, 75, 75);
pub const VFD_TEAL: Color32 = Color32::from_rgb(78, 220, 190);
pub const NEEDLE_CREAM: Color32 = Color32::from_rgb(255, 246, 229);
pub const METER_BG: Color32 = Color32::from_rgb(243, 236, 218);
pub const METER_OVERLOAD: Color32 = Color32::from_rgb(220, 65, 55);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 242, 248);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(145, 160, 178);
pub const TEXT_DARK: Color32 = Color32::from_rgb(28, 28, 34);

pub fn apply_audiophile_style(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::dark());
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();

    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.button_padding = Vec2::new(14.0, 7.0);
    style.spacing.interact_size.y = 30.0;

    style.visuals.panel_fill = CHASSIS_BG;
    style.visuals.window_fill = FACEPLATE_BG;
    style.visuals.selection.bg_fill = Color32::from_rgb(45, 60, 80);
    style.visuals.selection.stroke = Stroke::new(1.0, AMBER_WARM);
    style.visuals.override_text_color = Some(TEXT_PRIMARY);

    style.visuals.widgets.noninteractive.bg_fill = CARD_BG;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BEZEL_STROKE);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);

    style.visuals.widgets.inactive.weak_bg_fill = CARD_BG;
    // Fill of check boxes and slider handles: lighter than the menus they sit in.
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(58, 72, 94);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BEZEL_STROKE);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);

    style.visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
    style.visuals.widgets.hovered.bg_fill = CARD_HOVER;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, GOLD_CHAMPAGNE);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, Color32::WHITE);

    style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(42, 54, 72);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(42, 54, 72);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.2, AMBER_WARM);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.5, AMBER_WARM);

    style.visuals.window_stroke = Stroke::new(1.0, BEZEL_STROKE);
    style.visuals.window_corner_radius = egui::CornerRadius::same(6);

    ctx.set_style_of(egui::Theme::Dark, style);
}
