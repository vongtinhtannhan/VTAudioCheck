#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod album_view;
mod cue_view;
mod duplicates_view;
mod extras;
mod features;
pub mod ui;
mod update_view;
use vt_audio_check::assessment::{self, AUDIO_EXTENSIONS, VerdictLevel, is_audio_file};
use vt_audio_check::i18n::t;
use vt_audio_check::library::{self, ListFilter};

/// Open dialog shared by the toolbar, the empty-state button and Ctrl+O, filtered with the same
/// extension list as folder scans; "All files" stays available for unusual extensions.
fn audio_file_dialog(en: bool) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .add_filter(if en { "Audio" } else { "Âm thanh" }, AUDIO_EXTENSIONS)
        .add_filter(if en { "All files" } else { "Tất cả file" }, &["*"])
}

use eframe::egui::{self, Color32, RichText, Vec2};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};
use vt_audio_check::{
    backend::Cancel,
    config::Layout,
    config::Settings,
    detail,
    dsp::Preview,
    live::LiveAnalyzer,
    model::{Metadata, Report},
    playback::Playback,
    report, shell, storage,
    worker::{self, Event},
};

const MUTED: Color32 = Color32::from_rgb(148, 168, 190);
const ACCENT: Color32 = Color32::from_rgb(75, 193, 244);
const LOGO: &[u8] = include_bytes!("../assets/branding/app-icon.png");
/// Files per session (queue, history views and folder scans together).
pub(crate) const MAX_ENTRIES: usize = 1000;
/// Spectrogram progress below which selecting another file may interrupt the running job.
const PREEMPT_BEFORE: f32 = 0.7;

struct Entry {
    path: PathBuf,
    stream: Option<u32>,
    force: bool,
    historical: bool,
    metadata: Option<Metadata>,
    report: Option<Report>,
    /// Source verdict of `report`, kept so the list can filter without recomputing every frame.
    verdict: Option<VerdictLevel>,
    preview: Option<Arc<Preview>>,
    status: String,
    progress: Option<f32>,
    done: bool,
    error: Option<String>,
    /// Per-file request for experimental source observations (does not touch global settings).
    experimental: bool,
}
impl Entry {
    fn has_warnings(&self) -> bool {
        self.error.is_some()
            || self
                .report
                .as_ref()
                .and_then(|r| r.deep.as_ref())
                .is_some_and(|d| !d.findings.is_empty())
    }
    /// The only way to change `report`: keeps the cached verdict in step.
    fn set_report(&mut self, report: Option<Report>) {
        self.verdict = report.as_ref().and_then(assessment::verdict_level);
        self.report = report;
    }
}
struct Job {
    index: usize,
    preempted: bool,
    cancel: Cancel,
    rx: crossbeam_channel::Receiver<Event>,
    handle: JoinHandle<()>,
}

