//! "Analyze each track (CUE)" section of the tools tab, for albums ripped into one file.
use super::App;
use crate::ui;
use eframe::egui::{self, RichText};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
    time::Duration,
};
use vt_audio_check::{
    backend::{Backend, Cancel},
    cue::{self, TrackResult},
    model::Metadata,
};

type Outcome = Result<Vec<TrackResult>, anyhow::Error>;

/// The search for the sheet next to an audio file, done on a thread.
enum Lookup {
    Pending(Receiver<Option<PathBuf>>),
    Done(Option<PathBuf>),
}

/// Everything is keyed by file path, so adding or removing list rows cannot mix results up.
#[derive(Default)]
pub(super) struct CueState {
    /// Audio file the sheet was last looked up for.
    looked_up: Option<(PathBuf, Lookup)>,
    job: Option<(PathBuf, Cancel, Receiver<Outcome>)>,
    done: Option<(PathBuf, Outcome)>,
}

impl CueState {
    /// The sheet next to `audio`. `None` while the lookup is still running or when there is none.
    fn sheet(&mut self, audio: &Path, ctx: &egui::Context) -> Option<PathBuf> {
        if self
            .looked_up
            .as_ref()
            .is_none_or(|(path, _)| path != audio)
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let (path, ctx) = (audio.to_path_buf(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(sheet_for(&path));
                ctx.request_repaint();
            });
            self.looked_up = Some((audio.to_path_buf(), Lookup::Pending(rx)));
        }
        let (_, lookup) = self.looked_up.as_mut()?;
        if let Lookup::Pending(rx) = lookup
            && let Ok(found) = rx.try_recv()
        {
            *lookup = Lookup::Done(found);
        }
        match lookup {
            Lookup::Done(found) => found.clone(),
            Lookup::Pending(_) => None,
        }
    }

    /// Stops the running measurement, if any.
    pub(super) fn stop(&self) {
        if let Some((_, stop, _)) = &self.job {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// `path` left the file list: nobody can see its measurement any more.
    pub(super) fn file_removed(&mut self, path: &Path) {
        if self.job.as_ref().is_some_and(|job| job.0 == path) {
            self.stop();
            self.job = None;
        }
    }
}

/// `album.cue` or `album.flac.cue` next to `album.flac`.
fn sheet_for(audio: &Path) -> Option<PathBuf> {
    let mut appended = audio.as_os_str().to_owned();
    appended.push(".cue");
    [audio.with_extension("cue"), PathBuf::from(appended)]
        .into_iter()
        .find(|candidate| candidate.is_file())
}

fn run(
    sheet: &Path,
    meta: &Metadata,
    rules: vt_audio_check::config::Rules,
    stop: &Cancel,
) -> anyhow::Result<Vec<TrackResult>> {
    if std::fs::metadata(sheet)?.len() > cue::MAX_BYTES {
        anyhow::bail!(cue::CueError::TooLarge);
    }
    // The sheet was found by the audio file's own name, so it describes this file even when
    // its FILE line still names the original .wav.
    let parsed = cue::parse(&std::fs::read(sheet)?)?;
    cue::measure(&Backend::discover()?, meta, &parsed, &rules, stop)
}

impl App {
    pub(super) fn cue_ui(&mut self, ui: &mut egui::Ui, meta: &Metadata) {
        if let Some((_, _, rx)) = &self.cue.job
            && let Ok(outcome) = rx.try_recv()
        {
            let (path, ..) = self.cue.job.take().expect("job present");
            self.cue.done = Some((path, outcome));
        }
        let en = self.prefs.language == "en";
        // A measurement of another file blocks the button here, so say so and allow stopping it.
        if let Some((path, ..)) = &self.cue.job {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
            if path != &meta.path {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = format!(
                    "{} {name}",
                    if en {
                        "Measuring the tracks of"
                    } else {
                        "Đang đo từng bài của"
                    }
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(text);
                    if ui.button(if en { "Stop" } else { "Dừng" }).clicked() {
                        self.cue.stop();
                    }
                });
            }
        }
        let Some(sheet) = self.cue.sheet(&meta.path, ui.ctx()) else {
            return;
        };
        ui.separator();
        let running_here = self.cue.job.as_ref().is_some_and(|j| j.0 == meta.path);
        ui.horizontal(|ui| {
            let label = if en {
                "Analyze each track (CUE)"
            } else {
                "Phân tích từng bài (CUE)"
            };
            if ui
                .add_enabled(self.cue.job.is_none(), egui::Button::new(label))
                .clicked()
            {
                let stop: Cancel = Arc::new(AtomicBool::new(false));
                let (tx, rx) = std::sync::mpsc::channel();
                let (meta_for_job, rules, flag) =
                    (meta.clone(), self.prefs.rules.clone(), stop.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(run(&sheet, &meta_for_job, rules, &flag));
                });
                self.cue.job = Some((meta.path.clone(), stop, rx));
            }
            if running_here {
                ui.spinner();
                if ui.button(if en { "Stop" } else { "Dừng" }).clicked() {
                    self.cue.stop();
                }
            }
        });
        let Some((path, outcome)) = &self.cue.done else {
            return;
        };
        if path != &meta.path {
            return;
        }
        match outcome {
            Err(error) => {
                let text = error
                    .downcast_ref::<cue::CueError>()
                    .map_or_else(|| format!("{error:#}"), |e| e.message(en));
                ui.label(RichText::new(text).color(ui::SIGNAL_RUBY));
            }
            Ok(tracks) => track_table(ui, tracks, en),
        }
    }
}

fn track_table(ui: &mut egui::Ui, tracks: &[TrackResult], en: bool) {
    let number = |v: Option<f64>| v.map_or("–".to_string(), |v| format!("{v:.1}"));
    egui::Grid::new("cue_tracks")
        .striped(true)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for title in [
                "#",
                if en { "Title" } else { "Tên bài" },
                "LUFS",
                "True peak",
                "DR",
                if en { "Findings" } else { "Cảnh báo" },
            ] {
                ui.label(RichText::new(title).strong().color(ui::GOLD_CHAMPAGNE));
            }
            ui.end_row();
            for track in tracks {
                let deep = &track.deep;
                ui.label(track.number.to_string());
                ui.label(&track.title);
                ui.label(number(deep.integrated_lufs));
                ui.label(number(deep.true_peak_dbtp));
                ui.label(
                    deep.dr
                        .as_ref()
                        .map_or("–".to_string(), |dr| dr.score.to_string()),
                );
                ui.label(deep.findings.len().to_string());
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::app_with;

    #[test]
    fn removing_the_file_stops_its_cue_job() {
        let (mut app, _dir) = app_with(2);
        let stop: Cancel = Arc::new(AtomicBool::new(false));
        let (_tx, rx) = std::sync::mpsc::channel();
        app.cue.job = Some((app.entries[0].path.clone(), stop.clone(), rx));
        app.remove_entries([1].into());
        assert!(!stop.load(Ordering::Relaxed), "another file was removed");
        app.remove_entries([0].into());
        assert!(stop.load(Ordering::Relaxed));
        assert!(app.cue.job.is_none());
    }

    #[test]
    fn the_sheet_next_to_a_file_is_found_off_the_ui_thread() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("album.flac");
        let sheet = dir.path().join("album.cue");
        std::fs::write(&sheet, b"x").unwrap();
        let ctx = egui::Context::default();
        let mut state = CueState::default();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(found) = state.sheet(&audio, &ctx) {
                assert_eq!(found, sheet);
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no answer");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
