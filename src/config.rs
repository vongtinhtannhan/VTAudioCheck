use serde::{Deserialize, Serialize};
pub const ANALYSIS_REVISION: &str = "stft-v6-realfft-power / stats-v3-series / observations-v4-always / bandwidth-v1 / dr-v2 / tags-v2 / hf-holes-v1";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub silence_db: f64,
    pub silence_seconds: f64,
    pub imbalance_db: f64,
    pub imbalance_seconds: f64,
    pub near_peak_db: f64,
    pub dc_offset: f64,
    pub experimental: bool,
    pub click_residual: f64,
    /// True-peak level (dBTP) above which a time region is reported.
    pub true_peak_db: f64,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            silence_db: -60.,
            silence_seconds: 2.,
            imbalance_db: 6.,
            imbalance_seconds: 5.,
            near_peak_db: -0.1,
            dc_offset: 0.01,
            experimental: false,
            click_residual: 0.3,
            true_peak_db: -1.,
        }
    }
}
/// Perceptual frequency axis. `None` keeps the linear / logarithmic choice of `Display::logarithmic`.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum FreqWarp {
    #[default]
    None,
    Mel,
    Bark,
}
impl FreqWarp {
    pub const ALL: [FreqWarp; 3] = [FreqWarp::None, FreqWarp::Mel, FreqWarp::Bark];
    pub fn label(self) -> &'static str {
        match self {
            FreqWarp::None => "Hz",
            FreqWarp::Mel => "Mel",
            FreqWarp::Bark => "Bark",
        }
    }
    /// Value on the warped axis for a frequency in Hz.
    fn forward(self, hz: f32) -> f32 {
        match self {
            FreqWarp::None => hz,
            FreqWarp::Mel => 2595. * (1. + hz / 700.).log10(),
            FreqWarp::Bark => 13. * (0.00076 * hz).atan() + 3.5 * (hz / 7500.).powi(2).atan(),
        }
    }
    fn inverse(self, value: f32, max_hz: f32) -> f32 {
        match self {
            FreqWarp::None => value,
            FreqWarp::Mel => 700. * (10f32.powf(value / 2595.) - 1.),
            FreqWarp::Bark => {
                // No closed form: the Bark scale is monotonic, so bisect.
                let (mut lo, mut hi) = (0f32, max_hz.max(1.));
                for _ in 0..40 {
                    let mid = 0.5 * (lo + hi);
                    if self.forward(mid) < value {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                0.5 * (lo + hi)
            }
        }
    }
}

/// Arrangement of the main window.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Layout {
    /// The spectrogram grows with the window.
    #[default]
    Flexible,
    /// Meters and playback controls in a column on the right.
    SideMeters,
    /// Only the spectrogram and a playback bar (also F11).
    FullSpectrum,
}

