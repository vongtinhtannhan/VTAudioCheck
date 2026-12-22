//! GUI logic added on top of the original app: playhead and keyboard control, A/B comparison
//! with time alignment, the batch table, folder watching, cover art, integrity checks,
//! Windows integration and completion notices.
use super::App;
use crate::ui::{self, Marker, marker_color};
use eframe::egui::{self, Color32, RichText};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
    time::{Duration, Instant},
};
use vt_audio_check::{
    assessment::{self, VerdictLevel},
    backend::{Backend, Cancel},
    compare::{self, Alignment},
    dsp::Preview,
    i18n::t,
    integrity, library,
    model::{IntegrityResult, Report},
    notify,
    playback::OutputDevice,
    profiles, report, shell,
    watch::{self, Stamp},
};

// ---- state ---------------------------------------------------------------------------------

#[derive(Default)]
pub(super) struct AbState {
    /// The comparison file is the one being listened to.
    pub on_b: bool,
    pub match_loudness: bool,
    pub use_alignment: bool,
    pub alignment: Option<Alignment>,
    pub align_job: Option<(Cancel, Receiver<Result<Alignment, String>>)>,
    pub diff_texture: Option<egui::TextureHandle>,
}

impl AbState {
    pub fn reset(&mut self) {
        if let Some((stop, _)) = self.align_job.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.on_b = false;
        self.alignment = None;
        self.diff_texture = None;
    }
}

#[derive(Default)]
pub(super) struct TableState {
    pub filter: String,
    pub sort: usize,
    pub descending: bool,
    pub only_fail: bool,
}
pub(super) struct WatchState {
    pub folder: PathBuf,
    seen: HashMap<PathBuf, Stamp>,
    pending: HashMap<PathBuf, Stamp>,
    rx: Option<Receiver<Vec<(PathBuf, Stamp)>>>,
    last: Instant,
    /// The first scan only records what is already there.
    primed: bool,
    pub added: usize,
}

/// Decoded cover thumbnail: width, height and RGBA bytes.
type CoverImage = Option<(usize, usize, Vec<u8>)>;

#[derive(Default)]
pub(super) struct CoverState {
    path: Option<PathBuf>,
    pub texture: Option<egui::TextureHandle>,
    rx: Option<Receiver<CoverImage>>,
}

impl CoverState {
    pub fn rx_pending(&self) -> bool {
        self.rx.is_some()
    }
}

pub(super) type IntegrityJob = (usize, Cancel, Receiver<Result<IntegrityResult, String>>);

pub(super) enum SettingsAction {
    PickWatchFolder,
    ToggleWatch(bool),
    RegisterMenu,
    UnregisterMenu,
}

/// Page shown in the settings dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SettingsTab {
    #[default]
    Analysis,
    Display,
    Thresholds,
    Interface,
    Storage,
    Automation,
}

/// The audio outputs for the settings window, read on a thread when first asked for.
#[derive(Default)]
pub(super) struct DeviceList {
    pending: Option<std::sync::mpsc::Receiver<Vec<OutputDevice>>>,
    found: Option<Vec<OutputDevice>>,
}

impl DeviceList {
    /// `None` until the system has answered.
    pub fn get(&mut self, ctx: &egui::Context) -> Option<&[OutputDevice]> {
        if self.found.is_none() && self.pending.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(vt_audio_check::playback::output_devices());
                ctx.request_repaint();
            });
            self.pending = Some(rx);
        }
        if let Some(list) = self.pending.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.found = Some(list);
            self.pending = None;
        }
        self.found.as_deref()
    }
}

#[derive(Default)]
pub(super) struct SettingsExt {
    pub devices: DeviceList,
    /// Custom profile being created or edited in the settings window.
    pub profile_draft: Option<profiles::CustomProfile>,
    pub tab: SettingsTab,
    /// Set by the dialog's Close button; the app closes the window.
    pub close: bool,
    /// Result of the last "clear cache" click.
    pub cache_note: Option<String>,
    pub watching: bool,
    pub watch_folder: Option<PathBuf>,
    pub menu_registered: bool,
    pub action: Option<SettingsAction>,
}

/// Looks up the preview of `reports[i]`: the resident one first, then the analysis cache.
/// One at a time, so that exporting a long list does not load every spectrum at once.
pub(super) fn preview_source(
    reports: &[Report],
    resident: Vec<Option<Arc<Preview>>>,
) -> impl FnMut(usize) -> Option<Preview> + '_ {
    let history = if resident.iter().any(Option::is_none) {
        vt_audio_check::storage::history()
    } else {
        Vec::new()
    };
    move |i| {
        if let Some(Some(preview)) = resident.get(i) {
            return Some(preview.as_ref().clone());
        }
        let report = reports.get(i)?;
        history
            .iter()
            .find(|h| {
                h.report.metadata.path == report.metadata.path
                    && h.report.metadata.stream_index == report.metadata.stream_index
            })
            .and_then(|h| vt_audio_check::storage::read_cache(&h.key))
            .map(|bundle| bundle.preview)
    }
}

