//! "Is this lossless real or fake?" card: one big verdict, a frequency ruler a non-expert can
//! read at a glance, a yes/no checklist, and the technical reasons folded away.
use super::super::{materials, theme::*};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use vt_audio_check::{
    assessment::{self, SourceStatus, SourceVerdict, VerdictLevel},
    model::Report,
};

pub const VERDICT_GREEN: Color32 = Color32::from_rgb(92, 214, 128);

/// The single colour that stands for a verdict everywhere (card, ruler, file list badge).
pub fn verdict_color(level: VerdictLevel) -> Color32 {
    match level {
        VerdictLevel::LikelyGenuine => VERDICT_GREEN,
        VerdictLevel::FakeHiRes | VerdictLevel::Suspicious => AMBER_WARM,
        VerdictLevel::LikelyFake => SIGNAL_RUBY,
        VerdictLevel::Lossy => Color32::from_rgb(220, 140, 90),
        VerdictLevel::Unknown => TEXT_MUTED,
    }
}

#[derive(Clone, Copy)]
pub enum Glyph {
    Check,
    Cross,
    Warn,
    Dot,
    Question,
}

pub fn verdict_glyph(level: VerdictLevel) -> Glyph {
    match level {
        VerdictLevel::LikelyGenuine => Glyph::Check,
        VerdictLevel::FakeHiRes | VerdictLevel::Suspicious => Glyph::Warn,
        VerdictLevel::LikelyFake => Glyph::Cross,
        VerdictLevel::Lossy => Glyph::Dot,
        VerdictLevel::Unknown => Glyph::Question,
    }
}

/// Icons are drawn with strokes: the bundled fonts lack several of these symbols (✖ showed as
/// a box), and painted shapes scale cleanly at every size.
pub fn paint_glyph(painter: &egui::Painter, center: Pos2, size: f32, glyph: Glyph, color: Color32) {
    let r = size / 2.0;
    let stroke = Stroke::new((size * 0.14).max(1.6), color);
    match glyph {
        Glyph::Check => {
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.75, 0.0),
                    center + Vec2::new(-r * 0.2, r * 0.55),
                    center + Vec2::new(r * 0.8, -r * 0.6),
                ],
                stroke,
            );
        }
        Glyph::Cross => {
            let d = r * 0.6;
            painter.line_segment(
                [center + Vec2::new(-d, -d), center + Vec2::new(d, d)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-d, d), center + Vec2::new(d, -d)],
                stroke,
            );
        }
        Glyph::Dot => {
            painter.circle_filled(center, r * 0.45, color);
        }
        Glyph::Warn | Glyph::Question => {
            let text = if matches!(glyph, Glyph::Warn) {
                "!"
            } else {
                "?"
            };
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                text,
                FontId::proportional(size * 1.05),
                color,
            );
        }
    }
}

/// Glyph in a tinted circle, allocated inline in a layout.
pub fn glyph_badge(ui: &mut Ui, size: f32, glyph: Glyph, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(rect.center(), size / 2.0, color.gamma_multiply(0.18));
    painter.circle_stroke(rect.center(), size / 2.0 - 1.0, Stroke::new(1.2, color));
    paint_glyph(painter, rect.center(), size * 0.62, glyph, color);
}

