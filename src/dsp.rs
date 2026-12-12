use crate::{
    config::{ColorMap, Display, Rules},
    model::{ChannelMetrics, DeepResult, Finding, db},
};
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 256;

/// Serialised form (the cache) carries only the small fields as JSON: `pixels` is derived from
/// `levels` (see [`Preview::repaint`]) and `levels` is stored as raw f32 by `storage`.
#[derive(Clone, Serialize, Deserialize)]
pub struct Preview {
    #[serde(skip)]
    pub pixels: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub waveform: Vec<Vec<(f32, f32)>>,
    pub seconds: f64,
    pub extent: f64,
    pub complete: bool,
    pub start: f64,
    pub display: Display,
    pub sample_rate: u32,
    #[serde(skip)]
    pub levels: Vec<Vec<f32>>,
    pub average_spectrum: Vec<Vec<f32>>,
    pub channel_ids: Vec<usize>,
}

impl Preview {
    pub fn select_channel(&self, channel: Option<usize>) -> Self {
        let Some(ch) = channel.filter(|ch| *ch < self.channels) else {
            return self.clone();
        };
        let height = self.height / self.channels;
        let bytes = self.width * height * 4;
        Self {
            pixels: self.pixels[ch * bytes..(ch + 1) * bytes].to_vec(),
            width: self.width,
            height,
            channels: 1,
            waveform: vec![self.waveform[ch].clone()],
            levels: vec![self.levels[ch].clone()],
            average_spectrum: vec![self.average_spectrum[ch].clone()],
            channel_ids: vec![self.channel_ids[ch]],
            seconds: self.seconds,
            extent: self.extent,
            complete: self.complete,
            start: self.start,
            display: self.display.clone(),
            sample_rate: self.sample_rate,
        }
    }
    /// Re-maps the stored dBFS levels to a new colour range without re-decoding or re-running
    /// the FFT. Only the colour range changes; frequency layout and time axis stay identical.
    /// Columns not yet analysed keep their placeholder colour on an incomplete preview.
    pub fn recolored(&self, db_min: f32, db_max: f32) -> Self {
        let mut result = self.clone_without_pixels();
        result.display.db_min = db_min;
        result.display.db_max = db_max;
        result.repaint();
        result
    }
    /// Like [`Preview::recolored`], taking the colour range *and* colour map from `display`.
    pub fn recolored_for(&self, display: &Display) -> Self {
        let mut result = self.clone_without_pixels();
        result.display.db_min = display.db_min;
        result.display.db_max = display.db_max;
        result.display.colormap = display.colormap;
        result.repaint();
        result
    }
    /// Rebuilds `pixels` from `levels` with the current colour range.
    pub fn repaint(&mut self) {
        let filled = if self.complete {
            self.width
        } else {
            ((self.seconds / self.extent * self.width as f64).ceil() as usize).min(self.width)
        };
        self.pixels = colorize(&self.levels, self.width, filled, &self.display);
    }
    fn clone_without_pixels(&self) -> Self {
        Self {
            pixels: Vec::new(),
            width: self.width,
            height: self.height,
            channels: self.channels,
            waveform: self.waveform.clone(),
            seconds: self.seconds,
            extent: self.extent,
            complete: self.complete,
            start: self.start,
            display: self.display.clone(),
            sample_rate: self.sample_rate,
            levels: self.levels.clone(),
            average_spectrum: self.average_spectrum.clone(),
            channel_ids: self.channel_ids.clone(),
        }
    }
}

/// RGBA image of per-channel level grids stacked vertically; columns at or past `filled`
/// get the "not analysed yet" placeholder colour.
fn colorize(levels: &[Vec<f32>], width: usize, filled: usize, display: &Display) -> Vec<u8> {
    // Precomputed colour ramp: one multiply-add and a table lookup per pixel instead of a
    // piecewise-linear interpolation with float→int conversions. 4096 steps over the colour
    // range is far finer than the 8-bit output can show.
    static RAMPS: [std::sync::OnceLock<Vec<[u8; 4]>>; ColorMap::ALL.len()] =
        [const { std::sync::OnceLock::new() }; ColorMap::ALL.len()];
    let map = display.colormap;
    let ramp = RAMPS[ColorMap::ALL.iter().position(|m| *m == map).unwrap_or(0)].get_or_init(|| {
        (0..RAMP_STEPS)
            .map(|i| {
                let rgb = palette_for(map, i as f32 / (RAMP_STEPS - 1) as f32 * 100. - 100.);
                [rgb[0], rgb[1], rgb[2], 255]
            })
            .collect()
    });
    const PLACEHOLDER: [u8; 4] = [24, 30, 39, 255];
    let scale = (RAMP_STEPS - 1) as f32 / (display.db_max - display.db_min);
    let offset = -display.db_min * scale;
    let total: usize = levels.iter().map(Vec::len).sum();
    let mut pixels = Vec::with_capacity(total * 4);
    for channel in levels {
        for row in channel.chunks_exact(width) {
            let (done, pending) = row.split_at(filled.min(width));
            for &level in done {
                let index = (level * scale + offset + 0.5).clamp(0., (RAMP_STEPS - 1) as f32);
                pixels.extend_from_slice(&ramp[index as usize]);
            }
            for _ in pending {
                pixels.extend_from_slice(&PLACEHOLDER);
            }
        }
    }
    pixels
}
const RAMP_STEPS: usize = 4096;

/// Piecewise-linear colour ramp through `stops` for `x` in 0‥1.
fn ramp(stops: &[[f32; 3]], x: f32) -> [u8; 3] {
    let x = x.clamp(0., 1.) * (stops.len() - 1) as f32;
    let i = (x.floor() as usize).min(stops.len() - 2);
    let t = x - i as f32;
    std::array::from_fn(|c| (stops[i][c] * (1. - t) + stops[i + 1][c] * t) as u8)
}

