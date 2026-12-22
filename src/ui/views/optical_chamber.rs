use super::super::{
    layout, materials, motion,
    spectrum_view::{CutMark, View},
    theme::*,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use std::sync::Arc;
use vt_audio_check::{
    config::{ColorMap, Display, FreqWarp},
    dsp::{Preview, palette_for},
    i18n::t,
    model::{LoudnessPoint, clock},
};

/// A time range worth looking at (finding), drawn as a coloured tick under the spectrogram.
pub struct Marker {
    pub start: f64,
    pub end: f64,
    pub code: String,
    pub color: Color32,
}

pub fn marker_color(code: &str) -> Color32 {
    match code {
        "clipping" | "intersample_clip" | "true_peak" => SIGNAL_RUBY,
        "true_peak_region" => AMBER_WARM,
        "silence" => TEXT_MUTED,
        "imbalance" => PHOSPHOR_CYAN,
        "stuck_samples" | "click_suspect" | "dropout_suspect" => Color32::from_rgb(200, 120, 230),
        "bandwidth_drop" | "encoder_delay" => GOLD_MUTED,
        _ => GOLD_CHAMPAGNE,
    }
}

/// Everything the chamber draws on top of the spectrogram and reports back.
pub struct ChamberOverlay<'a> {
    /// Playhead position in seconds (timeline of the file shown).
    pub playhead: Option<f64>,
    pub playing: bool,
    /// Previous image, fading out under the current one, and the opacity of the current one.
    pub fade: Option<(&'a motion::Fade, f32)>,
    /// Uncovered part (0..1 of the file) while the spectrum is being built.
    pub reveal: Option<f32>,
    /// Finding (start time) to light up after jumping to it, and how strongly.
    pub flash: Option<(f64, f32)>,
    pub markers: &'a [Marker],
    pub loudness: &'a [LoudnessPoint],
    pub plr_psr: (Option<f64>, Option<f64>),
    /// Height to leave free under the chamber for whatever the caller draws next.
    pub below: f32,
    /// Full-spectrum view: no loudness strip and no telemetry line.
    pub minimal: bool,
    /// Output: a click (not a drag) on the spectrogram, in seconds.
    pub clicked: Option<f64>,
    /// Output: previous / next marker button, in seconds.
    pub jump: Option<f64>,
    /// Where the sound stops, once the whole file has been measured.
    pub mark: Option<CutMark>,
    pub show_mark: bool,
    /// Only the highest frequencies, on a linear axis.
    pub focus: bool,
    /// The image can be drawn on a linear axis (history entries cannot be re-rendered).
    pub can_focus: bool,
}

/// Covers what has been decoded but not uncovered yet, with a glowing line at the edge.
fn paint_scan_line(ui: &Ui, area: Rect, zoom: [f32; 2], uncovered: f32) {
    let fraction = (uncovered - zoom[0]) / (zoom[1] - zoom[0]).max(1e-6);
    if fraction >= 1.0 {
        return;
    }
    let x = area.left() + fraction.max(0.0) * area.width();
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    // Same colour as the columns that are not decoded yet.
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(x, area.top()), area.right_bottom()),
        0.0,
        Color32::from_rgb(24, 30, 39),
    );
    if fraction < 0.0 {
        return;
    }
    let glow = 0.55 + 0.45 * motion::pulse(ui.ctx());
    let steps = 14;
    let step = 2.5;
    for i in 0..steps {
        let right = x - i as f32 * step;
        let strength = (1.0 - i as f32 / steps as f32).powi(2) * 0.35 * glow;
        painter.rect_filled(
            Rect::from_x_y_ranges(right - step..=right, area.y_range()),
            0.0,
            PHOSPHOR_CYAN.gamma_multiply(strength),
        );
    }
    painter.vline(
        x,
        area.y_range(),
        Stroke::new(1.5, PHOSPHOR_CYAN.gamma_multiply(glow)),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_optical_chamber(
    ui: &mut Ui,
    en: bool,
    texture: Option<&egui::TextureHandle>,
    preview: &Arc<Preview>,
    detail_preview: Option<&Arc<Preview>>,
    channel: &mut usize,
    display_cfg: &mut Display,
    zoom: &mut [f32; 2],
    drag_start: &mut Option<f32>,
    overlay: &mut ChamberOverlay<'_>,
    sample_rate: u32,
    on_reset_zoom: impl FnOnce(),
) {
    // 1. Chamber Top Deck Controls
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t("Kênh:", en)).strong().color(GOLD_CHAMPAGNE));

        ui.selectable_value(channel, 0, t("Tất cả", en));
        ui.selectable_value(channel, 1, t("1 / L", en));
        if preview.channels >= 2 {
            ui.selectable_value(channel, 2, t("2 / R", en));
        } else if *channel == 2 {
            *channel = 0;
        }

        if preview.channels > 2 {
            egui::ComboBox::from_id_salt("channels_opt")
                .selected_text(format!("Kênh {}", *channel))
                .show_ui(ui, |ui| {
                    for ch in 1..=preview.channels {
                        ui.selectable_value(channel, ch, format!("Kênh {ch}"));
                    }
                });
        }

        ui.add_space(8.0);
        let axis_label = match (display_cfg.warp, display_cfg.logarithmic) {
            (FreqWarp::Mel, _) => "Mel",
            (FreqWarp::Bark, _) => "Bark",
            (_, true) => "Log",
            _ => "Hz",
        };
        ui.label(RichText::new(t("Trục:", en)).color(TEXT_MUTED));
        // Inspecting the highs is always linear.
        ui.add_enabled_ui(!overlay.focus, |ui| {
            egui::ComboBox::from_id_salt("axis_opt")
                .selected_text(axis_label)
                .width(70.0)
                .show_ui(ui, |ui| {
                    for (label, warp, log) in [
                        (
                            if en {
                                "Hz (linear)"
                            } else {
                                "Hz (tuyến tính)"
                            },
                            FreqWarp::None,
                            false,
                        ),
                        ("Hz (log)", FreqWarp::None, true),
                        ("Mel", FreqWarp::Mel, false),
                        ("Bark", FreqWarp::Bark, false),
                    ] {
                        if ui
                            .selectable_label(
                                display_cfg.warp == warp
                                    && (warp != FreqWarp::None || display_cfg.logarithmic == log),
                                label,
                            )
                            .clicked()
                        {
                            display_cfg.warp = warp;
                            display_cfg.logarithmic = log;
                        }
                    }
                });
        });
        ui.add_enabled_ui(overlay.can_focus || overlay.focus, |ui| {
            ui.toggle_value(
                &mut overlay.focus,
                if en { "Inspect highs" } else { "Soi dải cao" },
            )
            .on_hover_text(if en {
                "Spread the highest frequencies over the whole height to look for a flat cut"
            } else {
                "Kéo dải tần cao ra hết khung để tìm vết cắt phẳng"
            });
        });
        if overlay.mark.is_some() {
            ui.toggle_value(
                &mut overlay.show_mark,
                if en { "Cut line" } else { "Vạch cắt" },
            );
        }
        ui.label(RichText::new(t("Màu:", en)).color(TEXT_MUTED));
        egui::ComboBox::from_id_salt("colormap_opt")
            .selected_text(display_cfg.colormap.label(en))
            .width(120.0)
            .show_ui(ui, |ui| {
                for map in ColorMap::ALL {
                    ui.selectable_value(&mut display_cfg.colormap, map, map.label(en));
                }
            });
        ui.add_space(8.0);
        {
            // Jump between findings (clipping, true-peak regions, silence …).
            let reference = overlay.playhead.unwrap_or(zoom[0] as f64 * preview.extent);
            let next = overlay
                .markers
                .iter()
                .map(|m| m.start)
                .filter(|s| *s > reference + 0.05)
                .fold(f64::INFINITY, f64::min);
            let previous = overlay
                .markers
                .iter()
                .map(|m| m.start)
                .filter(|s| *s < reference - 0.05)
                .fold(f64::NEG_INFINITY, f64::max);
            ui.add_enabled_ui(!overlay.markers.is_empty(), |ui| {
                if ui
                    .add_enabled(previous.is_finite(), egui::Button::new("‹"))
                    .on_hover_text(t("Điểm cảnh báo trước (PageUp)", en))
                    .clicked()
                {
                    overlay.jump = Some(previous);
                }
                ui.label(
                    RichText::new(format!("{} {}", overlay.markers.len(), t("điểm", en)))
                        .small()
                        .color(TEXT_MUTED),
                );
                if ui
                    .add_enabled(next.is_finite(), egui::Button::new("›"))
                    .on_hover_text(t("Điểm cảnh báo sau (PageDown)", en))
                    .clicked()
                {
                    overlay.jump = Some(next);
                }
            });
        }

        ui.add_space(8.0);
        if ui
            .button(RichText::new(t("Toàn bài", en)).color(TEXT_PRIMARY))
            .on_hover_text(t("Kéo vùng trên phổ để phóng to thời gian", en))
            .clicked()
        {
            on_reset_zoom();
        }

        ui.add_space(8.0);
        let total = preview.extent;
        let mut start = zoom[0] as f64 * total;
        let mut end = zoom[1] as f64 * total;
        ui.label(
            RichText::new(if en {
                "Time region (s):"
            } else {
                "Vùng thời gian (giây):"
            })
            .color(TEXT_MUTED),
        );

        let a = ui.add(
            egui::DragValue::new(&mut start)
                .speed(0.1)
                .range(0.0..=total),
        );
        let b = ui.add(egui::DragValue::new(&mut end).speed(0.1).range(0.0..=total));
        if (a.changed() || b.changed()) && end - start > 1.0 / preview.sample_rate as f64 {
            *zoom = [(start / total) as f32, (end / total) as f32];
        }
    });
    let total = preview.extent;

    // 2. Optical Chamber Frame Sizing (Optimized height for full page ergonomics)
    let channels = if *channel == 0 { preview.channels } else { 1 };
    let loudness_height = if overlay.minimal || overlay.loudness.is_empty() {
        0.0
    } else {
        64.0
    };
    // Time axis, telemetry line and the spacing between the rows.
    let footer = if overlay.minimal { 30.0 } else { 54.0 };
    // `max_rect` scrolls with the content, so scrolling does not change the height.
    let available = ui.max_rect().bottom() - ui.cursor().top();
    let desired_height = layout::spectrum_height(
        available,
        footer + loudness_height + overlay.below,
        channels,
    );
    let desired_width = (ui.available_width() - 140.0).max(180.0);
    let shown = detail_preview.unwrap_or(preview);
    let frequency_display: &Display = &shown.display;
    let view = View::new(
        frequency_display,
        sample_rate,
        overlay.focus,
        overlay.mark.as_ref().map(|m| m.hz),
    );

    let mut chamber_inner: Option<Rect> = None;
    ui.horizontal(|ui| {
        // Y-axis Frequency Labels (Laser graticule labels on left)
        let (axes, _) =
            ui.allocate_exact_size(Vec2::new(56.0, desired_height), egui::Sense::hover());
        for ch in 0..channels {
            let rect = Rect::from_min_size(
                axes.min + Vec2::new(0.0, ch as f32 * desired_height / channels as f32),
                Vec2::new(56.0, desired_height / channels as f32),
            );
            for tick in 0..=4 {
                if tick == 4 && ch + 1 < channels {
                    continue;
                }
                let y = egui::lerp(rect.top()..=rect.bottom() - 12.0, tick as f32 / 4.0);
                ui.painter().text(
                    Pos2::new(rect.right() - 4.0, y),
                    egui::Align2::RIGHT_TOP,
                    format!("{:.1}k", view.hz_at(1.0 - tick as f32 / 4.0) / 1000.0),
                    FontId::monospace(11.0),
                    PHOSPHOR_CYAN,
                );
            }
        }

        // Main Spectrogram Optical Well
        if let Some(tex) = texture {
            let (v0, v1) = if *channel == 0 {
                (0.0, 1.0)
            } else {
                (
                    (*channel - 1) as f32 / preview.channels as f32,
                    *channel as f32 / preview.channels as f32,
                )
            };

            let (chamber_rect, _) = ui.allocate_exact_size(
                Vec2::new(desired_width, desired_height),
                egui::Sense::hover(),
            );

            // 1. Paint recessed chamber well & 4 corner screws
            materials::paint_recessed_chamber(ui.painter(), chamber_rect, 4.0);
            materials::paint_screw(
                ui.painter(),
                chamber_rect.left_top() + Vec2::new(8.0, 8.0),
                3.0,
            );
            materials::paint_screw(
                ui.painter(),
                chamber_rect.right_top() + Vec2::new(-8.0, 8.0),
                3.0,
            );
            materials::paint_screw(
                ui.painter(),
                chamber_rect.left_bottom() + Vec2::new(8.0, -8.0),
                3.0,
            );
            materials::paint_screw(
                ui.painter(),
                chamber_rect.right_bottom() + Vec2::new(-8.0, -8.0),
                3.0,
            );

            // 2. Spectrogram Texture Image
            let inner_rect = chamber_rect.shrink(4.0);
            chamber_inner = Some(inner_rect);
            let uv_rect = Rect::from_min_max(
                Pos2::new(
                    if detail_preview.is_some() {
                        0.0
                    } else {
                        zoom[0]
                    },
                    v0,
                ),
                Pos2::new(
                    if detail_preview.is_some() {
                        1.0
                    } else {
                        zoom[1]
                    },
                    v1,
                ),
            );

            let response = ui.allocate_rect(inner_rect, egui::Sense::click_and_drag());
            let mut tint = Color32::WHITE;
            // The outgoing image may be on another axis, which a cropped view cannot show.
            if let Some((old, opacity)) = overlay.fade.filter(|_| !view.focused()) {
                let window =
                    Rect::from_min_max(Pos2::new(old.window[0], v0), Pos2::new(old.window[1], v1));
                ui.painter()
                    .image(old.texture.id(), inner_rect, window, Color32::WHITE);
                tint = Color32::WHITE.gamma_multiply(opacity);
            }
            if view.focused() {
                // The top of each channel's strip, stretched over that channel's share.
                let strip = (v1 - v0) / channels as f32;
                let height = inner_rect.height() / channels as f32;
                for ch in 0..channels {
                    let top = v0 + ch as f32 * strip;
                    let target = Rect::from_min_size(
                        inner_rect.min + Vec2::new(0.0, ch as f32 * height),
                        Vec2::new(inner_rect.width(), height),
                    );
                    let part = Rect::from_min_max(
                        Pos2::new(uv_rect.min.x, top),
                        Pos2::new(uv_rect.max.x, top + strip * view.visible()),
                    );
                    ui.painter().image(tex.id(), target, part, tint);
                }
            } else {
                ui.painter().image(tex.id(), inner_rect, uv_rect, tint);
            }
            if let Some(uncovered) = overlay.reveal {
                paint_scan_line(ui, inner_rect, *zoom, uncovered);
            }

            if overlay.focus && !view.focused() {
                let text = ui.painter().layout_no_wrap(
                    if en {
                        "Drawing the highs…"
                    } else {
                        "Đang dựng dải cao…"
                    }
                    .into(),
                    FontId::proportional(13.0),
                    TEXT_PRIMARY,
                );
                let at = inner_rect.center_top() + Vec2::new(-text.size().x / 2.0, 10.0);
                ui.painter().rect_filled(
                    Rect::from_min_size(at, text.size()).expand(5.0),
                    3.0,
                    Color32::from_black_alpha(200),
                );
                ui.painter().galley(at, text, TEXT_PRIMARY);
            }

            // Where the sound stops.
            if overlay.show_mark
                && let Some(mark) = &overlay.mark
                && let Some(fraction) = view.fraction_of(mark.hz)
            {
                let color = if mark.alarm { SIGNAL_RUBY } else { VFD_TEAL };
                let height = inner_rect.height() / channels as f32;
                for ch in 0..channels {
                    let top = inner_rect.top() + ch as f32 * height;
                    let y = top + (1.0 - fraction) * height;
                    let ends = [
                        Pos2::new(inner_rect.left(), y),
                        Pos2::new(inner_rect.right(), y),
                    ];
                    // Dark underlay: the line has to read on the brightest colours too.
                    ui.painter()
                        .line_segment(ends, Stroke::new(3.0, Color32::from_black_alpha(150)));
                    ui.painter().extend(egui::Shape::dashed_line(
                        &ends,
                        Stroke::new(1.5, color),
                        8.0,
                        5.0,
                    ));
                    if ch == 0 {
                        let text = ui.painter().layout_no_wrap(
                            mark.label.clone(),
                            FontId::proportional(12.0),
                            color,
                        );
                        // Below the line when there is no room above it.
                        let above = y - text.size().y - 4.0;
                        let at = Pos2::new(
                            inner_rect.right() - text.size().x - 8.0,
                            if above < top { y + 4.0 } else { above },
                        );
                        ui.painter().rect_filled(
                            Rect::from_min_size(at, text.size()).expand(3.0),
                            3.0,
                            Color32::from_black_alpha(190),
                        );
                        ui.painter().galley(at, text, color);
                    }
                }
            }

            // Channel watermark text
            for ch in 0..channels {
                let pos = inner_rect.min
                    + Vec2::new(
                        10.0,
                        ch as f32 * inner_rect.height() / channels as f32 + 8.0,
                    );
                ui.painter().text(
                    pos,
                    egui::Align2::LEFT_TOP,
                    format!("CH {}", if *channel == 0 { ch + 1 } else { *channel }),
                    FontId::monospace(11.0),
                    GOLD_CHAMPAGNE,
                );
            }

            // 4. Cursor Hover Crosshair & Readout
            if let Some(pos) = response.hover_pos() {
                let t_frac = ((pos.x - inner_rect.left()) / inner_rect.width()).clamp(0.0, 1.0);
                let time = (zoom[0] + t_frac * (zoom[1] - zoom[0])) as f64 * total;
                let fraction =
                    ((pos.y - inner_rect.top()) / (inner_rect.height() / channels as f32)).fract();
                let hz = view.hz_at(1.0 - fraction);
                let caption = format!("{}  |  {:.0} Hz", clock(time), hz);
                response.clone().on_hover_text(caption);

                // Laser crosshair line
                ui.painter().line_segment(
                    [
                        Pos2::new(pos.x, inner_rect.top()),
                        Pos2::new(pos.x, inner_rect.bottom()),
                    ],
                    Stroke::new(1.0, AMBER_WARM),
                );
            }

            // 5. Click & Drag Region Selection (Vernier Caliper style)
            let events = ui.input(|i| i.raw.events.clone());
            for event in events {
                if let egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } = event
                {
                    let fraction =
                        ((pos.x - inner_rect.left()) / inner_rect.width()).clamp(0.0, 1.0);
                    if pressed
                        && inner_rect.contains(pos)
                        && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
                    {
                        *drag_start = Some(fraction);
                    }
                    if !pressed && let Some(start) = drag_start.take() {
                        if (fraction - start).abs() > 0.015 {
                            let old = *zoom;
                            *zoom = [
                                old[0] + start.min(fraction) * (old[1] - old[0]),
                                old[0] + start.max(fraction) * (old[1] - old[0]),
                            ];
                        } else if inner_rect.contains(pos) {
                            // A click without a drag: listen from here.
                            overlay.clicked =
                                Some((zoom[0] + fraction * (zoom[1] - zoom[0])) as f64 * total);
                        }
                    }
                }
            }

            // Findings strip along the bottom edge, with a tooltip for the one under the pointer.
            let span = (zoom[1] - zoom[0]) as f64 * total;
            let origin = zoom[0] as f64 * total;
            let x_of = |time: f64| {
                inner_rect.left() + ((time - origin) / span.max(1e-9)) as f32 * inner_rect.width()
            };
            let strip = Rect::from_min_max(
                Pos2::new(inner_rect.left(), inner_rect.bottom() - 7.0),
                inner_rect.right_bottom(),
            );
            for marker in overlay.markers {
                if marker.end < origin || marker.start > origin + span {
                    continue;
                }
                let x0 = x_of(marker.start).max(inner_rect.left());
                let x1 = x_of(marker.end).min(inner_rect.right()).max(x0 + 3.0);
                ui.painter().rect_filled(
                    Rect::from_x_y_ranges(x0..=x1, strip.y_range()),
                    0.0,
                    marker.color,
                );
            }
            if let Some((time, strength)) = overlay.flash
                && let Some(marker) = overlay
                    .markers
                    .iter()
                    .find(|m| (m.start - time).abs() < 1e-6)
                && marker.end >= origin
                && marker.start <= origin + span
            {
                let x0 = x_of(marker.start).max(inner_rect.left());
                let x1 = x_of(marker.end).min(inner_rect.right()).max(x0 + 3.0);
                // Closes in on the finding while it fades, so a very short one is seen too.
                let halo = 26.0 * strength;
                let band = Rect::from_x_y_ranges(x0 - halo..=x1 + halo, inner_rect.y_range())
                    .intersect(inner_rect);
                ui.painter()
                    .rect_filled(band, 0.0, marker.color.gamma_multiply(0.45 * strength));
                ui.painter().rect_stroke(
                    band,
                    0.0,
                    Stroke::new(1.5, marker.color.gamma_multiply(strength)),
                    egui::StrokeKind::Inside,
                );
            }
            if let Some(pos) = response.hover_pos()
                && pos.y >= strip.top() - 3.0
            {
                let time =
                    origin + ((pos.x - inner_rect.left()) / inner_rect.width()) as f64 * span;
                let slack = span * 0.004;
                if let Some(marker) = overlay
                    .markers
                    .iter()
                    .find(|m| time >= m.start - slack && time <= m.end + slack)
                {
                    egui::Tooltip::always_open(
                        ui.ctx().clone(),
                        ui.layer_id(),
                        ui.scope_id().with("marker_tip"),
                        egui::PopupAnchor::Pointer,
                    )
                    .show(|ui| {
                        ui.label(format!(
                            "{} · {} – {}",
                            marker.code,
                            clock(marker.start),
                            clock(marker.end)
                        ));
                    });
                }
            }
            // Playhead.
            if let Some(playhead) = overlay.playhead
                && playhead >= origin
                && playhead <= origin + span
            {
                // Zoomed in, the playhead crosses many pixels a second: draw more often. On a
                // whole track the usual rate already looks continuous.
                if overlay.playing
                    && motion::enabled(ui.ctx())
                    && f64::from(inner_rect.width()) > 40.0 * span
                {
                    motion::fast_repaint(ui.ctx());
                }
                let x = x_of(playhead);
                ui.painter().line_segment(
                    [
                        Pos2::new(x, inner_rect.top()),
                        Pos2::new(x, inner_rect.bottom()),
                    ],
                    Stroke::new(1.5, Color32::WHITE),
                );
                ui.painter().add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(x - 5.0, inner_rect.top()),
                        Pos2::new(x + 5.0, inner_rect.top()),
                        Pos2::new(x, inner_rect.top() + 7.0),
                    ],
                    Color32::WHITE,
                    Stroke::NONE,
                ));
            }

            // Visual Caliper Drag Box
            if let (Some(start), Some(pos)) = (*drag_start, ui.input(|i| i.pointer.latest_pos())) {
                let end = ((pos.x - inner_rect.left()) / inner_rect.width()).clamp(0.0, 1.0);
                let selection = Rect::from_x_y_ranges(
                    inner_rect.left() + start.min(end) * inner_rect.width()
                        ..=inner_rect.left() + start.max(end) * inner_rect.width(),
                    inner_rect.y_range(),
                );
                ui.painter().rect_filled(
                    selection,
                    0.0,
                    Color32::from_rgba_premultiplied(255, 176, 59, 45),
                );
                ui.painter().rect_stroke(
                    selection,
                    0.0,
                    Stroke::new(1.0, GOLD_CHAMPAGNE),
                    egui::StrokeKind::Outside,
                );
            }
        }

        // dB Color Scale Bar on Right
        let (bar, _) =
            ui.allocate_exact_size(Vec2::new(48.0, desired_height), egui::Sense::hover());
        materials::paint_recessed_chamber(ui.painter(), bar, 2.0);
        for y in 0..100 {
            let rgb = palette_for(frequency_display.colormap, -(y as f32));
            let strip = Rect::from_min_max(
                Pos2::new(
                    bar.left() + 2.0,
                    bar.top() + y as f32 / 100.0 * bar.height(),
                ),
                Pos2::new(
                    bar.left() + 14.0,
                    bar.top() + (y + 1) as f32 / 100.0 * bar.height(),
                ),
            );
            ui.painter()
                .rect_filled(strip, 0.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        }
        for tick in 0..=5 {
            ui.painter().text(
                Pos2::new(
                    bar.left() + 18.0,
                    egui::lerp(bar.top()..=bar.bottom() - 12.0, tick as f32 / 5.0),
                ),
                egui::Align2::LEFT_TOP,
                format!(
                    "{:.0}",
                    frequency_display.db_max
                        - tick as f32 * (frequency_display.db_max - frequency_display.db_min) / 5.0
                ),
                FontId::monospace(10.0),
                TEXT_MUTED,
            );
        }
    });

    // Time Axis Scale Bar below chamber
    {
        let (axis, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), egui::Sense::hover());
        for tick in 0..=5 {
            let t = zoom[0] + (zoom[1] - zoom[0]) * tick as f32 / 5.0;
            ui.painter().text(
                axis.min + Vec2::new(60.0 + desired_width * tick as f32 / 5.0, 2.0),
                egui::Align2::CENTER_TOP,
                clock(t as f64 * total),
                FontId::monospace(11.0),
                TEXT_MUTED,
            );
        }
    }

    // Loudness over time (LUFS-M / LUFS-S), aligned with the spectrogram's time axis.
    if loudness_height > 0.0
        && let Some(inner) = chamber_inner
    {
        let height = loudness_height;
        let (area, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let plot = Rect::from_x_y_ranges(inner.x_range(), area.top() + 14.0..=area.bottom() - 2.0);
        ui.painter()
            .rect_filled(plot, 2.0, Color32::from_rgb(9, 16, 27));
        let (origin, span) = (
            zoom[0] as f64 * total,
            ((zoom[1] - zoom[0]) as f64 * total).max(1e-9),
        );
        let y_of = |db: f32| plot.bottom() - ((db.clamp(-50.0, 0.0) + 50.0) / 50.0) * plot.height();
        for (db, label) in [(-14.0, "−14"), (-23.0, "−23")] {
            ui.painter().line_segment(
                [
                    Pos2::new(plot.left(), y_of(db)),
                    Pos2::new(plot.right(), y_of(db)),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 160, 200, 60)),
            );
            ui.painter().text(
                Pos2::new(plot.left() - 4.0, y_of(db)),
                egui::Align2::RIGHT_CENTER,
                label,
                FontId::monospace(10.0),
                TEXT_MUTED,
            );
        }
        let valid = |v: f32| v > vt_audio_check::loudness::FLOOR + 0.5;
        for (pick, color) in [
            (0usize, Color32::from_rgb(75, 193, 244)),
            (1usize, Color32::from_rgb(243, 160, 74)),
        ] {
            let value = |p: &LoudnessPoint| if pick == 0 { p.momentary } else { p.short_term };
            let mut points: Vec<Pos2> = Vec::new();
            for point in overlay.loudness {
                let t = f64::from(point.t);
                if t < origin - span * 0.02 || t > origin + span * 1.02 || !valid(value(point)) {
                    if points.len() > 1 {
                        ui.painter().add(egui::Shape::line(
                            std::mem::take(&mut points),
                            Stroke::new(1.2, color),
                        ));
                    }
                    points.clear();
                    continue;
                }
                points.push(Pos2::new(
                    plot.left() + ((t - origin) / span) as f32 * plot.width(),
                    y_of(value(point)),
                ));
            }
            if points.len() > 1 {
                ui.painter()
                    .add(egui::Shape::line(points, Stroke::new(1.2, color)));
            }
        }
        let ratio = |v: Option<f64>| v.map_or_else(|| "–".to_string(), |v| format!("{v:.1} dB"));
        ui.painter().text(
            Pos2::new(plot.left(), area.top()),
            egui::Align2::LEFT_TOP,
            format!(
                "LUFS-S (cam) / LUFS-M (xanh)   PLR {}   PSR {}",
                ratio(overlay.plr_psr.0),
                ratio(overlay.plr_psr.1)
            ),
            FontId::monospace(10.5),
            GOLD_MUTED,
        );
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && plot.contains(pos)
        {
            let time = origin + ((pos.x - plot.left()) / plot.width()) as f64 * span;
            if let Some(point) = overlay.loudness.iter().min_by(|a, b| {
                (f64::from(a.t) - time)
                    .abs()
                    .total_cmp(&(f64::from(b.t) - time).abs())
            }) {
                ui.painter().line_segment(
                    [
                        Pos2::new(pos.x, plot.top()),
                        Pos2::new(pos.x, plot.bottom()),
                    ],
                    Stroke::new(1.0, AMBER_WARM),
                );
                let show = |v: f32| {
                    if valid(v) {
                        format!("{v:.1}")
                    } else {
                        "–".into()
                    }
                };
                ui.painter().text(
                    Pos2::new(plot.right() - 4.0, area.top()),
                    egui::Align2::RIGHT_TOP,
                    format!(
                        "{}  S {}  M {}",
                        clock(time),
                        show(point.short_term),
                        show(point.momentary)
                    ),
                    FontId::monospace(10.5),
                    TEXT_PRIMARY,
                );
            }
        }
    }

    // Chamber Telemetry Watermark line
    if overlay.minimal {
        return;
    }
    ui.label(
        RichText::new(format!(
            "OPTICAL CHAMBER // {} · {} · {} · {:.0} → {:.0} dBFS",
            if preview.complete {
                "FULL SPECTRUM ACQUIRED"
            } else {
                "PARTIAL BUFFER"
            },
            clock(preview.seconds),
            match (frequency_display.warp, frequency_display.logarithmic) {
                (FreqWarp::Mel, _) => "MEL SCALE",
                (FreqWarp::Bark, _) => "BARK SCALE",
                (_, true) => "LOGARITHMIC 20Hz-NYQUIST",
                _ => "LINEAR SCALE",
            },
            frequency_display.db_min,
            frequency_display.db_max
        ))
        .monospace()
        .size(10.0)
        .color(GOLD_MUTED),
    );
}
