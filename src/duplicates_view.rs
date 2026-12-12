//! The "Duplicates" window. It only points at files; nothing is ever deleted from disk.
use super::App;
use crate::ui;
use eframe::egui::{self, RichText};
use vt_audio_check::{
    assessment::format_label,
    duplicates::{self, DuplicateGroup},
    model::Report,
    shell,
};

#[derive(Default)]
pub(super) struct DuplicateState {
    pub open: bool,
    /// Groups of the current list; indices are rows of `App::entries`.
    groups: Vec<DuplicateGroup>,
    stamp: u64,
}

impl App {
    fn refresh_duplicates(&mut self) {
        let stamp = self.reports_stamp();
        if stamp == self.duplicates.stamp {
            return;
        }
        let (rows, reports): (Vec<usize>, Vec<&Report>) = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| Some((index, entry.report.as_ref()?)))
            .unzip();
        let mut groups = duplicates::find(&reports);
        for group in &mut groups {
            for member in &mut group.members {
                *member = rows[*member];
            }
            group.best = rows[group.best];
        }
        self.duplicates.groups = groups;
        self.duplicates.stamp = stamp;
    }

    pub(super) fn duplicates_ui(&mut self, ctx: &egui::Context) {
        if !self.duplicates.open {
            return;
        }
        self.refresh_duplicates();
        let en = self.prefs.language == "en";
        let mut open = true;
        let mut select = None;
        let mut reveal = None;
        egui::Window::new(if en {
            "Likely duplicates"
        } else {
            "Bài có thể trùng"
        })
        .open(&mut open)
        .default_width(640.)
        .default_height(480.)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(if en {
                    "Matched by tags or file name and length, not by listening. Check before removing anything."
                } else {
                    "So theo tag hoặc tên file và thời lượng, không nghe nội dung. Hãy kiểm tra trước khi bỏ bản nào."
                })
                .size(11.0)
                .color(ui::TEXT_MUTED),
            );
            if self.duplicates.groups.is_empty() {
                ui.label(if en {
                    "No duplicates among the analysed files."
                } else {
                    "Không thấy bài trùng trong các file đã phân tích."
                });
                return;
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (number, group) in self.duplicates.groups.iter().enumerate() {
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "{} {}",
                                if en { "Group" } else { "Nhóm" },
                                number + 1
                            ))
                            .strong()
                            .color(ui::GOLD_CHAMPAGNE),
                        );
                        for &index in &group.members {
                            let Some(entry) = self.entries.get(index) else {
                                continue;
                            };
                            let Some(report) = &entry.report else {
                                continue;
                            };
                            ui.horizontal_wrapped(|ui| {
                                if index == group.best {
                                    ui.label(
                                        RichText::new(if en { "KEEP" } else { "NÊN GIỮ" })
                                            .strong()
                                            .color(ui::VFD_TEAL),
                                    );
                                }
                                let name = entry
                                    .path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy();
                                if ui
                                    .link(name)
                                    .on_hover_text(shell::display_path(&entry.path))
                                    .clicked()
                                {
                                    select = Some(index);
                                }
                                let mut facts = format_label(&report.metadata);
                                if let Some(verdict) = entry.verdict {
                                    facts = format!("{facts} · {}", verdict.badge(en));
                                }
                                ui.label(RichText::new(facts).color(ui::TEXT_MUTED));
                                if ui
                                    .small_button(if en {
                                        "Show in folder"
                                    } else {
                                        "Mở thư mục chứa"
                                    })
                                    .clicked()
                                {
                                    reveal = Some(entry.path.clone());
                                }
                            });
                        }
                    }
                });
        });
        self.duplicates.open = open;
        if let Some(index) = select.filter(|&i| i < self.entries.len()) {
            self.select(index);
        }
        if let Some(path) = reveal
            && let Err(error) = shell::reveal(&path)
        {
            self.notice = format!("Explorer: {error}");
        }
    }
}