pub fn render_source_verdict(ui: &mut Ui, en: bool, report: &Report) {
    let verdict = assessment::source_verdict(report, en);
    let color = verdict_color(verdict.level);
    egui::Frame::new()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.5, color))
        .corner_radius(6)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 4.0).max(100.0));
            ui.label(
                RichText::new(if en {
                    "IS THIS LOSSLESS REAL OR FAKE?"
                } else {
                    "LOSSLESS THẬT HAY GIẢ?"
                })
                .size(11.0)
                .color(GOLD_CHAMPAGNE),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                verdict_seal(ui, verdict.level, color);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(&verdict.title)
                            .size(21.0)
                            .strong()
                            .color(color),
                    );
                    if let Some(estimate) = &verdict.estimated_source {
                        ui.label(
                            RichText::new(format!(
                                "{} {estimate}",
                                if en {
                                    "Probable original:"
                                } else {
                                    "Nguồn gốc có thể là:"
                                }
                            ))
                            .size(13.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                        );
                    }
                    if verdict.applicable_checks > 0 {
                        check_leds(ui, en, &verdict);
                    }
                });
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(&verdict.summary)
                    .size(13.5)
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(2.0);
            ui.label(RichText::new(&verdict.advice).size(12.0).color(TEXT_MUTED));

            if verdict.audio_up_to_hz.is_some() {
                ui.add_space(12.0);
                frequency_ruler(ui, en, &verdict, report);
            }

            if !verdict.checks.is_empty() {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(if en {
                        "WHAT WAS CHECKED"
                    } else {
                        "ĐÃ KIỂM TRA NHỮNG GÌ"
                    })
                    .size(11.0)
                    .color(GOLD_MUTED),
                );
                for check in &verdict.checks {
                    let (icon, answer, answer_color) = match check.status {
                        SourceStatus::NoSignsDetected => {
                            (Glyph::Check, if en { "No" } else { "Không" }, VERDICT_GREEN)
                        }
                        SourceStatus::SignsDetected => (
                            Glyph::Warn,
                            if en {
                                "Yes — sign found"
                            } else {
                                "Có dấu hiệu"
                            },
                            AMBER_WARM,
                        ),
                        _ => (
                            Glyph::Question,
                            if en {
                                "Not enough data"
                            } else {
                                "Chưa đủ dữ liệu"
                            },
                            TEXT_MUTED,
                        ),
                    };
                    let response = ui
                        .horizontal(|ui| {
                            glyph_badge(ui, 18.0, icon, answer_color);
                            ui.label(RichText::new(check.question).size(13.0).color(TEXT_PRIMARY));
                            ui.label(
                                RichText::new(answer)
                                    .size(13.0)
                                    .strong()
                                    .color(answer_color),
                            );
                        })
                        .response;
                    response.on_hover_text(&check.reason);
                }
                ui.label(
                    RichText::new(if en {
                        "Hover a line for the reason."
                    } else {
                        "Rê chuột vào từng dòng để xem lý do."
                    })
                    .size(11.0)
                    .color(TEXT_MUTED),
                );
            }

            ui.add_space(6.0);
            egui::CollapsingHeader::new(
                RichText::new(if en {
                    "Technical details for experts"
                } else {
                    "Chi tiết kỹ thuật (cho người rành)"
                })
                .size(12.0)
                .color(GOLD_MUTED),
            )
            .id_salt("source_verdict_details")
            .show(ui, |ui| technical_details(ui, en, report));
        });
}

/// Big round "stamp" with the verdict icon.
fn verdict_seal(ui: &mut Ui, level: VerdictLevel, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(54.0), egui::Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    painter.circle_filled(c, 26.0, color.gamma_multiply(0.18));
    painter.circle_stroke(c, 24.0, Stroke::new(2.5, color));
    paint_glyph(painter, c, 26.0, verdict_glyph(level), color);
}

/// One LED per applicable check: green = clean, amber = sign, grey = unknown.
fn check_leds(ui: &mut Ui, en: bool, verdict: &SourceVerdict) {
    ui.horizontal(|ui| {
        for check in &verdict.checks {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
            let (led, lit) = match check.status {
                SourceStatus::NoSignsDetected => (VERDICT_GREEN, true),
                SourceStatus::SignsDetected => (AMBER_WARM, true),
                _ => (Color32::from_rgb(70, 80, 95), false),
            };
            materials::paint_jewel_led(ui.painter(), rect.center(), 4.5, led, lit);
        }
        ui.label(
            RichText::new(if en {
                format!(
                    "{} / {} checks clean",
                    verdict.clean_checks, verdict.applicable_checks
                )
            } else {
                format!(
                    "{} / {} phép dò sạch",
                    verdict.clean_checks, verdict.applicable_checks
                )
            })
            .size(12.0)
            .color(TEXT_MUTED),
        );
    });
}

