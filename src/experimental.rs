//! Observational heuristics, opt-in; never provenance certification.
use crate::{
    config::Rules,
    model::{Finding, Metadata, SourceObservations},
};
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};
use std::sync::Arc;

pub struct Experimental {
    rate: u32,
    channels: usize,
    frames: u64,
    previous: Vec<[f32; 2]>,
    rules: Rules,
    findings: Vec<Finding>,
    last_click: f64,
    quantized: u64,
    active: u64,
    zero_start: Option<u64>,
    previous_peak: f32,
    /// Running mean of |residual| per channel: clicks must stand out from the local noise.
    residual_ema: Vec<f64>,
    /// Trailing zero bits of active samples on the 24-bit grid (index 24 = multiple of 2^24).
    tz_hist: [u64; 25],
    /// Absent below 44.1 kHz, where there is no full 16–20 kHz band.
    holes: Option<HfHoles>,
}

/// How far above the running mean residual an isolated spike must be to count as a click.
const CLICK_NOISE_FACTOR: f64 = 12.;
const EMA_ALPHA: f64 = 1. / 2048.;

impl Experimental {
    pub fn new(rate: u32, channels: usize, rules: Rules) -> Self {
        Self {
            rate,
            channels,
            rules,
            frames: 0,
            previous: vec![[0.; 2]; channels],
            findings: Vec::new(),
            last_click: -1.,
            quantized: 0,
            active: 0,
            zero_start: None,
            previous_peak: 0.,
            residual_ema: vec![0.; channels],
            tz_hist: [0; 25],
            holes: (rate >= 44100).then(|| HfHoles::new(rate)),
        }
    }
    pub fn push(&mut self, pcm: &[f32]) {
        // Source observations (spectrum edge, effective bits) always run; the click and dropout
        // heuristics only when the user enabled experimental findings.
        let behavioural = self.rules.experimental;
        for frame in pcm.chunks_exact(self.channels) {
            if let Some(holes) = &mut self.holes {
                holes.push(frame.iter().sum::<f32>() / self.channels as f32);
            }
            let peak = frame.iter().copied().map(f32::abs).fold(0., f32::max);
            if peak == 0. {
                if self.zero_start.is_none() && self.previous_peak > 0.01 {
                    self.zero_start = Some(self.frames);
                }
            } else if let Some(start) = self.zero_start.take() {
                let duration = (self.frames - start) as f64 / self.rate as f64;
                if behavioural
                    && (0.01..=2.).contains(&duration)
                    && peak > 0.01
                    && self.findings.len() < 100
                {
                    self.findings.push(Finding {code:"dropout_suspect".into(),message:"Thử nghiệm: đoạn zero tuyệt đối ngắn có biên nhảy; có thể là dropout hoặc chỉnh sửa chủ ý.".into(),start:Some(start as f64/self.rate as f64),end:Some(self.frames as f64/self.rate as f64)});
                }
            }
            for (ch, &x) in frame.iter().enumerate() {
                let [a, b] = self.previous[ch];
                let residual = (b - (a + x) / 2.).abs() as f64;
                let time = self.frames.saturating_sub(1) as f64 / self.rate as f64;
                let noise = self.residual_ema[ch];
                self.residual_ema[ch] += (residual - noise) * EMA_ALPHA;
                if behavioural
                    && self.frames >= 2
                    && residual > self.rules.click_residual
                    && residual > noise * CLICK_NOISE_FACTOR
                    && (a - x).abs() < self.rules.click_residual as f32 * 0.5
                    && time - self.last_click > 0.1
                    && self.findings.len() < 100
                {
                    self.findings.push(Finding {code:"click_suspect".into(),message:format!("Thử nghiệm: xung cô lập ở kênh {}, residual {:.3}; transient âm nhạc có thể cho dấu hiệu tương tự.",ch+1,residual),start:Some(time),end:Some(time+1./self.rate as f64)});
                    self.last_click = time;
                }
                self.previous[ch] = [b, x];
                if x.abs() > 0.0001 {
                    self.active += 1;
                    if (f64::from(x) * 32768. - (f64::from(x) * 32768.).round()).abs() < 1e-5 {
                        self.quantized += 1;
                    }
                    let v = f64::from(x) * 8388608.;
                    let r = v.round();
                    let tz = if (v - r).abs() < 0.01 && r != 0. {
                        (r as i64).trailing_zeros().min(24) as usize
                    } else {
                        0
                    };
                    self.tz_hist[tz] += 1;
                }
            }
            if peak != 0. {
                self.previous_peak = peak;
            }
            self.frames += 1;
        }
    }
    pub fn finish(self, meta: &Metadata, average: &[Vec<f32>]) -> Vec<Finding> {
        self.finish_with_observations(meta, average).0
    }
    pub fn finish_with_observations(
        mut self,
        meta: &Metadata,
        average: &[Vec<f32>],
    ) -> (Vec<Finding>, SourceObservations) {
        let mut observations = SourceObservations {
            active_samples: self.active,
            grid16_fraction: (self.active > 20000)
                .then(|| self.quantized as f64 / self.active as f64),
            hf_hole_fraction: self.holes.take().and_then(HfHoles::finish),
            ..Default::default()
        };
        if self.active > 20000 {
            // Largest t such that at least 99.999% of active samples are multiples of 2^t.
            let mut at_least = 0u64;
            let mut t = 0usize;
            for k in (0..=24).rev() {
                at_least += self.tz_hist[k];
                if at_least as f64 / self.active as f64 >= 0.99999 {
                    t = k;
                    break;
                }
            }
            observations.effective_bits = Some(24 - t as u32);
        }
        if let (Some(effective), Some(declared)) = (observations.effective_bits, meta.bit_depth)
            && declared > 16
            && effective + 4 <= declared.min(24)
        {
            self.findings.push(Finding {code:"quantization_grid".into(),message:format!("Thử nghiệm: mẫu chỉ dùng khoảng {effective} bit có nghĩa (≥99,999% mẫu nằm trên lưới lượng tử tương ứng) dù metadata khai báo {declared} bit. Đây là đặc điểm số đo, không chứng minh lịch sử nguồn/master."),start:None,end:None});
        }
        if self.frames as f64 / self.rate as f64 >= 5. && !average.is_empty() {
            let bins = average[0].len();
            let energy: Vec<f64> = (0..bins)
                .map(|i| average.iter().map(|c| 10f64.powf(c[i] as f64 / 10.)).sum())
                .collect();
            let total: f64 = energy.iter().skip(1).sum();
            if total > 1e-8 {
                let mut sum = 0.;
                let mut cutoff = 0.;
                for (i, p) in energy.iter().enumerate().skip(1) {
                    sum += p;
                    if sum >= total * 0.999999 {
                        cutoff = i as f64 * self.rate as f64 / (2. * (bins - 1) as f64);
                        break;
                    }
                }
                observations.bandwidth_hz = Some(cutoff);
                let db: Vec<f64> = energy.iter().map(|e| 10. * (e + 1e-20).log10()).collect();
                let cliff = spectral_cliff(&db, self.rate);
                observations.cliff_hz = cliff.map(|c| c.0);
                observations.cliff_drop_db = cliff.map(|c| c.1);
                let lossy_cliff = cliff.is_some_and(|(hz, _, _)| hz < LOSSY_CLIFF_HZ);
                if (cutoff < 18000. || lossy_cliff) && self.rate >= 44100 {
                    self.findings.push(Finding {code:"band_limit_observation".into(),message:format!("Thử nghiệm: 99,9999% năng lượng phổ trung bình dưới {:.0} Hz. Có thể do nguồn thu, nhạc cụ hoặc lọc phổ; chỉ là dấu hiệu để đối chiếu nguồn lossy.",cutoff),start:None,end:None});
                }
                let source = cliff.and_then(|(edge, _, knee)| {
                    upsample_source(self.rate, edge).or_else(|| upsample_source(self.rate, knee))
                });
                if self.rate > 48000 && (cutoff < 24000. || source.is_some()) {
                    let detail = match (cliff, source) {
                        (Some((hz, _, knee)), Some(s)) => format!(
                            " Vách phổ dốc tại {hz:.0} Hz (gối {knee:.0} Hz) khớp với nguồn {s} Hz."
                        ),
                        _ => String::new(),
                    };
                    self.findings.push(Finding {code:"upsample_suspect".into(),message:format!("Thử nghiệm: sample rate {} Hz nhưng năng lượng tập trung dưới {:.0} Hz.{detail} Có thể tương thích với upsample, cũng có thể là bản thu hợp lệ giới hạn dải tần.",self.rate,cutoff),start:None,end:None});
                }
            }
        }
        (self.findings, observations)
    }
}

