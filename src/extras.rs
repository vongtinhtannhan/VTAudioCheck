use super::{
    ACCENT, App, DetailJob, Entry, MAX_ENTRIES, MUTED,
    features::{DeviceList, SettingsAction, SettingsExt, SettingsTab},
};
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use vt_audio_check::i18n::t;
use vt_audio_check::{
    compare,
    config::{ColorMap, FreqWarp, Layout, Settings},
    detail,
    model::clock,
    playback::{self, Playback},
    profiles::{self, CustomProfile, PROFILES},
    storage,
};

impl App {
    pub(super) fn clear_detail(&mut self) {
        if let Some(job) = self.detail_job.take() {
            job.cancel.store(true, Ordering::Relaxed);
            drop(job.rx);
            drop(job.handle);
        }
        self.detail_preview = None;
        self.motion.fade = None;
        self.view_signature.clear();
        self.resolved_signature.clear();
        self.texture_dirty = true;
    }
    pub(super) fn poll_detail(&mut self, ctx: &egui::Context) {
        let result = self.detail_job.as_ref().and_then(|j| j.rx.try_recv().ok());
        let finished = self
            .detail_job
            .as_ref()
            .is_some_and(|j| j.handle.is_finished());
        if (result.is_some() || finished)
            && let Some(job) = self.detail_job.take()
        {
            let _ = job.handle.join();
            self.resolved_signature = job.signature.clone();
            if job.index == self.selected && job.signature == self.view_signature {
                match result {
                    Some(Ok(preview)) => {
                        // Renders use a normalised colour range; paint with the current one.
                        let (db_min, db_max) =
                            (self.prefs.display.db_min, self.prefs.display.db_max);
                        let preview = if preview.display.db_min != db_min
                            || preview.display.db_max != db_max
                            || preview.display.colormap != self.prefs.display.colormap
                        {
                            Arc::new(preview.recolored_for(&self.prefs.display))
                        } else {
                            preview
                        };
                        // The overview on screen fades out under the sharper image.
                        if self.tab == 0
                            && !self.texture_dirty
                            && self.detail_preview.is_none()
                            && let Some(overview) = self.texture.take()
                        {
                            self.motion.begin_fade(ctx, overview, self.zoom);
                        }
                        self.detail_preview = Some(preview);
                        self.texture_dirty = true;
                        self.notice = "Đã tạo phổ chi tiết từ vùng âm thanh gốc.".into();
                    }
                    Some(Err(error)) => self.notice = format!("Phổ chi tiết: {error}"),
                    None => self.notice = "Tác vụ phổ chi tiết không trả kết quả.".into(),
                }
            }
        }
    }
    pub(super) fn ensure_detail(&mut self, ctx: &egui::Context) {
        if self.tab != 0 {
            return;
        }
        let Some(entry) = self.entries.get(self.selected) else {
            return;
        };
        if entry.historical {
            return;
        }
        let (Some(preview), Some(meta)) = (&entry.preview, &entry.metadata) else {
            return;
        };
        if !preview.complete {
            return;
        }
        let mut display = self.prefs.display.clone();
        display.fft_size = self.fft_size;
        if self.focus_highs {
            display = crate::ui::spectrum_view::linear(display);
        }
        let (db_min, db_max) = (display.db_min, display.db_max);
        // The dB colour range only changes how stored levels are painted: it never needs a
        // re-decode, and it is kept out of detail signatures and cache keys.
        let layout = display.without_colors();
        if self.zoom == [0., 1.] && layout == preview.display.without_colors() {
            if display == preview.display {
                if self.detail_preview.is_some() || self.detail_job.is_some() {
                    self.clear_detail();
                }
                return;
            }
            let signature = format!(
                "recolor:{}:{:p}:{db_min}:{db_max}:{:?}",
                self.selected,
                Arc::as_ptr(preview),
                display.colormap
            );
            if self.view_signature != signature {
                let recolored = Arc::new(preview.recolored_for(&display));
                self.clear_detail();
                self.detail_preview = Some(recolored);
                self.view_signature = signature.clone();
                self.resolved_signature = signature;
            }
            return;
        }
        // Zoomed or re-binned view: an existing detail render only needs repainting when
        // just the colour range moved.
        if let Some(detail) = &self.detail_preview
            && (detail.display.db_min != db_min
                || detail.display.db_max != db_max
                || detail.display.colormap != display.colormap)
            && detail.display.without_colors() == layout
        {
            self.detail_preview = Some(Arc::new(detail.recolored_for(&display)));
            self.texture_dirty = true;
        }
        let display = layout;
        let start = self.zoom[0] as f64 * preview.extent;
        let end = self.zoom[1] as f64 * preview.extent;
        if end - start < 1. / meta.sample_rate as f64 {
            return;
        }
        // This runs every frame on the UI thread: re-stat the source at most once a second
        // (still notices a replaced file) instead of on every repaint.
        let stat_key = (self.selected, meta.stream_index);
        let file_info = match &self.detail_stat {
            Some((key, info, at)) if *key == stat_key && at.elapsed() < Duration::from_secs(1) => {
                *info
            }
            _ => {
                let info = std::fs::metadata(&meta.path)
                    .ok()
                    .and_then(|m| m.modified().ok());
                self.detail_stat = Some((stat_key, info, Instant::now()));
                info
            }
        };
        let signature = serde_json::to_string(&(
            self.selected,
            meta.stream_index,
            start,
            end,
            &display,
            file_info,
        ))
        .unwrap_or_default();
        if signature != self.view_signature {
            self.view_signature = signature.clone();
            self.view_changed = Instant::now();
            self.motion.fade = None;
            // Already showing the overview: no need to upload it again for every scroll step.
            if self.detail_preview.take().is_some() {
                self.texture_dirty = true;
            }
            if let Some(job) = &self.detail_job {
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
        if self.detail_job.is_some() || self.resolved_signature == signature {
            return;
        }
        if self.view_changed.elapsed() < Duration::from_millis(250) {
            ctx.request_repaint_after(Duration::from_millis(260));
            return;
        }
        let meta = meta.clone();
        let settings = self.prefs.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let result = detail::render_cached(&meta, start, end, display, &settings, &stop)
                .map(Arc::new)
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
        self.detail_job = Some(DetailJob {
            index: self.selected,
            signature,
            cancel,
            rx,
            handle,
        });
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    pub(super) fn preferences_ui(
        ui: &mut egui::Ui,
        prefs: &mut Settings,
        auto_deep: &mut bool,
        fft_size: &mut usize,
        ext: &mut SettingsExt,
    ) {
        use crate::ui::{
            AMBER_WARM, BEZEL_STROKE, CARD_BG, CARD_HOVER, GOLD_CHAMPAGNE, TEXT_MUTED, TEXT_PRIMARY,
        };
        let en = prefs.language == "en";
        let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };

        const NAV_WIDTH: f32 = 196.0;
        const FOOTER_HEIGHT: f32 = 52.0;
        let tabs = [
            (
                SettingsTab::Analysis,
                tr("Phân tích", "Analysis"),
                tr("FFT, kiểm tra sâu, hồ sơ chuẩn", "FFT, deep check, profile"),
            ),
            (
                SettingsTab::Display,
                tr("Hiển thị phổ", "Spectrum display"),
                tr("Trục, bảng màu, dải dB", "Axis, colour map, dB range"),
            ),
            (
                SettingsTab::Thresholds,
                tr("Ngưỡng cảnh báo", "Thresholds"),
                tr("Khoảng lặng, kênh, đỉnh", "Silence, channels, peaks"),
            ),
            (
                SettingsTab::Interface,
                tr("Giao diện & nghe thử", "Interface & playback"),
                tr("Ngôn ngữ, tỷ lệ, âm lượng", "Language, scale, volume"),
            ),
            (
                SettingsTab::Storage,
                tr("Lưu trữ", "Storage"),
                tr("Bộ nhớ đệm, hash, backend", "Cache, hashing, backend"),
            ),
            (
                SettingsTab::Automation,
                tr("Tự động hóa", "Automation"),
                tr("Theo dõi thư mục, Explorer", "Folder watch, Explorer"),
            ),
        ];
        let body_height = (ui.available_height() - FOOTER_HEIGHT).clamp(300.0, 1000.0);
        let total_width = ui.available_width();

        ui.horizontal_top(|ui| {
            // ---- navigation -------------------------------------------------------------
            ui.allocate_ui_with_layout(
                Vec2::new(NAV_WIDTH, body_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(NAV_WIDTH);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (tab, title, subtitle) in tabs {
                        let (rect, response) = ui
                            .allocate_exact_size(Vec2::new(NAV_WIDTH, 48.0), egui::Sense::click());
                        let selected = ext.tab == tab;
                        let painter = ui.painter();
                        if selected || response.hovered() {
                            painter.rect_filled(
                                rect,
                                5.0,
                                if selected { CARD_BG } else { CARD_HOVER },
                            );
                        }
                        if selected {
                            painter.rect_filled(
                                egui::Rect::from_min_size(
                                    rect.min + Vec2::new(0.0, 9.0),
                                    Vec2::new(3.0, rect.height() - 18.0),
                                ),
                                1.5,
                                AMBER_WARM,
                            );
                        }
                        painter.text(
                            rect.min + Vec2::new(16.0, 9.0),
                            egui::Align2::LEFT_TOP,
                            title,
                            egui::FontId::proportional(13.0),
                            if selected {
                                GOLD_CHAMPAGNE
                            } else {
                                TEXT_PRIMARY
                            },
                        );
                        painter.text(
                            rect.min + Vec2::new(16.0, 28.0),
                            egui::Align2::LEFT_TOP,
                            subtitle,
                            egui::FontId::proportional(10.0),
                            TEXT_MUTED,
                        );
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Tab, true, title)
                        });
                        if response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            ext.tab = tab;
                        }
                    }
                },
            );
            let divider_x = ui.cursor().left() + 6.0;
            ui.painter().line_segment(
                [
                    egui::Pos2::new(divider_x, ui.min_rect().top()),
                    egui::Pos2::new(divider_x, ui.min_rect().top() + body_height),
                ],
                Stroke::new(1.0, BEZEL_STROKE),
            );
            ui.add_space(16.0);

            // ---- content ----------------------------------------------------------------
            let content_width = (total_width - NAV_WIDTH - 24.0).max(320.0);
            ui.allocate_ui_with_layout(
                Vec2::new(content_width, body_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(content_width);
                    let active = tabs.iter().find(|t| t.0 == ext.tab).unwrap_or(&tabs[0]);
                    ui.label(
                        RichText::new(active.1)
                            .size(18.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(2.0);
                    egui::ScrollArea::vertical()
                        .id_salt("settings_scroll")
                        .auto_shrink([false, false])
                        .max_height(body_height - 34.0)
                        .show(ui, |ui| {
                            ui.set_width(content_width - 14.0);
                            ui.spacing_mut().slider_width = 170.0;
                            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                            match ext.tab {
                                SettingsTab::Analysis => {
                                    analysis_tab(ui, prefs, auto_deep, fft_size, en);
                                    custom_profiles_editor(ui, prefs, &mut ext.profile_draft, en);
                                }
                                SettingsTab::Display => display_tab(ui, prefs, en),
                                SettingsTab::Thresholds => thresholds_tab(ui, prefs, en),
                                SettingsTab::Interface => {
                                    interface_tab(ui, prefs, en);
                                    output_device_row(ui, prefs, &mut ext.devices, en);
                                    update_row(ui, prefs, en);
                                }
                                SettingsTab::Storage => storage_tab(ui, prefs, ext, en),
                                SettingsTab::Automation => automation_tab(ui, prefs, ext, en),
                            }
                        });
                },
            );
        });

        // ---- footer -----------------------------------------------------------------------
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(
                    "Tự động lưu · không sửa file nguồn",
                    "Saved automatically · source files are never modified",
                ))
                .size(10.5)
                .color(TEXT_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(tr("Đóng", "Close")).color(crate::ui::TEXT_DARK),
                        )
                        .fill(AMBER_WARM)
                        .stroke(Stroke::new(1.0, AMBER_WARM)),
                    )
                    .clicked()
                {
                    ext.close = true;
                }
                if ui
                    .button(tr("Đặt lại mục này", "Reset this section"))
                    .on_hover_text(tr(
                        "Chỉ đưa các cài đặt của mục đang xem về mặc định",
                        "Restores only the settings on this page to their defaults",
                    ))
                    .clicked()
                {
                    reset_tab(ext.tab, prefs, auto_deep, fft_size);
                }
            });
        });
    }
    pub(super) fn history_ui(&mut self, ctx: &egui::Context) {
        let en = self.prefs.language == "en";
        let mut chosen = None;
        let mut refresh = false;
        let mut export_history = false;
        let visible: Vec<bool> = self
            .histories
            .iter()
            .map(|h| self.history_matches(h))
            .collect();

        egui::Window::new(t("Lịch sử phân tích", en))
            .open(&mut self.history_open)
            .default_width(760.0)
            .max_height(600.0)
            .resizable(true)
            .show(ctx, |ui| {
                // Header Bar
                ui.horizontal(|ui| {
                    crate::ui::paint_jewel_led(
                        ui.painter(),
                        ui.cursor().left_top() + Vec2::new(4.0, 8.0),
                        3.0,
                        crate::ui::AMBER_WARM,
                        true,
                    );
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("ARCHIVE VAULT // LỊCH SỬ PHÂN TÍCH ÂM THANH")
                                .size(13.0)
                                .strong()
                                .color(crate::ui::GOLD_CHAMPAGNE),
                        );
                        ui.label(
                            RichText::new(t(
                                "Kết quả tại thời điểm lưu; có thể xem khi file nguồn không còn. Kiểm tra lại để đối chiếu nguồn hiện tại.",
                                en,
                            ))
                            .size(10.5)
                            .color(crate::ui::TEXT_MUTED),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(t("Xóa danh sách lịch sử", en))
                                        .size(11.0)
                                        .color(crate::ui::SIGNAL_RUBY),
                                )
                                .fill(crate::ui::CARD_BG)
                                .stroke(Stroke::new(1.0, crate::ui::BEZEL_STROKE)),
                            )
                            .clicked()
                        {
                            match storage::clear_history() {
                                Ok(()) => refresh = true,
                                Err(e) => self.notice = e.to_string(),
                            }
                        }
                    });
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(if en { "Search:" } else { "Tìm:" });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.history_filter)
                            .hint_text(if en {
                                "file, codec, artist, finding code (e.g. clipping)…"
                            } else {
                                "tên file, codec, nghệ sĩ, mã cảnh báo (vd. clipping)…"
                            })
                            .desired_width(330.0),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            visible.iter().filter(|v| **v).count(),
                            visible.len()
                        ))
                        .color(crate::ui::TEXT_MUTED),
                    );
                    if ui
                        .button(if en { "Export list (CSV)" } else { "Xuất danh sách (CSV)" })
                        .clicked()
                    {
                        export_history = true;
                    }
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Scrollable Vault Card List
                egui::ScrollArea::vertical()
                    .id_salt("history_vault_scroll")
                    .max_height(480.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.histories.is_empty() {
                            ui.add_space(30.0);
                            ui.vertical_centered(|ui| {
                                let rect = ui
                                    .allocate_exact_size(
                                        Vec2::new(60.0, 60.0),
                                        egui::Sense::hover(),
                                    )
                                    .0;
                                crate::ui::paint_recessed_chamber(ui.painter(), rect, 6.0);
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(t("Chưa có lịch sử.", en))
                                        .size(13.0)
                                        .color(crate::ui::TEXT_MUTED),
                                );
                            });
                            return;
                        }

                        let now_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);

                        for (i, h) in self.histories.iter().enumerate() {
                            if !visible[i] {
                                continue;
                            }
                            let r = &h.report;
                            let name = r
                                .metadata
                                .path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string();

                            let age_secs = now_secs.saturating_sub(r.analyzed_at_unix_seconds);
                            let age_str = if age_secs < 60 {
                                if en {
                                    "Just now".into()
                                } else {
                                    "Vừa xong".into()
                                }
                            } else if age_secs < 3600 {
                                format!("{}m", age_secs / 60)
                            } else if age_secs < 86400 {
                                format!("{}h", age_secs / 3600)
                            } else {
                                format!("{}d", age_secs / 86400)
                            };

                            let card_frame = egui::Frame::new()
                                .fill(crate::ui::CARD_BG)
                                .stroke(Stroke::new(1.0, crate::ui::BEZEL_STROKE))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(12, 10));

                            card_frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    // Status LED
                                    // Derived from the stored measurement, not from status text.
                                    use vt_audio_check::assessment::{Severity, assess};
                                    let led_color = match assess(r).severity {
                                        Severity::Clean => crate::ui::VFD_TEAL,
                                        Severity::DecodeProblem => crate::ui::SIGNAL_RUBY,
                                        Severity::Attention => crate::ui::AMBER_WARM,
                                        Severity::Incomplete => crate::ui::TEXT_MUTED,
                                    };

                                    crate::ui::paint_jewel_led(
                                        ui.painter(),
                                        ui.cursor().left_top() + Vec2::new(2.0, 7.0),
                                        3.0,
                                        led_color,
                                        true,
                                    );
                                    ui.add_space(8.0);

                                    // Title & Age
                                    ui.label(
                                        RichText::new(&name)
                                            .size(13.0)
                                            .strong()
                                            .color(crate::ui::TEXT_PRIMARY),
                                    );

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(&age_str)
                                                    .size(10.5)
                                                    .monospace()
                                                    .color(crate::ui::GOLD_MUTED),
                                            );
                                        },
                                    );
                                });

                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    // Metadata Badges
                                    crate::ui::render_meta_badges(ui, &r.metadata);
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(&r.deep_status)
                                            .size(11.0)
                                            .color(crate::ui::GOLD_CHAMPAGNE),
                                    );
                                });

                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(r.metadata.path.to_string_lossy())
                                            .size(10.0)
                                            .monospace()
                                            .color(crate::ui::TEXT_MUTED),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let load_btn = egui::Button::new(
                                                RichText::new(if en {
                                                    "> Load to Deck"
                                                } else {
                                                    "> Nạp vào bàn máy"
                                                })
                                                .size(11.0)
                                                .strong()
                                                .color(crate::ui::TEXT_DARK),
                                            )
                                            .fill(crate::ui::AMBER_WARM)
                                            .stroke(Stroke::new(1.0, crate::ui::GOLD_CHAMPAGNE));

                                            if ui.add(load_btn).clicked() {
                                                chosen = Some(i);
                                            }
                                        },
                                    );
                                });
                            });
                            ui.add_space(6.0);
                        }
                    });
            });
        if refresh {
            self.histories.clear();
        }
        if export_history {
            let reports: Vec<_> = self
                .histories
                .iter()
                .zip(&visible)
                .filter(|(_, show)| **show)
                .map(|(h, _)| h.report.clone())
                .collect();
            self.export_csv_of(reports);
        }
        if let Some(index) = chosen {
            let h = self.histories[index].clone();
            // The same history record already loaded: just show it again.
            if let Some(existing) = self.entries.iter().position(|e| {
                e.historical
                    && e.report.as_ref().is_some_and(|r| {
                        r.metadata.path == h.report.metadata.path
                            && r.metadata.stream_index == h.report.metadata.stream_index
                            && r.analyzed_at_unix_seconds == h.report.analyzed_at_unix_seconds
                    })
            }) {
                self.select(existing);
                self.history_open = false;
                return;
            }
            if self.entries.len() >= MAX_ENTRIES {
                self.notice = if en {
                    "Session limit: 1,000 files. Export reports and start a new session.".into()
                } else {
                    "Giới hạn phiên hiện tại: 1.000 file. Hãy xuất báo cáo rồi mở phiên mới.".into()
                };
                return;
            }
            let report = h.report;
            let verdict = vt_audio_check::assessment::verdict_level(&report);
            self.entries.push(Entry {
                path: report.metadata.path.clone(),
                stream: Some(report.metadata.stream_index),
                force: false,
                historical: true,
                metadata: Some(report.metadata.clone()),
                preview: None,
                report: Some(report),
                verdict,
                status: "Lịch sử — chưa đối chiếu nguồn hiện tại".into(),
                progress: None,
                done: true,
                error: None,
                experimental: false,
            });
            let index = self.entries.len() - 1;
            // Load this record's own cache bundle off the UI thread before select() looks one up.
            self.request_preview(index, Some(h.key));
            self.select(index);
            self.history_open = false;
        }
    }
    pub(super) fn listen(&mut self, start: f64, end: f64) {
        self.playback = None;
        if let Some(meta) = self
            .entries
            .get(self.selected)
            .and_then(|e| e.metadata.clone())
        {
            self.playback = Some(Playback::start_with_gain(
                meta,
                start,
                end,
                self.prefs.playback_volume,
                1.,
                self.prefs.output_device.clone(),
            ));
            self.play_offset = 0.;
            self.ab.on_b = false;
            self.playhead = Some(start);
        }
    }
    pub(super) fn tools_ui(&mut self, ui: &mut egui::Ui) {
        let en = self.prefs.language == "en";
        let index = self.selected;
        let Some(meta) = self.entries[index].metadata.clone() else {
            return;
        };
        self.cue_ui(ui, &meta);
        let total = self.entries[index]
            .preview
            .as_ref()
            .map(|p| p.extent)
            .or(meta.duration)
            .unwrap_or(0.);
        let start = self.zoom[0] as f64 * total;
        let end = self.zoom[1] as f64 * total;
        let mut stream = self.entries[index].stream.unwrap_or(meta.stream_index);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{}: {}",
                if en {
                    "Channel layout"
                } else {
                    "Bố cục kênh"
                },
                meta.channel_layout
            ));
            egui::ComboBox::from_label(if en {
                "Audio stream"
            } else {
                "Luồng âm thanh"
            })
            .selected_text(stream.to_string())
            .show_ui(ui, |ui| {
                for info in &meta.streams {
                    ui.selectable_value(
                        &mut stream,
                        info.index,
                        format!(
                            "{}: {} / {} {} / {}",
                            info.index,
                            info.codec,
                            info.channels,
                            if en { "ch" } else { "kênh" },
                            info.title
                        ),
                    );
                }
            });
        });
        if stream != meta.stream_index {
            let busy = self.is_running(index);
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(t("Áp dụng stream và kiểm tra lại", en)),
                )
                .clicked()
            {
                self.entries[index].stream = Some(stream);
                self.retry();
            }
            // Keep selection until the user applies it.
            self.entries[index].stream = Some(stream);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Vùng đang xem: {} – {}", clock(start), clock(end)));
            if ui.button(t("Nghe vùng đang xem", en)).clicked() {
                self.listen(start, end);
            }
            if ui.button(t("Nghe 10 giây từ đầu vùng", en)).clicked() {
                self.listen(start, (start + 10.).min(end));
            }
            if ui.button(t("Dừng nghe", en)).clicked() {
                self.playback = None;
            }
        });
        let mut preview_start = None;
        if let Some(deep) = self.entries[index]
            .report
            .as_ref()
            .and_then(|r| r.deep.as_ref())
        {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Tương quan L/R: {}",
                    deep.correlation
                        .map(|v| format!("{v:.5}"))
                        .unwrap_or_else(|| "Không xác định".into())
                ));
                if deep.identical_channels {
                    ui.label(t("Hai kênh giống nhau", en));
                }
            });
            ui.collapsing(t("Nghe tại cảnh báo", en), |ui| {
                for f in &deep.findings {
                    if let Some(t) = f.start
                        && ui.button(format!("{} — {}", clock(t), f.code)).clicked()
                    {
                        preview_start = Some(t);
                    }
                }
            });
        }
        if let Some(t) = preview_start {
            self.listen((t - 1.).max(0.), (t + 5.).min(total));
        }
        ui.separator();
        let old = self.compare;
        egui::ComboBox::from_label(if en {
            "Compare with file"
        } else {
            "Đối chiếu với file"
        })
        .selected_text(
            self.compare
                .and_then(|i| self.entries.get(i))
                .map(|e| {
                    e.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                })
                .unwrap_or_else(|| {
                    if en {
                        "Pick a file in this session".into()
                    } else {
                        "Chọn file trong phiên".into()
                    }
                }),
        )
        .show_ui(ui, |ui| {
            for (i, e) in self.entries.iter().enumerate() {
                if i != index {
                    ui.selectable_value(
                        &mut self.compare,
                        Some(i),
                        e.path.file_name().unwrap_or_default().to_string_lossy(),
                    );
                }
            }
        });
        if self.compare != old {
            self.compare_texture = None;
            self.compare_texture_a = None;
            self.ab.reset();
            if let Some((stop, _)) = self.compare_job.take() {
                stop.store(true, Ordering::Relaxed);
            }
        }
        if let Some(other) = self.compare.filter(|&i| i < self.entries.len()) {
            if ui
                .button(if en {
                    "Build comparison with a shared scale"
                } else {
                    "Tạo phổ so sánh cùng thang màu/tần số"
                })
                .clicked()
                && let Some(b_meta) = self.entries[other].metadata.clone()
            {
                if let Some((stop, _)) = self.compare_job.take() {
                    stop.store(true, Ordering::Relaxed);
                }
                let a_meta = meta.clone();
                let prefs = self.prefs.clone();
                let mut display = prefs.display.clone();
                display.max_hz = Some(a_meta.sample_rate.min(b_meta.sample_rate) as f32 / 2.);
                display.width = 1280;
                display.height = 256;
                let stop = Arc::new(AtomicBool::new(false));
                let cancel = stop.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                let a_end = self.entries[index]
                    .preview
                    .as_ref()
                    .map(|p| p.extent)
                    .or(a_meta.duration)
                    .unwrap_or(total);
                let b_end = self.entries[other]
                    .preview
                    .as_ref()
                    .map(|p| p.extent)
                    .or(b_meta.duration)
                    .unwrap_or(total);
                // With an alignment both spectrograms cover the same stretch of music; without
                // one each file is stretched over its own length.
                let ((a_from, a_to), (b_from, b_to)) =
                    match self.ab.alignment.filter(|_| self.ab.use_alignment) {
                        Some(alignment) => {
                            let (a_start, b_start) = alignment.starts();
                            let shared = (a_end - a_start).min(b_end - b_start).max(0.1);
                            ((a_start, a_start + shared), (b_start, b_start + shared))
                        }
                        None => ((0., a_end), (0., b_end)),
                    };
                std::thread::spawn(move || {
                    let result = (|| -> anyhow::Result<_> {
                        let a = detail::render_cached(
                            &a_meta,
                            a_from,
                            a_to,
                            display.clone(),
                            &prefs,
                            &cancel,
                        )?;
                        let b =
                            detail::render_cached(&b_meta, b_from, b_to, display, &prefs, &cancel)?;
                        let diff = compare::difference_image(&a, &b);
                        Ok((a, b, diff))
                    })();
                    let _ = tx.send(result.map_err(|e| format!("{e:#}")));
                });
                self.compare_job = Some((stop, rx));
            }
            if self.compare_job.is_some() {
                ui.spinner();
                ui.label(if en {
                    "Building comparison…"
                } else {
                    "Đang tạo hai phổ so sánh…"
                });
            }
            self.ab_ui(ui, other);
            let a = self.entries[index].preview.clone();
            let b = self.entries[other].preview.clone();
            if let (Some(a), Some(b)) = (a, b) {
                if self.compare_texture_a.is_none()
                    && (a.display != b.display || a.sample_rate != b.sample_rate)
                {
                    ui.colored_label(Color32::from_rgb(240,184,116),"Hai phổ khác cấu hình/sample rate; màu và trục chưa trực tiếp tương đương. Kiểm tra lại hai file bằng cùng cấu hình.");
                }
                if self.compare_texture.is_none() {
                    self.compare_texture = Some(ui.ctx().load_texture(
                        "compare",
                        egui::ColorImage::from_rgba_premultiplied([b.width, b.height], &b.pixels),
                        egui::TextureOptions::LINEAR,
                    ));
                }
                ui.columns(3, |cols| {
                    cols[0].label(t("A — file đang xem", en));
                    cols[1].label(t("B — file đối chiếu", en));
                    cols[2].label(if en {
                        "A − B (red: A louder, blue: B louder)"
                    } else {
                        "A − B (đỏ: A to hơn, xanh: B to hơn)"
                    });
                    if let Some(texture) = &self.ab.diff_texture {
                        cols[2].add(
                            egui::Image::new(texture)
                                .fit_to_exact_size(Vec2::new(cols[2].available_width(), 160.))
                                .maintain_aspect_ratio(false),
                        );
                    }
                    if let Some(texture) = self.compare_texture_a.as_ref().or(self.texture.as_ref())
                    {
                        cols[0].add(
                            egui::Image::new(texture)
                                .fit_to_exact_size(Vec2::new(cols[0].available_width(), 160.))
                                .maintain_aspect_ratio(false),
                        );
                    }
                    if let Some(texture) = &self.compare_texture {
                        cols[1].add(
                            egui::Image::new(texture)
                                .fit_to_exact_size(Vec2::new(cols[1].available_width(), 160.))
                                .maintain_aspect_ratio(false),
                        );
                    }
                });
                ui.label(t("So sánh trực quan không xác nhận hai file cùng master. Trục thời gian được chuẩn hóa theo độ dài từng bài.",en));
            } else {
                ui.label(t("Cần có phổ của cả hai file trong bộ nhớ; chọn Tạo lại phổ nếu phổ cũ đã được giải phóng.",en));
            }
        }
        ui.separator();
        ui.label(
            RichText::new(t("Phổ trung bình của vùng đang xem", en))
                .strong()
                .color(ACCENT),
        );
        if let Some(preview) = self
            .detail_preview
            .as_ref()
            .or(self.entries[index].preview.as_ref())
        {
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 150.), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 2., Color32::from_rgb(9, 16, 27));
            for (ch, bins) in preview.average_spectrum.iter().enumerate() {
                let mut points = Vec::new();
                for (i, db) in bins.iter().enumerate() {
                    let hz = i as f32 * meta.sample_rate as f32 / (2. * (bins.len() - 1) as f32);
                    let x = self.prefs.display.fraction_at(hz, meta.sample_rate);
                    if (0.0..=1.0).contains(&x) {
                        let level = ((*db - self.prefs.display.db_min)
                            / (self.prefs.display.db_max - self.prefs.display.db_min))
                            .clamp(0., 1.);
                        points.push(egui::pos2(
                            rect.left() + x * rect.width(),
                            rect.bottom() - level * rect.height(),
                        ));
                    }
                }
                let color = if ch % 2 == 0 {
                    ACCENT
                } else {
                    Color32::from_rgb(238, 169, 107)
                };
                ui.painter()
                    .add(egui::Shape::line(points, egui::Stroke::new(1., color)));
            }
            ui.label(RichText::new(format!("{} – {} · RMS biên độ phổ theo frame STFT, không phải PSD/Hz. Trục: Hz và dBFS.",clock(preview.start),clock(preview.start+preview.extent))).small().color(MUTED));
        }
    }
}

