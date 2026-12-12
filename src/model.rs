use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StreamInfo {
    pub index: u32,
    pub codec: String,
    pub channels: usize,
    pub title: String,
}

/// Descriptive tags and ReplayGain values read from the container (all optional).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub encoder: String,
    /// Every encoder / software tag found (format and stream level), de-duplicated.
    #[serde(default)]
    pub provenance: Vec<String>,
    pub track_gain_db: Option<f64>,
    pub track_peak: Option<f64>,
    pub album_gain_db: Option<f64>,
    #[serde(default)]
    pub track: Option<u32>,
    #[serde(default)]
    pub disc: Option<u32>,
    /// An attached picture stream exists (cover art).
    pub has_cover: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Metadata {
    pub path: PathBuf,
    pub bytes: u64,
    #[serde(default)]
    pub modified_unix_ms: Option<u64>,
    pub codec: String,
    pub container: String,
    pub duration: Option<f64>,
    pub sample_rate: u32,
    pub channels: usize,
    pub bit_rate: Option<u64>,
    pub bit_depth: Option<u32>,
    pub stream_index: u32,
    pub audio_streams: usize,
    #[serde(default)]
    pub channel_layout: String,
    #[serde(default)]
    pub streams: Vec<StreamInfo>,
    #[serde(default)]
    pub tags: Tags,
    /// Stream `start_time` in seconds (MP3/AAC encoder delay shows up here).
    #[serde(default)]
    pub start_time: Option<f64>,
    /// Declared encoder delay in samples (`initial_padding`).
    #[serde(default)]
    pub initial_padding: Option<u64>,
}

/// One point of the loudness-over-time curve (100 ms EBU R128 frames, decimated for storage).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LoudnessPoint {
    pub t: f32,
    pub momentary: f32,
    pub short_term: f32,
    pub true_peak: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrityStatus {
    Pass,
    Fail,
    /// Nothing to compare against (no embedded checksum for this format).
    NotApplicable,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IntegrityResult {
    pub method: String,
    pub status: IntegrityStatus,
    pub detail: String,
    #[serde(default)]
    pub embedded_md5: Option<String>,
    #[serde(default)]
    pub decoded_md5: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ChannelMetrics {
    pub sample_peak_dbfs: Option<f64>,
    pub rms_dbfs: Option<f64>,
    pub dc_offset: f64,
    pub near_full_scale_samples: u64,
    pub longest_near_full_scale_run: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    pub code: String,
    pub message: String,
    pub start: Option<f64>,
    pub end: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SourceObservations {
    pub bandwidth_hz: Option<f64>,
    pub active_samples: u64,
    pub grid16_fraction: Option<f64>,
    /// Frequency of the steepest spectral edge (a brick-wall low-pass), if any.
    #[serde(default)]
    pub cliff_hz: Option<f64>,
    /// Level drop across that edge, in dB.
    #[serde(default)]
    pub cliff_drop_db: Option<f64>,
    /// Bits actually used by the samples (24 minus the common trailing zero bits).
    #[serde(default)]
    pub effective_bits: Option<u32>,
    /// Share of the non-silent time in which 16–20 kHz drops far below its own usual level.
    /// Recorded for calibration only; no verdict uses it.
    #[serde(default)]
    pub hf_hole_fraction: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DeepResult {
    pub measured_seconds: f64,
    pub channels: Vec<ChannelMetrics>,
    pub integrated_lufs: Option<f64>,
    pub loudness_range_lu: Option<f64>,
    pub true_peak_dbtp: Option<f64>,
    pub findings: Vec<Finding>,
    pub decoder_log: String,
    #[serde(default)]
    pub correlation: Option<f64>,
    #[serde(default)]
    pub identical_channels: bool,
    #[serde(default)]
    pub source_observations: Option<SourceObservations>,
    #[serde(default)]
    pub loudness_series: Vec<LoudnessPoint>,
    /// True peak minus integrated loudness (peak-to-loudness ratio).
    #[serde(default)]
    pub plr_db: Option<f64>,
    /// True peak minus the highest short-term loudness (peak-to-short-term ratio).
    #[serde(default)]
    pub psr_db: Option<f64>,
    #[serde(default)]
    pub max_short_term_lufs: Option<f64>,
    #[serde(default)]
    pub max_momentary_lufs: Option<f64>,
    /// L/R correlation per band: < 250 Hz, 250 Hz–2 kHz, 2–8 kHz, > 8 kHz (stereo only).
    #[serde(default)]
    pub band_correlation: Vec<Option<f64>>,
    /// Highest active frequency (Hz) over time, ≤ 256 points; 0 = silent/unknown.
    #[serde(default)]
    pub bandwidth_timeline: Vec<f32>,
    #[serde(default)]
    pub leading_silence_seconds: Option<f64>,
    #[serde(default)]
    pub trailing_silence_seconds: Option<f64>,
    /// DR dynamic-range score; absent for silent or very short audio.
    #[serde(default)]
    pub dr: Option<crate::dr::DrResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub schema_version: u32,
    pub analyzed_at_unix_seconds: u64,
    pub app_version: String,
    pub backend_version: String,
    pub algorithm_version: String,
    pub metadata: Metadata,
    pub preview_complete: bool,
    pub preview_seconds: f64,
    pub deep_status: String,
    pub fft_size: usize,
    pub hop_size: usize,
    pub window: String,
    pub display_db_min: f32,
    pub rules: serde_json::Value,
    pub deep: Option<DeepResult>,
    pub errors: Vec<String>,
    #[serde(default)]
    pub integrity: Option<IntegrityResult>,
}

impl Report {
    pub fn new(metadata: Metadata, fft_size: usize, backend_version: String) -> Self {
        Self {
            schema_version: 3,
            analyzed_at_unix_seconds: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            backend_version,
            algorithm_version: crate::config::ANALYSIS_REVISION.into(),
            metadata,
            preview_complete: false,
            preview_seconds: 0.0,
            deep_status: "Chưa kiểm tra sâu".into(),
            fft_size,
            hop_size: fft_size / 4,
            window: "Periodic Hann; one-sided peak amplitude / window sum".into(),
            display_db_min: -100.0,
            rules: serde_json::json!({
                "version": 1, "silence_dbfs": -60.0, "silence_min_seconds": 2.0,
                "silence_window_seconds": 0.05, "near_full_scale_dbfs": -0.1,
                "channel_imbalance_db": 6.0, "channel_imbalance_seconds": 5.0,
                "dc_offset_threshold": 0.01,
                "near_silent_channel_rms_dbfs": -60.0
            }),
            deep: None,
            errors: Vec::new(),
            integrity: None,
        }
    }
}

pub fn db(amplitude: f64) -> Option<f64> {
    let value = 20.0 * amplitude.log10();
    value.is_finite().then_some(value)
}

pub fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    format!("{:02}:{:05.2}", (seconds / 60.0) as u64, seconds % 60.0)
}