struct DetailJob {
    index: usize,
    signature: String,
    cancel: Cancel,
    rx: std::sync::mpsc::Receiver<Result<Arc<Preview>, String>>,
    handle: JoinHandle<()>,
}
type ComparisonResult = Result<(Preview, Preview, Option<Vec<u8>>), String>;
struct App {
    logo: egui::TextureHandle,
    prefs: Settings,
    saved_prefs: Settings,
    last_settings_save: std::time::Instant,
    detail_job: Option<DetailJob>,
    detail_preview: Option<Arc<Preview>>,
    view_signature: String,
    resolved_signature: String,
    view_changed: std::time::Instant,
    /// Last source-file stat for the detail view: ((entry, stream), mtime, when checked).
    detail_stat: Option<(
        (usize, u32),
        Option<std::time::SystemTime>,
        std::time::Instant,
    )>,
    about_open: bool,
    history_open: bool,
    histories: Vec<storage::History>,
    playback: Option<Playback>,
    export_width: usize,
    export_region: bool,
    compare: Option<usize>,
    compare_texture: Option<egui::TextureHandle>,
    compare_texture_a: Option<egui::TextureHandle>,
    compare_job: Option<(Cancel, std::sync::mpsc::Receiver<ComparisonResult>)>,
    entries: Vec<Entry>,
    selected: usize,
    /// Running analyses, at most `max_jobs()` at a time (one worker thread each).
    jobs: Vec<Job>,
    texture: Option<egui::TextureHandle>,
    texture_dirty: bool,
    tab: usize,
    channel: usize,
    fft_size: usize,
    auto_deep: bool,
    paused: bool,
    settings: bool,
    search: String,
    list_filter: ListFilter,
    /// Scroll the file list to the selection on the next frame (set by keyboard navigation).
    reveal_selected: bool,
    /// The "clear the whole list" confirmation is showing.
    confirm_clear: bool,
    zoom: [f32; 2],
    drag_start: Option<f32>,
    notice: String,
    /// One receiver per folder scan; several folders may be scanned concurrently.
    scans: Vec<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    /// Background loads of cached previews, keyed by entry index.
    preview_loads: Vec<(usize, std::sync::mpsc::Receiver<Option<Preview>>)>,
    /// Startup backend lookup (off the UI thread): warning text for an unbundled FFmpeg.
    backend_check: Option<std::sync::mpsc::Receiver<Result<Option<String>, String>>>,
    backend_warning: Option<String>,
    export: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// Spectrum image being rendered for the clipboard.
    clipboard: Option<std::sync::mpsc::Receiver<Result<egui::ColorImage, String>>>,
    transport_state: ui::TransportState,
    layout_state: ui::layout::LayoutState,
    /// Layout on screen this frame: the chosen one, or the full spectrum opened with F11.
    layout: Layout,
    /// Height of the playback row measured last frame, kept free under the spectrogram.
    deck_height: f32,
    /// Spectrum tab: only the highest frequencies, and the line where the sound stops.
    focus_highs: bool,
    show_cut_line: bool,
    /// Playhead on the timeline of the selected file (seconds) and the shift of the file that
    /// is actually playing (comparison file B is shifted by the alignment).
    playhead: Option<f64>,
    play_offset: f64,
    live: LiveAnalyzer,
    /// Frame time of the last live analysis step.
    live_updated: Option<f64>,
    motion: ui::motion::SpectrumMotion,
    live_texture: Option<egui::TextureHandle>,
    table_open: bool,
    album: album_view::AlbumState,
    update: update_view::UpdateState,
    cue: cue_view::CueState,
    duplicates: duplicates_view::DuplicateState,
    table: features::TableState,
    history_filter: String,
    ab: features::AbState,
    watch: Option<features::WatchState>,
    settings_ext: features::SettingsExt,
    batch_active: bool,
    batch_done_at_start: usize,
    cover: features::CoverState,
    integrity_job: Option<features::IntegrityJob>,
    /// Files handed over by later launches (Explorer context menu), and the waker for them.
    instance: Option<(std::sync::mpsc::Receiver<Vec<PathBuf>>, shell::Waker)>,
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        paths: Vec<PathBuf>,
        instance: Option<(std::sync::mpsc::Receiver<Vec<PathBuf>>, shell::Waker)>,
    ) -> Self {
        ui::apply_audiophile_style(&cc.egui_ctx);
        if let Some(bytes) = report::system_font() {
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("system".into(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "system".into());
            cc.egui_ctx.set_fonts(fonts);
        }
        let image = image::load_from_memory(LOGO)
            .expect("embedded logo")
            .to_rgba8();
        let logo = cc.egui_ctx.load_texture(
            "brand",
            egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        );
        let prefs = storage::load_settings();
        let mut app = Self {
            logo,
            saved_prefs: prefs.clone(),
            last_settings_save: std::time::Instant::now() - Duration::from_millis(500),
            fft_size: prefs.display.fft_size,
            auto_deep: prefs.auto_deep,
            prefs,
            detail_job: None,
            detail_preview: None,
            view_signature: String::new(),
            resolved_signature: String::new(),
            view_changed: std::time::Instant::now(),
            detail_stat: None,
            about_open: false,
            history_open: false,
            histories: Vec::new(),
            playback: None,
            export_width: 1920,
            export_region: false,
            compare: None,
            compare_texture: None,
            compare_texture_a: None,
            compare_job: None,
            entries: Vec::new(),
            selected: 0,
            jobs: Vec::new(),
            texture: None,
            texture_dirty: false,
            tab: 0,
            channel: 0,
            paused: false,
            settings: false,
            search: String::new(),
            list_filter: ListFilter::All,
            reveal_selected: false,
            confirm_clear: false,
            zoom: [0., 1.],
            drag_start: None,
            notice: String::new(),
            scans: Vec::new(),
            preview_loads: Vec::new(),
            backend_check: None,
            backend_warning: None,
            export: None,
            clipboard: None,
            transport_state: ui::TransportState::default(),
            layout_state: Default::default(),
            layout: Layout::default(),
            deck_height: 96.0,
            focus_highs: false,
            show_cut_line: true,
            playhead: None,
            play_offset: 0.,
            live: LiveAnalyzer::new(),
            live_updated: None,
            motion: Default::default(),
            live_texture: None,
            table_open: false,
            album: Default::default(),
            update: Default::default(),
            cue: Default::default(),
            duplicates: Default::default(),
            table: features::TableState::default(),
            history_filter: String::new(),
            ab: features::AbState {
                match_loudness: true,
                ..Default::default()
            },
            watch: None,
            settings_ext: features::SettingsExt {
                menu_registered: shell::is_registered(),
                ..Default::default()
            },
            batch_active: false,
            batch_done_at_start: 0,
            cover: features::CoverState::default(),
            integrity_job: None,
            instance,
        };
        app.update = update_view::UpdateState::start(app.prefs.update_notice);
        if let Some((_, waker)) = &app.instance
            && let Ok(mut slot) = waker.lock()
        {
            let ctx = cc.egui_ctx.clone();
            *slot = Some(Box::new(move || ctx.request_repaint()));
        }
        let paths = if paths.is_empty() && app.prefs.restore_session {
            app.prefs.recent_files.clone()
        } else {
            paths
        };
        // Folders too: "Check with VT Audio Check" on a folder may be what started the app.
        app.add_paths(paths);
        let en = app.prefs.language == "en";
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(
                vt_audio_check::backend::Backend::discover()
                    .map(|backend| backend.external_warning(en))
                    .map_err(|error| format!("{error:#}")),
            );
        });
        app.backend_check = Some(rx);
        app
    }
    fn open_guide(&self) -> anyhow::Result<()> {
        let local = std::env::current_exe()?
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Không tìm thấy thư mục ứng dụng"))?
            .join("HUONG_DAN.html");
        let path = if local.is_file() {
            local
        } else {
            let dir = storage::data_dir();
            std::fs::create_dir_all(&dir)?;
            let path = dir.join("HUONG_DAN.html");
            std::fs::write(&path, include_str!("../HUONG_DAN.html"))?;
            path
        };
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()?;
        Ok(())
    }
    /// Adds files the user asked for: shows the first one and resumes the queue.
    fn add(&mut self, paths: Vec<PathBuf>) {
        if let Some(index) = self.enqueue(paths) {
            self.select(index);
            self.paused = false;
        }
    }
    /// Puts files in the queue without touching what is on screen or playing. Returns the row
    /// of the first of them.
    fn enqueue(&mut self, paths: Vec<PathBuf>) -> Option<usize> {
        let mut first = None;
        for path in paths {
            if self.entries.len() >= MAX_ENTRIES {
                self.notice =
                    "Giới hạn phiên hiện tại: 1.000 file. Hãy xuất báo cáo rồi mở phiên mới."
                        .into();
                break;
            }
            let path = std::fs::canonicalize(&path).unwrap_or(path);
            // Prefer the live entry; a history-only entry for the path is turned into a live one.
            let existing = self
                .entries
                .iter()
                .position(|e| e.path == path && !e.historical)
                .or_else(|| self.entries.iter().position(|e| e.path == path));
            if let Some(existing) = existing {
                first.get_or_insert(existing);
                if self.entries[existing].done {
                    self.entries[existing].done = false;
                    self.entries[existing].historical = false;
                    self.entries[existing].error = None;
                }
                continue;
            }
            if path.is_file() && !self.entries.iter().any(|e| e.path == path) {
                first.get_or_insert(self.entries.len());
                self.entries.push(Entry {
                    path,
                    stream: None,
                    force: false,
                    historical: false,
                    metadata: None,
                    report: None,
                    verdict: None,
                    preview: None,
                    status: "Đang chờ".into(),
                    progress: None,
                    done: false,
                    error: None,
                    experimental: false,
                });
            }
        }
        if first.is_some() {
            self.remember_recent_files();
        }
        first
    }
    /// The newest 32 files, in list order so that reopening them rebuilds the same list.
    fn remember_recent_files(&mut self) {
        let live = || self.entries.iter().filter(|e| !e.historical);
        let older = live().count().saturating_sub(32);
        self.prefs.recent_files = live().skip(older).map(|e| e.path.clone()).collect();
    }
    /// Takes files off the list (never off the disk). Everything that refers to a row by
    /// number is moved to the row's new number, or dropped together with the row.
    pub(crate) fn remove_entries(&mut self, mut removed: BTreeSet<usize>) {
        removed.retain(|&i| i < self.entries.len());
        if removed.is_empty() {
            return;
        }
        let remap = |index: usize| library::remap_index(index, &removed);
        self.jobs.retain_mut(|job| match remap(job.index) {
            Some(index) => {
                job.index = index;
                true
            }
            None => {
                // The worker notices the flag; its channel closes when `job` is dropped.
                job.cancel.store(true, Ordering::Relaxed);
                false
            }
        });
        self.preview_loads
            .retain_mut(|(index, _)| match remap(*index) {
                Some(new) => {
                    *index = new;
                    true
                }
                None => false,
            });
        if let Some((index, cancel, rx)) = self.integrity_job.take() {
            match remap(index) {
                Some(index) => self.integrity_job = Some((index, cancel, rx)),
                None => cancel.store(true, Ordering::Relaxed),
            }
        }
        for &index in &removed {
            self.cue.file_removed(&self.entries[index].path);
        }
        let done_removed = removed
            .iter()
            .filter(|&&i| self.entries[i].done && !self.entries[i].historical)
            .count();
        self.batch_done_at_start = self.batch_done_at_start.saturating_sub(done_removed);

        let selection_removed = removed.contains(&self.selected);
        let compare_removed = self.compare.is_some_and(|i| removed.contains(&i));
        self.compare = self.compare.and_then(remap);
        if compare_removed {
            self.compare_texture = None;
            self.compare_texture_a = None;
            if self.ab.on_b {
                self.playback = None;
            }
            self.ab.reset();
            if let Some((stop, _)) = self.compare_job.take() {
                stop.store(true, Ordering::Relaxed);
            }
        }

        let mut position = 0;
        self.entries.retain(|_| {
            let keep = !removed.contains(&position);
            position += 1;
            keep
        });
        self.selected =
            library::selection_after_removal(self.selected, &removed, self.entries.len());
        // Detail renders are identified by row number, so they are redone either way.
        self.clear_detail();
        self.detail_stat = None;
        self.remember_recent_files();
        if self.entries.is_empty() {
            self.playback = None;
            self.playhead = None;
            self.compare = None;
            self.ab.reset();
            self.texture = None;
            self.texture_dirty = false;
            self.cover = Default::default();
        } else if selection_removed {
            // Also stops playback of the removed file.
            self.select(self.selected);
        }
    }
    fn settings_window(title: &str) -> egui::Window<'_> {
        egui::Window::new(title)
            .id(egui::Id::unique("settings_window"))
            .default_size([800., 600.])
            .min_width(680.)
            .vscroll(false)
            .resizable(true)
    }
    fn confirm_clear_ui(&mut self, ctx: &egui::Context) {
        if !self.confirm_clear {
            return;
        }
        let en = self.prefs.language == "en";
        let count = self.entries.len();
        let mut clear = false;
        let modal = egui::Modal::new(egui::Id::unique("confirm_clear_list")).show(ctx, |ui| {
            ui.set_max_width(360.);
            ui.heading(if en {
                "Clear the list?"
            } else {
                "Xóa danh sách?"
            });
            ui.label(if en {
                format!("Remove all {count} files from the list. Files on disk are not deleted.")
            } else {
                format!("Gỡ tất cả {count} file khỏi danh sách. File trên ổ đĩa không bị xóa.")
            });
            ui.add_space(10.);
            ui.horizontal(|ui| {
                if ui
                    .button(if en { "Clear list" } else { "Xóa danh sách" })
                    .clicked()
                {
                    clear = true;
                }
                if ui.button(if en { "Cancel" } else { "Hủy" }).clicked() {
                    ui.close();
                }
            });
        });
        if clear {
            self.confirm_clear = false;
            self.remove_entries((0..count).collect());
        } else if modal.should_close() {
            self.confirm_clear = false;
        }
    }
    fn select(&mut self, index: usize) {
        self.selected = index;
        self.channel = 0;
        self.playhead = None;
        self.ab.reset();
        self.compare_texture = None;
        self.compare_texture_a = None;
        if let Some((stop, _)) = self.compare_job.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if !self.entries[index].historical
            && let Some(meta) = &self.entries[index].metadata
            && let Ok(current) = std::fs::metadata(&meta.path)
        {
            let modified = current
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64);
            if current.len() != meta.bytes || modified != meta.modified_unix_ms {
                let entry = &mut self.entries[index];
                entry.done = false;
                entry.preview = None;
                entry.set_report(None);
                entry.status = "Nguồn đã đổi — phân tích lại".into();
            }
        }
        if self.entries[index].done && self.entries[index].preview.is_none() {
            // Reading history.json and decompressing a cache bundle can take hundreds of
            // milliseconds; never do it on the UI thread.
            self.request_preview(index, None);
        }
        self.clear_detail();
        self.playback = None;
        // A free worker slot picks the selected file up in `start()`. With every slot busy,
        // make room by interrupting one job — but a preempted job restarts from scratch, so only
        // one that is cheap to redo: still in the spectrogram pass and below ~70%. Jobs that
        // published their preview report are in the deep pass and are left to finish; the
        // selected file then runs next.
        if self.entries.get(index).is_some_and(|e| !e.done)
            && !self.is_running(index)
            && self.jobs.len() >= self.max_jobs()
        {
            let entries = &self.entries;
            let victim = self
                .jobs
                .iter_mut()
                .filter(|job| !job.preempted)
                .filter(|job| {
                    let running = &entries[job.index];
                    running.report.is_none() && running.progress.unwrap_or(0.) < PREEMPT_BEFORE
                })
                .min_by(|a, b| {
                    let progress = |job: &Job| entries[job.index].progress.unwrap_or(0.);
                    progress(a).total_cmp(&progress(b))
                });
            if let Some(job) = victim {
                job.preempted = true;
                job.cancel.store(true, Ordering::Relaxed);
            } else {
                self.notice =
                    "File đang chọn sẽ được phân tích ngay khi có file đang chạy hoàn tất.".into();
            }
        }
        self.texture_dirty = true;
        self.texture = None;
        self.motion = Default::default();
        self.zoom = [0., 1.];
    }
    /// Loads a cached preview in the background. `key` is the cache key when known (history
    /// entries); otherwise the newest history record for the entry's path/stream is used.
    pub(crate) fn request_preview(&mut self, index: usize, key: Option<String>) {
        if self.preview_loads.iter().any(|(i, _)| *i == index) {
            return;
        }
        let path = self.entries[index].path.clone();
        let stream = self.entries[index]
            .metadata
            .as_ref()
            .map(|m| m.stream_index);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let key = key.or_else(|| {
                storage::history()
                    .into_iter()
                    .find(|h| {
                        h.report.metadata.path == path
                            && Some(h.report.metadata.stream_index) == stream
                    })
                    .map(|h| h.key)
            });
            let _ = tx.send(
                key.and_then(|key| storage::read_cache(&key))
                    .map(|bundle| bundle.preview),
            );
        });
        self.preview_loads.push((index, rx));
    }
    fn preview_loading(&self, index: usize) -> bool {
        self.preview_loads.iter().any(|(i, _)| *i == index)
    }
    fn poll_preview_loads(&mut self) {
        let mut finished = Vec::new();
        self.preview_loads
            .retain(|(index, rx)| match rx.try_recv() {
                Ok(preview) => {
                    finished.push((*index, preview));
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished.push((*index, None));
                    false
                }
            });
        for (index, preview) in finished {
            let entry = &mut self.entries[index];
            // A retry or re-analysis started meanwhile owns the preview now.
            if !entry.done || entry.preview.is_some() {
                continue;
            }
            match preview {
                Some(preview) => {
                    entry.preview = Some(Arc::new(preview));
                    if index == self.selected {
                        self.texture_dirty = true;
                    }
                }
                None if !entry.historical && entry.path.is_file() => {
                    // Cache evicted or never written: queue a re-analysis.
                    entry.done = false;
                }
                None => {}
            }
        }
    }
    fn scan_folder(&mut self, path: PathBuf) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.scans.push(rx);
        self.notice = "Đang tìm file trong thư mục…".into();
        let recursive = self.prefs.recursive;
        std::thread::spawn(move || {
            let files = walkdir::WalkDir::new(path)
                .max_depth(if recursive { usize::MAX } else { 1 })
                .follow_links(false)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|e| e.file_type().is_file())
                .map(|e| e.into_path())
                .filter(|p| is_audio_file(p))
                .take(MAX_ENTRIES)
                .collect();
            let _ = tx.send(files);
        });
    }
    fn is_running(&self, index: usize) -> bool {
        self.jobs.iter().any(|job| job.index == index)
    }
    /// Concurrent analyses. Each one runs two FFmpeg decoders (2 threads each) plus the
    /// spectrogram and meter threads, so "auto" uses about a quarter of the logical CPUs.
    pub(crate) fn max_jobs(&self) -> usize {
        match self.prefs.parallel_jobs {
            0 => std::thread::available_parallelism()
                .map(|n| (n.get() / 4).clamp(1, 4))
                .unwrap_or(1),
            n => n,
        }
    }
    fn start(&mut self) {
        while !self.paused && self.jobs.len() < self.max_jobs() && self.start_one() {}
    }
    /// Starts the selected file if it is waiting, else the first waiting file. Returns whether
    /// a job was started.
    fn start_one(&mut self) -> bool {
        let waiting = |app: &Self, index: usize| {
            app.entries.get(index).is_some_and(|e| !e.done) && !app.is_running(index)
        };
        let next = if waiting(self, self.selected) {
            Some(self.selected)
        } else {
            (0..self.entries.len()).find(|&i| waiting(self, i))
        };
        let Some(index) = next else {
            return false;
        };
        {
            let cancel = Arc::new(AtomicBool::new(false));
            let worker_cancel = cancel.clone();
            let (tx, rx) = crossbeam_channel::bounded(8);
            let path = self.entries[index].path.clone();
            let mut prefs = self.prefs.clone();
            prefs.display.fft_size = self.fft_size;
            prefs.auto_deep = self.auto_deep;
            if self.entries[index].experimental {
                prefs.rules.experimental = true;
                prefs.auto_deep = true;
            }
            let stream = self.entries[index].stream;
            let force = self.entries[index].force;
            let handle = std::thread::spawn(move || {
                worker::run_config(path, prefs, stream, force, worker_cancel, tx)
            });
            self.entries[index].status = "Đọc thông tin file".into();
            // A report from an earlier, interrupted run must not make this run look like it is
            // already in the deep pass (see the preemption rule in `select`).
            self.entries[index].set_report(None);
            self.entries[index].progress = None;
            self.jobs.push(Job {
                index,
                preempted: false,
                cancel,
                rx,
                handle,
            });
        }
        true
    }
    fn poll(&mut self, ctx: &egui::Context) {
        let mut found = Vec::new();
        self.scans.retain(|rx| match rx.try_recv() {
            Ok(files) => {
                found.push(files);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        for files in found {
            self.notice = format!(
                "Tìm thấy {} file (tối đa 1.000 file mỗi lần quét).",
                files.len()
            );
            self.add(files);
        }
        self.poll_preview_loads();
        if let Some(result) = self
            .backend_check
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.backend_check = None;
            match result {
                Ok(Some(warning)) => {
                    self.notice.clone_from(&warning);
                    self.backend_warning = Some(warning);
                }
                Ok(None) => {}
                // Missing/invalid backend: say so up front instead of on the first analysis.
                Err(error) => self.notice = error,
            }
        }
        if let Some(result) = self.export.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.notice = result.unwrap_or_else(|e| format!("Không xuất được: {e}"));
            self.export = None;
        }
        let mut finished_jobs = Vec::new();
        for (position, job) in self.jobs.iter().enumerate() {
            let mut finished = false;
            while let Ok(event) = job.rx.try_recv() {
                let entry = &mut self.entries[job.index];
                match event {
                    Event::Metadata(meta) => entry.metadata = Some(*meta),
                    Event::Status(status, progress) => {
                        entry.status = status;
                        entry.progress = progress;
                    }
                    Event::Preview(preview) => {
                        entry.preview = Some(preview);
                        if job.index == self.selected {
                            self.texture_dirty = true;
                        }
                    }
                    Event::Report(report) => {
                        entry.status = report.deep_status.clone();
                        if entry.error.is_none() {
                            entry.error = report.errors.first().cloned();
                        }
                        entry.set_report(Some(*report));
                    }
                    Event::Error(message) => {
                        entry.status = if job.cancel.load(Ordering::Relaxed) {
                            "Đã dừng".into()
                        } else {
                            "Không hoàn tất".into()
                        };
                        entry.error = Some(message);
                    }
                    Event::Done => {
                        entry.done = true;
                        entry.force = false;
                        entry.progress = None;
                        finished = true;
                    }
                }
            }
            if !finished && job.handle.is_finished() && job.rx.is_empty() {
                self.entries[job.index].error = Some("Luồng xử lý kết thúc ngoài dự kiến".into());
                self.entries[job.index].done = true;
                finished = true;
            }
            if finished {
                finished_jobs.push(position);
            }
        }
        for position in finished_jobs.into_iter().rev() {
            let job = self.jobs.remove(position);
            let _ = job.handle.join();
            if job.preempted {
                let entry = &mut self.entries[job.index];
                entry.done = false;
                entry.error = None;
                entry.status = "Chờ phân tích lại (đã ưu tiên file khác)".into();
                if let Some(report) = &mut entry.report {
                    report.deep_status = entry.status.clone();
                    report.errors.retain(|e| e != "Đã dừng theo yêu cầu");
                }
            }
        }
        // Bound resident preview memory. Metadata/reports are retained for the whole queue.
        let resident: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.preview.is_some())
            .map(|(i, _)| i)
            .collect();
        // Every running job keeps its live preview, plus the selected file, plus a few recent.
        let limit = 4 + self.jobs.len();
        if resident.len() > limit {
            let mut remove = resident.len() - limit;
            for i in resident {
                if remove > 0 && i != self.selected && !self.is_running(i) {
                    self.entries[i].preview = None;
                    remove -= 1;
                }
            }
        }
        self.start();
        self.poll_detail(ctx);
        self.poll_features(ctx);
        self.poll_clipboard(ctx);
        if self.playback.as_ref().is_some_and(|p| p.took_fallback()) {
            self.notice = if self.prefs.language == "en" {
                "The chosen audio device is not available; playing on the default one.".into()
            } else {
                "Không mở được thiết bị phát đã chọn; đang phát bằng thiết bị mặc định.".into()
            };
        }
        if let Some(result) = self
            .playback
            .as_ref()
            .and_then(|p| p.result.try_recv().ok())
        {
            if let Err(error) = result {
                self.notice = format!("Nghe thử: {error}");
            }
            self.playback = None;
        }
        if !self.jobs.is_empty()
            || !self.scans.is_empty()
            || !self.preview_loads.is_empty()
            || self.backend_check.is_some()
            || self.export.is_some()
            || self.clipboard.is_some()
            || self.detail_job.is_some()
            || self.playback.is_some()
            || self.compare_job.is_some()
            || self.watch.is_some()
            || self.ab.align_job.is_some()
            || self.integrity_job.is_some()
            || self.cover.rx_pending()
        {
            // Also keeps `App::logic` (and thus the queue) ticking while the window is hidden.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
    /// GPU texture work; runs only when the UI is actually shown (from `App::ui`).
    fn upload_textures(&mut self, ctx: &egui::Context) {
        if let Some(result) = self
            .compare_job
            .as_ref()
            .and_then(|(_, rx)| rx.try_recv().ok())
        {
            self.compare_job = None;
            match result {
                Ok((a, b, diff)) => {
                    self.ab.diff_texture = diff.map(|pixels| {
                        ctx.load_texture(
                            "compare-diff",
                            egui::ColorImage::from_rgba_premultiplied([a.width, a.height], &pixels),
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    self.compare_texture_a = Some(ctx.load_texture(
                        "compare-a",
                        egui::ColorImage::from_rgba_premultiplied([a.width, a.height], &a.pixels),
                        egui::TextureOptions::LINEAR,
                    ));
                    self.compare_texture = Some(ctx.load_texture(
                        "compare-b",
                        egui::ColorImage::from_rgba_premultiplied([b.width, b.height], &b.pixels),
                        egui::TextureOptions::LINEAR,
                    ));
                    self.notice =
                        "Đã tạo hai phổ và phổ hiệu A − B bằng cùng thang màu/tần số.".into();
                }
                Err(error) => self.notice = format!("So sánh: {error}"),
            }
        }
        if self.texture_dirty && self.tab == 0 {
            if let Some(p) = self.detail_preview.as_ref().or_else(|| {
                self.entries
                    .get(self.selected)
                    .and_then(|e| e.preview.as_ref())
            }) {
                let image =
                    egui::ColorImage::from_rgba_premultiplied([p.width, p.height], &p.pixels);
                if let Some(texture) = self.texture.as_mut() {
                    texture.set(image, egui::TextureOptions::LINEAR);
                } else {
                    self.texture =
                        Some(ctx.load_texture("spectrogram", image, egui::TextureOptions::LINEAR));
                }
            } else {
                self.texture = None;
            }
            self.texture_dirty = false;
        }
    }
    fn retry(&mut self) {
        if self.is_running(self.selected) {
            return;
        }
        if let Some(entry) = self.entries.get_mut(self.selected) {
            entry.done = false;
            entry.force = true;
            entry.historical = false;
            entry.error = None;
            entry.set_report(None);
            entry.status = "Đang chờ".into();
            entry.preview = None;
            self.texture = None;
            self.motion = Default::default();
            self.paused = false;
        }
        if self.entries.get(self.selected).is_some_and(|e| !e.done) {
            self.select(self.selected);
        }
    }
    /// Draws the selected file's spectrum as the export options ask (region, channel, width).
    /// The returned closure may run FFmpeg, so call it off the UI thread.
    fn spectrum_renderer(
        &self,
    ) -> Option<impl FnOnce() -> anyhow::Result<Preview> + Send + 'static> {
        let entry = self.entries.get(self.selected)?;
        let current = entry.report.as_ref()?;
        let source_meta = current.metadata.clone();
        let mut display = self.prefs.display.clone();
        display.fft_size = self.fft_size;
        display.width = self.export_width - 180;
        display.height = if self.export_width > 1920 { 512 } else { 256 };
        let total = entry
            .preview
            .as_ref()
            .map(|p| p.extent)
            .or(current.metadata.duration)
            .unwrap_or(current.preview_seconds);
        let region = if self.export_region {
            (self.zoom[0] as f64 * total, self.zoom[1] as f64 * total)
        } else {
            (0., total)
        };
        let channel = self.channel.checked_sub(1);
        let prefs = self.prefs.clone();
        let historical = entry.historical;
        let preview = entry.preview.clone();
        Some(move || {
            let full = if historical {
                preview
                    .as_ref()
                    .map(|p| p.as_ref().clone())
                    .ok_or_else(|| anyhow::anyhow!("Không có ảnh cache lịch sử"))?
            } else {
                detail::render_cached(
                    &source_meta,
                    region.0,
                    region.1,
                    display,
                    &prefs,
                    &Arc::new(AtomicBool::new(false)),
                )?
            };
            Ok(full.select_channel(channel))
        })
    }

    fn can_copy_spectrum(&self) -> bool {
        self.clipboard.is_none()
            && self
                .entries
                .get(self.selected)
                .is_some_and(|e| e.report.is_some() && e.preview.is_some())
    }

    /// Renders the annotated spectrum on a thread; `poll_clipboard` then copies it.
    fn copy_spectrum(&mut self) {
        if !self.can_copy_spectrum() {
            return;
        }
        let Some(render) = self.spectrum_renderer() else {
            return;
        };
        let Some(report) = self.entries[self.selected].report.clone() else {
            return;
        };
        let english = self.prefs.language == "en";
        let (tx, rx) = std::sync::mpsc::channel();
        self.clipboard = Some(rx);
        std::thread::spawn(move || {
            let result = render()
                .and_then(|p| report::render_png_image(&report, &p, english))
                .map(|image| {
                    let size = [image.width() as usize, image.height() as usize];
                    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw())
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
    }

    fn poll_clipboard(&mut self, ctx: &egui::Context) {
        let Some(result) = self.clipboard.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        self.clipboard = None;
        let en = self.prefs.language == "en";
        self.notice = match result {
            Ok(image) => {
                ctx.copy_image(image);
                if en {
                    "Spectrum image copied".into()
                } else {
                    "Đã chép ảnh phổ".into()
                }
            }
            Err(error) if en => format!("Could not copy the image: {error}"),
            Err(error) => format!("Không chép được ảnh: {error}"),
        };
    }

    fn export(&mut self, kind: &str) {
        if self.export.is_some() {
            return;
        }
        let Some(entry) = self.entries.get(self.selected) else {
            return;
        };
        let Some(current) = entry.report.clone() else {
            self.notice = "Đợi tạo phổ hoàn tất trước khi xuất.".into();
            return;
        };
        let stem = entry.path.file_stem().unwrap_or_default().to_string_lossy();
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{stem}-analysis.{kind}"))
            .add_filter(kind, &[kind])
            .save_file()
        else {
            return;
        };
        let Some(render) = self.spectrum_renderer() else {
            return;
        };
        let (reports, resident): (Vec<Report>, Vec<Option<Arc<Preview>>>) = if kind == "png" {
            (vec![current], Vec::new())
        } else {
            self.entries
                .iter()
                .filter_map(|e| e.report.clone().map(|r| (r, e.preview.clone())))
                .unzip()
        };
        let profile = self.prefs.profile.clone();
        let english = self.prefs.language == "en";
        let kind = kind.to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        self.export = Some(rx);
        std::thread::spawn(move || {
            let path = report::available_path(&path);
            let refs: Vec<_> = reports.iter().collect();
            let result = match kind.as_str() {
                "png" => render().and_then(|p| report::png(&path, &reports[0], &p, english)),
                "html" => {
                    // One self-contained file: spectrograms are embedded as base64 PNG.
                    let mut preview_at = features::preview_source(&reports, resident);
                    let images: Vec<Option<Vec<u8>>> = reports
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            preview_at(i).and_then(|p| report::png_bytes(r, &p, english).ok())
                        })
                        .collect();
                    report::html_with(
                        &path,
                        &refs,
                        &report::HtmlOptions {
                            images: &images,
                            profile: &profile,
                            english,
                        },
                    )
                }
                "pdf" => report::pdf_with(
                    &path,
                    &refs,
                    features::preview_source(&reports, resident),
                    &profile,
                    english,
                ),
                "csv" => report::csv_with(&path, &refs, &profile),
                _ => report::json_with(&path, &refs, &profile),
            };
            let _ = tx.send(
                result
                    .map(|_| {
                        let saved = if english { "Saved" } else { "Đã lưu" };
                        format!("{saved} {}", path.display())
                    })
                    .map_err(|e| format!("{e:#}")),
            );
        });
    }
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let en = self.prefs.language == "en";
        let logo_id = self.logo.id();
        let mut open_file = false;
        let mut open_folder = false;
        let mut open_hist = false;
        let mut open_table = false;
        let mut open_albums = false;
        let mut open_duplicates = false;
        let mut open_settings = false;
        let mut auto_deep = self.auto_deep;
        let mut export_target = None;
        let can_copy = self.can_copy_spectrum();
        let mut trigger_guide = false;
        let mut trigger_about = false;

        ui::render_faceplate(
            ui,
            logo_id,
            en,
            &mut auto_deep,
            || open_file = true,
            || open_folder = true,
            || open_hist = true,
            || open_table = true,
            || open_albums = true,
            || open_duplicates = true,
            || open_settings = true,
            |ui| {
                ui.checkbox(
                    &mut self.export_region,
                    t("Chỉ vùng thời gian đang xem (PNG)", en),
                );
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.export_width, 1920, t("1920 px", en));
                    ui.selectable_value(&mut self.export_width, 3840, t("3840 px", en));
                });
                if ui.button(t("Báo cáo HTML offline", en)).clicked() {
                    export_target = Some("html");
                    ui.close();
                }
                if ui
                    .button(if en {
                        "PDF report (processed files)"
                    } else {
                        "Báo cáo PDF (các file đã có kết quả)"
                    })
                    .clicked()
                {
                    export_target = Some("pdf");
                    ui.close();
                }
                if ui.button(t("Ảnh phổ PNG (file đang xem)", en)).clicked() {
                    export_target = Some("png");
                    ui.close();
                }
                let copy = if en {
                    "Copy spectrum image"
                } else {
                    "Chép ảnh phổ"
                };
                if ui.add_enabled(can_copy, egui::Button::new(copy)).clicked() {
                    export_target = Some("clipboard");
                    ui.close();
                }
                if ui
                    .button(t("Báo cáo JSON (các file đã có kết quả)", en))
                    .clicked()
                {
                    export_target = Some("json");
                    ui.close();
                }
                if ui
                    .button(t("Bảng CSV (các file đã có kết quả)", en))
                    .clicked()
                {
                    export_target = Some("csv");
                    ui.close();
                }
            },
            |ui| {
                if ui
                    .button(if en {
                        "User guide (HTML)"
                    } else {
                        "Hướng dẫn sử dụng (HTML)"
                    })
                    .clicked()
                {
                    trigger_guide = true;
                    ui.close();
                }
                if ui
                    .button(if en {
                        "About / Licenses"
                    } else {
                        "Giới thiệu / Bản quyền"
                    })
                    .clicked()
                {
                    trigger_about = true;
                    ui.close();
                }
            },
        );

        self.auto_deep = auto_deep;
        match export_target {
            Some("clipboard") => self.copy_spectrum(),
            Some(target) => self.export(target),
            None => {}
        }
        if trigger_guide && let Err(error) = self.open_guide() {
            self.notice = error.to_string();
        }
        if trigger_about {
            self.about_open = true;
        }

        if open_file && let Some(files) = audio_file_dialog(en).pick_files() {
            self.add(files);
        }
        if open_folder && let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.scan_folder(folder);
        }
        if open_hist {
            self.histories = storage::history();
            self.history_open = true;
        }
        if open_table {
            self.table_open = true;
        }
        if open_albums {
            self.album.open = true;
        }
        if open_duplicates {
            self.duplicates.open = true;
        }
        if open_settings {
            self.settings = true;
        }
    }
    /// Rows the file list currently shows, after the name search and the filter.
    pub(crate) fn visible_entries(&self) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
                library::matches(
                    self.list_filter,
                    &self.search,
                    &name,
                    entry.has_warnings(),
                    entry.verdict,
                )
            })
            .map(|(index, _)| index)
            .collect()
    }
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let en = self.prefs.language == "en";
        let total = self.entries.len();
        let done = self.entries.iter().filter(|e| e.done).count();

        let mapping = self.visible_entries();
        let items: Vec<_> = mapping
            .iter()
            .map(|&index| {
                let entry = &self.entries[index];
                ui::EntryViewItem {
                    name: entry
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(""),
                    path: &entry.path,
                    status: t(&entry.status, en),
                    done: entry.done,
                    error: entry.error.is_some(),
                    warnings: entry.has_warnings(),
                    selected: index == self.selected,
                    meta: entry.metadata.as_ref(),
                    report: entry.report.as_ref(),
                }
            })
            .collect();
        let reveal_selected = std::mem::take(&mut self.reveal_selected);

        let action = ui::render_tape_vault(
            ui,
            en,
            total,
            done,
            &mut self.search,
            &mut self.list_filter,
            &mut self.paused,
            &items,
            reveal_selected,
        );

        let row = |visual: usize| mapping.get(visual).copied();
        match action {
            Some(ui::VaultAction::Select(visual)) => {
                if let Some(index) = row(visual) {
                    self.select(index);
                }
            }
            Some(ui::VaultAction::Remove(visual)) => {
                if let Some(index) = row(visual) {
                    self.remove_entries(BTreeSet::from([index]));
                }
            }
            Some(ui::VaultAction::Reveal(visual)) => {
                if let Some(index) = row(visual)
                    && let Err(error) = shell::reveal(&self.entries[index].path)
                {
                    self.notice = format!("Explorer: {error}");
                }
            }
            Some(ui::VaultAction::CopyPath(visual)) => {
                if let Some(index) = row(visual) {
                    ui.ctx()
                        .copy_text(shell::display_path(&self.entries[index].path));
                }
            }
            Some(ui::VaultAction::Reanalyze(visual)) => {
                if let Some(index) = row(visual) {
                    self.select(index);
                    self.retry();
                }
            }
            Some(ui::VaultAction::ClearAll) => self.confirm_clear = true,
            None => {}
        }
    }
    fn detail(&mut self, ui: &mut egui::Ui) {
        let en = self.prefs.language == "en";
        if self.entries.is_empty() {
            ui.add_space((ui.available_height() * 0.16).max(24.));
            ui.vertical_centered(|ui| {
                let rect = ui
                    .allocate_exact_size(Vec2::new(120., 120.), egui::Sense::hover())
                    .0;
                ui::paint_recessed_chamber(ui.painter(), rect, 8.0);
                ui.painter().image(
                    self.logo.id(),
                    rect.shrink(8.0),
                    egui::Rect::from_min_max(egui::Pos2::new(0., 0.), egui::Pos2::new(1., 1.)),
                    Color32::WHITE,
                );
                ui.add_space(16.);
                ui.heading(
                    RichText::new(t("Mở một file nhạc để xem phổ", en)).color(ui::GOLD_CHAMPAGNE),
                );
                ui.add_space(6.);
                ui.label(
                    RichText::new(t("Kéo thả WAV, FLAC, MP3, M4A hoặc Ogg vào cửa sổ.", en))
                        .color(ui::TEXT_MUTED),
                );
                ui.add_space(18.);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if en {
                                "Choose audio files"
                            } else {
                                "Chọn file nhạc"
                            })
                            .strong()
                            .color(ui::TEXT_DARK),
                        )
                        .fill(ui::AMBER_WARM)
                        .min_size(Vec2::new(190., 38.)),
                    )
                    .clicked()
                    && let Some(files) = audio_file_dialog(en).pick_files()
                {
                    self.add(files);
                }
                ui.add_space(16.);
                ui.label(
                    RichText::new(t(
                        "Thông tin và phổ xuất hiện trước. Kiểm tra sâu tự chạy sau đó.",
                        en,
                    ))
                    .small()
                    .color(ui::TEXT_MUTED),
                );
                ui.label(
                    RichText::new(t("Toàn bộ phân tích chạy trên máy của bạn.", en))
                        .small()
                        .color(ui::TEXT_MUTED),
                );
            });
            return;
        }
        let index = self.selected;
        let name = self.entries[index]
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let path = self.entries[index].path.to_string_lossy().into_owned();
        let title = egui::Label::new(
            RichText::new(name)
                .size(16.)
                .strong()
                .color(ui::TEXT_PRIMARY),
        )
        .truncate();
        if self.layout == Layout::FullSpectrum {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let leave = if en {
                        "Leave full view (F11)"
                    } else {
                        "Thoát toàn phổ (F11)"
                    };
                    if ui.button(leave).clicked() {
                        self.layout = self.layout_state.update(self.prefs.layout, true, true);
                        ui.ctx().request_repaint();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(title).on_hover_text(path);
                    });
                });
            });
            self.spectrum(ui);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::Label::new(
                RichText::new(
                    self.entries[index]
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy(),
                )
                .size(16.)
                .strong()
                .color(ui::TEXT_PRIMARY),
            ))
            .on_hover_text(path);
            if let Some(meta) = &self.entries[index].metadata {
                ui::render_meta_badges(ui, meta);
            }
        });
        if let Some(meta) = &self.entries[index].metadata {
            if meta.audio_streams > 1 {
                ui.label(
                    RichText::new(if en {
                        format!(
                            "File has {} audio streams; using stream {} (choose in the Tools tab).",
                            meta.audio_streams, meta.stream_index
                        )
                    } else {
                        format!(
                            "File có {} audio stream; đang dùng stream {} (chọn trong tab Công cụ).",
                            meta.audio_streams, meta.stream_index
                        )
                    })
                    .size(11.0)
                    .color(ui::TEXT_MUTED),
                );
            }
        } else {
            ui.label(RichText::new(t("Đang chờ thông tin file…", en)).color(ui::TEXT_MUTED));
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in [
                if en {
                    "Spectrogram Chamber"
                } else {
                    "Phổ quang học"
                },
                if en {
                    "Mastering Rack Metrics"
                } else {
                    "Rack kiểm tra sâu"
                },
                if en {
                    "Tools / Comparison"
                } else {
                    "Công cụ / Đối chiếu"
                },
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.tab, tab, *label);
            }
            ui.add_space(14.);
            let running = self.is_running(index);
            if ui
                .add_enabled(
                    !running,
                    egui::Button::new(
                        RichText::new(if en { "Reanalyze" } else { "Kiểm tra lại" })
                            .color(ui::TEXT_PRIMARY),
                    ),
                )
                .clicked()
            {
                self.retry();
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("main_detail_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| match self.tab {
                0 => self.spectrum(ui),
                1 => self.metrics(ui),
                _ => self.tools_ui(ui),
            });
    }
    fn spectrum(&mut self, ui: &mut egui::Ui) {
        let en = self.prefs.language == "en";
        let Some(preview) = self.entries[self.selected].preview.clone() else {
            ui.add_space(50.);
            ui.label(
                RichText::new(t("Phổ sẽ được vẽ dần khi đọc file.", en)).color(ui::TEXT_MUTED),
            );
            if self.preview_loading(self.selected) {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(if en {
                            "Loading the cached spectrogram…"
                        } else {
                            "Đang nạp phổ từ cache…"
                        })
                        .color(ui::TEXT_MUTED),
                    );
                });
            } else if self.entries[self.selected].done {
                ui.label(RichText::new(t("Phổ cũ có thể đã được giải phóng để giữ giới hạn bộ nhớ. Chọn Tạo lại phổ để xem.",en)).color(ui::AMBER_WARM));
            }
            return;
        };

        let sample_rate = self.entries[self.selected]
            .metadata
            .as_ref()
            .map(|m| m.sample_rate)
            .unwrap_or(44100);

        let mut reset_zoom = false;
        let markers = self.markers();
        let ctx = ui.ctx().clone();
        let playing = self.playback.is_some();
        let playhead = self.motion.playhead(&ctx, self.playhead, playing);
        self.motion.follow(
            &ctx,
            &mut self.zoom,
            playhead,
            preview.extent,
            playing && self.drag_start.is_none(),
        );
        let reveal = self.motion.reveal(
            &ctx,
            (preview.seconds / preview.extent.max(1e-9)) as f32,
            preview.complete,
        );
        let flash = self.motion.flash_now(&ctx);
        let fade_in = self.motion.fade_in(&ctx);
        let deep = self.entries[self.selected]
            .report
            .as_ref()
            .and_then(|r| r.deep.as_ref());
        let mark = self.entries[self.selected]
            .report
            .as_ref()
            .filter(|r| r.deep.is_some())
            .and_then(|r| {
                let verdict = vt_audio_check::assessment::source_verdict(r, en);
                ui::spectrum_view::cut_mark(&verdict, en)
            });
        let can_focus = !self.entries[self.selected].historical
            || ui::spectrum_view::is_linear(&preview.display);
        let mut overlay = ui::ChamberOverlay {
            playhead,
            playing,
            fade: self.motion.fade.as_ref().map(|fade| (fade, fade_in)),
            reveal,
            flash,
            markers: &markers,
            loudness: deep.map_or(&[], |d| d.loudness_series.as_slice()),
            plr_psr: (deep.and_then(|d| d.plr_db), deep.and_then(|d| d.psr_db)),
            below: match self.layout {
                Layout::Flexible => self.deck_height,
                Layout::SideMeters => 0.0,
                Layout::FullSpectrum => self.deck_height,
            },
            minimal: self.layout == Layout::FullSpectrum,
            clicked: None,
            jump: None,
            mark,
            show_mark: self.show_cut_line,
            focus: self.focus_highs,
            can_focus,
        };
        // Layout B keeps a column on the right for the meters and the playback controls.
        let side = self.layout == Layout::SideMeters;
        let column = 210.0;
        let row_height = ui.available_height();
        let top = ui.cursor().min;
        let chamber_width = if side {
            (ui.available_width() - column - 8.0).max(360.0)
        } else {
            ui.available_width()
        };
        let mut chamber_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(
                    top,
                    Vec2::new(chamber_width, row_height),
                ))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        ui::render_optical_chamber(
            &mut chamber_ui,
            en,
            self.texture.as_ref(),
            &preview,
            self.detail_preview.as_ref(),
            &mut self.channel,
            &mut self.prefs.display,
            &mut self.zoom,
            &mut self.drag_start,
            &mut overlay,
            sample_rate,
            || reset_zoom = true,
        );
        let (clicked, jump) = (overlay.clicked, overlay.jump);
        (self.focus_highs, self.show_cut_line) = (overlay.focus, overlay.show_mark);
        if reset_zoom {
            self.zoom = [0.0, 1.0];
        }
        if let Some(time) = clicked {
            // Click to listen from this point.
            self.playhead = Some(time);
            self.play_from(time);
        }
        if let Some(time) = jump {
            self.motion.flash(&ctx, time);
            self.jump_to(time);
        }

        // Live Audio Transport Deck with Stereo Analog VU Meters
        let total = preview.extent;
        let start_time = self.zoom[0] as f64 * total;
        let end_time = self.zoom[1] as f64 * total;
        let is_playing = self.playback.is_some();
        let levels = self
            .playback
            .as_ref()
            .map(|p| p.levels())
            .unwrap_or((0.0, 0.0));

        let chamber = chamber_ui.min_rect();
        let style = match self.layout {
            Layout::Flexible => ui::DeckStyle::Row,
            Layout::SideMeters => ui::DeckStyle::Column,
            Layout::FullSpectrum => ui::DeckStyle::Bar,
        };
        let mut deck_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(if side {
                    egui::Rect::from_min_size(
                        egui::pos2(chamber.right() + 8.0, top.y),
                        Vec2::new(column, row_height),
                    )
                } else {
                    egui::Rect::from_min_size(
                        egui::pos2(top.x, chamber.bottom() + 4.0),
                        Vec2::new(chamber_width, row_height),
                    )
                })
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let mut play_action = false;
        let mut play_10s_action = false;
        let mut stop_action = false;

        ui::render_transport_deck(
            &mut deck_ui,
            en,
            style,
            &mut self.transport_state,
            is_playing,
            levels,
            &mut self.prefs.playback_volume,
            start_time,
            end_time,
            || play_action = true,
            || play_10s_action = true,
            || stop_action = true,
        );

        if play_action {
            self.listen(start_time, end_time);
        }
        if play_10s_action {
            self.listen(start_time, (start_time + 10.0).min(end_time));
        }
        if stop_action {
            self.playback = None;
        }
        let deck = deck_ui.min_rect();
        if !side && (deck.height() + 4.0 - self.deck_height).abs() > 0.5 {
            self.deck_height = deck.height() + 4.0;
            ui.ctx().request_repaint();
        }
        ui.advance_cursor_after_rect(chamber.union(deck));
        if self.layout == Layout::FullSpectrum {
            return;
        }
        ui.add_space(6.0);
        ui::render_live_analyzer(
            ui,
            en,
            &self.live,
            &mut self.live_texture,
            self.prefs.display.colormap,
            is_playing,
        );
        ui.label(
            RichText::new(t(
                "Phím tắt: Space phát/dừng · ←/→ lùi/tiến 5 giây (Shift 1 giây, Ctrl 30 giây) · PageUp/PageDown điểm cảnh báo · Home về đầu vùng · B đổi A/B · F11 toàn phổ",
                en,
            ))
            .small()
            .color(ui::TEXT_MUTED),
        );
    }
    fn metrics(&mut self, ui: &mut egui::Ui) {
        let en = self.prefs.language == "en";
        let Some(report) = self.entries[self.selected].report.as_ref() else {
            ui.label(
                RichText::new(t("Đang tạo phổ. Kiểm tra sâu sẽ tự chạy sau đó.", en))
                    .color(ui::TEXT_MUTED),
            );
            return;
        };
        let can_inspect = report.metadata.path.is_file() && !self.is_running(self.selected);
        if ui.add_enabled(can_inspect, egui::Button::new(if en {
            "Inspect source signs (full file)"
        } else {
            "Dò dấu hiệu nguồn (toàn bài)"
        })).on_hover_text(if en {
            "Enable experimental observations and run deep inspection again. Results do not certify authenticity."
        } else {
            "Bật nhận xét thử nghiệm và kiểm tra sâu lại. Kết quả không chứng nhận Thật/Giả."
        }).clicked() {
            // Only this file: changing global rules would silently alter every later analysis
            // and invalidate all existing cache keys.
            self.entries[self.selected].experimental = true;
            self.retry();
            return;
        }
        ui.add_space(8.0);
        let mut jump_target = None;
        ui::render_rack_metrics(ui, en, report, |start, end| {
            jump_target = Some((start, end));
        });
        let mut run_integrity = false;
        let integrity_running = self.integrity_job.is_some();
        ui::render_rack_extras(
            ui,
            en,
            report,
            &mut self.prefs.profile,
            self.cover.texture.as_ref(),
            integrity_running,
            || run_integrity = true,
        );
        if let Some((start, end)) = jump_target {
            let extent = self.entries[self.selected]
                .preview
                .as_ref()
                .map(|p| p.extent)
                .or(report.metadata.duration)
                .unwrap_or(100.0)
                .max(0.1);
            self.zoom = [
                ((start - 0.5).max(0.0) / extent) as f32,
                ((end + 0.5).min(extent) / extent) as f32,
            ];
            self.playhead = Some(start);
            self.motion.flash(ui.ctx(), start);
            self.tab = 0;
        }
        if run_integrity {
            self.run_integrity();
        }
    }
}