// ---- Settings dialog building blocks --------------------------------------------------------

/// Width of the label column in every settings form.
const LABEL_COLUMN: f32 = 250.0;

fn form(ui: &mut egui::Ui, id: &str, rows: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([18.0, 12.0])
        .min_col_width(LABEL_COLUMN)
        .show(ui, rows);
}

/// One form row: label with an optional hint on the left, the control on the right.
fn row(ui: &mut egui::Ui, label: &str, hint: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_max_width(LABEL_COLUMN);
        ui.label(
            RichText::new(label)
                .size(12.5)
                .color(crate::ui::TEXT_PRIMARY),
        );
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(10.5).color(crate::ui::TEXT_MUTED));
        }
    });
    ui.horizontal(control);
    ui.end_row();
}

/// Small gold caption that starts a group of rows.
fn group(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .size(10.5)
            .strong()
            .color(crate::ui::GOLD_MUTED),
    );
    ui.add_space(-2.0);
    ui.separator();
}

/// A framed note with muted text.
fn note(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(crate::ui::CHAMBER_BG)
        .stroke(Stroke::new(1.0, crate::ui::BEZEL_STROKE))
        .corner_radius(5.0)
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(crate::ui::TEXT_MUTED));
        });
}

/// Segmented button strip; returns the newly chosen index.
fn segmented(ui: &mut egui::Ui, labels: &[&str], selected: usize) -> Option<usize> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing.x = 4.0;
    for (index, label) in labels.iter().enumerate() {
        let on = index == selected;
        let button = egui::Button::new(RichText::new(*label).size(11.5).color(if on {
            crate::ui::TEXT_DARK
        } else {
            crate::ui::TEXT_PRIMARY
        }))
        .fill(if on {
            crate::ui::AMBER_WARM
        } else {
            crate::ui::CHASSIS_BG
        })
        .stroke(Stroke::new(
            1.0,
            if on {
                crate::ui::AMBER_WARM
            } else {
                crate::ui::BEZEL_STROKE
            },
        ));
        if ui.add(button).clicked() && !on {
            chosen = Some(index);
        }
    }
    chosen
}