/// Colour of `db` (−100 … 0 maps to the whole ramp) in the chosen colour map.
pub fn palette_for(map: ColorMap, db: f32) -> [u8; 3] {
    let x = (db + 100.) / 100.;
    match map {
        ColorMap::Classic => palette(db),
        ColorMap::Inferno => ramp(
            &[
                [0., 0., 4.],
                [31., 12., 72.],
                [85., 15., 109.],
                [136., 34., 106.],
                [186., 54., 85.],
                [227., 89., 51.],
                [249., 140., 10.],
                [249., 201., 50.],
                [252., 255., 164.],
            ],
            x,
        ),
        ColorMap::Viridis => ramp(
            &[
                [68., 1., 84.],
                [71., 44., 122.],
                [59., 81., 139.],
                [44., 113., 142.],
                [33., 144., 141.],
                [39., 173., 129.],
                [92., 200., 99.],
                [170., 220., 50.],
                [253., 231., 37.],
            ],
            x,
        ),
        ColorMap::Cividis => ramp(
            &[
                [0., 32., 77.],
                [0., 52., 110.],
                [49., 70., 108.],
                [87., 90., 109.],
                [122., 111., 115.],
                [158., 133., 117.],
                [197., 158., 108.],
                [237., 186., 82.],
                [254., 232., 56.],
            ],
            x,
        ),
        ColorMap::Gray => ramp(&[[0., 0., 0.], [255., 255., 255.]], x),
    }
}

pub fn palette(db: f32) -> [u8; 3] {
    let stops = [
        [9., 16., 30.],
        [27., 46., 102.],
        [83., 55., 150.],
        [194., 73., 125.],
        [244., 157., 74.],
        [255., 241., 170.],
    ];
    let x = ((db + 100.) / 100.).clamp(0., 1.) * 5.;
    let i = (x.floor() as usize).min(4);
    let t = x - i as f32;
    std::array::from_fn(|c| (stops[i][c] * (1. - t) + stops[i + 1][c] * t) as u8)
}

pub struct Spectrogram {
    channels: usize,
    rate: u32,
    size: usize,
    hop: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    scratch: Vec<Complex<f32>>,
    fft_input: Vec<f32>,
    fft_output: Vec<Complex<f32>>,
    /// One-sided peak power per FFT bin (amplitude², Hann-compensated) of the last frame.
    bins: Vec<f32>,
    window: Vec<f32>,
    window_sum: f32,
    samples: Vec<Vec<f32>>,
    frames: u64,
    next_frame: u64,
    extent: f64,
    levels: Vec<Vec<f32>>,
    waveform: Vec<Vec<(f32, f32)>>,
    pub completed: bool,
    width: usize,
    height: usize,
    display: Display,
    row_bins: Vec<(usize, usize)>,
    average_power: Vec<Vec<f64>>,
    average_frames: u64,
    last_removed: Vec<Vec<f32>>,
    terminal: bool,
    last_start: Option<u64>,
    /// Decoded audio may run slightly past a declared duration (VBR metadata, `-ss/-t` frame
    /// rounding). Up to this time, overflow is kept in the last column instead of halving the
    /// image resolution; `finish` rescales to the real length.
    overflow_limit: f64,
}