// ---- playback, playhead, keys --------------------------------------------------------------

impl App {
    pub(super) fn total_seconds(&self) -> f64 {
        self.entries
            .get(self.selected)
            .and_then(|e| {
                e.preview
                    .as_ref()
                    .map(|p| p.extent)
                    .or(e.metadata.as_ref().and_then(|m| m.duration))
            })
            .unwrap_or(0.)
    }
    pub(super) fn compare_ready(&self) -> bool {
        self.compare.is_some_and(|i| {
            i < self.entries.len() && i != self.selected && self.entries[i].metadata.is_some()
        })
    }
    /// Findings with a time range, as markers for the spectrogram.
    pub(super) fn markers(&self) -> Vec<Marker> {
        let Some(deep) = self
            .entries
            .get(self.selected)
            .and_then(|e| e.report.as_ref())
            .and_then(|r| r.deep.as_ref())
        else {
            return Vec::new();
        };
        let mut markers: Vec<Marker> = deep
            .findings
            .iter()
            .filter_map(|f| {
                let start = f.start?;
                Some(Marker {
                    start,
                    end: f.end.unwrap_or(start + 0.05).max(start),
                    code: f.code.clone(),
                    color: marker_color(&f.code),
                })
            })
            .collect();
        markers.sort_by(|a, b| a.start.total_cmp(&b.start));
        markers
    }
    /// Plays the current file (or the comparison file when `side_b`) from `a_time`, a position on
    /// the timeline of the selected file; B is shifted by the alignment.
    pub(super) fn start_playback(&mut self, side_b: bool, a_time: f64) {
        let index = if side_b {
            match self.compare {
                Some(i) if self.compare_ready() => i,
                _ => return,
            }
        } else {
            self.selected
        };
        let Some(entry) = self.entries.get(index) else {
            return;
        };
        let Some(meta) = entry.metadata.clone() else {
            return;
        };
        let offset = if side_b {
            self.ab
                .alignment
                .filter(|_| self.ab.use_alignment)
                .map_or(0., |a| a.lag_seconds)
        } else {
            0.
        };
        let end = entry
            .preview
            .as_ref()
            .map(|p| p.extent)
            .or(meta.duration)
            .unwrap_or(0.);
        let file_time = (a_time - offset).max(0.);
        self.playback = None;
        if file_time >= end - 0.05 {
            self.playhead = Some((end + offset).max(0.));
            return;
        }
        let gain = if self.ab.match_loudness && self.compare_ready() {
            let lufs = |i: usize| {
                self.entries[i]
                    .report
                    .as_ref()
                    .and_then(|r| r.deep.as_ref())
                    .and_then(|d| d.integrated_lufs)
            };
            let (a, b) = compare::loudness_match(lufs(self.selected), self.compare.and_then(lufs));
            if side_b { b } else { a }
        } else {
            1.
        };
        self.playback = Some(vt_audio_check::playback::Playback::start_with_gain(
            meta,
            file_time,
            end,
            self.prefs.playback_volume,
            gain,
            self.prefs.output_device.clone(),
        ));
        self.play_offset = offset;
        self.ab.on_b = side_b;
        self.playhead = Some(file_time + offset);
    }
    pub(super) fn play_from(&mut self, a_time: f64) {
        let side_b = self.ab.on_b && self.compare_ready();
        self.start_playback(side_b, a_time.max(0.));
    }
    pub(super) fn view_start(&self) -> f64 {
        f64::from(self.zoom[0]) * self.total_seconds()
    }
    pub(super) fn toggle_play(&mut self) {
        if self.playback.is_some() {
            self.tick_playhead();
            self.playback = None;
        } else {
            let from = self.playhead.unwrap_or_else(|| self.view_start());
            // At the end: start over from the beginning of the view.
            let from = if from >= self.total_seconds() - 0.1 {
                self.view_start()
            } else {
                from
            };
            self.play_from(from);
        }
    }
    pub(super) fn seek_by(&mut self, delta: f64) {
        let total = self.total_seconds();
        let now = self.playhead.unwrap_or_else(|| self.view_start());
        let target = (now + delta).clamp(0., total.max(0.));
        self.jump_to(target);
    }
    /// Moves the playhead, scrolls the zoomed view to show it, and continues playing from there
    /// if audio was running.
    pub(super) fn jump_to(&mut self, target: f64) {
        let total = self.total_seconds();
        if total <= 0. {
            return;
        }
        let (a, b) = (
            f64::from(self.zoom[0]) * total,
            f64::from(self.zoom[1]) * total,
        );
        if target < a || target > b {
            let span = (b - a).max(0.01);
            let start = (target - span / 2.).clamp(0., (total - span).max(0.));
            self.zoom = [(start / total) as f32, ((start + span) / total) as f32];
        }
        self.playhead = Some(target);
        if self.playback.is_some() {
            self.play_from(target);
        }
    }
    pub(super) fn tick_playhead(&mut self) {
        if let Some(playback) = &self.playback {
            self.playhead = Some(playback.origin + playback.position() + self.play_offset);
        }
    }
    pub(super) fn handle_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.entries.is_empty() {
            return;
        }
        use egui::{Key, Modifiers};
        let take = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        // File list keys work on every tab. A focused control (e.g. a knob) keeps its arrows.
        if !self.confirm_clear && ctx.memory(|m| m.focused()).is_none() {
            let step = if take(Modifiers::NONE, Key::ArrowDown) {
                1
            } else if take(Modifiers::NONE, Key::ArrowUp) {
                -1
            } else {
                0
            };
            if step != 0
                && let Some(index) =
                    library::step_selection(&self.visible_entries(), self.selected, step)
            {
                if index != self.selected {
                    self.select(index);
                }
                self.reveal_selected = true;
            }
            // Delete only acts on a file the user can see highlighted.
            if take(Modifiers::NONE, Key::Delete) && self.visible_entries().contains(&self.selected)
            {
                self.remove_entries([self.selected].into());
            }
        }
        if self.entries.is_empty() || self.tab == 1 {
            return;
        }
        let space = take(Modifiers::NONE, Key::Space);
        let mut seek = 0.;
        for (modifiers, step) in [
            (Modifiers::NONE, 5.),
            (Modifiers::SHIFT, 1.),
            (Modifiers::COMMAND, 30.),
        ] {
            if take(modifiers, Key::ArrowLeft) {
                seek -= step;
            }
            if take(modifiers, Key::ArrowRight) {
                seek += step;
            }
        }
        let previous = take(Modifiers::NONE, Key::PageUp);
        let next = take(Modifiers::NONE, Key::PageDown);
        let home = take(Modifiers::NONE, Key::Home);
        let swap = take(Modifiers::NONE, Key::B);
        if space {
            self.toggle_play();
        }
        if seek != 0. {
            self.seek_by(seek);
        }
        if previous || next {
            let here = self.playhead.unwrap_or_else(|| self.view_start());
            let starts = self.markers().into_iter().map(|m| m.start);
            let target = if next {
                starts.filter(|s| *s > here + 0.05).reduce(f64::min)
            } else {
                starts.filter(|s| *s < here - 0.05).reduce(f64::max)
            };
            if let Some(target) = target {
                self.motion.flash(ctx, target);
                self.jump_to(target);
            }
        }
        if home {
            let start = self.view_start();
            self.jump_to(start);
        }
        if swap && self.compare_ready() {
            self.ab.on_b = !self.ab.on_b;
            self.tick_playhead();
            let from = self.playhead.unwrap_or_else(|| self.view_start());
            self.play_from(from);
        }
    }
    pub(super) fn update_live(&mut self, ctx: &egui::Context) {
        if self.tab != 0 {
            return;
        }
        if let Some(playback) = &self.playback {
            // One column per time step, however often the window is drawn: animations and mouse
            // movement repaint faster than this.
            let now = ctx.input(|i| i.time);
            let elapsed = now - self.live_updated.unwrap_or(f64::NEG_INFINITY);
            if elapsed >= 0.03 {
                let dt = elapsed.min(0.1) as f32;
                self.live.update(playback.tap(), playback.sample_rate(), dt);
                self.live_updated = Some(now);
            }
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if !self.live.history.is_empty() {
            self.live.reset();
        }
    }
}