const HOLE_FFT: usize = 4096;
/// A frame is a hole when its 16–20 kHz level is this far under the 90th percentile.
const HOLE_DEPTH_DB: f64 = 30.;
const HOLE_MIN_FRAMES: usize = 50;
/// Mean square of 2–8 kHz below this (about -70 dBFS) counts as silence.
const HOLE_ACTIVE_FLOOR: f64 = 1e-7;
/// A 90th percentile under this means there is no top band whose gaps could be measured.
const HOLE_BAND_FLOOR_DB: f64 = -90.;

/// How often the top band of the mono mix switches off while the music goes on. Lossy encoders
/// drop it frame by frame; a fixed low-pass filter does not.
struct HfHoles {
    plan: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// Turns summed bin power into mean square, allowing for the window.
    scale: f64,
    block: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    mid: std::ops::Range<usize>,
    high: std::ops::Range<usize>,
    /// 16–20 kHz level (dB) of every non-silent block.
    levels: Vec<f32>,
}

impl HfHoles {
    fn new(rate: u32) -> Self {
        let plan = RealFftPlanner::<f32>::new().plan_fft_forward(HOLE_FFT);
        let bin = |hz: f64| (hz * HOLE_FFT as f64 / f64::from(rate)).round() as usize;
        let window: Vec<f32> = (0..HOLE_FFT)
            .map(|i| {
                let phase = std::f64::consts::TAU * i as f64 / HOLE_FFT as f64;
                (0.5 - 0.5 * phase.cos()) as f32
            })
            .collect();
        let window_power: f64 = window.iter().map(|&w| f64::from(w * w)).sum();
        Self {
            spectrum: plan.make_output_vec(),
            plan,
            scale: 2. / (HOLE_FFT as f64 * window_power),
            window,
            block: Vec::with_capacity(HOLE_FFT),
            mid: bin(2000.)..bin(8000.),
            high: bin(16000.)..bin(20000.),
            levels: Vec::new(),
        }
    }

