//! DR dynamic-range score, computed the way the DR14 meters do: for each channel, the second
//! highest 3-second block peak against the RMS of the loudest fifth of the blocks. Results can
//! differ by ±1 from other DR tools.
use serde::{Deserialize, Serialize};

const BLOCK_SECONDS: usize = 3;
/// Channels whose loud blocks are quieter than this (about -70 dBFS: digital silence or bare
/// dither) are not scored.
const SILENT_RMS: f64 = 3e-4;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DrResult {
    /// Average over the scored channels, rounded; the usual "DR12" number.
    pub score: u32,
    /// Unrounded value of each scored (non-silent) channel.
    pub per_channel: Vec<f64>,
}

#[derive(Clone, Default)]
struct Channel {
    sum_squares: f64,
    peak: f64,
    /// `(rms, peak)` of every completed block.
    blocks: Vec<(f64, f64)>,
}

pub struct DrMeter {
    channels: Vec<Channel>,
    block_frames: usize,
    frames_in_block: usize,
    /// Channel the next sample belongs to; chunks may end in the middle of a frame.
    next_channel: usize,
}

impl DrMeter {
    pub fn new(rate: u32, channels: usize) -> Self {
        Self {
            channels: vec![Channel::default(); channels.max(1)],
            block_frames: (rate as usize * BLOCK_SECONDS).max(1),
            frames_in_block: 0,
            next_channel: 0,
        }
    }

    /// Interleaved samples.
    pub fn push(&mut self, pcm: &[f32]) {
        for &sample in pcm {
            let value = if sample.is_finite() {
                f64::from(sample)
            } else {
                0.
            };
            let channel = &mut self.channels[self.next_channel];
            channel.sum_squares += value * value;
            channel.peak = channel.peak.max(value.abs());
            self.next_channel += 1;
            if self.next_channel == self.channels.len() {
                self.next_channel = 0;
                self.frames_in_block += 1;
                if self.frames_in_block == self.block_frames {
                    self.close_block();
                }
            }
        }
    }

    fn close_block(&mut self) {
        let frames = self.frames_in_block as f64;
        for channel in &mut self.channels {
            // The factor 2 makes a full-scale sine read 0 dB.
            let rms = (2. * channel.sum_squares / frames).sqrt();
            channel.blocks.push((rms, channel.peak));
            channel.sum_squares = 0.;
            channel.peak = 0.;
        }
        self.frames_in_block = 0;
    }

    /// `None` with fewer than two whole blocks or when every channel is silent. A trailing
    /// partial block is ignored.
    pub fn finish(self) -> Option<DrResult> {
        let per_channel: Vec<f64> = self.channels.iter().filter_map(channel_dr).collect();
        if per_channel.is_empty() {
            return None;
        }
        let mean = per_channel.iter().sum::<f64>() / per_channel.len() as f64;
        Some(DrResult {
            score: mean.round().max(0.) as u32,
            per_channel,
        })
    }
}

fn channel_dr(channel: &Channel) -> Option<f64> {
    let count = channel.blocks.len();
    if count < 2 {
        return None;
    }
    let mut rms: Vec<f64> = channel.blocks.iter().map(|b| b.0).collect();
    let mut peaks: Vec<f64> = channel.blocks.iter().map(|b| b.1).collect();
    rms.sort_by(|a, b| b.total_cmp(a));
    peaks.sort_by(|a, b| b.total_cmp(a));
    let loudest = (count / 5).max(1);
    let loud_rms = (rms[..loudest].iter().map(|r| r * r).sum::<f64>() / loudest as f64).sqrt();
    (loud_rms >= SILENT_RMS && peaks[1] > 0.).then(|| 20. * (peaks[1] / loud_rms).log10())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(amp: f32, seconds: usize) -> Vec<f32> {
        (0..44100 * seconds)
            .map(|i| amp * (i as f32 * 2. * std::f32::consts::PI * 1000. / 44100.).sin())
            .collect()
    }
    fn score(pcm: &[f32]) -> Option<u32> {
        let mut meter = DrMeter::new(44100, 1);
        for chunk in pcm.chunks(997) {
            meter.push(chunk)
        }
        meter.finish().map(|r| r.score)
    }

    #[test]
    fn steady_sine_has_no_dynamic_range() {
        assert_eq!(score(&tone(0.5, 12)), Some(0));
    }

    #[test]
    fn two_full_scale_spikes_over_a_quiet_sine_give_20() {
        let mut pcm = tone(0.1, 12);
        pcm[10] = 1.0;
        pcm[44100 * 3 + 10] = 1.0;
        assert_eq!(score(&pcm), Some(20));
    }

    #[test]
    fn silence_or_too_short_has_no_score() {
        assert_eq!(score(&vec![0.; 44100 * 12]), None);
        assert_eq!(score(&tone(0.5, 5)), None);
    }

    /// +-1 LSB of 16-bit noise: what a "silent" pregap or hidden track holds.
    fn dither(seconds: usize) -> Vec<f32> {
        (0..44100 * seconds)
            .map(|i| ((i * 7919 % 3) as f32 - 1.) / 32768.)
            .collect()
    }

    #[test]
    fn dithered_silence_has_no_score() {
        assert_eq!(score(&dither(20)), None);
    }

    #[test]
    fn a_very_quiet_recording_is_still_scored() {
        // -60 dBFS is quiet music, not silence.
        assert_eq!(score(&tone(0.001, 12)), Some(0));
    }

    #[test]
    fn a_silent_channel_does_not_drag_the_score_down() {
        let mut loud = tone(0.1, 12);
        loud[10] = 1.0;
        loud[44100 * 3 + 10] = 1.0;
        let stereo: Vec<f32> = loud.iter().flat_map(|&l| [l, 0.]).collect();
        let mut meter = DrMeter::new(44100, 2);
        // Odd chunk size: frames are split across calls.
        for chunk in stereo.chunks(1001) {
            meter.push(chunk)
        }
        let result = meter.finish().unwrap();
        assert_eq!(result.score, 20);
        assert_eq!(result.per_channel.len(), 1);
    }
}
