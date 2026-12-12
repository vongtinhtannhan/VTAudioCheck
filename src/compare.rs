//! A/B comparison helpers: time alignment by cross-correlation, loudness matching and the
//! difference spectrogram.
use crate::{
    backend::{Backend, Cancel, DecodeOptions},
    dsp::Preview,
    model::Metadata,
};
use anyhow::{Result, bail};
use realfft::{RealFftPlanner, num_complex::Complex};

/// Rate and length of the mono signals used for alignment.
pub const ALIGN_RATE: u32 = 8000;
pub const ALIGN_SECONDS: f64 = 90.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alignment {
    /// `B[t] ≈ A[t + lag]`: positive when B lacks the first `lag` seconds that A has, negative
    /// when B has extra material (silence, count-in) at the start.
    pub lag_seconds: f64,
    /// Normalised correlation at the peak, 0‥1. Low values mean the files do not match.
    pub confidence: f64,
}

impl Alignment {
    /// `(a_start, b_start)` of the region both files share.
    pub fn starts(&self) -> (f64, f64) {
        if self.lag_seconds >= 0. {
            (self.lag_seconds, 0.)
        } else {
            (0., -self.lag_seconds)
        }
    }
}

/// First [`ALIGN_SECONDS`] of the file as mono at [`ALIGN_RATE`].
pub fn decode_mono(backend: &Backend, meta: &Metadata, cancel: &Cancel) -> Result<Vec<f32>> {
    let options = DecodeOptions {
        region: Some((0., ALIGN_SECONDS)),
        mono_rate: Some(ALIGN_RATE),
        ..Default::default()
    };
    let mut samples = Vec::new();
    backend.pcm_decode(meta, &options, cancel, |pcm| {
        samples.extend_from_slice(pcm);
        Ok(())
    })?;
    if samples.is_empty() {
        bail!("Không giải mã được tín hiệu để căn chỉnh");
    }
    Ok(samples)
}

/// Lag (in samples) maximising Σ a[n + lag]·b[n], found with an FFT cross-correlation.
pub fn estimate_lag(a: &[f32], b: &[f32], rate: u32) -> Option<Alignment> {
    if a.len() < 64 || b.len() < 64 {
        return None;
    }
    let n = (a.len() + b.len()).next_power_of_two();
    let mut planner = RealFftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(n);
    let inverse = planner.plan_fft_inverse(n);
    let transform = |x: &[f32]| -> Option<Vec<Complex<f32>>> {
        let mut input = vec![0f32; n];
        input[..x.len()].copy_from_slice(x);
        let mut output = forward.make_output_vec();
        forward.process(&mut input, &mut output).ok()?;
        Some(output)
    };
    let fa = transform(a)?;
    let fb = transform(b)?;
    let mut product: Vec<Complex<f32>> = fa.iter().zip(&fb).map(|(x, y)| x * y.conj()).collect();
    // The inverse transform of a real-signal spectrum has zero imaginary DC/Nyquist parts.
    product[0].im = 0.;
    if let Some(last) = product.last_mut() {
        last.im = 0.;
    }
    let mut correlation = vec![0f32; n];
    inverse.process(&mut product, &mut correlation).ok()?;
    // r[k] for k ≥ 0 lives at index k, for k < 0 at n + k.
    let (mut best, mut best_index) = (f32::MIN, 0usize);
    for (i, &v) in correlation.iter().enumerate() {
        let lag = if i <= n / 2 {
            i as i64
        } else {
            i as i64 - n as i64
        };
        if lag > a.len() as i64 || -lag > b.len() as i64 {
            continue;
        }
        if v > best {
            best = v;
            best_index = i;
        }
    }
    let lag = if best_index <= n / 2 {
        best_index as i64
    } else {
        best_index as i64 - n as i64
    };
    let energy = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    let norm = (energy(a) * energy(b)).sqrt().max(1e-12);
    Some(Alignment {
        lag_seconds: lag as f64 / f64::from(rate),
        // `inverse` is unnormalised: divide by n.
        confidence: (f64::from(best) / n as f64 / norm).clamp(0., 1.),
    })
}

