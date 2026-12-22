use super::super::{materials, theme::*, widgets};
use eframe::egui::{self, Pos2, RichText, Stroke, Ui, Vec2};
use vt_audio_check::{
    assessment::{self, assess, format_label},
    i18n::t,
    model::{Report, clock},
};

pub fn render_rack_metrics(
    ui: &mut Ui,
    en: bool,
    report: &Report,
    mut on_jump_to_spectrogram: impl FnMut(f64, f64),
) {
    let evaluation = assess(report);

    // No ScrollArea here: the detail panel already scrolls; a nested vertical one fought it.
    ui.vertical(|ui| {
            // 0. Plain-language "real or fake lossless" verdict first: it is what most users came for.
            super::render_source_verdict(ui, en, report);
            ui.add_space(12.0);

            // 1. Master Assessment Head Unit (Gold / Ruby Bezel)
            let is_clean = evaluation.severity == assessment::Severity::Clean;
            let accent_color = if is_clean { VFD_TEAL } else { AMBER_WARM };

            egui::Frame::new()
                .fill(CARD_BG)
                .stroke(Stroke::new(1.0, if is_clean { BEZEL_STROKE } else { AMBER_WARM }))
                .corner_radius(6)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width((ui.available_width() - 4.0).max(100.0));
                    ui.horizontal(|ui| {
                        materials::paint_jewel_led(
                            ui.painter(),
                            ui.cursor().left_top() + Vec2::new(6.0, 10.0),
                            4.5,
                            accent_color,
                            true,
                        );
                        ui.add_space(14.0);
                        ui.label(RichText::new(if en { "TECHNICAL ASSESSMENT" } else { "ĐÁNH GIÁ KỸ THUẬT" }).size(11.0).color(GOLD_CHAMPAGNE));
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(evaluation.title).size(20.0).strong().color(accent_color));
                    ui.label(RichText::new(evaluation.explanation).size(13.0).color(TEXT_PRIMARY));
                    ui.label(RichText::new(evaluation.action).size(12.0).color(TEXT_MUTED));
                    ui.add_space(4.0);
                    widgets::format_badge(ui, &format_label(&report.metadata),
                        assessment::hi_res(&report.metadata),
                        assessment::encoding(&report.metadata.codec) == assessment::Encoding::Lossy);
                });

            ui.add_space(12.0);

            let Some(deep) = &report.deep else {
                ui.label(RichText::new(if en {
                    "Analysis in progress or preview only. Full rack metrics require deep inspection."
                } else {
                    "Đang phân tích. Số đo toàn bài chỉ xuất hiện khi kiểm tra sâu hoàn tất."
                }).color(TEXT_MUTED));
                return;
            };

            let number = |v: Option<f64>, unit: &str| {
                v.map(|val| format!("{val:.2} {unit}"))
                    .unwrap_or_else(|| "N/A".into())
            };

            // 2. 19-inch Rack Units: Loudness, Peak, Phase
            ui.label(RichText::new("RACK UNIT 1 // DYNAMICS & HEADROOM").size(11.0).color(GOLD_MUTED));
            ui.horizontal_wrapped(|ui| {
                // Integrated LUFS
                egui::Frame::new().fill(CARD_BG).stroke(Stroke::new(1.0, BEZEL_STROKE)).inner_margin(14.0).corner_radius(4).show(ui, |ui| {
                    ui.set_min_width(170.0);
                    ui.label(RichText::new("INTEGRATED LOUDNESS").size(10.0).color(TEXT_MUTED));
                    ui.label(RichText::new(number(deep.integrated_lufs, "LUFS")).size(20.0).strong().color(AMBER_WARM));
                });

                // Loudness Range (LRA)
                egui::Frame::new().fill(CARD_BG).stroke(Stroke::new(1.0, BEZEL_STROKE)).inner_margin(14.0).corner_radius(4).show(ui, |ui| {
                    ui.set_min_width(170.0);
                    ui.label(RichText::new("LOUDNESS RANGE (LRA)").size(10.0).color(TEXT_MUTED));
                    ui.label(RichText::new(number(deep.loudness_range_lu, "LU")).size(20.0).strong().color(VFD_TEAL));
                });

                // DR score
                egui::Frame::new().fill(CARD_BG).stroke(Stroke::new(1.0, BEZEL_STROKE)).inner_margin(14.0).corner_radius(4).show(ui, |ui| {
                    ui.set_min_width(120.0);
                    ui.label(RichText::new("DYNAMIC RANGE (DR)").size(10.0).color(TEXT_MUTED));
                    let text = deep.dr.as_ref().map_or_else(|| "–".to_string(), |dr| format!("DR{}", dr.score));
                    ui.label(RichText::new(text).size(20.0).strong().color(VFD_TEAL));
                });

                // True Peak (dBTP)
                let is_tp_clip = deep.true_peak_dbtp.is_some_and(|tp| tp > 0.0);
                egui::Frame::new().fill(CARD_BG).stroke(Stroke::new(1.0, if is_tp_clip { SIGNAL_RUBY } else { BEZEL_STROKE })).inner_margin(14.0).corner_radius(4).show(ui, |ui| {
                    ui.set_min_width(170.0);
                    ui.label(RichText::new("TRUE PEAK LEVEL").size(10.0).color(if is_tp_clip { SIGNAL_RUBY } else { TEXT_MUTED }));
                    ui.label(RichText::new(number(deep.true_peak_dbtp, "dBTP")).size(20.0).strong().color(if is_tp_clip { SIGNAL_RUBY } else { PHOSPHOR_CYAN }));
                });
            });

            ui.add_space(12.0);

            // 3. Stereo Correlation & Phase Unit
            ui.label(RichText::new("RACK UNIT 2 // STEREO PHASE & CORRELATION").size(11.0).color(GOLD_MUTED));
            egui::Frame::new().fill(CARD_BG).stroke(Stroke::new(1.0, BEZEL_STROKE)).inner_margin(14.0).corner_radius(4).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PHASE CORRELATION:").size(11.0).color(TEXT_MUTED));
                    // None = mono, silent or constant channels: undefined, never "+1 in phase".
                    let correlation = deep.correlation.filter(|v| v.is_finite()).map(|v| v as f32);
                    match correlation {
                        Some(corr_val) => {
                            let color = if corr_val >= 0.0 { VFD_TEAL } else { SIGNAL_RUBY };
                            ui.label(RichText::new(format!("{corr_val:+.4}")).size(13.0).strong().color(color));
                            ui.add_space(16.0);
                            // Phase correlation bar: -1.0 (out of phase) to +1.0 (in phase mono)
                            let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(160.0, 16.0), egui::Sense::hover());
                            materials::paint_recessed_chamber(ui.painter(), bar_rect, 2.0);
                            let norm_corr = ((corr_val + 1.0) / 2.0).clamp(0.0, 1.0);
                            let ptr_x = bar_rect.left() + norm_corr * bar_rect.width();
                            ui.painter().line_segment(
                                [Pos2::new(ptr_x, bar_rect.top() + 1.0), Pos2::new(ptr_x, bar_rect.bottom() - 1.0)],
                                Stroke::new(3.0, color),
                            );
                        }
                        None => {
                            ui.label(RichText::new("N/A").size(13.0).strong().color(TEXT_MUTED));
                            ui.label(
                                RichText::new(if en {
                                    "Not defined (mono, silent or constant channel)"
                                } else {
                                    "Không xác định (mono, im lặng hoặc kênh không đổi)"
                                })
                                .size(11.0)
                                .color(TEXT_MUTED),
                            );
                        }
                    }

                    if deep.identical_channels {
                        ui.add_space(12.0);
                        ui.label(RichText::new("! DUAL MONO (IDENTICAL L/R)").color(AMBER_WARM));
                    }
                });
            });

            ui.add_space(14.0);

            // 4. Per-channel hardware telemetry grid
            ui.label(RichText::new("RACK UNIT 3 // PER-CHANNEL TELEMETRY").size(11.0).color(GOLD_MUTED));
            egui::Grid::new("audiophile_channel_stats")
                .striped(true)
                .spacing(Vec2::new(24.0, 8.0))
                .show(ui, |ui| {
                    ui.strong(RichText::new(if en { "Channel" } else { "Kênh" }).color(GOLD_CHAMPAGNE));
                    ui.strong(RichText::new("Sample Peak").color(TEXT_PRIMARY));
                    ui.strong(RichText::new("RMS Level").color(TEXT_PRIMARY));
                    ui.strong(RichText::new("DC Offset").color(TEXT_PRIMARY));
                    ui.strong(RichText::new(if en { "Near-peak samples" } else { "Mẫu sát Peak" }).color(TEXT_PRIMARY));
                    ui.end_row();

                    for (i, c) in deep.channels.iter().enumerate() {
                        ui.label(RichText::new(format!("CH {}", i + 1)).strong().color(PHOSPHOR_CYAN));
                        ui.label(number(c.sample_peak_dbfs, "dBFS"));
                        ui.label(number(c.rms_dbfs, "dBFS"));
                        ui.label(format!("{:.6}", c.dc_offset));
                        ui.label(c.near_full_scale_samples.to_string());
                        ui.end_row();
                    }
                });

            ui.add_space(16.0);

            // 5. Findings & Diagnostic Log Unit
            ui.label(RichText::new(format!("RACK UNIT 4 // DIAGNOSTIC FINDINGS ({})", deep.findings.len())).size(11.0).color(GOLD_MUTED));
            if deep.findings.is_empty() {
                ui.label(RichText::new(t("Chưa phát hiện bất thường theo các quy tắc hiện tại.", en)).color(VFD_TEAL));
            }

            // Up to 1,000 findings used to be laid out on every frame. Group them by code (in
            // order of first appearance): small groups open, large ones collapsed — egui does
            // not lay out a closed body — and an open group shows a page at a time.
            let mut groups: Vec<(&str, Vec<&vt_audio_check::model::Finding>)> = Vec::new();
            for finding in &deep.findings {
                match groups.iter_mut().find(|(code, _)| *code == finding.code) {
                    Some((_, items)) => items.push(finding),
                    None => groups.push((&finding.code, vec![finding])),
                }
            }
            for (code, items) in groups {
                let first = items[0];
                let title = if en {
                    vt_audio_check::i18n::finding(code)
                } else {
                    first.message.as_str()
                };
                let header = if items.len() > 1 {
                    format!("{title} (×{})", items.len())
                } else {
                    title.to_string()
                };
                ui.separator();
                egui::CollapsingHeader::new(RichText::new(header).color(AMBER_WARM))
                    .id_salt(("finding_group", code))
                    .default_open(items.len() <= FINDINGS_OPEN_UP_TO)
                    .show(ui, |ui| {
                        // Per file and code, so another file starts from the first page again.
                        let shown_id = ui.scope_id().with(("shown", &report.metadata.path));
                        let shown = ui
                            .data(|d| d.get_temp::<usize>(shown_id))
                            .unwrap_or(FINDINGS_PAGE)
                            .min(items.len());
                        for finding in &items[..shown] {
                            // Per-item text only where it differs (e.g. channel numbers).
                            if !en && finding.message != first.message {
                                ui.label(RichText::new(&finding.message).color(TEXT_MUTED));
                            }
                            if let Some(start) = finding.start {
                                let end = finding.end.unwrap_or(start);
                                if ui
                                    .button(RichText::new(format!("🔍 {} – {} · {}", clock(start), clock(end), if en { "Show on spectrogram" } else { "Xem trên phổ quang học" })).color(GOLD_CHAMPAGNE))
                                    .clicked()
                                {
                                    on_jump_to_spectrogram(start, end);
                                }
                            }
                        }
                        if shown < items.len() {
                            let label = if en {
                                format!("Show {} more ({} hidden)", FINDINGS_PAGE.min(items.len() - shown), items.len() - shown)
                            } else {
                                format!("Hiện thêm {} ({} đang ẩn)", FINDINGS_PAGE.min(items.len() - shown), items.len() - shown)
                            };
                            if ui.button(label).clicked() {
                                ui.data_mut(|d| d.insert_temp(shown_id, shown + FINDINGS_PAGE));
                            }
                        }
                    });
            }

            ui.add_space(16.0);
            ui.collapsing(if en { "📚 Audio terms & how to read the numbers" } else { "📚 Giải thích thuật ngữ âm thanh & cách đọc số liệu" }, |ui| {
                for (term, description) in assessment::TERMS {
                    ui.collapsing(*term, |ui| {
                        ui.label(RichText::new(*description).color(TEXT_MUTED));
                    });
                }
            });
        });
}

/// Finding groups with at most this many entries start expanded.
const FINDINGS_OPEN_UP_TO: usize = 5;
/// Entries laid out per page inside an expanded finding group.
const FINDINGS_PAGE: usize = 100;