/// Horizontal ruler from 0 Hz to the format's limit (Nyquist). The filled part is where the
/// file really carries sound; reference ticks show where MP3 128/320 and CD stop.
fn frequency_ruler(ui: &mut Ui, en: bool, verdict: &SourceVerdict, report: &Report) {
    let Some(up_to) = verdict.audio_up_to_hz else {
        return;
    };
    let limit = verdict.format_limit_hz.max(1.0);
    let khz = |hz: f64| assessment::khz_label(hz, en);
    ui.label(
        RichText::new(if en {
            format!(
                "Sound reaches {} — this format can hold up to {}",
                khz(up_to),
                khz(limit)
            )
        } else {
            format!(
                "Âm thanh kéo tới {} — định dạng này chứa được tối đa {}",
                khz(up_to),
                khz(limit)
            )
        })
        .size(12.5)
        .strong()
        .color(TEXT_PRIMARY),
    );
    let width = ui.available_width().max(160.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 58.0), egui::Sense::hover());
    let bar = Rect::from_min_size(rect.min + Vec2::new(0.0, 4.0), Vec2::new(width, 20.0));
    let painter = ui.painter();
    materials::paint_recessed_chamber(painter, bar, 3.0);
    let x_of = |hz: f64| bar.left() + (hz / limit).clamp(0.0, 1.0) as f32 * bar.width();

    // Filled band: gradient from teal to the verdict colour so "where it stops" stands out.
    let color = verdict_color(verdict.level);
    let fill_end = x_of(up_to);
    let steps = 48;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let x0 = bar.left() + t0 * (fill_end - bar.left());
        let x1 = bar.left() + t1 * (fill_end - bar.left());
        let c = lerp_color(VFD_TEAL, color, t0);
        painter.rect_filled(
            // Opaque and edge-to-edge: translucent overlapping slices showed as vertical seams.
            Rect::from_min_max(
                Pos2::new(x0, bar.top() + 2.0),
                Pos2::new(x1 + 0.5, bar.bottom() - 2.0),
            ),
            0.0,
            c,
        );
    }
    // The empty part (no sound) is hatched lightly so it reads as "missing".
    let mut x = fill_end + 4.0;
    while x < bar.right() - 2.0 {
        painter.line_segment(
            [
                Pos2::new(x, bar.bottom() - 3.0),
                Pos2::new((x + 8.0).min(bar.right() - 2.0), bar.top() + 3.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
        );
        x += 7.0;
    }
    painter.line_segment(
        [
            Pos2::new(fill_end, bar.top() - 3.0),
            Pos2::new(fill_end, bar.bottom() + 3.0),
        ],
        Stroke::new(2.5, color),
    );

    // Reference ticks below the bar.
    let mut marks: Vec<(f64, &str)> =
        vec![(16_000., "MP3 128"), (20_000., "MP3 320"), (22_050., "CD")];
    if report.metadata.sample_rate > 48_000 {
        marks.push((24_000., "48 kHz"));
    }
    let mut last_label_right = f32::NEG_INFINITY;
    for (hz, label) in marks {
        if hz >= limit {
            continue;
        }
        let mx = x_of(hz);
        painter.line_segment(
            [Pos2::new(mx, bar.top()), Pos2::new(mx, bar.bottom() + 6.0)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
        );
        let galley = painter.layout_no_wrap(label.to_string(), FontId::monospace(9.5), TEXT_MUTED);
        let left = (mx - galley.size().x / 2.0).max(bar.left());
        if left > last_label_right + 4.0 {
            last_label_right = left + galley.size().x;
            painter.galley(Pos2::new(left, bar.bottom() + 8.0), galley, TEXT_MUTED);
        }
    }
    painter.text(
        Pos2::new(bar.left(), bar.bottom() + 22.0),
        egui::Align2::LEFT_TOP,
        if en {
            "0 Hz · bass"
        } else {
            "0 Hz · âm trầm"
        },
        FontId::proportional(10.0),
        TEXT_MUTED,
    );
    painter.text(
        Pos2::new(bar.right(), bar.bottom() + 22.0),
        egui::Align2::RIGHT_TOP,
        if en {
            "treble · format limit"
        } else {
            "âm cao · giới hạn định dạng"
        },
        FontId::proportional(10.0),
        TEXT_MUTED,
    );
    ui.label(
        RichText::new(if en {
            "MP3/AAC throw away the highest sounds, so their bar stops early (≈16 kHz at 128 kb/s, ≈20 kHz at 320 kb/s). A real lossless file usually fills up to about 20–22 kHz."
        } else {
            "MP3/AAC bỏ đi phần âm cao nhất nên thanh của chúng dừng sớm (≈16 kHz ở 128 kb/s, ≈20 kHz ở 320 kb/s). File lossless thật thường đầy tới khoảng 20–22 kHz."
        })
        .size(11.0)
        .color(TEXT_MUTED),
    );
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// The original per-check table and raw numbers, unchanged in meaning.
fn technical_details(ui: &mut Ui, en: bool, report: &Report) {
    ui.label(format!(
        "{}: {}",
        if en {
            "Hi-Res specifications"
        } else {
            "Thông số Hi-Res"
        },
        if assessment::hi_res(&report.metadata) {
            if en {
                "Meets the app convention"
            } else {
                "Đạt quy ước ứng dụng"
            }
        } else if en {
            "Not established (below thresholds or unknown encoding/depth)"
        } else {
            "Chưa xác lập (không đạt ngưỡng hoặc thiếu thông tin codec/bit depth)"
        }
    ));
    let source = assessment::source_assessment(report);
    let rows = [
        (
            if en {
                "Lossy-to-lossless (spectral edge)"
            } else {
                "Lossy chuyển sang lossless (vách phổ)"
            },
            source.lossy_origin,
            &source.reasons.lossy_origin,
        ),
        (
            if en {
                "Lossy encoder trace in tags"
            } else {
                "Dấu vết encoder trong tag"
            },
            source.encoder_trace,
            &source.reasons.encoder_trace,
        ),
        (
            if en {
                "Re-compressed lossy file"
            } else {
                "Lossy nén lại (bitrate so với phổ)"
            },
            source.recompression,
            &source.reasons.recompression,
        ),
        (
            if en { "Upsampling" } else { "Upsample" },
            source.upsampling,
            &source.reasons.upsampling,
        ),
        (
            if en {
                "Real bit depth below declared"
            } else {
                "Bit depth thực thấp hơn khai báo"
            },
            source.padded_bit_depth,
            &source.reasons.padded_bit_depth,
        ),
    ];
    for (label, status, why) in rows {
        if status == SourceStatus::NotApplicable {
            continue;
        }
        let color = if status == SourceStatus::SignsDetected {
            AMBER_WARM
        } else {
            TEXT_MUTED
        };
        ui.label(RichText::new(format!("{label}: {}", status.label(en))).color(color));
        ui.label(RichText::new(why.as_str()).size(12.0).color(TEXT_MUTED));
    }
    if let Some(obs) = report
        .deep
        .as_ref()
        .and_then(|d| d.source_observations.as_ref())
    {
        if let Some(hz) = obs.bandwidth_hz {
            ui.label(
                RichText::new(format!(
                    "{}: {hz:.0} Hz",
                    if en {
                        "99.9999% average spectral energy below"
                    } else {
                        "99,9999% năng lượng phổ trung bình dưới"
                    }
                ))
                .size(12.0)
                .color(TEXT_MUTED),
            );
        }
        if let Some(hz) = obs.cliff_hz {
            ui.label(
                RichText::new(format!(
                    "{}: {hz:.0} Hz ({:.0} dB)",
                    if en {
                        "Steepest spectral edge"
                    } else {
                        "Vách phổ dốc nhất"
                    },
                    obs.cliff_drop_db.unwrap_or_default()
                ))
                .size(12.0)
                .color(TEXT_MUTED),
            );
        }
        if let Some(bits) = obs.effective_bits {
            ui.label(
                RichText::new(format!(
                    "~{bits} bit {} ({} {})",
                    if en { "effective" } else { "thực" },
                    obs.active_samples,
                    if en {
                        "active samples"
                    } else {
                        "mẫu có tín hiệu"
                    }
                ))
                .size(12.0)
                .color(TEXT_MUTED),
            );
        }
    }
    ui.add_space(4.0);
    ui.label(RichText::new(if en {
        "Suspected means a sign worth checking; Not seen does not mean authentic. Each check covers one sign only. Reasons are shown in Vietnamese."
    } else {
        source.reason
    }).size(12.0).color(TEXT_MUTED));
    if !en {
        ui.label(
            RichText::new(assessment::SOURCE_NOTE)
                .size(12.0)
                .color(TEXT_MUTED),
        );
        ui.label(
            RichText::new(assessment::FORMAT_NOTE)
                .size(12.0)
                .color(TEXT_MUTED),
        );
    }
}
