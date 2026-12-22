use super::super::{materials, theme::*, widgets};
use eframe::egui::{self, Color32, FontId, Pos2, RichText, Stroke, Ui, Vec2};
use vt_audio_check::assessment::VerdictLevel;
use vt_audio_check::i18n::t;
use vt_audio_check::library::ListFilter;
use vt_audio_check::model::{Metadata, Report};

pub struct EntryViewItem<'a> {
    pub name: &'a str,
    pub path: &'a std::path::Path,
    pub status: &'a str,
    pub done: bool,
    pub error: bool,
    pub warnings: bool,
    pub selected: bool,
    pub meta: Option<&'a Metadata>,
    /// Finished report, for the "real / fake lossless" badge (computed for visible rows only).
    pub report: Option<&'a Report>,
}

/// What the user asked for in the file list. Row numbers are positions in `items`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultAction {
    Select(usize),
    Remove(usize),
    Reveal(usize),
    CopyPath(usize),
    Reanalyze(usize),
    ClearAll,
}

fn filter_label(filter: ListFilter, en: bool) -> &'static str {
    match filter {
        ListFilter::All if en => "All files",
        ListFilter::All => "Tất cả file",
        ListFilter::Warnings if en => "Only files with findings",
        ListFilter::Warnings => "Chỉ file cần kiểm tra",
        ListFilter::Verdict(level) => level.badge(en),
    }
}