impl eframe::App for App {
    /// Runs before every `ui` pass *and* while the window is minimized/occluded (when a repaint
    /// was requested), so the analysis queue keeps advancing and worker channels keep draining
    /// even when no UI is drawn. `ui` itself is not called for hidden windows.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let en = self.prefs.language == "en";
        let ctx = ui.ctx().clone();
        ctx.set_zoom_factor(self.prefs.ui_scale);
        ui::motion::set_reduced(&ctx, self.prefs.reduce_motion);
        self.upload_textures(&ctx);
        self.handle_keys(&ctx);
        self.update_live(&ctx);
        self.ensure_cover();
        let dropped: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        self.add_paths(dropped);
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::O))
            && let Some(files) = audio_file_dialog(en).pick_files()
        {
            self.add(files);
        }
        let toggle_full = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11));
        self.layout =
            self.layout_state
                .update(self.prefs.layout, toggle_full, !self.entries.is_empty());
        let full = self.layout == Layout::FullSpectrum;
        if full {
            self.tab = 0;
        }
        if !full {
            egui::Panel::top("toolbar")
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(ui::FACEPLATE_BG)
                        .inner_margin(egui::Margin::symmetric(14, 8)),
                )
                .show(ui, |ui| self.toolbar(ui));
        }

        let mut stop_active = false;
        let mut stop_playback = false;

        // Show the selected file's job when it is running, else the first one; mention others.
        let shown = self
            .jobs
            .iter()
            .find(|job| job.index == self.selected)
            .or(self.jobs.first());
        let active_text = shown.map(|job| {
            let entry = &self.entries[job.index];
            let status = t(&entry.status, en);
            let text = match self.jobs.len() {
                1 => status.to_string(),
                n if en => format!("{status} (+{} more running)", n - 1),
                n => format!("{status} (+{} file khác đang chạy)", n - 1),
            };
            (text, entry.progress)
        });
        let active_info = active_text
            .as_ref()
            .map(|(text, progress)| (text.as_str(), *progress));

        let err_text = self
            .entries
            .get(self.selected)
            .and_then(|e| e.error.as_deref());

        egui::Panel::bottom("status")
            .resizable(false)
            .min_size(36.)
            .frame(
                egui::Frame::new()
                    .fill(ui::FACEPLATE_BG)
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ui, |ui| {
                ui::render_status_annunciator(
                    ui,
                    en,
                    active_info,
                    self.detail_job.is_some(),
                    self.playback.is_some(),
                    self.export.is_some(),
                    &self.notice,
                    err_text,
                    || stop_active = true,
                    || stop_playback = true,
                );
            });

        if stop_active {
            for job in &self.jobs {
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
        if stop_playback {
            self.playback = None;
        }

        if !full {
            egui::Panel::left("library")
                .resizable(true)
                .default_size(260.)
                .min_size(210.)
                .frame(egui::Frame::new().fill(ui::CARD_BG).inner_margin(12))
                .show(ui, |ui| self.sidebar(ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui::CHASSIS_BG).inner_margin(10))
            .show(ui, |ui| self.detail(ui));
        self.confirm_clear_ui(&ctx);
        Self::settings_window(t("Cấu hình phân tích", en))
            .open(&mut self.settings)
            .show(&ctx, |ui| {
                Self::preferences_ui(
                    ui,
                    &mut self.prefs,
                    &mut self.auto_deep,
                    &mut self.fft_size,
                    &mut self.settings_ext,
                );
            });
        if !self.settings {
            // Read the outputs again next time: devices come and go.
            self.settings_ext.devices = Default::default();
        }
        if std::mem::take(&mut self.settings_ext.close) {
            self.settings = false;
        }
        egui::Window::new(if en {
            "About VT Audio Check"
        } else {
            "Giới thiệu VT Audio Check"
        })
        .open(&mut self.about_open)
        .default_width(520.)
        .resizable(false)
        .show(&ctx, |ui| {
            ui.horizontal(|ui| {
                let crest_rect = ui
                    .allocate_exact_size(Vec2::new(72.0, 72.0), egui::Sense::hover())
                    .0;
                ui::paint_recessed_chamber(ui.painter(), crest_rect, 6.0);
                ui.painter().image(
                    self.logo.id(),
                    crest_rect.shrink(4.0),
                    egui::Rect::from_min_max(egui::Pos2::new(0., 0.), egui::Pos2::new(1., 1.)),
                    Color32::WHITE,
                );
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("VT AUDIO CHECK")
                            .size(17.0)
                            .strong()
                            .color(ui::GOLD_CHAMPAGNE),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            if en { "Version" } else { "Phiên bản" },
                            env!("CARGO_PKG_VERSION")
                        ))
                            .size(11.5)
                            .color(ui::AMBER_WARM),
                    );
                    if let Some(warning) = &self.backend_warning {
                        ui.label(
                            RichText::new(format!("! {warning}"))
                                .size(11.0)
                                .color(ui::AMBER_WARM),
                        );
                    }
                    ui.label(
                        RichText::new("Vong Tình Tán Nhân // VPP Đặng Ngoan")
                            .size(11.0)
                            .color(ui::TEXT_MUTED),
                    );
                    ui.hyperlink_to("vppdangngoan.shop", "http://vppdangngoan.shop");
                });
            });
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(
                RichText::new(if en {
                    "Professional offline audio quality inspector and precision spectrum analyzer."
                } else {
                    "Phần mềm phân tích chất lượng âm thanh chuyên sâu ngoại tuyến."
                })
                .size(11.0)
                .color(ui::TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(if en {
                    "Application licensed under MIT. FFmpeg and bundled libraries retain their respective licenses."
                } else {
                    "Mã nguồn ứng dụng theo giấy phép MIT. FFmpeg và các thư viện đi kèm có giấy phép riêng; xem LICENSE và THIRD_PARTY_NOTICES.md."
                })
                .size(10.5)
                .color(ui::TEXT_MUTED),
            );
        });
        self.history_ui(&ctx);
        self.table_ui(&ctx);
        self.album_ui(&ctx);
        self.update_ui(&ctx);
        self.duplicates_ui(&ctx);
        self.apply_settings_actions();
        self.prefs.display.fft_size = self.fft_size;
        self.prefs.auto_deep = self.auto_deep;
        self.prefs.sanitize();
        vt_audio_check::profiles::set_custom(&self.prefs.custom_profiles);
        if let Some(playback) = &self.playback {
            playback.set_volume(self.prefs.playback_volume);
        }
        if self.prefs != self.saved_prefs
            && self.last_settings_save.elapsed() >= Duration::from_millis(500)
        {
            match storage::save_settings(&self.prefs) {
                Ok(()) => self.saved_prefs = self.prefs.clone(),
                Err(e) => self.notice = format!("Không lưu được cấu hình: {e}"),
            };
            self.last_settings_save = std::time::Instant::now();
        }
        if self.prefs != self.saved_prefs {
            ctx.request_repaint_after(
                Duration::from_millis(500).saturating_sub(self.last_settings_save.elapsed()),
            );
        }
        self.ensure_detail(&ctx);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if self.prefs != self.saved_prefs {
            let _ = storage::save_settings(&self.prefs);
        }
        self.playback = None;
        self.clear_detail();
        self.cue.stop();
        if let Some((stop, _)) = self.compare_job.take() {
            stop.store(true, Ordering::Relaxed);
        }
        // Signal every job first so they wind down in parallel, then wait for each.
        for job in &self.jobs {
            job.cancel.store(true, Ordering::Relaxed);
        }
        for job in self.jobs.drain(..) {
            drop(job.rx);
            let _ = job.handle.join();
        }
    }
}