// ---- background work polled once per frame --------------------------------------------------

impl App {
    pub(super) fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let (folders, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
        // Together, so that the first file is the one shown.
        self.add(files);
        for folder in folders {
            self.scan_folder(folder);
        }
    }
    pub(super) fn poll_features(&mut self, ctx: &egui::Context) {
        self.tick_playhead();
        // Files handed over by later launches (Explorer menu, multi-selection).
        let received: Vec<Vec<PathBuf>> = self
            .instance
            .as_ref()
            .map(|(rx, _)| rx.try_iter().collect())
            .unwrap_or_default();
        if !received.is_empty() {
            for paths in received {
                self.add_paths(paths);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.poll_watch();
        if let Some((_, _, rx)) = &self.integrity_job
            && let Ok(result) = rx.try_recv()
        {
            let (index, ..) = self.integrity_job.take().expect("job present");
            match result {
                Ok(result) => {
                    if let Some(report) =
                        self.entries.get_mut(index).and_then(|e| e.report.as_mut())
                    {
                        report.integrity = Some(result);
                    }
                }
                Err(error) => self.notice = format!("Toàn vẹn: {error}"),
            }
        }
        if let Some(rx) = &self.cover.rx
            && let Ok(result) = rx.try_recv()
        {
            self.cover.rx = None;
            self.cover.texture = result.map(|(w, h, rgba)| {
                ctx.load_texture(
                    "cover",
                    egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
                    egui::TextureOptions::LINEAR,
                )
            });
        }
        if let Some((_, rx)) = &self.ab.align_job
            && let Ok(result) = rx.try_recv()
        {
            self.ab.align_job = None;
            match result {
                Ok(alignment) => {
                    self.ab.use_alignment = alignment.confidence >= 0.15;
                    self.ab.alignment = Some(alignment);
                }
                Err(error) => self.notice = format!("Căn chỉnh: {error}"),
            }
        }
        self.notify_when_batch_finishes();
    }
    /// A Windows notification when a queue of files has finished.
    fn notify_when_batch_finishes(&mut self) {
        let busy = !self.jobs.is_empty()
            || (!self.paused && self.entries.iter().any(|e| !e.done && !e.historical));
        let finished_now = self
            .entries
            .iter()
            .filter(|e| e.done && !e.historical)
            .count();
        if busy && !self.batch_active {
            self.batch_active = true;
            self.batch_done_at_start = finished_now;
        } else if !busy && self.batch_active {
            self.batch_active = false;
            let files = finished_now.saturating_sub(self.batch_done_at_start);
            if files >= 2 && self.prefs.notify_when_done {
                let attention = self
                    .entries
                    .iter()
                    .filter(|e| {
                        e.error.is_some()
                            || e.report
                                .as_ref()
                                .and_then(|r| r.deep.as_ref())
                                .is_some_and(|d| !d.findings.is_empty())
                    })
                    .count();
                let en = self.prefs.language == "en";
                notify::toast(
                    "VT Audio Check",
                    &if en {
                        format!("Finished {files} files ({attention} to review).")
                    } else {
                        format!("Đã kiểm tra xong {files} file ({attention} file cần xem lại).")
                    },
                );
            }
        }
    }
    pub(super) fn ensure_cover(&mut self) {
        let Some(meta) = self
            .entries
            .get(self.selected)
            .and_then(|e| e.metadata.as_ref())
        else {
            return;
        };
        if !meta.tags.has_cover {
            if self.cover.path.is_some() {
                self.cover = CoverState::default();
            }
            return;
        }
        if self.cover.path.as_ref() == Some(&meta.path) {
            return;
        }
        let path = meta.path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let source = path.clone();
        std::thread::spawn(move || {
            let image = vt_audio_check::tags::extract_cover(&source)
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|image| {
                    let thumb = image.thumbnail(256, 256).to_rgba8();
                    (
                        thumb.width() as usize,
                        thumb.height() as usize,
                        thumb.into_raw(),
                    )
                });
            let _ = tx.send(image);
        });
        self.cover = CoverState {
            path: Some(path),
            texture: None,
            rx: Some(rx),
        };
    }
    pub(super) fn run_integrity(&mut self) {
        if self.integrity_job.is_some() {
            return;
        }
        let Some(meta) = self
            .entries
            .get(self.selected)
            .and_then(|e| e.metadata.clone())
        else {
            return;
        };
        let cancel: Cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = Backend::discover()
                .and_then(|backend| integrity::check(&backend, &meta, &stop))
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
        self.integrity_job = Some((self.selected, cancel, rx));
        self.notice = "Đang kiểm tra toàn vẹn…".into();
    }
}

// ---- folder watching ------------------------------------------------------------------------

impl App {
    pub(super) fn start_watch(&mut self, folder: PathBuf) {
        self.prefs.watch_folder = Some(folder.clone());
        self.watch = Some(WatchState {
            folder,
            seen: HashMap::new(),
            pending: HashMap::new(),
            rx: None,
            last: Instant::now() - Duration::from_secs(10),
            primed: false,
            added: 0,
        });
    }
    pub(super) fn poll_watch(&mut self) {
        let recursive = self.prefs.recursive;
        let Some(state) = &mut self.watch else {
            return;
        };
        let mut ready = Vec::new();
        if let Some(rx) = &state.rx
            && let Ok(candidates) = rx.try_recv()
        {
            state.rx = None;
            if !state.primed {
                // Files already in the folder are not new: remember them, analyse nothing.
                state.seen = candidates.into_iter().collect();
                state.primed = true;
            } else {
                ready = watch::ready_files(&candidates, &state.seen, &mut state.pending, true);
                let stamps: HashMap<_, _> = candidates.into_iter().collect();
                for path in &ready {
                    if let Some(stamp) = stamps.get(path) {
                        state.seen.insert(path.clone(), *stamp);
                    }
                }
            }
        }
        if state.rx.is_none() && state.last.elapsed() >= Duration::from_secs(3) {
            state.last = Instant::now();
            let (tx, rx) = std::sync::mpsc::channel();
            let folder = state.folder.clone();
            std::thread::spawn(move || {
                // No limit here: a new file may sort after any number of old ones. The
                // list itself is still capped when files are added to it.
                let _ = tx.send(watch::scan(&folder, recursive, usize::MAX));
            });
            state.rx = Some(rx);
        }
        if !ready.is_empty() {
            state.added += ready.len();
            let count = ready.len();
            // Nobody clicked anything: keep the selection, playback and pause state.
            let was_empty = self.entries.is_empty();
            if self.enqueue(ready).is_some() && was_empty {
                self.select(0);
            }
            self.notice = format!("Theo dõi thư mục: thêm {count} file mới.");
        }
    }
    pub(super) fn apply_settings_actions(&mut self) {
        self.settings_ext.watching = self.watch.is_some();
        self.settings_ext.watch_folder = self.prefs.watch_folder.clone();
        let en = self.prefs.language == "en";
        match self.settings_ext.action.take() {
            Some(SettingsAction::PickWatchFolder) => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.start_watch(folder);
                }
            }
            Some(SettingsAction::ToggleWatch(true)) => {
                if let Some(folder) = self.prefs.watch_folder.clone() {
                    self.start_watch(folder);
                }
            }
            Some(SettingsAction::ToggleWatch(false)) => self.watch = None,
            Some(SettingsAction::RegisterMenu) => {
                self.notice = match std::env::current_exe()
                    .map_err(anyhow::Error::from)
                    .and_then(|exe| shell::register(&exe, en))
                {
                    Ok(()) => {
                        self.settings_ext.menu_registered = true;
                        t("Đã thêm mục chuột phải vào Explorer.", en).into()
                    }
                    Err(error) => format!("Không thêm được menu chuột phải: {error:#}"),
                };
            }
            Some(SettingsAction::UnregisterMenu) => {
                let _ = shell::unregister();
                self.settings_ext.menu_registered = shell::is_registered();
                self.notice = t("Đã gỡ mục chuột phải khỏi Explorer.", en).into();
            }
            None => {}
        }
    }
}