fn switch(ui: &mut egui::Ui, value: &mut bool) {
    crate::ui::widgets::toggle_switch(ui, value, "");
}

fn status_text(ui: &mut egui::Ui, on: bool, on_text: &str, off_text: &str) {
    ui.label(
        RichText::new(if on { on_text } else { off_text }).color(if on {
            crate::ui::VFD_TEAL
        } else {
            crate::ui::TEXT_MUTED
        }),
    );
}

fn reset_tab(tab: SettingsTab, prefs: &mut Settings, auto_deep: &mut bool, fft_size: &mut usize) {
    let defaults = Settings::default();
    match tab {
        SettingsTab::Analysis => {
            *auto_deep = defaults.auto_deep;
            *fft_size = defaults.display.fft_size;
            prefs.display.fft_size = defaults.display.fft_size;
            prefs.parallel_jobs = defaults.parallel_jobs;
            prefs.profile = defaults.profile;
        }
        SettingsTab::Display => {
            let keep_fft = prefs.display.fft_size;
            prefs.display = defaults.display;
            prefs.display.fft_size = keep_fft;
        }
        SettingsTab::Thresholds => prefs.rules = defaults.rules,
        SettingsTab::Interface => {
            prefs.ui_scale = defaults.ui_scale;
            prefs.playback_volume = defaults.playback_volume;
            prefs.restore_session = defaults.restore_session;
            prefs.reduce_motion = defaults.reduce_motion;
            prefs.layout = defaults.layout;
        }
        SettingsTab::Storage => {
            prefs.cache_mb = defaults.cache_mb;
            prefs.strong_hash = defaults.strong_hash;
        }
        SettingsTab::Automation => {
            prefs.recursive = defaults.recursive;
            prefs.notify_when_done = defaults.notify_when_done;
        }
    }
}