impl Spectrogram {
    pub fn new(rate: u32, channels: usize, size: usize, duration: Option<f64>) -> Self {
        Self::with_display(
            rate,
            channels,
            Display {
                fft_size: size,
                ..Display::default()
            },
            duration,
        )
    }
    pub fn with_display(
        rate: u32,
        channels: usize,
        display: Display,
        duration: Option<f64>,
    ) -> Self {
        let size = display.fft_size;
        let width = display.width;
        let height = display.height;
        let row_bins = (0..height)
            .map(|y| {
                let lo = display.hz_at(
                    ((height - 1 - y) as f32 - 0.5).max(0.) / (height - 1) as f32,
                    rate,
                );
                let hi = display.hz_at(
                    ((height - 1 - y) as f32 + 0.5).min((height - 1) as f32) / (height - 1) as f32,
                    rate,
                );
                let a = (lo * size as f32 / rate as f32).floor() as usize;
                let b = ((hi * size as f32 / rate as f32).ceil() as usize)
                    .max(a + 1)
                    .min(size / 2 + 1);
                (a.min(size / 2), b)
            })
            .collect();
        let extent = duration.unwrap_or(60.).max(0.1);
        let overflow_limit = if duration.is_some() {
            extent * 1.02 + size as f64 / rate as f64
        } else {
            extent
        };
        // Real-input FFT: the same N-point spectrum as a complex FFT of real data, about half
        // the work, computed independently per channel (no cross-channel packing tricks that
        // would leak one channel's energy into another's noise floor).
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
        let scratch = fft.make_scratch_vec();
        let window: Vec<f32> = (0..size)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos())
            .collect();
        Self {
            channels,
            rate,
            size,
            hop: size / 4,
            scratch,
            fft_input: fft.make_input_vec(),
            fft_output: fft.make_output_vec(),
            fft,
            bins: vec![0.; size / 2 + 1],
            window_sum: window.iter().sum(),
            window,
            samples: vec![Vec::with_capacity(size * 2); channels],
            frames: 0,
            next_frame: 0,
            extent,
            overflow_limit,
            levels: vec![vec![-160.; width * height]; channels],
            waveform: vec![vec![(0., 0.); width]; channels],
            completed: false,
            width,
            height,
            display,
            row_bins,
            average_power: vec![vec![0.; size / 2 + 1]; channels],
            average_frames: 0,
            last_removed: vec![vec![0.; size / 4]; channels],
            terminal: false,
            last_start: None,
        }
    }
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }
    fn resize_extent(&mut self, extent: f64) {
        let old_extent = self.extent;
        for channel in 0..self.channels {
            let old = std::mem::replace(
                &mut self.levels[channel],
                vec![-160.; self.width * self.height],
            );
            let wave = std::mem::replace(&mut self.waveform[channel], vec![(0., 0.); self.width]);
            if extent >= old_extent {
                for (x, &(lo, hi)) in wave.iter().enumerate() {
                    // Map column centres: a ratio near 1 must not shift every column by one.
                    let target =
                        (((x as f64 + 0.5) * old_extent / extent) as usize).min(self.width - 1);
                    self.waveform[channel][target].0 = self.waveform[channel][target].0.min(lo);
                    self.waveform[channel][target].1 = self.waveform[channel][target].1.max(hi);
                    for y in 0..self.height {
                        self.levels[channel][y * self.width + target] = self.levels[channel]
                            [y * self.width + target]
                            .max(old[y * self.width + x]);
                    }
                }
            } else {
                for x in 0..self.width {
                    let source =
                        (((x as f64 + 0.5) * extent / old_extent) as usize).min(self.width - 1);
                    self.waveform[channel][x] = wave[source];
                    for y in 0..self.height {
                        self.levels[channel][y * self.width + x] = old[y * self.width + source];
                    }
                }
            }
        }
        self.extent = extent;
    }
    /// Image column of the frame with absolute index `frame`.
    fn column(&self, frame: u64) -> usize {
        ((frame as f64 / self.rate as f64 / self.extent * self.width as f64) as usize)
            .min(self.width - 1)
    }
    /// Feeds interleaved PCM. Processes runs of frames that share the same image column, the
    /// same extent and the same FFT window instead of one frame at a time: each run is one
    /// deinterleaving copy and one min/max pass per channel. Results are identical to the
    /// per-frame form (column and extent checks are evaluated with the same formulas).
    pub fn push(&mut self, pcm: &[f32]) {
        let channels = self.channels;
        let total = pcm.len() / channels;
        let mut offset = 0;
        while offset < total {
            if self.seconds() >= self.extent.max(self.overflow_limit) {
                self.resize_extent(self.extent * 2.);
                self.overflow_limit = self.extent;
            }
            let x = self.column(self.frames);
            let limit = self.extent.max(self.overflow_limit);
            let rate = self.rate as f64;
            // Run length: up to the end of the input, the next full FFT window, the next resize
            // and the next column. Estimates come from inverting the formulas, then are
            // corrected by evaluating the exact per-frame conditions on the run's last frame.
            let mut run = (total - offset).min(self.size - self.samples[0].len());
            let to_limit = ((limit * rate).ceil() as u64)
                .saturating_sub(self.frames)
                .max(1);
            run = run.min(to_limit as usize);
            if x + 1 < self.width {
                let next = ((x + 1) as f64 * self.extent / self.width as f64 * rate).ceil() as u64;
                run = run.min(next.saturating_sub(self.frames).max(1) as usize);
            }
            while run > 1 {
                let last = self.frames + run as u64 - 1;
                if self.column(last) == x && (last as f64 / rate) < limit {
                    break;
                }
                run -= 1;
            }
            let block = &pcm[offset * channels..(offset + run) * channels];
            for ch in 0..channels {
                let samples = &mut self.samples[ch];
                let start = samples.len();
                if channels == 1 {
                    samples.extend_from_slice(block);
                } else {
                    samples.extend(block.iter().skip(ch).step_by(channels));
                }
                let (lo, hi) = samples[start..]
                    .iter()
                    .fold(self.waveform[ch][x], |(lo, hi), &v| (lo.min(v), hi.max(v)));
                self.waveform[ch][x] = (lo, hi);
            }
            self.frames += run as u64;
            offset += run;
            if self.samples[0].len() >= self.size {
                self.transform();
                for (index, ch) in self.samples.iter_mut().enumerate() {
                    self.last_removed[index].copy_from_slice(&ch[..self.hop]);
                    ch.drain(..self.hop);
                }
                self.next_frame += self.hop as u64;
            }
        }
    }
    fn transform(&mut self) {
        let time = self.next_frame as f64 / self.rate as f64;
        let x = ((time / self.extent * self.width as f64) as usize).min(self.width - 1);
        let accumulate = self.last_start != Some(self.next_frame);
        // Stretch each STFT column to its represented time span; no fabricated time gaps.
        let end = (((if self.terminal {
            self.seconds()
        } else {
            time + self.hop as f64 / self.rate as f64
        }) / self.extent
            * self.width as f64)
            .ceil() as usize)
            .min(self.width);
        let half = self.size / 2;
        // Peak amplitude = |X| · (1 or 2, one-sided) / Σwindow. Work in power (amplitude²):
        // max over a pixel row is the same in power as in dB, so the logarithm runs once per
        // row (≤ 1024) instead of once per bin (up to 4097), and no square root is needed.
        let edge = 1. / (self.window_sum * self.window_sum);
        let inner = 4. * edge;
        for ch in 0..self.channels {
            // Windowed copy; a short final buffer (file shorter than one window) is zero-padded.
            let samples = &self.samples[ch];
            let filled = samples.len().min(self.size);
            for ((input, &w), &s) in self.fft_input.iter_mut().zip(&self.window).zip(samples) {
                *input = s * w;
            }
            self.fft_input[filled..].fill(0.);
            // Input length and output length are fixed at construction; this cannot fail.
            let _ = self.fft.process_with_scratch(
                &mut self.fft_input,
                &mut self.fft_output,
                &mut self.scratch,
            );
            for (bin, (power, value)) in self.bins.iter_mut().zip(&self.fft_output).enumerate() {
                let scale = if bin == 0 || bin == half { edge } else { inner };
                *power = value.norm_sqr() * scale;
            }
            if accumulate {
                for (sum, &power) in self.average_power[ch].iter_mut().zip(&self.bins) {
                    *sum += f64::from(power);
                }
            }
            for (y, &(a, b)) in self.row_bins.iter().enumerate() {
                let power = self.bins[a..b].iter().copied().fold(0f32, f32::max);
                let level = (10. * power.max(1e-20).log10()).max(-160.);
                for cell in &mut self.levels[ch][y * self.width + x..y * self.width + end] {
                    *cell = cell.max(level);
                }
            }
        }
        if accumulate {
            self.average_frames += 1;
            self.last_start = Some(self.next_frame);
        }
    }
    pub fn finish(&mut self) {
        self.terminal = true;
        if self.frames >= self.size as u64 {
            // Analyze the final full window of actual samples, rather than manufacturing an abrupt zero-padded edge.
            let missing = self.size - self.samples[0].len();
            for ch in 0..self.channels {
                let mut tail = self.last_removed[ch][self.hop - missing..].to_vec();
                tail.extend_from_slice(&self.samples[ch]);
                self.samples[ch] = tail;
            }
            self.next_frame = self.frames - self.size as u64;
            self.transform();
        } else if self.frames > 0 {
            self.transform();
        }
        if self.seconds() > 0. {
            self.resize_extent(self.seconds());
        }
        self.completed = true;
    }
    pub fn snapshot(&self) -> Preview {
        let height = self.height * self.channels;
        let filled = if self.completed {
            self.width
        } else {
            ((self.seconds() / self.extent * self.width as f64).ceil() as usize).min(self.width)
        };
        let pixels = colorize(&self.levels, self.width, filled, &self.display);
        Preview {
            pixels,
            width: self.width,
            height,
            channels: self.channels,
            waveform: self.waveform.clone(),
            seconds: self.seconds(),
            extent: self.extent,
            complete: self.completed,
            start: 0.,
            display: self.display.clone(),
            sample_rate: self.rate,
            levels: self.levels.clone(),
            average_spectrum: self
                .average_power
                .iter()
                .map(|bins| {
                    bins.iter()
                        .map(|p| {
                            (10. * (p / self.average_frames.max(1) as f64).max(1e-20).log10())
                                as f32
                        })
                        .collect()
                })
                .collect(),
            channel_ids: (0..self.channels).collect(),
        }
    }
}

