//! The "Album" window: one card per album of the files in the list.
use super::App;
use crate::ui;
use eframe::egui::{self, RichText};
use std::hash::{DefaultHasher, Hash, Hasher};
use vt_audio_check::{
    album::{self, AlbumSummary},
    assessment::VerdictLevel,
    model::Report,
    report,
};

#[derive(Default)]
pub(super) struct AlbumState {
    pub open: bool,
    /// Summaries of the current list; `members` are rows of `App::entries`.
    albums: Vec<AlbumSummary>,
    /// What `albums` was computed from.
    stamp: u64,
}

impl App {
    /// Changes whenever the set of analysed files (or their position in the list) changes.
    pub(super) fn reports_stamp(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if let Some(report) = &entry.report {
                index.hash(&mut hasher);
                entry.path.hash(&mut hasher);
                report.analyzed_at_unix_seconds.hash(&mut hasher);
                report.deep.is_some().hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// Recomputes the summaries only when the analysed files change.
    fn refresh_albums(&mut self) {
        let stamp = self.reports_stamp();
        if stamp == self.album.stamp {
            return;
        }
        let (rows, reports): (Vec<usize>, Vec<&Report>) = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| Some((index, entry.report.as_ref()?)))
            .unzip();
        let mut albums = album::summarize(&reports);
        for album in &mut albums {
            for member in &mut album.members {
                *member = rows[*member];
            }
        }
        self.album.albums = albums;
        self.album.stamp = stamp;
    }

    pub(super) fn album_ui(&mut self, ctx: &egui::Context) {
        if !self.album.open {
            return;
        }
        self.refresh_albums();
        let en = self.prefs.language == "en";
        let mut open = true;
        let mut select = None;
        let mut export = false;
        egui::Window::new(if en { "Albums" } else { "Album" })
            .open(&mut open)
            .default_width(620.)
            .default_height(520.)
            .resizable(true)
            .show(ctx, |ui| {
                if self.album.albums.is_empty() {
                    ui.label(if en {
                        "No analysed files yet."
                    } else {
                        "Chưa có file nào phân tích xong."
                    });
                    return;
                }
                export = ui
                    .button(if en { "Export CSV" } else { "Xuất CSV" })
                    .clicked();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for album in &self.album.albums {
                            if album_card(ui, album, en) {
                                select = album.members.first().copied();
                            }
                        }
                    });
            });
        self.album.open = open;
        if let Some(index) = select.filter(|&i| i < self.entries.len()) {
            self.select(index);
        }
        if export {
            self.export_albums_csv();
        }
    }

    fn export_albums_csv(&mut self) {
        if self.export.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("albums.csv")
            .add_filter("csv", &["csv"])
            .save_file()
        else {
            return;
        };
        let albums = self.album.albums.clone();
        let en = self.prefs.language == "en";
        let (tx, rx) = std::sync::mpsc::channel();
        self.export = Some(rx);
        std::thread::spawn(move || {
            let path = report::available_path(&path);
            let result = report::albums_csv(&path, &albums)
                .map(|_| {
                    let saved = if en { "Saved" } else { "Đã lưu" };
                    format!("{saved} {}", path.display())
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
    }
}

/// Draws one album; returns whether "show first track" was clicked.
fn album_card(ui: &mut egui::Ui, album: &AlbumSummary, en: bool) -> bool {
    let mut warnings = Vec::new();
    let list = |values: &[u32]| {
        values
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(" / ")
    };
    if album.sample_rates.len() > 1 {
        warnings.push(format!(
            "{}: {} Hz",
            if en {
                "Mixed sample rates"
            } else {
                "Lệch sample rate"
            },
            list(&album.sample_rates)
        ));
    }
    if album.bit_depths.len() > 1 {
        warnings.push(format!(
            "{}: {} bit",
            if en {
                "Mixed bit depths"
            } else {
                "Lệch bit depth"
            },
            list(&album.bit_depths)
        ));
    }
    if !album.missing_tracks.is_empty() {
        let several_discs = album.missing_tracks.iter().any(|m| m.0 > 1);
        let numbers: Vec<String> = album
            .missing_tracks
            .iter()
            .map(|(disc, track)| {
                if several_discs {
                    format!("{disc}-{track}")
                } else {
                    track.to_string()
                }
            })
            .collect();
        warnings.push(format!(
            "{}: {}",
            if en { "Missing tracks" } else { "Thiếu bài" },
            numbers.join(", ")
        ));
    }
    for (level, count) in &album.verdicts {
        if *level != VerdictLevel::LikelyGenuine {
            warnings.push(format!("{count} × {}", level.badge(en)));
        }
    }

    let mut clicked = false;
    egui::Frame::new()
        .fill(ui::CARD_BG)
        .stroke(egui::Stroke::new(
            1.0,
            if warnings.is_empty() {
                ui::BEZEL_STROKE
            } else {
                ui::AMBER_WARM
            },
        ))
        .corner_radius(4)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(&album.title)
                    .strong()
                    .size(15.0)
                    .color(ui::TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(vt_audio_check::shell::display_path(&album.folder))
                    .size(10.5)
                    .color(ui::TEXT_MUTED),
            );
            let mut facts = vec![format!(
                "{} {}",
                album.members.len(),
                if en { "tracks" } else { "bài" }
            )];
            if let Some(lufs) = album.loudness_lufs {
                facts.push(format!(
                    "{lufs:.1} LUFS ({})",
                    if en { "estimate" } else { "ước tính" }
                ));
            }
            if let Some(spread) = album.loudness_spread_lu {
                facts.push(format!(
                    "{} {spread:.1} LU",
                    if en {
                        "track spread"
                    } else {
                        "chênh giữa các bài"
                    }
                ));
            }
            if let Some(dr) = album.dr {
                facts.push(format!("DR{dr}"));
            }
            ui.label(RichText::new(facts.join(" · ")).color(ui::TEXT_PRIMARY));
            for warning in &warnings {
                ui.label(RichText::new(warning).color(ui::AMBER_WARM));
            }
            clicked = ui
                .button(if en {
                    "Show first track"
                } else {
                    "Xem bài đầu"
                })
                .clicked();
        });
    ui.add_space(8.0);
    clicked
}