fn analysis_tab(
    ui: &mut egui::Ui,
    prefs: &mut Settings,
    auto_deep: &mut bool,
    fft_size: &mut usize,
    en: bool,
) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    group(ui, tr("Kiểm tra", "Inspection"));
    form(ui, "settings_analysis", |ui| {
        row(
            ui,
            tr(
                "Tự kiểm tra sâu sau khi tạo phổ",
                "Deep check after the spectrum",
            ),
            tr(
                "Đo LUFS, true peak, tương quan và dò dấu hiệu nguồn cho cả bài.",
                "Measures LUFS, true peak, correlation and source signs for the whole file.",
            ),
            |ui| switch(ui, auto_deep),
        );
        row(
            ui,
            tr("Cửa sổ FFT", "FFT window"),
            tr(
                "FFT lớn tăng chi tiết tần số, giảm chi tiết thời gian. Áp dụng cho công việc kế tiếp.",
                "Larger FFT gives finer frequency and coarser time detail. Applies to the next job.",
            ),
            |ui| {
                let sizes = [2048usize, 4096, 8192];
                let labels = ["2048", "4096", "8192"];
                let current = sizes.iter().position(|s| s == fft_size).unwrap_or(1);
                if let Some(index) = segmented(ui, &labels, current) {
                    *fft_size = sizes[index];
                    prefs.display.fft_size = sizes[index];
                }
            },
        );
        row(
            ui,
            tr("File phân tích song song", "Files analysed in parallel"),
            tr(
                "0 = tự động (khoảng một phần tư số luồng CPU).",
                "0 = automatic (about a quarter of the CPU threads).",
            ),
            |ui| {
                ui.add(egui::Slider::new(&mut prefs.parallel_jobs, 0..=8));
            },
        );
    });
    group(ui, tr("Hồ sơ chuẩn", "Target profile"));
    form(ui, "settings_profile_form", |ui| {
        row(
            ui,
            tr("Hồ sơ mục tiêu", "Target profile"),
            tr(
                "Dùng cho kết luận Đạt / Không đạt về loudness và true peak.",
                "Used for the pass / fail verdict on loudness and true peak.",
            ),
            |ui| {
                let current = profiles::find(&prefs.profile).unwrap_or(&PROFILES[0]);
                egui::ComboBox::from_id_salt("settings_profile")
                    .selected_text(if en { current.name_en } else { current.name })
                    .width(250.0)
                    .show_ui(ui, |ui| {
                        for p in profiles::all() {
                            ui.selectable_value(
                                &mut prefs.profile,
                                p.id.to_string(),
                                if en { p.name_en } else { p.name },
                            );
                        }
                    });
            },
        );
    });
    ui.add_space(12.0);
    note(
        ui,
        tr(
            "Dò nguồn (lossy → lossless, upsample, bit depth thực, dấu vết encoder, nén lại) luôn chạy trong kiểm tra sâu. Kết quả nằm ở thẻ DẤU HIỆU NGUỒN, kèm lý do cho từng phép dò.",
            "Source detection (lossy → lossless, upsampling, real bit depth, encoder trace, re-compression) always runs during the deep check. Results appear in the SOURCE OBSERVATIONS card with a reason for each check.",
        ),
    );
}