// ---- A/B comparison -------------------------------------------------------------------------

impl App {
    pub(super) fn ab_ui(&mut self, ui: &mut egui::Ui, other: usize) {
        let en = self.prefs.language == "en";
        ui.add_space(6.0);
        ui.label(
            RichText::new(if en {
                "A/B LISTENING & ALIGNMENT"
            } else {
                "NGHE A/B & CĂN CHỈNH THỜI GIAN"
            })
            .size(11.0)
            .color(ui::GOLD_MUTED),
        );
        let (Some(a_meta), Some(b_meta)) = (
            self.entries[self.selected].metadata.clone(),
            self.entries[other].metadata.clone(),
        ) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.ab.align_job.is_none(),
                    egui::Button::new(if en {
                        "Align by cross-correlation"
                    } else {
                        "Căn thời gian (tương quan chéo)"
                    }),
                )
                .on_hover_text(if en {
                    "Finds the time offset between the two files from the first 90 s."
                } else {
                    "Tìm độ lệch thời gian giữa hai file từ 90 giây đầu."
                })
                .clicked()
            {
                let stop: Cancel = Arc::new(AtomicBool::new(false));
                let cancel = stop.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let result = (|| -> anyhow::Result<Alignment> {
                        let backend = Backend::discover()?;
                        let a = compare::decode_mono(&backend, &a_meta, &cancel)?;
                        let b = compare::decode_mono(&backend, &b_meta, &cancel)?;
                        compare::estimate_lag(&a, &b, compare::ALIGN_RATE)
                            .ok_or_else(|| anyhow::anyhow!("Tín hiệu quá ngắn để căn chỉnh"))
                    })();
                    let _ = tx.send(result.map_err(|e| format!("{e:#}")));
                });
                self.ab.align_job = Some((stop, rx));
            }
            if self.ab.align_job.is_some() {
                ui.spinner();
            }
            if let Some(alignment) = self.ab.alignment {
                let weak = alignment.confidence < 0.15;
                ui.label(
                    RichText::new(format!(
                        "B {} {:+.3} s · {} {:.0}%",
                        if en { "offset" } else { "lệch" },
                        -alignment.lag_seconds,
                        if en { "confidence" } else { "độ tin cậy" },
                        alignment.confidence * 100.
                    ))
                    .color(if weak { ui::AMBER_WARM } else { ui::VFD_TEAL }),
                );
                if weak {
                    ui.label(
                        RichText::new(if en {
                            "Low confidence: the files may not be the same recording."
                        } else {
                            "Độ tin cậy thấp: hai file có thể không phải cùng một bản thu."
                        })
                        .small()
                        .color(ui::AMBER_WARM),
                    );
                }
                ui.checkbox(
                    &mut self.ab.use_alignment,
                    if en {
                        "Use alignment"
                    } else {
                        "Dùng căn chỉnh"
                    },
                );
            }
        });
        let lufs = |i: usize| {
            self.entries[i]
                .report
                .as_ref()
                .and_then(|r| r.deep.as_ref())
                .and_then(|d| d.integrated_lufs)
        };
        let (gain_a, gain_b) = compare::loudness_match(lufs(self.selected), lufs(other));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut self.ab.match_loudness,
                if en {
                    "Match loudness"
                } else {
                    "Khớp loudness khi nghe"
                },
            )
            .on_hover_text(if en {
                "Attenuates the louder file so both play at the same integrated loudness."
            } else {
                "Giảm bản to hơn để hai file có cùng loudness tích hợp."
            });
            if self.ab.match_loudness {
                let db = |g: f32| 20. * g.log10();
                ui.label(
                    RichText::new(format!("A {:+.1} dB · B {:+.1} dB", db(gain_a), db(gain_b)))
                        .small()
                        .color(ui::TEXT_MUTED),
                );
            }
            let playing = self.playback.is_some();
            for (label, side_b) in [("Nghe A", false), ("Nghe B", true)] {
                let active = playing && self.ab.on_b == side_b;
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).strong()).fill(if active {
                            ui::VFD_TEAL
                        } else {
                            Color32::TRANSPARENT
                        }),
                    )
                    .clicked()
                {
                    self.tick_playhead();
                    let from = self.playhead.unwrap_or_else(|| self.view_start());
                    self.start_playback(side_b, from);
                }
            }
            if ui
                .button(if en {
                    "A ↔ B (key B)"
                } else {
                    "A ↔ B (phím B)"
                })
                .clicked()
            {
                self.ab.on_b = !self.ab.on_b;
                self.tick_playhead();
                let from = self.playhead.unwrap_or_else(|| self.view_start());
                self.play_from(from);
            }
        });
        ui.label(
            RichText::new(if en {
                "Switching continues from the same position of the music (shifted by the alignment)."
            } else {
                "Khi đổi A/B, nhạc tiếp tục đúng vị trí đang nghe (đã trừ độ lệch căn chỉnh)."
            })
            .small()
            .color(ui::TEXT_MUTED),
        );
    }
}