#[derive(Default)]
struct Accumulator {
    peak: f64,
    sum: f64,
    squares: f64,
    near: u64,
    run: u64,
    longest: u64,
}

pub struct Meter {
    rate: u32,
    channels: usize,
    frames: u64,
    stats: Vec<Accumulator>,
    window_frames: u64,
    window_peak: f64,
    window_squares: Vec<f64>,
    silence_start: Option<f64>,
    imbalance_start: Option<f64>,
    findings: Vec<Finding>,
    rules: Rules,
    cross: f64,
    identical: bool,
    // Time-resolved detectors (per channel unless noted).
    run_start: Vec<u64>,
    clips: Vec<(u64, u64)>,
    last_value: Vec<f32>,
    same_run: Vec<u64>,
    same_start: Vec<u64>,
    stuck: Vec<(u64, u64)>,
    /// Stereo only: sum l^2, r^2, l*r for each of the four bands.
    bands: [[f64; 3]; 4],
    /// Cascaded one-pole low-pass states (18 dB/octave) for the 250 Hz, 2 kHz and 8 kHz band
    /// splits: `[split][stage][channel]`.
    lowpass: [[[f64; 2]; 3]; 3],
    lowpass_coef: [f64; 3],
    first_audible: Option<u64>,
    last_audible: u64,
}

/// Consecutive near-full-scale samples that make a clipping candidate.
const CLIP_MIN_RUN: u64 = 3;
/// Identical consecutive non-zero samples that make a "stuck" candidate.
const STUCK_MIN_RUN: u64 = 24;
/// Amplitude above which a frame counts as audible for leading/trailing silence (-80 dBFS).
const AUDIBLE: f32 = 1e-4;
const MAX_RAW_REGIONS: usize = 50_000;
pub const BAND_NAMES: [&str; 4] = ["< 250 Hz", "250 Hz – 2 kHz", "2 – 8 kHz", "> 8 kHz"];