/// List of the user's own delivery profiles with add / edit / delete. Edits go to `draft` and
/// only reach the settings on Save.
/// Adds or replaces a profile. A new one becomes the active profile; editing one does not
/// change which profile files are judged against.
fn store_profile(prefs: &mut Settings, saved: CustomProfile) {
    match prefs.custom_profiles.iter_mut().find(|p| p.id == saved.id) {
        Some(existing) => *existing = saved,
        None => {
            prefs.profile.clone_from(&saved.id);
            prefs.custom_profiles.push(saved);
        }
    }
    profiles::sanitize_custom(&mut prefs.custom_profiles, prefs.language == "en");
}

fn custom_profiles_editor(
    ui: &mut egui::Ui,
    prefs: &mut Settings,
    draft: &mut Option<CustomProfile>,
    en: bool,
) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    group(ui, tr("Hồ sơ tự tạo", "Your profiles"));
    let mut delete = None;
    for profile in &prefs.custom_profiles {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&profile.name).color(crate::ui::TEXT_PRIMARY));
            if ui.button(tr("Sửa", "Edit")).clicked() {
                *draft = Some(profile.clone());
            }
            if ui.button(tr("Xóa", "Delete")).clicked() {
                delete = Some(profile.id.clone());
            }
        });
    }
    if let Some(id) = delete {
        prefs.custom_profiles.retain(|p| p.id != id);
        if prefs.profile == id {
            prefs.profile = "streaming".into();
        }
        if draft.as_ref().is_some_and(|d| d.id == id) {
            *draft = None;
        }
        profiles::set_custom(&prefs.custom_profiles);
    }
    let Some(editing) = draft else {
        if prefs.custom_profiles.len() < profiles::MAX_CUSTOM
            && ui.button(tr("Thêm hồ sơ", "Add profile")).clicked()
        {
            *draft = Some(CustomProfile {
                id: profiles::next_id(&prefs.custom_profiles),
                name: String::new(),
                target_lufs: Some((-14., 1.)),
                max_true_peak: -1.,
                no_clipping: false,
            });
        }
        return;
    };
    let mut save = false;
    let mut cancel = false;
    form(ui, "settings_custom_profile", |ui| {
        row(ui, tr("Tên hồ sơ", "Name"), "", |ui| {
            ui.add(egui::TextEdit::singleline(&mut editing.name).desired_width(220.0));
        });
        let mut has_target = editing.target_lufs.is_some();
        row(
            ui,
            tr("Đặt mục tiêu loudness", "Loudness target"),
            "",
            |ui| {
                switch(ui, &mut has_target);
            },
        );
        if has_target != editing.target_lufs.is_some() {
            editing.target_lufs = has_target.then_some((-14., 1.));
        }
        if let Some((target, tolerance)) = &mut editing.target_lufs {
            row(ui, tr("Mục tiêu", "Target"), "", |ui| {
                ui.add(egui::Slider::new(target, -40.0..=0.0).suffix(" LUFS"));
            });
            row(ui, tr("Dung sai", "Tolerance"), "", |ui| {
                ui.add(egui::Slider::new(tolerance, 0.1..=5.0).suffix(" LU"));
            });
        }
        row(
            ui,
            tr("True peak tối đa", "Maximum true peak"),
            "",
            |ui| {
                ui.add(egui::Slider::new(&mut editing.max_true_peak, -9.0..=0.0).suffix(" dBTP"));
            },
        );
        row(ui, tr("Cấm clipping", "Fail on clipping"), "", |ui| {
            switch(ui, &mut editing.no_clipping);
        });
    });
    ui.horizontal(|ui| {
        save = ui.button(tr("Lưu hồ sơ", "Save profile")).clicked();
        cancel = ui.button(tr("Hủy", "Cancel")).clicked();
    });
    if save {
        store_profile(prefs, editing.clone());
        profiles::set_custom(&prefs.custom_profiles);
    }
    if save || cancel {
        *draft = None;
    }
}