/// Colour map used to paint spectrograms.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ColorMap {
    #[default]
    Classic,
    Inferno,
    Viridis,
    /// Designed for the most common colour-vision deficiencies.
    Cividis,
    Gray,
}
impl ColorMap {
    pub const ALL: [ColorMap; 5] = [
        ColorMap::Classic,
        ColorMap::Inferno,
        ColorMap::Viridis,
        ColorMap::Cividis,
        ColorMap::Gray,
    ];
    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (ColorMap::Classic, false) => "Mặc định",
            (ColorMap::Classic, true) => "Default",
            (ColorMap::Inferno, _) => "Inferno",
            (ColorMap::Viridis, _) => "Viridis",
            (ColorMap::Cividis, false) => "Cividis (mù màu)",
            (ColorMap::Cividis, true) => "Cividis (colour-blind safe)",
            (ColorMap::Gray, false) => "Thang xám",
            (ColorMap::Gray, true) => "Grayscale",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Display {
    pub logarithmic: bool,
    pub db_min: f32,
    pub db_max: f32,
    pub fft_size: usize,
    pub width: usize,
    pub height: usize,
    pub max_hz: Option<f32>,
    pub warp: FreqWarp,
    pub colormap: ColorMap,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            logarithmic: false,
            db_min: -100.,
            db_max: 0.,
            fft_size: 4096,
            width: 1280,
            height: 256,
            max_hz: None,
            warp: FreqWarp::None,
            colormap: ColorMap::Classic,
        }
    }
}
impl Display {
    /// Everything except the dB colour range, normalised. Two displays with the same layout
    /// share levels/FFT results and differ only in how stored levels are painted, so this is
    /// what analysis caches and detail renders are keyed on.
    pub fn without_colors(&self) -> Self {
        let defaults = Self::default();
        Self {
            db_min: defaults.db_min,
            db_max: defaults.db_max,
            colormap: defaults.colormap,
            ..self.clone()
        }
    }
    pub fn hz_at(&self, fraction_from_bottom: f32, rate: u32) -> f32 {
        let nyquist = self
            .max_hz
            .filter(|f| f.is_finite() && *f > 20.)
            .unwrap_or(rate as f32 / 2.)
            .min(rate as f32 / 2.);
        if self.warp != FreqWarp::None {
            let top = self.warp.forward(nyquist);
            self.warp.inverse(fraction_from_bottom * top, nyquist)
        } else if self.logarithmic {
            let low = 20f32.min(nyquist);
            low * (nyquist / low).powf(fraction_from_bottom)
        } else {
            nyquist * fraction_from_bottom
        }
    }
    pub fn fraction_at(&self, hz: f32, rate: u32) -> f32 {
        let nyquist = self
            .max_hz
            .filter(|f| f.is_finite() && *f > 20.)
            .unwrap_or(rate as f32 / 2.)
            .min(rate as f32 / 2.);
        if self.warp != FreqWarp::None {
            self.warp.forward(hz.clamp(0., nyquist)) / self.warp.forward(nyquist)
        } else if self.logarithmic {
            let low = 20f32.min(nyquist);
            (hz.max(low) / low).ln() / (nyquist / low).ln()
        } else {
            hz / nyquist
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Look for a newer version at startup. On unless the user switches it off.
    /// (Not the old `check_updates`: that was saved as off by builds that never showed it.)
    pub update_notice: bool,
    /// Switch interface animation off (sliding, fading, pulsing).
    pub reduce_motion: bool,
    /// How the main window is arranged around the spectrogram.
    pub layout: Layout,
    /// Audio output used for previews; `None` follows the system default.
    pub output_device: Option<String>,
    pub auto_deep: bool,
    pub recursive: bool,
    pub rules: Rules,
    pub display: Display,
    pub cache_mb: u64,
    pub strong_hash: bool,
    pub language: String,
    pub playback_volume: f32,
    pub ui_scale: f32,
    pub restore_session: bool,
    pub recent_files: Vec<std::path::PathBuf>,
    /// Files analysed at the same time; 0 = automatic (about a quarter of the logical CPUs).
    pub parallel_jobs: usize,
    /// Target profile id used for pass/fail verdicts (see `profiles`).
    pub profile: String,
    /// Show a Windows notification when a batch of files has finished.
    pub notify_when_done: bool,
    /// Folder watched by the GUI while watching is switched on.
    pub watch_folder: Option<std::path::PathBuf>,
    /// Delivery profiles the user created, selectable like the built-in ones.
    pub custom_profiles: Vec<crate::profiles::CustomProfile>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            update_notice: true,
            reduce_motion: false,
            layout: Layout::default(),
            output_device: None,
            auto_deep: true,
            recursive: true,
            rules: Rules::default(),
            display: Display::default(),
            cache_mb: 512,
            strong_hash: false,
            language: "vi".into(),
            playback_volume: 0.5,
            ui_scale: 1.,
            restore_session: false,
            recent_files: Vec::new(),
            parallel_jobs: 0,
            profile: "streaming".into(),
            notify_when_done: true,
            watch_folder: None,
            custom_profiles: Vec::new(),
        }
    }
}
impl Settings {
    pub fn sanitize(&mut self) {
        let d = &mut self.display;
        if ![2048, 4096, 8192].contains(&d.fft_size) {
            d.fft_size = 4096;
        }
        d.width = d.width.clamp(256, 4096);
        d.height = d.height.clamp(128, 1024);
        if !d.db_min.is_finite() {
            d.db_min = -100.;
        }
        if !d.db_max.is_finite() {
            d.db_max = 0.;
        }
        d.db_min = d.db_min.clamp(-160., -10.);
        d.db_max = d.db_max.clamp(d.db_min + 10., 20.);
        let r = &mut self.rules;
        if !r.silence_db.is_finite() {
            r.silence_db = -60.;
        }
        if !r.silence_seconds.is_finite() {
            r.silence_seconds = 2.;
        }
        if !r.imbalance_db.is_finite() {
            r.imbalance_db = 6.;
        }
        if !r.imbalance_seconds.is_finite() {
            r.imbalance_seconds = 5.;
        }
        if !r.near_peak_db.is_finite() {
            r.near_peak_db = -0.1;
        }
        if !r.dc_offset.is_finite() {
            r.dc_offset = 0.01;
        }
        if !r.click_residual.is_finite() {
            r.click_residual = 0.3;
        }
        if !r.true_peak_db.is_finite() {
            r.true_peak_db = -1.;
        }
        r.true_peak_db = r.true_peak_db.clamp(-6., 0.);
        r.silence_db = r.silence_db.clamp(-120., -10.);
        r.silence_seconds = r.silence_seconds.clamp(0.1, 30.);
        r.imbalance_db = r.imbalance_db.clamp(1., 30.);
        r.imbalance_seconds = r.imbalance_seconds.clamp(0.1, 30.);
        r.near_peak_db = r.near_peak_db.clamp(-6., 0.);
        r.dc_offset = r.dc_offset.clamp(0.0001, 0.1);
        r.click_residual = r.click_residual.clamp(0.05, 1.);
        self.cache_mb = self.cache_mb.clamp(32, 4096);
        if !self.playback_volume.is_finite() {
            self.playback_volume = 0.5;
        }
        self.playback_volume = self.playback_volume.clamp(0., 1.);
        if !self.ui_scale.is_finite() {
            self.ui_scale = 1.;
        }
        self.ui_scale = self.ui_scale.clamp(0.75, 2.);
        self.recent_files.truncate(32);
        self.parallel_jobs = self.parallel_jobs.min(8);
        crate::profiles::sanitize_custom(&mut self.custom_profiles, self.language == "en");
        // Checked against this settings object, not the process-wide registry.
        let known = crate::profiles::PROFILES
            .iter()
            .map(|p| p.id)
            .chain(self.custom_profiles.iter().map(|p| p.id.as_str()))
            .any(|id| id == self.profile);
        if !known {
            self.profile = "streaming".into();
        }
        if self.language != "en" {
            self.language = "vi".into();
        }
    }
}