// ---- batch table -----------------------------------------------------------------------------

struct Row {
    index: usize,
    name: String,
    codec: String,
    rate: u32,
    bits: Option<u32>,
    lufs: Option<f64>,
    lra: Option<f64>,
    tp: Option<f64>,
    plr: Option<f64>,
    clips: usize,
    findings: usize,
    verdict: Option<bool>,
    source: Option<VerdictLevel>,
    dr: Option<u32>,
}

const COLUMNS: [(&str, &str, f32); 13] = [
    ("Tệp", "File", 230.),
    ("Codec", "Codec", 70.),
    ("Hz", "Hz", 62.),
    ("Bit", "Bit", 40.),
    ("LUFS", "LUFS", 62.),
    ("LRA", "LRA", 52.),
    ("True peak", "True peak", 76.),
    ("PLR", "PLR", 52.),
    ("Clip", "Clip", 44.),
    ("Cảnh báo", "Findings", 70.),
    ("Hồ sơ", "Profile", 90.),
    ("Nguồn", "Source", 110.),
    ("DR", "DR", 44.),
];

impl App {
    fn table_rows(&self) -> Vec<Row> {
        let profile = profiles::find(&self.prefs.profile).unwrap_or(&profiles::PROFILES[0]);
        let query = self.table.filter.to_lowercase();
        let mut rows: Vec<Row> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let meta = entry.metadata.as_ref()?;
                let name = entry.path.file_name()?.to_string_lossy().to_string();
                let deep = entry.report.as_ref().and_then(|r| r.deep.as_ref());
                let verdict = deep.and_then(|d| profiles::evaluate(profile, d).pass);
                if !query.is_empty()
                    && !name.to_lowercase().contains(&query)
                    && !meta.codec.to_lowercase().contains(&query)
                {
                    return None;
                }
                if self.table.only_fail && verdict != Some(false) {
                    return None;
                }
                Some(Row {
                    index,
                    name,
                    codec: meta.codec.clone(),
                    rate: meta.sample_rate,
                    bits: meta.bit_depth,
                    lufs: deep.and_then(|d| d.integrated_lufs),
                    lra: deep.and_then(|d| d.loudness_range_lu),
                    tp: deep.and_then(|d| d.true_peak_dbtp),
                    plr: deep.and_then(|d| d.plr_db),
                    clips: deep
                        .map(|d| {
                            d.findings
                                .iter()
                                .filter(|f| f.code == "clipping" || f.code == "intersample_clip")
                                .count()
                        })
                        .unwrap_or(0),
                    findings: deep.map_or(0, |d| d.findings.len()),
                    verdict,
                    source: entry.report.as_ref().and_then(assessment::verdict_level),
                    dr: deep.and_then(|d| d.dr.as_ref()).map(|dr| dr.score),
                })
            })
            .collect();
        let key = |row: &Row| -> f64 {
            let missing = f64::NEG_INFINITY;
            match self.table.sort {
                2 => f64::from(row.rate),
                3 => row.bits.map_or(missing, f64::from),
                4 => row.lufs.unwrap_or(missing),
                5 => row.lra.unwrap_or(missing),
                6 => row.tp.unwrap_or(missing),
                7 => row.plr.unwrap_or(missing),
                8 => row.clips as f64,
                9 => row.findings as f64,
                10 => match row.verdict {
                    Some(true) => 2.,
                    Some(false) => 1.,
                    None => 0.,
                },
                11 => row.source.map_or(missing, |v| f64::from(v.rank())),
                12 => row.dr.map_or(missing, f64::from),
                _ => 0.,
            }
        };
        rows.sort_by(|a, b| {
            let order = match self.table.sort {
                0 => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                1 => a.codec.cmp(&b.codec),
                _ => key(a).total_cmp(&key(b)),
            };
            if self.table.descending {
                order.reverse()
            } else {
                order
            }
        });
        rows
    }
    pub(super) fn table_ui(&mut self, ctx: &egui::Context) {
        if !self.table_open {
            return;
        }
        let en = self.prefs.language == "en";
        let rows = self.table_rows();
        let profile = profiles::find(&self.prefs.profile).unwrap_or(&profiles::PROFILES[0]);
        let mut open = self.table_open;
        let mut select = None;
        let mut export = false;
        let mut sort = (self.table.sort, self.table.descending);
        egui::Window::new(if en {
            "Batch summary"
        } else {
            "Bảng tổng hợp batch"
        })
        .open(&mut open)
        .default_width(1000.)
        .default_height(520.)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(if en { "Filter:" } else { "Lọc:" });
                ui.add(egui::TextEdit::singleline(&mut self.table.filter).desired_width(160.));
                ui.checkbox(
                    &mut self.table.only_fail,
                    if en {
                        "Only files failing the profile"
                    } else {
                        "Chỉ file không đạt hồ sơ"
                    },
                );
                ui.label(
                    RichText::new(format!(
                        "{}: {}",
                        if en { "Profile" } else { "Hồ sơ" },
                        if en { profile.name_en } else { profile.name }
                    ))
                    .color(ui::TEXT_MUTED),
                );
                if ui
                    .button(if en {
                        "Export these rows (CSV)"
                    } else {
                        "Xuất các dòng này (CSV)"
                    })
                    .clicked()
                {
                    export = true;
                }
                // Up here, not under the list: the list takes all the height that is left, so
                // anything after it would make the window grow on every frame.
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        rows.len(),
                        if en { "rows" } else { "dòng" }
                    ))
                    .small()
                    .color(ui::TEXT_MUTED),
                );
            });
            ui.add_space(4.0);
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (i, (vi, en_label, width)) in COLUMNS.iter().enumerate() {
                        let arrow = if sort.0 == i {
                            if sort.1 { " ↓" } else { " ↑" }
                        } else {
                            ""
                        };
                        let label = format!("{}{arrow}", if en { en_label } else { vi });
                        if ui
                            .add_sized(
                                [*width, 22.],
                                egui::Button::new(
                                    RichText::new(label).strong().color(ui::GOLD_CHAMPAGNE),
                                ),
                            )
                            .clicked()
                        {
                            sort = if sort.0 == i {
                                (i, !sort.1)
                            } else {
                                (i, i >= 2)
                            };
                        }
                    }
                });
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, 22.0, rows.len(), |ui, range| {
                        for row in &rows[range] {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let n = |v: Option<f64>, d: usize| {
                                    v.map_or("–".into(), |v| format!("{v:.d$}"))
                                };
                                let verdict = match row.verdict {
                                    Some(true) => (t("Đạt", en), ui::VFD_TEAL),
                                    Some(false) => (t("Không đạt", en), ui::SIGNAL_RUBY),
                                    None => ("–", ui::TEXT_MUTED),
                                };
                                let source = row.source.map_or(("–", ui::TEXT_MUTED), |v| {
                                    (v.badge(en), ui::verdict_color(v))
                                });
                                let cells: [(String, Color32); 13] = [
                                    (row.name.clone(), ui::TEXT_PRIMARY),
                                    (row.codec.clone(), ui::TEXT_MUTED),
                                    (row.rate.to_string(), ui::TEXT_MUTED),
                                    (
                                        row.bits.map_or("–".into(), |b| b.to_string()),
                                        ui::TEXT_MUTED,
                                    ),
                                    (n(row.lufs, 1), ui::AMBER_WARM),
                                    (n(row.lra, 1), ui::TEXT_PRIMARY),
                                    (
                                        n(row.tp, 1),
                                        if row.tp.is_some_and(|v| v > 0.) {
                                            ui::SIGNAL_RUBY
                                        } else {
                                            ui::PHOSPHOR_CYAN
                                        },
                                    ),
                                    (n(row.plr, 1), ui::TEXT_PRIMARY),
                                    (
                                        row.clips.to_string(),
                                        if row.clips > 0 {
                                            ui::SIGNAL_RUBY
                                        } else {
                                            ui::TEXT_MUTED
                                        },
                                    ),
                                    (
                                        row.findings.to_string(),
                                        if row.findings > 0 {
                                            ui::AMBER_WARM
                                        } else {
                                            ui::TEXT_MUTED
                                        },
                                    ),
                                    (verdict.0.to_string(), verdict.1),
                                    (source.0.to_string(), source.1),
                                    (
                                        row.dr.map_or("–".into(), |v| v.to_string()),
                                        ui::TEXT_PRIMARY,
                                    ),
                                ];
                                for (i, (text, color)) in cells.into_iter().enumerate() {
                                    let response = ui.add_sized(
                                        [COLUMNS[i].2, 20.],
                                        egui::Button::selectable(
                                            self.selected == row.index,
                                            RichText::new(text).color(color).monospace().size(12.0),
                                        )
                                        .frame(false),
                                    );
                                    if response.clicked() {
                                        select = Some(row.index);
                                    }
                                }
                            });
                        }
                    });
            });
        });
        self.table_open = open;
        (self.table.sort, self.table.descending) = sort;
        if let Some(index) = select {
            self.select(index);
        }
        if export {
            let reports: Vec<Report> = rows
                .iter()
                .filter_map(|row| self.entries[row.index].report.clone())
                .collect();
            self.export_csv_of(reports);
        }
    }
    /// Writes `reports` as CSV (file dialog on the UI thread, writing on a worker).
    pub(super) fn export_csv_of(&mut self, reports: Vec<Report>) {
        if reports.is_empty() || self.export.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("audio-summary.csv")
            .add_filter("csv", &["csv"])
            .save_file()
        else {
            return;
        };
        let profile = self.prefs.profile.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.export = Some(rx);
        std::thread::spawn(move || {
            let path = report::available_path(&path);
            let refs: Vec<_> = reports.iter().collect();
            let result = report::csv_with(&path, &refs, &profile)
                .map(|_| format!("Đã lưu {}", path.display()))
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
    }
    /// History search / filter: matches file name, codec, container, status and finding codes.
    pub(super) fn history_matches(&self, h: &vt_audio_check::storage::History) -> bool {
        let query = self.history_filter.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let r = &h.report;
        let name = r.metadata.path.to_string_lossy().to_lowercase();
        let codes = r
            .deep
            .as_ref()
            .map(|d| {
                d.findings
                    .iter()
                    .map(|f| f.code.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        query.split_whitespace().all(|word| {
            name.contains(word)
                || r.metadata.codec.to_lowercase().contains(word)
                || r.metadata.container.to_lowercase().contains(word)
                || r.deep_status.to_lowercase().contains(word)
                || codes.contains(word)
                || r.metadata.tags.artist.to_lowercase().contains(word)
                || r.metadata.tags.title.to_lowercase().contains(word)
        })
    }
}

#[cfg(test)]
mod watch_tests {
    use super::*;
    use crate::{MAX_ENTRIES, tests::app_with};

    /// Runs the watcher until `done`, without waiting out the three seconds between scans.
    fn watch_until(app: &mut App, done: impl Fn(&WatchState) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            app.poll_watch();
            let state = app.watch.as_mut().expect("watching");
            if done(state) {
                return;
            }
            if state.rx.is_none() {
                state.last = Instant::now() - Duration::from_secs(10);
            }
            assert!(Instant::now() < deadline, "the watcher found nothing");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_new_file_is_found_in_a_folder_with_more_than_a_thousand_songs() {
        let (mut app, _dir) = app_with(0);
        let folder = tempfile::tempdir().unwrap();
        for i in 0..MAX_ENTRIES {
            std::fs::write(folder.path().join(format!("{i:04}.wav")), b"x").unwrap();
        }
        app.start_watch(folder.path().to_path_buf());
        watch_until(&mut app, |state| state.primed);
        std::fs::write(folder.path().join("zzz-new.wav"), b"x").unwrap();
        watch_until(&mut app, |state| state.added > 0);
        assert!(app.entries.iter().any(|e| e.path.ends_with("zzz-new.wav")));
    }

    #[test]
    fn a_watched_file_arriving_does_not_take_over_the_selection() {
        let (mut app, _dir) = app_with(2);
        app.select(1);
        app.paused = true;
        app.playhead = Some(3.);
        let folder = tempfile::tempdir().unwrap();
        app.start_watch(folder.path().to_path_buf());
        watch_until(&mut app, |state| state.primed);
        std::fs::write(folder.path().join("new.wav"), b"x").unwrap();
        watch_until(&mut app, |state| state.added > 0);
        assert_eq!(app.entries.len(), 3);
        assert_eq!(app.selected, 1);
        assert_eq!(app.playhead, Some(3.), "listening position was reset");
        assert!(app.paused, "a paused queue stays paused");
    }
}