fn filter_picker(ui: &mut Ui, en: bool, filter: &mut ListFilter) {
    use VerdictLevel::*;
    let verdicts = [
        LikelyFake,
        FakeHiRes,
        Suspicious,
        LikelyGenuine,
        Lossy,
        Unknown,
    ];
    egui::ComboBox::from_id_salt("library_filter")
        .width(ui.available_width() - 8.0)
        .selected_text(filter_label(*filter, en))
        .show_ui(ui, |ui| {
            for option in [ListFilter::All, ListFilter::Warnings]
                .into_iter()
                .chain(verdicts.map(ListFilter::Verdict))
            {
                ui.selectable_value(filter, option, filter_label(option, en));
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn render_tape_vault(
    ui: &mut Ui,
    en: bool,
    total_files: usize,
    done_files: usize,
    search: &mut String,
    filter: &mut ListFilter,
    paused: &mut bool,
    items: &[EntryViewItem],
    reveal_selected: bool,
) -> Option<VaultAction> {
    let mut action = None;
    ui.add_space(4.0);

    // Vault Title Header
    ui.horizontal(|ui| {
        materials::paint_jewel_led(
            ui.painter(),
            ui.cursor().left_top() + Vec2::new(6.0, 10.0),
            3.5,
            GOLD_CHAMPAGNE,
            true,
        );
        ui.add_space(14.0);
        ui.add_space(14.0);
        ui.label(
            RichText::new(if en {
                "MASTER TAPE VAULT"
            } else {
                "THƯ VIỆN BĂNG ĐĨA"
            })
            .strong()
            .size(14.0)
            .color(TEXT_PRIMARY),
        );
    });

    ui.label(
        RichText::new(format!(
            "{done_files} / {total_files} {}",
            if en {
                "reels analyzed"
            } else {
                "file đã phân tích"
            }
        ))
        .size(11.0)
        .color(GOLD_CHAMPAGNE),
    );

    ui.add_space(6.0);

    // Search bar
    ui.add(
        egui::TextEdit::singleline(search)
            .hint_text(t("Tìm tên file…", en))
            .desired_width(f32::INFINITY),
    );

    filter_picker(ui, en, filter);

    ui.separator();

    // Scrollable list of tape items
    egui::ScrollArea::vertical()
        .id_salt("tape_vault_scroll")
        .max_height((ui.available_height() - 105.0).max(100.0))
        .show_rows(ui, 62.0, items.len(), |ui, rows| {
            // Rows outside the view are not laid out, so the target is computed from the
            // fixed row height.
            if reveal_selected && let Some(target) = items.iter().position(|i| i.selected) {
                let height = 62.0 + ui.spacing().item_spacing.y;
                let top = ui.max_rect().top() + (target as f32 - rows.start as f32) * height;
                ui.scroll_to_rect(
                    egui::Rect::from_min_size(
                        Pos2::new(ui.max_rect().left(), top),
                        Vec2::new(ui.available_width(), 62.0),
                    ),
                    None,
                );
            }
            for idx in rows {
                let item = &items[idx];
                let card_bg = if item.selected {
                    Color32::from_rgb(38, 48, 65)
                } else {
                    CARD_BG
                };

                let stroke_color = if item.selected {
                    GOLD_CHAMPAGNE
                } else if item.warnings {
                    AMBER_WARM
                } else if item.error {
                    SIGNAL_RUBY
                } else {
                    BEZEL_STROKE
                };

                let (card_rect, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 62.0),
                    egui::Sense::click(),
                );

                // Remove button, only on the card under the pointer. Registered after the
                // card so it takes the click.
                let close_rect = egui::Rect::from_center_size(
                    Pos2::new(card_rect.right() - 13.0, card_rect.top() + 15.0),
                    Vec2::splat(18.0),
                );
                let show_close = ui.rect_contains_pointer(card_rect);
                let close = show_close.then(|| {
                    ui.interact(
                        close_rect,
                        ui.scope_id().with(("remove_file", idx)),
                        egui::Sense::click(),
                    )
                    .on_hover_text(if en {
                        "Remove from list (the file stays on disk)"
                    } else {
                        "Gỡ khỏi danh sách (không xóa file)"
                    })
                });
                if close.as_ref().is_some_and(|c| c.clicked()) {
                    action = Some(VaultAction::Remove(idx));
                } else if response.clicked() {
                    action = Some(VaultAction::Select(idx));
                }

                response.context_menu(|ui| {
                    // Checked only while the menu is open: a history entry may point at a
                    // file that has since been moved or deleted.
                    let on_disk = item.path.is_file();
                    let mut entry = |ui: &mut Ui, enabled: bool, label: &str, chosen| {
                        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                            action = Some(chosen);
                            ui.close();
                        }
                    };
                    let pick = |vi: &'static str, english: &'static str| {
                        if en { english } else { vi }
                    };
                    entry(
                        ui,
                        on_disk,
                        pick("Mở thư mục chứa", "Show in folder"),
                        VaultAction::Reveal(idx),
                    );
                    entry(
                        ui,
                        true,
                        pick("Chép đường dẫn", "Copy path"),
                        VaultAction::CopyPath(idx),
                    );
                    entry(
                        ui,
                        on_disk,
                        pick("Phân tích lại", "Analyze again"),
                        VaultAction::Reanalyze(idx),
                    );
                    ui.separator();
                    entry(
                        ui,
                        true,
                        pick("Gỡ khỏi danh sách", "Remove from list"),
                        VaultAction::Remove(idx),
                    );
                });

                // Render Tape Cartridge Shell
                let painter = ui.painter();
                painter.rect_filled(card_rect, 4.0, card_bg);
                painter.rect_stroke(
                    card_rect,
                    4.0,
                    Stroke::new(if item.selected { 1.5 } else { 1.0 }, stroke_color),
                    egui::StrokeKind::Outside,
                );

                // Status Jewel LED on left of card
                let led_pos = Pos2::new(card_rect.left() + 14.0, card_rect.top() + 18.0);
                if item.error {
                    materials::paint_jewel_led(painter, led_pos, 3.5, SIGNAL_RUBY, true);
                } else if item.warnings {
                    materials::paint_jewel_led(painter, led_pos, 3.5, AMBER_WARM, true);
                } else if item.done {
                    materials::paint_jewel_led(painter, led_pos, 3.5, VFD_TEAL, true);
                } else {
                    materials::paint_jewel_led(
                        painter,
                        led_pos,
                        3.5,
                        Color32::from_rgb(70, 80, 95),
                        false,
                    );
                }

                // File name, truncated with "…" to the card's actual width (the library panel
                // is resizable, so a fixed character count was either too short or overflowed).
                let name_color = if item.selected {
                    TEXT_PRIMARY
                } else {
                    TEXT_MUTED
                };
                let mut job = egui::text::LayoutJob::simple_singleline(
                    item.name.to_string(),
                    FontId::proportional(12.5),
                    name_color,
                );
                job.wrap.max_width = (card_rect.width() - 52.0).max(20.0);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                job.wrap.overflow_character = Some('…');
                painter.galley(
                    Pos2::new(card_rect.left() + 26.0, card_rect.top() + 10.0),
                    painter.layout_job(job),
                    name_color,
                );
                if let Some(close) = &close {
                    let color = if close.hovered() {
                        SIGNAL_RUBY
                    } else {
                        TEXT_MUTED
                    };
                    super::paint_glyph(
                        painter,
                        close_rect.center(),
                        12.0,
                        super::Glyph::Cross,
                        color,
                    );
                }
                // Full name on hover.
                if item.name.chars().count() > 1 {
                    response.clone().on_hover_text(item.name);
                }

                // Subtitle: Status & Format Info
                let status_text = item.status;
                painter.text(
                    Pos2::new(card_rect.left() + 26.0, card_rect.top() + 32.0),
                    egui::Align2::LEFT_TOP,
                    status_text,
                    FontId::monospace(10.0),
                    if item.warnings {
                        AMBER_WARM
                    } else if item.error {
                        SIGNAL_RUBY
                    } else {
                        Color32::from_rgb(115, 135, 160)
                    },
                );

                // Verdict badge (bottom-right): the answer most users scan the list for.
                if let Some(report) = item.report.filter(|r| r.deep.is_some()) {
                    let level = vt_audio_check::assessment::source_verdict(report, en).level;
                    let color = super::verdict_color(level);
                    let galley = painter.layout_no_wrap(
                        level.badge(en).to_string(),
                        FontId::proportional(10.5),
                        color,
                    );
                    let icon = 10.0;
                    let size = galley.size() + Vec2::new(10.0 + icon + 4.0, 4.0);
                    let pill = egui::Rect::from_min_size(
                        Pos2::new(
                            card_rect.right() - size.x - 8.0,
                            card_rect.bottom() - size.y - 6.0,
                        ),
                        size,
                    );
                    painter.rect_filled(pill, 8.0, color.gamma_multiply(0.15));
                    painter.rect_stroke(
                        pill,
                        8.0,
                        Stroke::new(1.0, color),
                        egui::StrokeKind::Inside,
                    );
                    super::paint_glyph(
                        painter,
                        Pos2::new(pill.left() + 5.0 + icon / 2.0, pill.center().y),
                        icon,
                        super::verdict_glyph(level),
                        color,
                    );
                    painter.galley(pill.min + Vec2::new(5.0 + icon + 4.0, 2.0), galley, color);
                }
            }
        });

    ui.separator();
    widgets::toggle_switch(ui, paused, t("Tạm dừng hàng đợi kế tiếp", en));
    ui.add_space(4.0);
    if ui
        .add_enabled(
            total_files > 0,
            egui::Button::new(if en { "Clear list" } else { "Xóa danh sách" }),
        )
        .clicked()
    {
        action = Some(VaultAction::ClearAll);
    }
    action
}