    fn push(&mut self, sample: f32) {
        self.block.push(sample);
        if self.block.len() < HOLE_FFT {
            return;
        }
        for (x, w) in self.block.iter_mut().zip(&self.window) {
            *x *= w;
        }
        if self
            .plan
            .process(&mut self.block, &mut self.spectrum)
            .is_ok()
        {
            let power = |band: &std::ops::Range<usize>| {
                self.spectrum[band.clone()]
                    .iter()
                    .map(|c| f64::from(c.norm_sqr()))
                    .sum::<f64>()
                    * self.scale
            };
            if power(&self.mid) > HOLE_ACTIVE_FLOOR {
                let level = 10. * (power(&self.high) + 1e-20).log10();
                self.levels.push(level as f32);
            }
        }
        self.block.clear();
    }

    fn finish(mut self) -> Option<f64> {
        if self.levels.len() < HOLE_MIN_FRAMES {
            return None;
        }
        self.levels.sort_by(f32::total_cmp);
        let usual = f64::from(self.levels[(self.levels.len() - 1) * 9 / 10]);
        if usual < HOLE_BAND_FLOOR_DB {
            return None;
        }
        let holes = self
            .levels
            .partition_point(|&v| f64::from(v) < usual - HOLE_DEPTH_DB);
        Some(holes as f64 / self.levels.len() as f64)
    }
}

/// A brick-wall edge below this frequency looks like a lossy encoder low-pass. Edges at 20 kHz
/// and above also occur in genuine CD-rate converter filters, so they are not reported.
const LOSSY_CLIFF_HZ: f64 = 19_500.;
const SOURCE_RATES: [u32; 6] = [32_000, 44_100, 48_000, 88_200, 96_000, 176_400];

