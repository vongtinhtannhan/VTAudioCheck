//! Measurements derived from a finished spectrogram rather than from the PCM stream.
use crate::{dsp::Preview, model::Finding};

/// Points kept in `DeepResult::bandwidth_timeline`.
pub const TIMELINE_POINTS: usize = 256;
/// Columns quieter than this (dBFS, loudest cell) are treated as silent.
const ACTIVE_DB: f32 = -60.;

/// Highest active frequency (Hz) for every image column, plus findings for stretches whose
/// bandwidth falls well below the file's usual bandwidth.
///
/// A cell counts as active when it is within 70 dB of the column's loudest cell (and above
/// −85 dBFS), so the reading follows the signal's own dynamic range rather than a fixed
/// floor. It is an observation of the spectrum, not a statement about lossy origin.
pub fn bandwidth_timeline(preview: &Preview) -> (Vec<f32>, Vec<Finding>) {
    let (width, channels) = (preview.width, preview.channels.max(1));
    if width == 0 || preview.levels.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let height = preview.levels[0].len() / width;
    if height < 2 {
        return (Vec::new(), Vec::new());
    }
    let mut per_column = vec![0f32; width];
    for (x, slot) in per_column.iter_mut().enumerate() {
        let level = |ch: usize, y: usize| preview.levels[ch][y * width + x];
        let peak = (0..channels)
            .flat_map(|ch| (0..height).map(move |y| (ch, y)))
            .map(|(ch, y)| level(ch, y))
            .fold(f32::NEG_INFINITY, f32::max);
        if peak < ACTIVE_DB {
            continue;
        }
        let cutoff = (peak - 70.).max(-85.);
        // Row 0 is the highest frequency.
        if let Some(row) = (0..height).find(|&y| (0..channels).any(|ch| level(ch, y) > cutoff)) {
            let fraction = (height - 1 - row) as f32 / (height - 1) as f32;
            *slot = preview.display.hz_at(fraction, preview.sample_rate);
        }
    }
    let mut active: Vec<f32> = per_column.iter().copied().filter(|v| *v > 0.).collect();
    let mut findings = Vec::new();
    if active.len() >= 16 {
        active.sort_by(f32::total_cmp);
        let typical = active[active.len() * 8 / 10];
        let min_columns = (width * 3 / 100).max(8);
        let mut run_start: Option<usize> = None;
        let close = |from: usize, to: usize, findings: &mut Vec<Finding>| {
            if to - from >= min_columns && findings.len() < 20 {
                let seconds = |x: usize| preview.start + x as f64 / width as f64 * preview.extent;
                let low = per_column[from..to]
                    .iter()
                    .copied()
                    .filter(|v| *v > 0.)
                    .fold(f32::MAX, f32::min);
                findings.push(Finding {
                    code: "bandwidth_drop".into(),
                    message: format!(
                        "Dải tần tối đa tụt xuống ~{:.1} kHz (thường ~{:.1} kHz): đoạn này có thể đến từ nguồn khác, bị lọc hoặc nén mạnh hơn.",
                        low / 1000.,
                        typical / 1000.
                    ),
                    start: Some(seconds(from)),
                    end: Some(seconds(to)),
                });
            }
        };
        for (x, &value) in per_column.iter().enumerate() {
            let low = value > 0. && value < typical * 0.6;
            match (low, run_start) {
                (true, None) => run_start = Some(x),
                (false, Some(from)) if value > 0. => {
                    close(from, x, &mut findings);
                    run_start = None;
                }
                _ => {}
            }
        }
        if let Some(from) = run_start {
            close(from, width, &mut findings);
        }
    }
    let group = width.div_ceil(TIMELINE_POINTS).max(1);
    let timeline = per_column
        .chunks(group)
        .map(|chunk| {
            let active: Vec<f32> = chunk.iter().copied().filter(|v| *v > 0.).collect();
            if active.is_empty() {
                0.
            } else {
                active.iter().sum::<f32>() / active.len() as f32
            }
        })
        .collect();
    (timeline, findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::Spectrogram;

    #[test]
    fn narrowing_bandwidth_is_reported_with_its_time_range() {
        let rate = 48000u32;
        let mut state = 12345u32;
        let pcm: Vec<f32> = (0..rate * 6)
            .map(|i| {
                if i < rate * 3 {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    ((state >> 8) as f32 / (1 << 24) as f32 - 0.5) * 0.5
                } else {
                    ((std::f64::consts::TAU * 1000. * f64::from(i) / f64::from(rate)).sin() * 0.5)
                        as f32
                }
            })
            .collect();
        let mut spectrum = Spectrogram::new(rate, 1, 4096, Some(6.));
        spectrum.push(&pcm);
        spectrum.finish();
        let (timeline, findings) = bandwidth_timeline(&spectrum.snapshot());
        assert!(timeline.len() <= TIMELINE_POINTS && timeline.len() > 100);
        assert!(timeline[10] > 15000., "{}", timeline[10]);
        assert!(
            timeline[timeline.len() - 10] < 5000.,
            "{}",
            timeline[timeline.len() - 10]
        );
        let drop = findings
            .iter()
            .find(|f| f.code == "bandwidth_drop")
            .expect("drop reported");
        assert!((drop.start.unwrap() - 3.).abs() < 0.3, "{drop:?}");
        assert!((drop.end.unwrap() - 6.).abs() < 0.3, "{drop:?}");
    }

    #[test]
    fn steady_bandwidth_reports_nothing() {
        let rate = 48000u32;
        let pcm: Vec<f32> = (0..rate * 4)
            .map(|i| {
                ((std::f64::consts::TAU * 3000. * f64::from(i) / f64::from(rate)).sin() * 0.5)
                    as f32
            })
            .collect();
        let mut spectrum = Spectrogram::new(rate, 1, 4096, Some(4.));
        spectrum.push(&pcm);
        spectrum.finish();
        assert!(bandwidth_timeline(&spectrum.snapshot()).1.is_empty());
    }
}