fn main() -> eframe::Result {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    // Files opened from the Explorer context menu go to the window that is already running.
    let instance = match shell::acquire(&paths) {
        shell::Instance::Forwarded => return Ok(()),
        shell::Instance::Primary { rx, waker } => Some((rx, waker)),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon({
                let image = image::load_from_memory(LOGO)
                    .expect("embedded icon")
                    .to_rgba8();
                egui::IconData {
                    width: image.width(),
                    height: image.height(),
                    rgba: image.into_raw(),
                }
            })
            .with_inner_size([1280., 760.])
            .with_maximized(true)
            .with_min_inner_size([900., 600.])
            .with_clamp_size_to_monitor_size(true)
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "VT Audio Check",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, paths, instance)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A headless app listing `count` small files `0.wav`, `1.wav`, …
    pub(crate) fn app_with(count: usize) -> (App, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<_> = (0..count)
            .map(|i| {
                let path = dir.path().join(format!("{i}.wav"));
                std::fs::write(&path, b"x").unwrap();
                path
            })
            .collect();
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, Vec::new(), None);
        app.entries.clear();
        app.add(paths);
        (app, dir)
    }
    /// A window sized from its own content must settle, not grow a little on every frame.
    #[test]
    fn menu_windows_keep_their_height() {
        use crate::features::SettingsTab as Tab;
        let (mut app, _dir) = app_with(30);
        let settings = [
            Tab::Analysis,
            Tab::Display,
            Tab::Thresholds,
            Tab::Interface,
            Tab::Storage,
            Tab::Automation,
        ];
        for which in 0..4 + settings.len() {
            for screen in [Vec2::new(1400.0, 860.0), Vec2::new(1000.0, 600.0)] {
                let ctx = egui::Context::default();
                ui::apply_audiophile_style(&ctx);
                app.history_open = which == 0;
                app.table_open = which == 1;
                app.album.open = which == 2;
                app.duplicates.open = which == 3;
                if which >= 4 {
                    app.settings_ext.tab = settings[which - 4];
                }
                let mut sizes = Vec::new();
                for _ in 0..40 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)),
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| {
                        let ctx = ui.ctx().clone();
                        app.history_ui(&ctx);
                        app.table_ui(&ctx);
                        app.album_ui(&ctx);
                        app.duplicates_ui(&ctx);
                        if which >= 4 {
                            App::settings_window("settings").show(&ctx, |ui| {
                                App::preferences_ui(
                                    ui,
                                    &mut app.prefs,
                                    &mut app.auto_deep,
                                    &mut app.fft_size,
                                    &mut app.settings_ext,
                                )
                            });
                        }
                    });
                    output.textures_delta.clear();
                    let mut heights: Vec<f32> = ctx.memory(|m| {
                        m.areas()
                            .visible_layer_ids()
                            .iter()
                            .filter_map(|layer| m.area_rect(layer.id))
                            .map(|rect| rect.height())
                            .collect()
                    });
                    heights.sort_by(f32::total_cmp);
                    sizes.push(heights);
                }
                assert_eq!(sizes[5], sizes[39], "window {which} on {screen:?}");
            }
        }
    }
    #[test]
    fn copying_the_spectrum_puts_an_annotated_image_on_the_clipboard() {
        let (mut app, _dir) = app_with(1);
        assert!(!app.can_copy_spectrum(), "nothing analysed yet");

        let mut spectrum = vt_audio_check::dsp::Spectrogram::new(44100, 1, 2048, Some(1.));
        spectrum.push(&vec![0.1; 44100]);
        spectrum.finish();
        let preview = spectrum.snapshot();
        let size = [preview.width + 180, preview.height + 216];
        let meta = vt_audio_check::model::Metadata {
            path: app.entries[0].path.clone(),
            sample_rate: 44100,
            channels: 1,
            duration: Some(1.),
            ..Default::default()
        };
        app.entries[0].set_report(Some(Report::new(meta, 2048, String::new())));
        app.entries[0].preview = Some(Arc::new(preview));
        // A history entry draws from its stored spectrum, so no FFmpeg run is needed.
        app.entries[0].historical = true;
        assert!(app.can_copy_spectrum());

        app.copy_spectrum();
        let ctx = egui::Context::default();
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            let mut output = ctx.run_ui(Default::default(), |ui| app.poll_clipboard(ui.ctx()));
            output.textures_delta.clear();
            let copied = output
                .platform_output
                .commands
                .iter()
                .find_map(|c| match c {
                    egui::OutputCommand::CopyImage(image) => Some(image.size),
                    _ => None,
                });
            if let Some(copied) = copied {
                assert_eq!(copied, size);
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{}", app.notice);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn name(app: &App, index: usize) -> String {
        let file = app.entries[index].path.file_name().unwrap();
        file.to_string_lossy().into_owned()
    }
    fn idle_job(index: usize) -> (Job, Cancel) {
        let cancel: Cancel = Arc::new(AtomicBool::new(false));
        let (_, rx) = crossbeam_channel::bounded(1);
        let job = Job {
            index,
            preempted: false,
            cancel: cancel.clone(),
            rx,
            handle: std::thread::spawn(|| {}),
        };
        (job, cancel)
    }

    fn press(app: &mut App, key: egui::Key) {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let input = egui::RawInput {
            events: vec![event],
            ..Default::default()
        };
        let mut output = egui::Context::default().run_ui(input, |ui| app.handle_keys(ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn a_folder_given_at_startup_is_scanned() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("song.wav"), b"x").unwrap();
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, vec![dir.path().to_path_buf()], None);
        let ctx = egui::Context::default();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !app.entries.iter().any(|e| e.path.ends_with("song.wav")) {
            assert!(std::time::Instant::now() < deadline, "folder ignored");
            app.paused = true;
            app.poll(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn reopening_recent_files_keeps_their_order() {
        let (app, _dir) = app_with(3);
        let remembered: Vec<_> = app
            .prefs
            .recent_files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(remembered, ["0.wav", "1.wav", "2.wav"]);
    }

    #[test]
    fn only_the_newest_recent_files_are_remembered() {
        let (app, _dir) = app_with(40);
        assert_eq!(app.prefs.recent_files.len(), 32);
        assert_eq!(app.prefs.recent_files[0], app.entries[8].path);
        assert_eq!(app.prefs.recent_files[31], app.entries[39].path);
    }

    #[test]
    fn arrows_and_delete_work_on_every_tab_and_skip_filtered_files() {
        let (mut app, _dir) = app_with(3);
        app.select(0);
        app.tab = 1;
        press(&mut app, egui::Key::ArrowDown);
        assert_eq!(name(&app, app.selected), "1.wav");
        app.search = "2.wav".into();
        press(&mut app, egui::Key::ArrowDown);
        assert_eq!(name(&app, app.selected), "2.wav");
        press(&mut app, egui::Key::Delete);
        assert_eq!(app.entries.len(), 2);
        // The selection is now hidden by the search: Delete must not remove an unseen file.
        press(&mut app, egui::Key::Delete);
        assert_eq!(app.entries.len(), 2);
    }

    #[test]
    fn removing_a_file_keeps_everything_pointing_at_the_same_files() {
        let (mut app, _dir) = app_with(5);
        app.select(2);
        let (job1, cancelled) = idle_job(1);
        let (job3, kept) = idle_job(3);
        app.jobs = vec![job1, job3];
        app.compare = Some(4);
        let integrity: Cancel = Arc::new(AtomicBool::new(false));
        let (_tx, rx) = std::sync::mpsc::channel();
        app.integrity_job = Some((1, integrity.clone(), rx));

        app.remove_entries(BTreeSet::from([1]));

        assert_eq!(app.entries.len(), 4);
        assert_eq!(name(&app, app.selected), "2.wav");
        assert_eq!(name(&app, app.compare.unwrap()), "4.wav");
        assert_eq!(app.jobs.len(), 1);
        assert_eq!(name(&app, app.jobs[0].index), "3.wav");
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(!kept.load(Ordering::Relaxed));
        assert!(app.integrity_job.is_none());
        assert!(integrity.load(Ordering::Relaxed));
        assert_eq!(app.prefs.recent_files.len(), 4);
    }

    #[test]
    fn removing_the_selected_and_compared_file_selects_the_next_one() {
        let (mut app, _dir) = app_with(3);
        app.select(1);
        app.compare = Some(1);
        app.remove_entries(BTreeSet::from([1]));
        assert_eq!(name(&app, app.selected), "2.wav");
        assert!(app.compare.is_none());
    }

    #[test]
    fn clearing_the_whole_list_leaves_a_usable_empty_app() {
        let (mut app, _dir) = app_with(3);
        let (job, cancelled) = idle_job(0);
        app.jobs = vec![job];
        app.compare = Some(2);
        app.remove_entries((0..3).collect());
        assert!(app.entries.is_empty() && app.jobs.is_empty());
        assert_eq!(app.selected, 0);
        assert!(app.compare.is_none() && cancelled.load(Ordering::Relaxed));
        assert!(app.prefs.recent_files.is_empty());
        // The next file added starts from a clean state.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new.wav");
        std::fs::write(&path, b"x").unwrap();
        app.add(vec![path]);
        assert_eq!(name(&app, app.selected), "new.wav");
    }
}