/// Steepest brick-wall edge of an averaged power spectrum (`db[i]` = bin `i`, 0..=Nyquist).
/// The level must fall by at least 25 dB within ~1 kHz and stay at least 35 dB below the band
/// under the edge for the whole remaining spectrum, which natural roll-off does not do.
/// Returns the edge frequency (Hz), its local drop (dB) and the "knee": the first frequency up to
/// 6 kHz below the edge that is already 3 dB under the level there. Gentle resampler filters
/// (ffmpeg's default) roll off over several kHz, so the knee sits near the source Nyquist.
pub fn spectral_cliff(db: &[f64], rate: u32) -> Option<(f64, f64, f64)> {
    let bins = db.len();
    if bins < 64 || rate == 0 {
        return None;
    }
    let nyquist = rate as f64 / 2.;
    let hz = nyquist / (bins - 1) as f64;
    let mut prefix = vec![0.; bins + 1];
    for (i, v) in db.iter().enumerate() {
        prefix[i + 1] = prefix[i] + if v.is_finite() { *v } else { -200. };
    }
    let idx = |f: f64| ((f / hz).round().max(0.) as usize).min(bins - 1);
    let mean = |lo: f64, hi: f64| {
        let (a, b) = (idx(lo), idx(hi));
        (b > a).then(|| (prefix[b + 1] - prefix[a]) / (b - a + 1) as f64)
    };
    let step = hz.max(50.);
    let mut best: Option<(f64, f64)> = None;
    let mut f = 8_000.;
    while f < nyquist - 1_500. {
        if let (Some(below), Some(above), Some(tail)) = (
            mean(f - 700., f - 100.),
            mean(f + 100., f + 700.),
            mean(f + 100., nyquist - 50.),
        ) {
            let local = below - above;
            if local >= 25. && below - tail >= 35. && best.is_none_or(|(_, d)| local > d) {
                best = Some((f, local));
            }
        }
        f += step;
    }
    let (edge, drop) = best?;
    let knee = mean(edge - 6_000., edge - 4_000.)
        .and_then(|reference| {
            let mut g = edge - 6_000.;
            while g < edge {
                if mean(g - 150., g + 150.).is_some_and(|v| v < reference - 3.) {
                    return Some(g);
                }
                g += step;
            }
            None
        })
        .unwrap_or(edge);
    Some((edge, drop, knee))
}

/// Standard source rate below `rate` whose Nyquist matches an edge at `cliff_hz`
/// (anti-alias filters sit between about 82% and 100% of the source Nyquist).
pub fn upsample_source(rate: u32, cliff_hz: f64) -> Option<u32> {
    SOURCE_RATES
        .iter()
        .copied()
        .filter(|&s| s < rate)
        .filter(|&s| {
            let n = s as f64 / 2.;
            cliff_hz >= 0.82 * n && cliff_hz <= n + 500.
        })
        .min_by(|a, b| {
            let d = |s: &u32| (s.to_owned() as f64 / 2. - cliff_hz).abs();
            d(a).total_cmp(&d(b))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mono signal with a 4 kHz tone and an 18 kHz tone, each gated by time in seconds.
    fn holes(rate: u32, seconds: u32, mid: fn(f64) -> bool, high: fn(f64) -> bool) -> Option<f64> {
        let pcm: Vec<f32> = (0..rate * seconds)
            .map(|i| {
                let t = f64::from(i) / f64::from(rate);
                let tone = |hz: f64, on: bool| {
                    if on {
                        0.2 * (std::f64::consts::TAU * hz * t).sin()
                    } else {
                        0.
                    }
                };
                (tone(4000., mid(t)) + tone(18000., high(t))) as f32
            })
            .collect();
        let mut experimental = Experimental::new(rate, 1, Rules::default());
        experimental.push(&pcm);
        experimental
            .finish_with_observations(&Metadata::default(), &[])
            .1
            .hf_hole_fraction
    }

    #[test]
    fn a_steady_top_band_has_no_holes() {
        assert!(holes(44100, 20, |_| true, |_| true).unwrap() < 0.01);
    }

    #[test]
    fn a_top_band_that_switches_off_half_the_time_is_measured() {
        let fraction = holes(44100, 20, |_| true, |t| t % 2. < 1.).unwrap();
        assert!((0.35..0.6).contains(&fraction), "{fraction}");
    }

    #[test]
    fn silence_is_not_counted_as_a_hole() {
        let fraction = holes(44100, 20, |t| t < 10., |t| t < 10.).unwrap();
        assert!(fraction < 0.02, "{fraction}");
    }

    #[test]
    fn nothing_is_reported_without_a_top_band_or_enough_audio() {
        assert_eq!(holes(44100, 20, |_| true, |_| false), None);
        assert_eq!(holes(32000, 20, |_| true, |_| true), None);
        assert_eq!(holes(44100, 2, |_| true, |_| true), None);
    }
}