fn display_tab(ui: &mut egui::Ui, prefs: &mut Settings, en: bool) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    group(ui, tr("Trục tần số", "Frequency axis"));
    form(ui, "settings_display_axis", |ui| {
        row(
            ui,
            tr("Thang tần số log", "Logarithmic frequency scale"),
            tr("20 Hz đến Nyquist.", "20 Hz up to Nyquist."),
            |ui| switch(ui, &mut prefs.display.logarithmic),
        );
        row(
            ui,
            tr("Trục theo thính giác", "Perceptual axis"),
            tr(
                "Mel / Bark thay cho công tắc log.",
                "Mel / Bark instead of the log switch.",
            ),
            |ui| {
                egui::ComboBox::from_id_salt("settings_warp")
                    .selected_text(if prefs.display.warp == FreqWarp::None {
                        tr("Hz (theo công tắc log)", "Hz (log switch)")
                    } else {
                        prefs.display.warp.label()
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        for warp in FreqWarp::ALL {
                            let label = if warp == FreqWarp::None {
                                tr("Hz (theo công tắc log)", "Hz (log switch)")
                            } else {
                                warp.label()
                            };
                            ui.selectable_value(&mut prefs.display.warp, warp, label);
                        }
                    });
            },
        );
    });
    group(ui, tr("Màu", "Colour"));
    form(ui, "settings_display_colour", |ui| {
        row(ui, tr("Bảng màu phổ", "Colour map"), "", |ui| {
            egui::ComboBox::from_id_salt("settings_colormap")
                .selected_text(prefs.display.colormap.label(en))
                .width(200.0)
                .show_ui(ui, |ui| {
                    for map in ColorMap::ALL {
                        ui.selectable_value(&mut prefs.display.colormap, map, map.label(en));
                    }
                });
        });
        row(
            ui,
            tr("Dải màu thấp", "Low end of the colour range"),
            tr(
                "Mức dBFS ứng với màu tối nhất.",
                "dBFS level shown with the darkest colour.",
            ),
            |ui| {
                ui.add(
                    egui::Slider::new(&mut prefs.display.db_min, -160.0..=-20.0).suffix(" dBFS"),
                );
            },
        );
        row(
            ui,
            tr("Dải màu cao", "High end of the colour range"),
            tr(
                "Mức dBFS ứng với màu sáng nhất.",
                "dBFS level shown with the brightest colour.",
            ),
            |ui| {
                ui.add(egui::Slider::new(&mut prefs.display.db_max, -20.0..=10.0).suffix(" dBFS"));
            },
        );
        row(ui, tr("Xem trước", "Preview"), "", |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(250.0, 16.0), egui::Sense::hover());
            let steps = 100;
            let (lo, hi) = (
                prefs.display.db_min,
                prefs.display.db_max.max(prefs.display.db_min + 1.0),
            );
            for i in 0..steps {
                let t = i as f32 / (steps - 1) as f32;
                let [r, g, b] =
                    vt_audio_check::dsp::palette_for(prefs.display.colormap, lo + t * (hi - lo));
                let x0 = rect.left() + rect.width() * i as f32 / steps as f32;
                let x1 = rect.left() + rect.width() * (i + 1) as f32 / steps as f32 + 0.5;
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::Pos2::new(x0, rect.top()),
                        egui::Pos2::new(x1, rect.bottom()),
                    ),
                    0.0,
                    Color32::from_rgb(r, g, b),
                );
            }
            ui.painter().rect_stroke(
                rect,
                2.0,
                Stroke::new(1.0, crate::ui::BEZEL_STROKE),
                egui::StrokeKind::Inside,
            );
        });
    });
}

