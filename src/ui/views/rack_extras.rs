//! Extra rack units: tags / cover / ReplayGain, loudness dynamics, delivery profiles, per-band
//! stereo correlation, bandwidth over time and the integrity check.
use super::super::{materials, theme::*};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use vt_audio_check::{
    dsp::BAND_NAMES,
    i18n::t,
    model::{IntegrityStatus, Report},
    profiles::{self, PROFILES},
    tags,
};

fn unit_title(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(text).size(11.0).color(GOLD_MUTED));
}

fn card(ui: &mut Ui, border: Color32, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0, border))
        .inner_margin(14.0)
        .corner_radius(4)
        .show(ui, add);
}

fn value_card(ui: &mut Ui, title: &str, value: String, color: Color32) {
    card(ui, BEZEL_STROKE, |ui| {
        ui.set_min_width(130.0);
        ui.label(RichText::new(title).size(10.0).color(TEXT_MUTED));
        ui.label(RichText::new(value).size(18.0).strong().color(color));
    });
}

#[allow(clippy::too_many_arguments)]
pub fn render_rack_extras(
    ui: &mut Ui,
    en: bool,
    report: &Report,
    profile: &mut String,
    cover: Option<&egui::TextureHandle>,
    integrity_running: bool,
    on_integrity: impl FnOnce(),
) {
    let meta = &report.metadata;
    let tags_info = &meta.tags;
    let number = |v: Option<f64>, unit: &str| {
        v.map(|v| format!("{v:.1} {unit}"))
            .unwrap_or_else(|| "N/A".into())
    };

    // ---- Tags, cover and ReplayGain ------------------------------------------------------
    let has_tags = !(tags_info.title.is_empty()
        && tags_info.artist.is_empty()
        && tags_info.album.is_empty()
        && tags_info.track_gain_db.is_none())
        || cover.is_some();
    if has_tags {
        unit_title(
            ui,
            if en {
                "TAGS & COVER ART"
            } else {
                "THẺ TAG & ẢNH BÌA"
            },
        );
        card(ui, BEZEL_STROKE, |ui| {
            ui.horizontal(|ui| {
                if let Some(texture) = cover {
                    ui.add(
                        egui::Image::new(texture)
                            .fit_to_exact_size(Vec2::splat(112.0))
                            .corner_radius(4),
                    );
                    ui.add_space(8.0);
                }
                ui.vertical(|ui| {
                    for (label, value) in [
                        (if en { "Title" } else { "Tên bài" }, &tags_info.title),
                        (if en { "Artist" } else { "Nghệ sĩ" }, &tags_info.artist),
                        ("Album", &tags_info.album),
                        (if en { "Encoder" } else { "Phần mềm mã hóa" }, &tags_info.encoder),
                    ] {
                        if !value.is_empty() {
                            ui.label(
                                RichText::new(format!("{label}: {value}")).color(TEXT_PRIMARY),
                            );
                        }
                    }
                    if let Some(gain) = tags_info.track_gain_db {
                        ui.label(
                            RichText::new(format!(
                                "ReplayGain: {gain:+.2} dB{}{}",
                                tags_info
                                    .track_peak
                                    .map(|p| format!(" · peak {p:.3}"))
                                    .unwrap_or_default(),
                                tags_info
                                    .album_gain_db
                                    .map(|g| format!(" · album {g:+.2} dB"))
                                    .unwrap_or_default()
                            ))
                            .color(TEXT_MUTED),
                        );
                        if let Some(deviation) = tags::replaygain_deviation(
                            tags_info,
                            report.deep.as_ref().and_then(|d| d.integrated_lufs),
                        ) {
                            let off = deviation.abs() > 1.5;
                            ui.label(
                                RichText::new(if en {
                                    format!(
                                        "{} measured loudness suggests {:+.2} dB (tag differs by {:+.1} dB)",
                                        if off { "⚠" } else { "OK" },
                                        gain - deviation,
                                        deviation
                                    )
                                } else {
                                    format!(
                                        "{} LUFS đo được gợi ý {:+.2} dB (tag lệch {:+.1} dB)",
                                        if off { "⚠" } else { "OK" },
                                        gain - deviation,
                                        deviation
                                    )
                                })
                                .size(12.0)
                                .color(if off { AMBER_WARM } else { VFD_TEAL }),
                            );
                        }
                    }
                });
            });
        });
    }

    let Some(deep) = &report.deep else {
        return;
    };

    // ---- Loudness dynamics -----------------------------------------------------------------
    unit_title(ui, "RACK UNIT 5 // LOUDNESS DYNAMICS");
    ui.horizontal_wrapped(|ui| {
        value_card(
            ui,
            "MAX SHORT-TERM (LUFS-S)",
            number(deep.max_short_term_lufs, "LUFS"),
            AMBER_WARM,
        );
        value_card(
            ui,
            "MAX MOMENTARY (LUFS-M)",
            number(deep.max_momentary_lufs, "LUFS"),
            PHOSPHOR_CYAN,
        );
        value_card(
            ui,
            "PLR (PEAK-TO-LOUDNESS)",
            number(deep.plr_db, "dB"),
            VFD_TEAL,
        );
        value_card(
            ui,
            "PSR (PEAK-TO-SHORT-TERM)",
            number(deep.psr_db, "dB"),
            VFD_TEAL,
        );
    });
    if deep.leading_silence_seconds.is_some() {
        ui.label(
            RichText::new(format!(
                "{}: {:.0} ms · {}: {:.0} ms (< −80 dBFS)",
                if en {
                    "Leading silence"
                } else {
                    "Im lặng đầu file"
                },
                deep.leading_silence_seconds.unwrap_or(0.) * 1000.,
                if en { "trailing" } else { "cuối file" },
                deep.trailing_silence_seconds.unwrap_or(0.) * 1000.,
            ))
            .size(12.0)
            .color(TEXT_MUTED),
        );
    }

    // ---- Delivery profiles -----------------------------------------------------------------
    unit_title(
        ui,
        if en {
            "RACK UNIT 6 // DELIVERY PROFILES"
        } else {
            "RACK UNIT 6 // HỒ SƠ CHUẨN PHÁT HÀNH"
        },
    );
    let active = profiles::find(profile).unwrap_or(&PROFILES[0]);
    card(ui, BEZEL_STROKE, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Hồ sơ đang dùng:", en)).color(TEXT_MUTED));
            egui::ComboBox::from_id_salt("profile_pick")
                .selected_text(if en { active.name_en } else { active.name })
                .width(330.0)
                .show_ui(ui, |ui| {
                    for p in profiles::all() {
                        if ui
                            .selectable_label(
                                p.id == active.id,
                                if en { p.name_en } else { p.name },
                            )
                            .clicked()
                        {
                            *profile = p.id.to_string();
                        }
                    }
                });
        });
        let verdict = profiles::evaluate(active, deep);
        let color = match verdict.pass {
            Some(true) => VFD_TEAL,
            Some(false) => SIGNAL_RUBY,
            None => TEXT_MUTED,
        };
        ui.label(
            RichText::new(verdict.label(en).to_uppercase())
                .size(20.0)
                .strong()
                .color(color),
        );
        for check in &verdict.checks {
            let (mark, c) = match check.pass {
                Some(true) => ("OK", VFD_TEAL),
                Some(false) => ("X", SIGNAL_RUBY),
                None => ("?", TEXT_MUTED),
            };
            ui.label(
                RichText::new(format!(
                    "{mark} {}: {} {} ({} {})",
                    if en { check.label_en } else { check.label },
                    check
                        .value
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "N/A".into()),
                    check.unit,
                    if en { "limit" } else { "giới hạn" },
                    check.limit
                ))
                .color(c),
            );
        }
        ui.label(
            RichText::new(active.note_for(en))
                .size(11.0)
                .color(TEXT_MUTED),
        );
        ui.add_space(6.0);
        egui::Grid::new("all_profiles")
            .spacing(Vec2::new(18.0, 4.0))
            .show(ui, |ui| {
                for p in profiles::all() {
                    let v = profiles::evaluate(p, deep);
                    ui.label(
                        RichText::new(if en { p.name_en } else { p.name })
                            .size(11.5)
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(v.label(en))
                            .size(11.5)
                            .strong()
                            .color(match v.pass {
                                Some(true) => VFD_TEAL,
                                Some(false) => SIGNAL_RUBY,
                                None => TEXT_MUTED,
                            }),
                    );
                    ui.end_row();
                }
            });
    });

    // ---- Per-band stereo correlation ----------------------------------------------------------
    if deep.band_correlation.iter().any(Option::is_some) {
        unit_title(
            ui,
            if en {
                "RACK UNIT 7 // STEREO CORRELATION BY BAND"
            } else {
                "RACK UNIT 7 // TƯƠNG QUAN L/R THEO DẢI"
            },
        );
        card(ui, BEZEL_STROKE, |ui| {
            for (name, value) in BAND_NAMES.iter().zip(&deep.band_correlation) {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [120.0, 16.0],
                        egui::Label::new(RichText::new(*name).color(TEXT_PRIMARY)),
                    );
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(180.0, 14.0), egui::Sense::hover());
                    materials::paint_recessed_chamber(ui.painter(), rect, 2.0);
                    match value {
                        Some(v) => {
                            let x = rect.left()
                                + ((*v as f32 + 1.0) / 2.0).clamp(0.0, 1.0) * rect.width();
                            let color = if *v > 0.999 {
                                AMBER_WARM
                            } else if *v >= 0.0 {
                                VFD_TEAL
                            } else {
                                SIGNAL_RUBY
                            };
                            ui.painter().line_segment(
                                [
                                    Pos2::new(x, rect.top() + 1.0),
                                    Pos2::new(x, rect.bottom() - 1.0),
                                ],
                                Stroke::new(3.0, color),
                            );
                            ui.label(RichText::new(format!("{v:+.4}")).monospace().color(color));
                        }
                        None => {
                            ui.label(RichText::new("N/A").color(TEXT_MUTED));
                        }
                    }
                });
            }
            ui.label(
                RichText::new(if en {
                    "A mono lowest band is normal practice; a mono mid/high band in a stereo file can indicate fake stereo."
                } else {
                    "Dải trầm mono là thực hành bình thường; dải giữa/cao gần như mono trong file stereo có thể là stereo giả."
                })
                .size(11.0)
                .color(TEXT_MUTED),
            );
        });
    }

    // ---- Bandwidth over time ------------------------------------------------------------------
    if deep.bandwidth_timeline.iter().any(|v| *v > 0.) {
        unit_title(
            ui,
            if en {
                "RACK UNIT 8 // MAX ACTIVE FREQUENCY OVER TIME"
            } else {
                "RACK UNIT 8 // DẢI TẦN TỐI ĐA THEO THỜI GIAN"
            },
        );
        card(ui, BEZEL_STROKE, |ui| {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().min(720.0), 90.0),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(rect, 2.0, Color32::from_rgb(9, 16, 27));
            let top = (meta.sample_rate as f32 / 2.0).max(1.0);
            let count = deep.bandwidth_timeline.len().max(2);
            let points: Vec<Pos2> = deep
                .bandwidth_timeline
                .iter()
                .enumerate()
                .filter(|(_, v)| **v > 0.)
                .map(|(i, v)| {
                    Pos2::new(
                        rect.left() + i as f32 / (count - 1) as f32 * rect.width(),
                        rect.bottom() - (*v / top).clamp(0.0, 1.0) * rect.height(),
                    )
                })
                .collect();
            ui.painter()
                .add(egui::Shape::line(points, Stroke::new(1.4, PHOSPHOR_CYAN)));
            ui.painter().text(
                rect.left_top() + Vec2::new(4.0, 2.0),
                egui::Align2::LEFT_TOP,
                format!("{:.1} kHz", top / 1000.0),
                egui::FontId::monospace(10.0),
                TEXT_MUTED,
            );
            let max = deep.bandwidth_timeline.iter().copied().fold(0f32, f32::max);
            ui.label(
                RichText::new(format!(
                    "{}: {:.1} kHz",
                    if en {
                        "Highest active frequency"
                    } else {
                        "Tần số hoạt động cao nhất"
                    },
                    max / 1000.0
                ))
                .size(11.0)
                .color(TEXT_MUTED),
            );
        });
    }

    // ---- Integrity ---------------------------------------------------------------------------
    unit_title(
        ui,
        if en {
            "RACK UNIT 9 // FILE INTEGRITY"
        } else {
            "RACK UNIT 9 // TOÀN VẸN DỮ LIỆU"
        },
    );
    card(ui, BEZEL_STROKE, |ui| {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !integrity_running && meta.path.is_file(),
                    egui::Button::new(if en {
                        "Verify integrity (CRC / MD5)"
                    } else {
                        "Kiểm tra toàn vẹn (CRC / MD5)"
                    }),
                )
                .clicked()
            {
                on_integrity();
            }
            if integrity_running {
                ui.spinner();
            }
        });
        match &report.integrity {
            Some(result) => {
                let (label, color) = match result.status {
                    IntegrityStatus::Pass => (if en { "PASS" } else { "ĐẠT" }, VFD_TEAL),
                    IntegrityStatus::Fail => (if en { "FAIL" } else { "KHÔNG ĐẠT" }, SIGNAL_RUBY),
                    IntegrityStatus::NotApplicable => {
                        (if en { "N/A" } else { "KHÔNG ÁP DỤNG" }, TEXT_MUTED)
                    }
                };
                ui.label(
                    RichText::new(format!("{label} — {}", result.method))
                        .strong()
                        .color(color),
                );
                ui.label(RichText::new(&result.detail).color(TEXT_PRIMARY));
                if let Some(md5) = &result.embedded_md5 {
                    ui.label(
                        RichText::new(format!("MD5 nhúng:   {md5}"))
                            .monospace()
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                }
                if let Some(md5) = &result.decoded_md5 {
                    ui.label(
                        RichText::new(format!("MD5 giải mã: {md5}"))
                            .monospace()
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                }
            }
            None => {
                ui.label(
                    RichText::new(if en {
                        "FLAC: embedded MD5 vs decoded audio. WavPack/APE/TAK/ALAC: block CRC. AccurateRip / CUETools need an online database and are not offered by this offline tool."
                    } else {
                        "FLAC: đối chiếu MD5 nhúng với âm thanh giải mã. WavPack/APE/TAK/ALAC: CRC khối. AccurateRip / CUETools cần cơ sở dữ liệu trực tuyến nên công cụ ngoại tuyến này không hỗ trợ."
                    })
                    .size(11.0)
                    .color(TEXT_MUTED),
                );
            }
        }
    });
    let _ = Rect::NOTHING;
}