impl Meter {
    pub fn new(rate: u32, channels: usize) -> Self {
        Self::with_rules(rate, channels, Rules::default())
    }
    pub fn with_rules(rate: u32, channels: usize, rules: Rules) -> Self {
        Self {
            rate,
            channels,
            frames: 0,
            stats: (0..channels).map(|_| Accumulator::default()).collect(),
            window_frames: 0,
            window_peak: 0.,
            window_squares: vec![0.; channels],
            silence_start: None,
            imbalance_start: None,
            findings: Vec::new(),
            rules,
            cross: 0.,
            identical: channels == 2,
            run_start: vec![0; channels],
            clips: Vec::new(),
            last_value: vec![f32::NAN; channels],
            same_run: vec![0; channels],
            same_start: vec![0; channels],
            stuck: Vec::new(),
            bands: [[0.; 3]; 4],
            lowpass: [[[0.; 2]; 3]; 3],
            lowpass_coef: [250., 2000., 8000.]
                .map(|fc| 1. - (-std::f64::consts::TAU * fc / f64::from(rate.max(1))).exp()),
            first_audible: None,
            last_audible: 0,
        }
    }
    fn band_push(&mut self, l: f64, r: f64) {
        let input = [l, r];
        let mut low = [[0.; 2]; 3];
        for (k, stages) in self.lowpass.iter_mut().enumerate() {
            for ch in 0..2 {
                let mut x = input[ch];
                for stage in stages.iter_mut() {
                    stage[ch] += self.lowpass_coef[k] * (x - stage[ch]);
                    x = stage[ch];
                }
                low[k][ch] = x;
            }
        }
        for (band, accumulator) in self.bands.iter_mut().enumerate() {
            let value = |ch: usize| match band {
                0 => low[0][ch],
                1 => low[1][ch] - low[0][ch],
                2 => low[2][ch] - low[1][ch],
                _ => input[ch] - low[2][ch],
            };
            let (a, b) = (value(0), value(1));
            accumulator[0] += a * a;
            accumulator[1] += b * b;
            accumulator[2] += a * b;
        }
    }
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }
    pub fn push(&mut self, pcm: &[f32]) {
        let threshold = 10f64.powf(self.rules.near_peak_db / 20.);
        for frame in pcm.chunks_exact(self.channels) {
            if frame.iter().any(|v| v.abs() > AUDIBLE) {
                self.first_audible.get_or_insert(self.frames);
                self.last_audible = self.frames;
            }
            if self.channels == 2 {
                self.band_push(f64::from(frame[0]), f64::from(frame[1]));
                self.cross += f64::from(frame[0]) * f64::from(frame[1]);
                if (frame[0] - frame[1]).abs() > 1e-7 {
                    self.identical = false;
                }
            }
            for (ch, &sample) in frame.iter().enumerate() {
                let value = sample as f64;
                let stat = &mut self.stats[ch];
                stat.peak = stat.peak.max(value.abs());
                stat.sum += value;
                stat.squares += value * value;
                if value.abs() >= threshold {
                    if stat.run == 0 {
                        self.run_start[ch] = self.frames;
                    }
                    stat.near += 1;
                    stat.run += 1;
                    stat.longest = stat.longest.max(stat.run);
                } else {
                    if stat.run >= CLIP_MIN_RUN && self.clips.len() < MAX_RAW_REGIONS {
                        self.clips.push((self.run_start[ch], self.frames));
                    }
                    stat.run = 0;
                }
                if sample == self.last_value[ch] {
                    self.same_run[ch] += 1;
                } else {
                    if self.same_run[ch] >= STUCK_MIN_RUN
                        && self.last_value[ch].abs() > 1e-3
                        && f64::from(self.last_value[ch].abs()) < threshold
                        && self.stuck.len() < MAX_RAW_REGIONS
                    {
                        self.stuck.push((self.same_start[ch], self.frames));
                    }
                    self.last_value[ch] = sample;
                    self.same_run[ch] = 1;
                    self.same_start[ch] = self.frames;
                }
                self.window_peak = self.window_peak.max(value.abs());
                self.window_squares[ch] += value * value;
            }
            self.frames += 1;
            self.window_frames += 1;
            if self.window_frames >= (self.rate / 20).max(1) as u64 {
                self.window();
            }
        }
    }
    fn add_interval(&mut self, code: &str, message: &str, start: f64, end: f64, minimum: f64) {
        if end - start + 1e-6 >= minimum && self.findings.len() < 1000 {
            self.findings.push(Finding {
                code: code.into(),
                message: message.into(),
                start: Some(start),
                end: Some(end),
            });
        }
    }
    fn window(&mut self) {
        let end = self.seconds();
        let start = end - self.window_frames as f64 / self.rate as f64;
        if self.window_peak <= 10f64.powf(self.rules.silence_db / 20.) {
            self.silence_start.get_or_insert(start);
        } else if let Some(s) = self.silence_start.take() {
            self.add_interval(
                "silence",
                "Tín hiệu dưới ngưỡng khoảng lặng đã cấu hình; có thể là chủ ý nghệ thuật.",
                s,
                start,
                self.rules.silence_seconds,
            );
        }
        let imbalance = if self.channels == 2 {
            let a = self.window_squares[0] / self.window_frames as f64;
            let b = self.window_squares[1] / self.window_frames as f64;
            a.max(b) > 1e-6
                && (10. * (a.max(1e-20) / b.max(1e-20)).log10()).abs() > self.rules.imbalance_db
        } else {
            false
        };
        if imbalance {
            self.imbalance_start.get_or_insert(start);
        } else if let Some(s) = self.imbalance_start.take() {
            self.add_interval(
                "imbalance",
                "Chênh mức L/R vượt ngưỡng đã cấu hình; cần kiểm tra phối khí/panning.",
                s,
                start,
                self.rules.imbalance_seconds,
            );
        }
        self.window_frames = 0;
        self.window_peak = 0.;
        self.window_squares.fill(0.);
    }
    pub fn finish(self, log: String) -> DeepResult {
        self.finish_with(log, &[])
    }
    /// Merges raw `(start, end)` frame ranges closer than `gap` seconds.
    fn merge_regions(rate: u32, mut raw: Vec<(u64, u64)>, gap: f64) -> Vec<(f64, f64, usize)> {
        raw.sort_unstable();
        let rate = f64::from(rate);
        let gap_frames = (gap * rate) as u64;
        let mut merged: Vec<(u64, u64, usize)> = Vec::new();
        for (start, end) in raw {
            match merged.last_mut() {
                Some((_, last_end, count)) if start <= *last_end + gap_frames => {
                    *last_end = (*last_end).max(end);
                    *count += 1;
                }
                _ => merged.push((start, end, 1)),
            }
        }
        merged
            .into_iter()
            .map(|(a, b, n)| (a as f64 / rate, (b.max(a + 1)) as f64 / rate, n))
            .collect()
    }
    /// `frames` is the per-frame EBU R128 log (empty when unavailable).
    pub fn finish_with(mut self, log: String, frames: &[crate::loudness::Frame]) -> DeepResult {
        if self.window_frames > 0 {
            self.window();
        }
        for ch in 0..self.channels {
            if self.stats[ch].run >= CLIP_MIN_RUN {
                self.clips.push((self.run_start[ch], self.frames));
            }
            if self.same_run[ch] >= STUCK_MIN_RUN
                && self.last_value[ch].abs() > 1e-3
                && f64::from(self.last_value[ch].abs()) < 10f64.powf(self.rules.near_peak_db / 20.)
            {
                self.stuck.push((self.same_start[ch], self.frames));
            }
        }
        let clips = Self::merge_regions(self.rate, std::mem::take(&mut self.clips), 0.05);
        for (start, end, runs) in clips.into_iter().take(300) {
            self.findings.push(Finding {
                code: "clipping".into(),
                message: format!(
                    "Vùng sát đỉnh: {runs} đoạn ≥ {CLIP_MIN_RUN} mẫu liên tiếp trên {:.2} dBFS; nghi clipping, cần nghe lại.",
                    self.rules.near_peak_db
                ),
                start: Some(start),
                end: Some(end),
            });
        }
        let stuck = Self::merge_regions(self.rate, std::mem::take(&mut self.stuck), 0.05);
        for (start, end, runs) in stuck.into_iter().take(200) {
            self.findings.push(Finding {
                code: "stuck_samples".into(),
                message: format!(
                    "Mẫu bị giữ nguyên ≥ {STUCK_MIN_RUN} mẫu liên tiếp ({runs} đoạn, không ở mức đỉnh): có thể là dropout/hold lỗi; cũng có thể là dụng ý."
                ),
                start: Some(start),
                end: Some(end),
            });
        }
        let end = self.seconds();
        if let Some(start) = self.silence_start.take() {
            self.add_interval(
                "silence",
                "Khoảng lặng dưới ngưỡng đã cấu hình đến cuối file.",
                start,
                end,
                self.rules.silence_seconds,
            );
        }
        if let Some(start) = self.imbalance_start.take() {
            self.add_interval(
                "imbalance",
                "Chênh mức L/R vượt ngưỡng đã cấu hình đến cuối file.",
                start,
                end,
                self.rules.imbalance_seconds,
            );
        }
        let channels: Vec<_> = self.stats.iter().enumerate().map(|(ch, s)| {
            let rms = (s.squares / self.frames.max(1) as f64).sqrt();
            if s.near > 0 { self.findings.push(Finding { code: "near_full_scale".into(), message: format!("Kênh {}: {} mẫu ≥ {:.2} dBFS, chuỗi dài nhất {} mẫu. Chưa đủ để khẳng định clipping.", ch + 1, s.near, self.rules.near_peak_db, s.longest), start: None, end: None }); }
            let dc = s.sum / self.frames.max(1) as f64;
            if dc.abs() > self.rules.dc_offset { self.findings.push(Finding { code: "dc_offset".into(), message: format!("Kênh {}: DC offset {:.5}, vượt ngưỡng {:.5} full scale.", ch + 1, dc, self.rules.dc_offset), start: None, end: None }); }
            if rms < 10f64.powf(self.rules.silence_db/20.) { self.findings.push(Finding { code: "near_silent_channel".into(), message: format!("Kênh {} gần im lặng: RMS dưới {:.1} dBFS.", ch + 1,self.rules.silence_db), start: None, end: None }); }
            ChannelMetrics { sample_peak_dbfs: db(s.peak), rms_dbfs: db(rms), dc_offset: dc, near_full_scale_samples: s.near, longest_near_full_scale_run: s.longest }
        }).collect();
        let (mut integrated, mut lra, mut tp) = parse_loudness(&log);
        if self.stats.iter().all(|s| s.peak == 0.) {
            integrated = None;
            lra = None;
            tp = None;
        }
        if tp.is_some_and(|v| v > 0.) {
            self.findings.push(Finding {
                code: "true_peak".into(),
                message: "True peak vượt 0 dBTP; có nguy cơ vượt full scale khi tái tạo.".into(),
                start: None,
                end: None,
            });
        }
        let decoder_log = log
            .lines()
            .filter(|l| {
                let l = l.to_lowercase();
                ["error", "corrupt", "invalid", "failed"]
                    .iter()
                    .any(|s| l.contains(s))
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !decoder_log.is_empty() {
            self.findings.push(Finding { code: "decoder_warning".into(), message: "Decoder báo bất thường; xem log trong báo cáo. File vẫn có thể đã được giải mã với phần dữ liệu được che lỗi.".into(), start: None, end: None });
        }
        let correlation = if self.channels == 2 {
            let n = self.frames.max(1) as f64;
            let a = self.stats[0].squares - self.stats[0].sum.powi(2) / n;
            let b = self.stats[1].squares - self.stats[1].sum.powi(2) / n;
            let denom = (a * b).max(0.).sqrt();
            (denom > 1e-15).then(|| {
                ((self.cross - self.stats[0].sum * self.stats[1].sum / n) / denom).clamp(-1., 1.)
            })
        } else {
            None
        };
        if self.identical && self.stats.iter().any(|s| s.peak > 0.001) {
            self.findings.push(Finding {
                code: "identical_channels".into(),
                message: "Hai kênh giống nhau trong dung sai 1e-7; có thể là dual mono chủ ý."
                    .into(),
                start: None,
                end: None,
            });
        }
        if correlation.is_some_and(|v| v < -0.95) {
            self.findings.push(Finding {code:"negative_correlation".into(),message:"Tương quan L/R dưới −0,95; cần nghe lại khi gộp mono, không tự kết luận lỗi pha.".into(),start:None,end:None});
        }
        let mut band_findings = Vec::new();
        let band_correlation: Vec<Option<f64>> = if self.channels == 2 {
            self.bands
                .iter()
                .enumerate()
                .map(|(index, [ll, rr, lr])| {
                    let energy = (ll + rr) / self.frames.max(1) as f64;
                    let denom = (ll * rr).sqrt();
                    let value = (energy > 1e-8 && denom > 1e-15).then(|| (lr / denom).clamp(-1., 1.));
                    // A lower band that is mono is ordinary mixing practice: not flagged.
                    if let Some(v) = value
                        && index >= 1
                        && v > 0.999
                        && !self.identical
                    {
                        band_findings.push(Finding {
                            code: "band_mono".into(),
                            message: format!(
                                "Dải {} gần như mono (tương quan {v:.4}) dù file là stereo: có thể là stereo giả ở dải này.",
                                BAND_NAMES[index]
                            ),
                            start: None,
                            end: None,
                        });
                    }
                    value
                })
                .collect()
        } else {
            Vec::new()
        };
        self.findings.extend(band_findings);
        let analysis = crate::loudness::analyse(frames, &self.rules, integrated, tp);
        self.findings.extend(analysis.findings);
        let rate = f64::from(self.rate);
        let silence_edges = self.first_audible.map(|first| {
            (
                first as f64 / rate,
                (self.frames.saturating_sub(self.last_audible + 1)) as f64 / rate,
            )
        });
        DeepResult {
            // Measured by `DrMeter` in the deep pass.
            dr: None,
            measured_seconds: end,
            correlation,
            identical_channels: self.identical,
            channels,
            integrated_lufs: integrated,
            loudness_range_lu: lra,
            true_peak_dbtp: tp,
            findings: self.findings,
            decoder_log,
            source_observations: None,
            loudness_series: analysis.series,
            plr_db: analysis.plr_db,
            psr_db: analysis.psr_db,
            max_short_term_lufs: analysis.max_short_term,
            max_momentary_lufs: analysis.max_momentary,
            band_correlation,
            bandwidth_timeline: Vec::new(),
            leading_silence_seconds: silence_edges.map(|e| e.0),
            trailing_silence_seconds: silence_edges.map(|e| e.1),
        }
    }
}

pub fn parse_loudness(log: &str) -> (Option<f64>, Option<f64>, Option<f64>) {
    let summary = log.rsplit_once("Summary:").map(|(_, s)| s).unwrap_or("");
    let value = |prefix: &str| {
        summary.lines().find_map(|line| {
            let rest = line.trim().strip_prefix(prefix)?;
            rest.split_whitespace()
                .next()?
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
        })
    };
    (value("I:"), value("LRA:"), value("Peak:"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tone_peak_rms_and_dc_survive_irregular_chunks() {
        let rate = 48000;
        let pcm: Vec<f32> = (0..rate)
            .map(|i| (std::f64::consts::TAU * 1000. * i as f64 / rate as f64).sin() as f32 * 0.5)
            .collect();
        let mut meter = Meter::new(rate, 1);
        for chunk in pcm.chunks(137) {
            meter.push(chunk);
        }
        let result = meter.finish(String::new());
        assert!((result.channels[0].sample_peak_dbfs.unwrap() + 6.0206).abs() < 0.001);
        assert!((result.channels[0].rms_dbfs.unwrap() + 9.0309).abs() < 0.001);
        assert!(result.channels[0].dc_offset.abs() < 1e-7);
    }
    #[test]
    fn silence_boundaries_cross_chunks() {
        let mut meter = Meter::new(1000, 1);
        meter.push(&vec![0.1; 1000]);
        for _ in 0..30 {
            meter.push(&[0.; 100]);
        }
        meter.push(&vec![0.1; 1000]);
        let result = meter.finish(String::new());
        let silence = result
            .findings
            .iter()
            .find(|f| f.code == "silence")
            .unwrap();
        assert!((silence.start.unwrap() - 1.).abs() < 0.001);
        assert!((silence.end.unwrap() - 4.).abs() < 0.001);
    }
    #[test]
    fn fft_tone_level_and_frequency_are_calibrated() {
        let n = 4096;
        let bin = 80;
        let pcm: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * bin as f32 * i as f32 / n as f32).sin() * 0.5)
            .collect();
        let mut spectrum = Spectrogram::new(48000, 1, n, Some(1.));
        spectrum.push(&pcm);
        let y = HEIGHT - 1 - (bin as f32 * (HEIGHT - 1) as f32 / (n / 2) as f32).round() as usize;
        assert!((spectrum.levels[0][y * WIDTH] + 6.0206).abs() < 0.02);
    }
    #[test]
    fn opposite_stereo_channels_do_not_cancel() {
        let pcm: Vec<f32> = (0..8192)
            .flat_map(|i| {
                let v = (i as f32 * 0.1).sin() * 0.5;
                [v, -v]
            })
            .collect();
        let mut spec = Spectrogram::new(48000, 2, 2048, None);
        spec.push(&pcm);
        assert_eq!(spec.levels[0], spec.levels[1]);
    }
    #[test]
    fn ebu_summary_parser_ignores_live_logs() {
        let (i, l, t) = parse_loudness(
            "I: -99.0 LUFS\nSummary:\n Integrated loudness:\n I: -18.2 LUFS\n Loudness range:\n LRA: 4.2 LU\n True peak:\n Peak: -1.1 dBFS",
        );
        assert_eq!((i, l, t), (Some(-18.2), Some(4.2), Some(-1.1)));
        assert_eq!(parse_loudness("Summary:\nPeak: -inf dBFS").2, None);
    }
    #[test]
    fn changing_tone_does_not_smear_old_frequencies_into_future_columns() {
        let rate = 48000;
        let mut spectrum = Spectrogram::new(rate, 1, 4096, Some(3.));
        let pcm: Vec<f32> = (0..3 * rate)
            .map(|i| {
                let hz = if i < rate { 1000. } else { 4000. };
                (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * 0.5
            })
            .collect();
        for chunk in pcm.chunks(7777) {
            spectrum.push(chunk);
        }
        spectrum.finish();
        let y_1k = HEIGHT - 1 - (1000f32 / 24000. * (HEIGHT - 1) as f32).round() as usize;
        let y_4k = HEIGHT - 1 - (4000f32 / 24000. * (HEIGHT - 1) as f32).round() as usize;
        let late_x = WIDTH * 5 / 6;
        assert!(
            spectrum.levels[0][y_1k * WIDTH + late_x] < -80.,
            "old 1 kHz energy leaked into the 4 kHz-only section"
        );
        assert!(spectrum.levels[0][y_4k * WIDTH + late_x] > -10.);
    }
    #[test]
    fn small_overrun_of_declared_duration_keeps_full_time_resolution() {
        // Gated tone: 7000-sample bursts every 21000 samples over 300 s.
        let rate = 44100;
        let n = rate as usize * 300;
        let pcm: Vec<f32> = (0..n + 2000)
            .map(|i| {
                if (i / 7000) % 3 == 0 {
                    (std::f32::consts::TAU * 1000. * i as f32 / rate as f32).sin() * 0.5
                } else {
                    0.
                }
            })
            .collect();
        let render = |len: usize| {
            let mut s = Spectrogram::new(rate, 1, 4096, Some(300.));
            for chunk in pcm[..len].chunks(16384) {
                s.push(chunk);
            }
            s.finish();
            s.snapshot()
        };
        let exact = render(n);
        for extra in [1, 2000] {
            let over = render(n + extra);
            let differing = (0..WIDTH)
                .filter(|&x| {
                    (0..HEIGHT).any(|y| {
                        (exact.levels[0][y * WIDTH + x] - over.levels[0][y * WIDTH + x]).abs() > 3.
                    })
                })
                .count();
            assert!(
                differing < WIDTH / 20,
                "{extra} extra samples changed {differing} of {WIDTH} columns"
            );
        }
    }
    #[test]
    fn recoloring_matches_a_fresh_render_with_that_color_range() {
        let rate = 48000;
        let pcm: Vec<f32> = (0..rate * 2)
            .flat_map(|i| {
                let t = i as f32 / rate as f32;
                let v = (std::f32::consts::TAU * 440. * t).sin() * 0.3
                    + (std::f32::consts::TAU * 9000. * t).sin() * 0.01;
                [v, v * 0.5]
            })
            .collect();
        let render = |db_min: f32, db_max: f32| {
            let display = Display {
                db_min,
                db_max,
                ..Display::default()
            };
            let mut s = Spectrogram::with_display(rate, 2, display, Some(2.));
            s.push(&pcm);
            s.finish();
            s.snapshot()
        };
        let base = render(-100., 0.);
        let target = render(-70., -20.);
        let repainted = base.recolored(-70., -20.);
        assert_eq!(repainted.pixels, target.pixels);
        assert_eq!(repainted.display, target.display);
        assert_eq!(repainted.levels, base.levels);
        assert_ne!(repainted.pixels, base.pixels);
        assert_eq!(
            target.display.without_colors(),
            base.display.without_colors()
        );
    }
    #[test]
    fn block_processing_is_bit_identical_to_frame_by_frame() {
        let rate = 8000;
        // Varying content so columns, waveform extremes and FFT windows all differ.
        let pcm: Vec<f32> = (0..rate as usize * 75)
            .flat_map(|i| {
                let t = i as f32 / rate as f32;
                let a = (std::f32::consts::TAU * (200. + 30. * t) * t).sin() * (0.2 + t % 0.7);
                [a, -0.5 * a, (i % 97) as f32 / 200.]
            })
            .collect();
        // Unknown duration (grows 60 s → 120 s) and a declared duration that is overrun.
        for duration in [None, Some(74.9)] {
            let run = |chunk_frames: usize| {
                let mut s = Spectrogram::new(rate, 3, 2048, duration);
                for chunk in pcm.chunks(chunk_frames * 3) {
                    s.push(chunk);
                }
                s.finish();
                s.snapshot()
            };
            let reference = run(1);
            for chunk_frames in [7, 1000, 16384] {
                let blocks = run(chunk_frames);
                assert_eq!(blocks.extent, reference.extent);
                assert_eq!(
                    blocks.levels, reference.levels,
                    "{duration:?} / {chunk_frames}"
                );
                assert_eq!(blocks.waveform, reference.waveform);
                assert_eq!(blocks.average_spectrum, reference.average_spectrum);
            }
        }
    }
    #[test]
    fn unknown_duration_still_grows_past_the_initial_extent() {
        let mut s = Spectrogram::new(1000, 1, 2048, None);
        s.push(&vec![0.1; 1000 * 70]);
        s.finish();
        let p = s.snapshot();
        assert!((p.extent - 70.).abs() < 0.01);
        assert!(p.waveform[0][WIDTH - 1].1 > 0.09);
    }
    #[test]
    fn final_window_does_not_fabricate_a_broadband_zero_padding_edge() {
        let pcm: Vec<f32> = (0..48000)
            .map(|i| (std::f64::consts::TAU * 1000. * i as f64 / 48000.).sin() as f32 * 0.5)
            .collect();
        let mut spectrum = Spectrogram::new(48000, 1, 4096, Some(1.));
        spectrum.push(&pcm);
        spectrum.finish();
        let y = HEIGHT - 1 - (8000f32 / 24000. * (HEIGHT - 1) as f32).round() as usize;
        assert!(spectrum.levels[0][y * WIDTH + WIDTH - 2] < -90.);
    }
}