fn thresholds_tab(ui: &mut egui::Ui, prefs: &mut Settings, en: bool) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    let r = &mut prefs.rules;
    group(ui, tr("Khoảng lặng", "Silence"));
    form(ui, "settings_th_silence", |ui| {
        row(
            ui,
            tr("Ngưỡng khoảng lặng", "Silence level"),
            tr(
                "Dưới mức này được tính là im lặng.",
                "Anything below this counts as silent.",
            ),
            |ui| {
                ui.add(egui::Slider::new(&mut r.silence_db, -100.0..=-20.0).suffix(" dBFS"));
            },
        );
        row(
            ui,
            tr("Khoảng lặng tối thiểu", "Minimum silence length"),
            "",
            |ui| {
                ui.add(egui::Slider::new(&mut r.silence_seconds, 0.1..=10.0).suffix(" s"));
            },
        );
        row(ui, tr("Cài sẵn", "Preset"), "", |ui| {
            if ui
                .button(tr("Rà soát khoảng lặng ngắn", "Scan for short silences"))
                .clicked()
            {
                r.silence_db = -70.;
                r.silence_seconds = 0.5;
            }
        });
    });
    group(ui, tr("Kênh trái / phải", "Left / right channels"));
    form(ui, "settings_th_channels", |ui| {
        row(ui, tr("Chênh lệch L/R", "L/R imbalance"), "", |ui| {
            ui.add(egui::Slider::new(&mut r.imbalance_db, 1.0..=20.0).suffix(" dB"));
        });
        row(
            ui,
            tr("Lệch kênh tối thiểu", "Minimum imbalance length"),
            "",
            |ui| {
                ui.add(egui::Slider::new(&mut r.imbalance_seconds, 0.1..=15.0).suffix(" s"));
            },
        );
    });
    group(ui, tr("Đỉnh và độ lệch", "Peaks and offset"));
    form(ui, "settings_th_peaks", |ui| {
        row(
            ui,
            tr("Mẫu gần đỉnh", "Near-peak samples"),
            "",
            |ui| {
                ui.add(egui::Slider::new(&mut r.near_peak_db, -3.0..=0.0).suffix(" dBFS"));
            },
        );
        row(
            ui,
            tr("Ngưỡng true peak", "True-peak limit"),
            tr(
                "Vượt mức này được ghi nhận là vùng true peak.",
                "Above this a true-peak region is reported.",
            ),
            |ui| {
                ui.add(egui::Slider::new(&mut r.true_peak_db, -6.0..=0.0).suffix(" dBTP"));
            },
        );
        row(
            ui,
            tr("DC offset", "DC offset"),
            tr("Tỷ lệ full scale.", "Fraction of full scale."),
            |ui| {
                ui.add(egui::Slider::new(&mut r.dc_offset, 0.0001..=0.05).logarithmic(true));
            },
        );
    });
    group(ui, tr("Nhận xét thử nghiệm", "Experimental findings"));
    form(ui, "settings_th_experimental", |ui| {
        row(
            ui,
            tr("Dò click và dropout", "Click and dropout detection"),
            tr(
                "Có thể báo nhầm với transient của nhạc. Dò nguồn luôn bật, không cần công tắc này.",
                "May misfire on musical transients. Source detection is always on and does not need this switch.",
            ),
            |ui| switch(ui, &mut r.experimental),
        );
        row(
            ui,
            tr("Độ nhạy click", "Click residual"),
            tr("Càng thấp càng nhạy.", "Lower is more sensitive."),
            |ui| {
                ui.add_enabled(
                    r.experimental,
                    egui::Slider::new(&mut r.click_residual, 0.05..=1.0),
                );
            },
        );
    });
}

fn interface_tab(ui: &mut egui::Ui, prefs: &mut Settings, en: bool) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    group(ui, tr("Giao diện", "Interface"));
    form(ui, "settings_interface", |ui| {
        row(ui, "Language / Ngôn ngữ", "", |ui| {
            let current = usize::from(prefs.language == "en");
            if let Some(index) = segmented(ui, &["Tiếng Việt", "English"], current) {
                prefs.language = ["vi", "en"][index].into();
            }
        });
        row(
            ui,
            tr("Tỷ lệ giao diện", "Interface scale"),
            "",
            |ui| {
                ui.add(egui::Slider::new(&mut prefs.ui_scale, 0.75..=2.0));
            },
        );
        row(
            ui,
            tr(
                "Mở lại file gần đây khi khởi động",
                "Reopen recent files at startup",
            ),
            "",
            |ui| switch(ui, &mut prefs.restore_session),
        );
        row(
            ui,
            tr("Bố cục phổ", "Spectrum layout"),
            tr(
                "F11 bật hoặc tắt nhanh chế độ toàn phổ.",
                "F11 switches the full-spectrum view on and off.",
            ),
            |ui| {
                let layouts = [Layout::Flexible, Layout::SideMeters, Layout::FullSpectrum];
                let current = layouts.iter().position(|l| *l == prefs.layout).unwrap_or(0);
                let labels = [
                    tr("A. Co giãn", "A. Flexible"),
                    tr("B. Cột đo", "B. Side meters"),
                    tr("C. Toàn phổ", "C. Full spectrum"),
                ];
                if let Some(index) = segmented(ui, &labels, current) {
                    prefs.layout = layouts[index];
                }
            },
        );
        row(
            ui,
            tr("Giảm chuyển động", "Reduce motion"),
            tr(
                "Tắt các hiệu ứng trượt, mờ dần và nhấp nháy của giao diện.",
                "Turns off sliding, fading and pulsing effects in the interface.",
            ),
            |ui| switch(ui, &mut prefs.reduce_motion),
        );
    });
    group(ui, tr("Nghe thử", "Playback"));
    form(ui, "settings_playback", |ui| {
        row(
            ui,
            tr("Âm lượng nghe thử", "Preview volume"),
            "",
            |ui| {
                ui.add(egui::Slider::new(&mut prefs.playback_volume, 0.0..=1.0));
            },
        );
    });
}

fn update_row(ui: &mut egui::Ui, prefs: &mut Settings, en: bool) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    group(ui, tr("Cập nhật", "Updates"));
    let note = tr(
        "Khi mở app, hỏi file.vppdangngoan.shop xem có bản mới không; không gửi dữ liệu về file của bạn.",
        "At startup, asks file.vppdangngoan.shop for a newer version; nothing about your files is sent.",
    );
    form(ui, "settings_update", |ui| {
        row(
            ui,
            tr("Báo khi có bản mới", "Tell me about new versions"),
            note,
            |ui| switch(ui, &mut prefs.update_notice),
        );
    });
}

