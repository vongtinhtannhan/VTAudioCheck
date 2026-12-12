//! Real-time spectrum analyser and scrolling spectrogram fed from the audio the output stage
//! is actually playing.
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

pub const FFT_SIZE: usize = 2048;
/// Frequency rows of the analyser (log spaced) and columns kept by the scrolling spectrogram.
pub const BANDS: usize = 96;
pub const HISTORY: usize = 240;
const RING: usize = 16384;

/// Written by the audio thread (non-blocking), read by the UI.
#[derive(Default)]
pub struct LiveTap {
    ring: Mutex<VecDeque<f32>>,
    /// Frames the output stage has consumed so far.
    frames: AtomicU64,
}

impl LiveTap {
    /// Called from the audio thread: never waits for the UI.
    pub fn push_block(&self, mono: &[f32], frames: u64) {
        self.frames.fetch_add(frames, Ordering::Relaxed);
        if let Ok(mut ring) = self.ring.try_lock() {
            ring.extend(mono.iter().copied());
            let excess = ring.len().saturating_sub(RING);
            ring.drain(..excess);
        }
    }
    pub fn frames_played(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }
    fn latest(&self, out: &mut [f32]) -> bool {
        let Ok(ring) = self.ring.lock() else {
            return false;
        };
        out.fill(0.);
        let take = ring.len().min(out.len());
        let offset = out.len() - take;
        for (slot, value) in out[offset..]
            .iter_mut()
            .zip(ring.iter().skip(ring.len() - take))
        {
            *slot = *value;
        }
        take > 0
    }
}

pub struct LiveAnalyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    window_sum: f32,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    samples: Vec<f32>,
    /// Current level per band in dBFS and the slowly falling peak-hold line.
    pub bands: Vec<f32>,
    pub peaks: Vec<f32>,
    /// Newest column last; each column has [`BANDS`] dBFS values.
    pub history: VecDeque<Vec<f32>>,
    rate: u32,
}

pub const FLOOR_DB: f32 = -100.;

impl Default for LiveAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveAnalyzer {
    pub fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        Self {
            window_sum: window.iter().sum(),
            window,
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            samples: vec![0.; FFT_SIZE],
            bands: vec![FLOOR_DB; BANDS],
            peaks: vec![FLOOR_DB; BANDS],
            history: VecDeque::with_capacity(HISTORY),
            rate: 44100,
        }
    }
    pub fn reset(&mut self) {
        self.bands.fill(FLOOR_DB);
        self.peaks.fill(FLOOR_DB);
        self.history.clear();
    }
    /// Frequency (Hz) at the lower edge of band `i`; bands are log spaced 30 Hz … 20 kHz
    /// (limited by Nyquist).
    pub fn band_edge(&self, i: usize) -> f32 {
        let top = (self.rate as f32 / 2.).min(20000.);
        30. * (top / 30.).powf(i as f32 / BANDS as f32)
    }
    /// Takes the newest samples from `tap`, transforms them and appends one column. `dt` is
    /// the time since the previous call, for the peak-hold fall-off.
    pub fn update(&mut self, tap: &LiveTap, rate: u32, dt: f32) {
        self.rate = rate.max(8000);
        if !tap.latest(&mut self.samples) {
            return;
        }
        for ((input, &w), &s) in self.input.iter_mut().zip(&self.window).zip(&self.samples) {
            *input = s * w;
        }
        if self
            .fft
            .process_with_scratch(&mut self.input, &mut self.output, &mut self.scratch)
            .is_err()
        {
            return;
        }
        // Same calibration as the spectrogram: one-sided peak amplitude / window sum.
        let norm = 2. / self.window_sum;
        let bin_hz = self.rate as f32 / FFT_SIZE as f32;
        let mut column = vec![FLOOR_DB; BANDS];
        for (band, level) in column.iter_mut().enumerate() {
            let lo = (self.band_edge(band) / bin_hz).floor() as usize;
            let hi = ((self.band_edge(band + 1) / bin_hz).ceil() as usize).max(lo + 1);
            let peak = self.output[lo.min(FFT_SIZE / 2)..hi.min(FFT_SIZE / 2 + 1)]
                .iter()
                .map(|c| c.norm() * norm)
                .fold(0f32, f32::max);
            *level = (20. * peak.max(1e-6).log10()).max(FLOOR_DB);
        }
        for ((band, peak), &level) in self.bands.iter_mut().zip(&mut self.peaks).zip(&column) {
            // Fast attack, smooth release.
            *band = if level > *band {
                level
            } else {
                *band - (*band - level) * (dt * 8.).min(1.)
            };
            *peak = if level > *peak {
                level
            } else {
                (*peak - 20. * dt).max(level)
            };
        }
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(column);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tone_lights_the_right_band_with_calibrated_level() {
        let rate = 48000;
        let tap = LiveTap::default();
        let tone: Vec<f32> = (0..FFT_SIZE * 2)
            .map(|i| (std::f32::consts::TAU * 1000. * i as f32 / rate as f32).sin() * 0.5)
            .collect();
        tap.push_block(&tone, tone.len() as u64);
        let mut analyzer = LiveAnalyzer::new();
        analyzer.update(&tap, rate, 0.03);
        let (index, level) = analyzer
            .bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, v)| (i, *v))
            .unwrap();
        assert!(
            (analyzer.band_edge(index) / 1000. - 1.).abs() < 0.06,
            "band at {} Hz",
            analyzer.band_edge(index)
        );
        // Hann scalloping can cost up to ~1.4 dB: 0.5 amplitude = -6.02 dBFS.
        assert!((level + 6.02).abs() < 1.6, "{level}");
        assert_eq!(analyzer.history.len(), 1);
        assert_eq!(tap.frames_played(), tone.len() as u64);
    }
    #[test]
    fn history_is_bounded() {
        let tap = LiveTap::default();
        tap.push_block(&[0.1; 4096], 4096);
        let mut analyzer = LiveAnalyzer::new();
        for _ in 0..HISTORY + 10 {
            analyzer.update(&tap, 44100, 0.03);
        }
        assert_eq!(analyzer.history.len(), HISTORY);
    }
}