/// dB gain to apply to A and B (both ≤ 0, only the louder one is attenuated) so that their
/// integrated loudness matches.
pub fn loudness_match(a_lufs: Option<f64>, b_lufs: Option<f64>) -> (f32, f32) {
    let (Some(a), Some(b)) = (a_lufs, b_lufs) else {
        return (1., 1.);
    };
    let linear = |db: f64| 10f64.powf(db.min(0.) / 20.) as f32;
    (linear(b - a), linear(a - b))
}

/// Largest difference shown at full colour intensity, in dB.
pub const DIFF_RANGE_DB: f32 = 24.;

/// RGBA image of `a - b` per time/frequency cell (same layout as [`Preview::pixels`]).
/// Red: A louder; blue: B louder; dark: equal. `None` when the grids do not match.
pub fn difference_image(a: &Preview, b: &Preview) -> Option<Vec<u8>> {
    if a.width != b.width
        || a.height != b.height
        || a.channels != b.channels
        || a.levels.len() != b.levels.len()
        || a.levels
            .iter()
            .zip(&b.levels)
            .any(|(x, y)| x.len() != y.len())
    {
        return None;
    }
    const NEUTRAL: [f32; 3] = [20., 26., 36.];
    const A_LOUDER: [f32; 3] = [236., 80., 60.];
    const B_LOUDER: [f32; 3] = [70., 140., 240.];
    let mut pixels = Vec::with_capacity(a.levels.iter().map(Vec::len).sum::<usize>() * 4);
    for (la, lb) in a.levels.iter().zip(&b.levels) {
        for (&x, &y) in la.iter().zip(lb) {
            // Cells below the noise floor in both files carry no information.
            let diff = if x < -120. && y < -120. { 0. } else { x - y };
            let amount = (diff.abs() / DIFF_RANGE_DB).clamp(0., 1.);
            let target = if diff >= 0. { A_LOUDER } else { B_LOUDER };
            for c in 0..3 {
                pixels.push((NEUTRAL[c] + (target[c] - NEUTRAL[c]) * amount) as u8);
            }
            pixels.push(255);
        }
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn noise(n: usize, seed: u32) -> Vec<f32> {
        let mut state = seed;
        (0..n)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                (state >> 8) as f32 / (1 << 24) as f32 - 0.5
            })
            .collect()
    }
    #[test]
    fn lag_is_recovered_in_both_directions() {
        let a = noise(16000, 7);
        // B starts 0.25 s into A.
        let b = a[2000..].to_vec();
        let l = estimate_lag(&a, &b, 8000).unwrap();
        assert!((l.lag_seconds - 0.25).abs() < 1e-9, "{l:?}");
        assert!(l.confidence > 0.5);
        assert_eq!(l.starts(), (0.25, 0.));
        // B has 0.125 s of leading silence.
        let mut c = vec![0f32; 1000];
        c.extend(&a);
        let l = estimate_lag(&a, &c, 8000).unwrap();
        assert!((l.lag_seconds + 0.125).abs() < 1e-9, "{l:?}");
        assert_eq!(l.starts(), (0., 0.125));
    }
    #[test]
    fn unrelated_signals_have_low_confidence() {
        let l = estimate_lag(&noise(8000, 1), &noise(8000, 99), 8000).unwrap();
        assert!(l.confidence < 0.1, "{l:?}");
    }
    #[test]
    fn only_the_louder_file_is_attenuated() {
        let (a, b) = loudness_match(Some(-8.), Some(-14.));
        assert!((a - 10f32.powf(-6. / 20.)).abs() < 1e-6);
        assert_eq!(b, 1.);
        assert_eq!(loudness_match(None, Some(-14.)), (1., 1.));
    }
}