/// Output picker. The device list is read on a thread the first time the row is shown.
fn output_device_row(ui: &mut egui::Ui, prefs: &mut Settings, devices: &mut DeviceList, en: bool) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    let list = devices.get(ui.ctx());
    form(ui, "settings_output", |ui| {
        row(ui, tr("Thiết bị phát", "Output device"), "", |ui| {
            let default = tr("Mặc định của Windows", "Windows default");
            let selected = match (&prefs.output_device, list) {
                (None, _) => default.to_string(),
                (Some(_), None) => tr("Đang đọc danh sách…", "Loading…").to_string(),
                (Some(id), Some(list)) => playback::pick(Some(id), list).map_or_else(
                    || tr("Đã rút ra (dùng mặc định)", "Unplugged (using default)").into(),
                    |d| d.name.clone(),
                ),
            };
            egui::ComboBox::from_id_salt("settings_output_device")
                .selected_text(selected)
                .width(260.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut prefs.output_device, None, default);
                    for device in list.unwrap_or_default() {
                        ui.selectable_value(
                            &mut prefs.output_device,
                            Some(device.id.clone()),
                            &device.name,
                        );
                    }
                });
        });
    });
}

fn storage_tab(ui: &mut egui::Ui, prefs: &mut Settings, ext: &mut SettingsExt, en: bool) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    group(ui, tr("Bộ nhớ đệm", "Cache"));
    form(ui, "settings_storage", |ui| {
        row(
            ui,
            tr("Dung lượng cache tối đa", "Maximum cache size"),
            tr(
                "Cache lưu phổ và kết quả để mở lại file nhanh hơn.",
                "The cache keeps spectra and results so files reopen faster.",
            ),
            |ui| {
                ui.add(egui::Slider::new(&mut prefs.cache_mb, 32..=2048).suffix(" MB"));
            },
        );
        row(
            ui,
            tr("Hash toàn nội dung nguồn", "Hash the whole source"),
            tr(
                "Chậm hơn khi mở file, nhưng nhận ra thay đổi nhỏ nhất trong nội dung.",
                "Slower to open, but notices the smallest content change.",
            ),
            |ui| switch(ui, &mut prefs.strong_hash),
        );
        row(ui, tr("Dọn cache", "Clear cache"), "", |ui| {
            if ui
                .button(tr("Dọn cache trên đĩa", "Clear disk cache"))
                .clicked()
            {
                ext.cache_note = Some(match storage::clear_cache() {
                    Ok(()) => tr("Đã dọn cache.", "Cache cleared.").to_string(),
                    Err(e) => format!("{e:#}"),
                });
            }
            if let Some(text) = &ext.cache_note {
                ui.label(RichText::new(text).size(11.0).color(crate::ui::VFD_TEAL));
            }
        });
    });
    group(ui, tr("Vị trí dữ liệu", "Data location"));
    ui.label(
        RichText::new(storage::data_dir().to_string_lossy())
            .monospace()
            .size(11.0)
            .color(crate::ui::TEXT_MUTED),
    );
    ui.add_space(6.0);
    note(
        ui,
        tr(
            "Ứng dụng dùng FFmpeg/ffprobe cạnh file chạy (thư mục tools) hoặc trong PATH; đặt VT_AUDIO_BACKEND_DIR để chỉ định thư mục khác. Giữ tối đa 4 phổ trong RAM; báo cáo giữ cho cả hàng đợi.",
            "The app uses FFmpeg/ffprobe next to the executable (tools folder) or on PATH; set VT_AUDIO_BACKEND_DIR to choose another folder. At most 4 spectra stay in RAM; reports are kept for the whole queue.",
        ),
    );
}

fn automation_tab(ui: &mut egui::Ui, prefs: &mut Settings, ext: &mut SettingsExt, en: bool) {
    let tr = |vi: &'static str, e: &'static str| if en { e } else { vi };
    group(ui, tr("Khi quét thư mục", "When scanning folders"));
    form(ui, "settings_auto_scan", |ui| {
        row(
            ui,
            tr("Quét cả thư mục con", "Include sub-folders"),
            "",
            |ui| switch(ui, &mut prefs.recursive),
        );
        row(
            ui,
            tr(
                "Thông báo Windows khi batch xong",
                "Windows notification when a batch ends",
            ),
            "",
            |ui| switch(ui, &mut prefs.notify_when_done),
        );
    });
    group(ui, tr("Theo dõi thư mục", "Folder watch"));
    ui.label(
        RichText::new(
            ext.watch_folder
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| tr("Chưa chọn thư mục", "No folder chosen").to_string()),
        )
        .monospace()
        .size(11.0)
        .color(crate::ui::TEXT_MUTED),
    );
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(tr("Chọn thư mục và bắt đầu…", "Choose folder and start…"))
            .clicked()
        {
            ext.action = Some(SettingsAction::PickWatchFolder);
        }
        if ext.watching {
            if ui.button(tr("Dừng theo dõi", "Stop watching")).clicked() {
                ext.action = Some(SettingsAction::ToggleWatch(false));
            }
        } else if ext.watch_folder.is_some()
            && ui
                .button(tr("Tiếp tục theo dõi", "Resume watching"))
                .clicked()
        {
            ext.action = Some(SettingsAction::ToggleWatch(true));
        }
        status_text(
            ui,
            ext.watching,
            tr("• đang theo dõi", "• watching"),
            tr("không theo dõi", "not watching"),
        );
    });
    ui.label(
        RichText::new(tr(
            "File mới hoặc đổi nội dung được phân tích khi kích thước đã ổn định. File có sẵn lúc bắt đầu không bị phân tích lại.",
            "Files that appear or change are analysed once their size stops changing. Files already in the folder are not re-analysed.",
        ))
        .size(10.5)
        .color(crate::ui::TEXT_MUTED),
    );
    group(ui, tr("Windows Explorer", "Windows Explorer"));
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(tr("Thêm mục chuột phải", "Add right-click entry"))
            .clicked()
        {
            ext.action = Some(SettingsAction::RegisterMenu);
        }
        if ui
            .add_enabled(
                ext.menu_registered,
                egui::Button::new(tr("Gỡ bỏ", "Remove")),
            )
            .clicked()
        {
            ext.action = Some(SettingsAction::UnregisterMenu);
        }
        status_text(
            ui,
            ext.menu_registered,
            tr("• đã cài", "• installed"),
            tr("chưa cài", "not installed"),
        );
    });
    ui.label(
        RichText::new(tr(
            "Thêm mục \"Kiểm tra bằng VT Audio Check\" cho file nhạc và thư mục (chỉ người dùng hiện tại, không cần quyền quản trị). Chọn nhiều file sẽ mở chung một cửa sổ.",
            "Adds \"Check with VT Audio Check\" for audio files and folders (current user only, no administrator rights). Several selected files open in one window.",
        ))
        .size(10.5)
        .color(crate::ui::TEXT_MUTED),
    );
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    fn custom(id: &str, name: &str) -> CustomProfile {
        CustomProfile {
            id: id.into(),
            name: name.into(),
            target_lufs: None,
            max_true_peak: -1.,
            no_clipping: false,
        }
    }

    #[test]
    fn a_new_profile_is_selected_but_editing_one_keeps_the_selection() {
        let mut prefs = Settings::default();
        store_profile(&mut prefs, custom("custom-1", "A"));
        assert_eq!(prefs.profile, "custom-1");
        prefs.profile = "cd".into();
        store_profile(&mut prefs, custom("custom-1", "B"));
        assert_eq!(prefs.profile, "cd");
        assert_eq!(prefs.custom_profiles.len(), 1);
        assert_eq!(prefs.custom_profiles[0].name, "B");
    }
}
