use crate::{
    backend::{Backend, Cancel},
    live::LiveTap,
    model::Metadata,
};
use anyhow::{Result, bail};
use rodio::{
    ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, Sample, SampleRate, Source,
    buffer::SamplesBuffer,
    cpal::traits::{DeviceTrait, HostTrait},
};
use std::{
    num::NonZero,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

/// An audio output of this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDevice {
    /// Stable identifier, saved in the settings.
    pub id: String,
    pub name: String,
}

fn describe(device: &rodio::cpal::Device) -> Option<OutputDevice> {
    Some(OutputDevice {
        id: device.id().ok()?.to_string(),
        name: device.description().ok()?.name().to_string(),
    })
}

/// The outputs currently connected. Asks the system, so call it off the UI thread.
pub fn output_devices() -> Vec<OutputDevice> {
    rodio::cpal::default_host()
        .output_devices()
        .map(|devices| devices.filter_map(|d| describe(&d)).collect())
        .unwrap_or_default()
}

/// The chosen device if it is still connected; `None` means "use the system default".
pub fn pick<'a>(wanted: Option<&str>, devices: &'a [OutputDevice]) -> Option<&'a OutputDevice> {
    let wanted = wanted?;
    devices.iter().find(|d| d.id == wanted)
}

fn open_device(wanted: &str) -> Option<MixerDeviceSink> {
    let device = rodio::cpal::default_host()
        .output_devices()
        .ok()?
        .find(|d| {
            let found: Vec<_> = describe(d).into_iter().collect();
            pick(Some(wanted), &found).is_some()
        })?;
    DeviceSinkBuilder::from_device(device)
        .ok()?
        .open_stream()
        .ok()
}

/// Opens the chosen output, or the default one when it is gone (`fell_back` is then set).
fn open_sink(wanted: Option<&str>, fell_back: &AtomicBool) -> Result<MixerDeviceSink> {
    if let Some(wanted) = wanted {
        if let Some(sink) = open_device(wanted) {
            return Ok(sink);
        }
        fell_back.store(true, Ordering::Relaxed);
    }
    Ok(DeviceSinkBuilder::open_default_sink()?)
}

#[derive(Default)]
pub struct PlaybackLevels {
    pub peak_l: AtomicU32,
    pub peak_r: AtomicU32,
}

impl PlaybackLevels {
    pub fn set(&self, l: f32, r: f32) {
        self.peak_l.store(l.to_bits(), Ordering::Relaxed);
        self.peak_r.store(r.to_bits(), Ordering::Relaxed);
    }
    pub fn get(&self) -> (f32, f32) {
        (
            f32::from_bits(self.peak_l.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_r.load(Ordering::Relaxed)),
        )
    }
}

pub struct Playback {
    cancel: Cancel,
    volume: Arc<AtomicU32>,
    /// Fixed per-playback gain (loudness matching in A/B comparison), applied on top of `volume`.
    gain: Arc<AtomicU32>,
    levels: Arc<PlaybackLevels>,
    tap: Arc<LiveTap>,
    sample_rate: u32,
    /// Set when the chosen output could not be opened and the default one is used.
    fell_back: Arc<AtomicBool>,
    /// Position in the source file where this playback began, in seconds.
    pub origin: f64,
    thread: Option<std::thread::JoinHandle<()>>,
    pub result: std::sync::mpsc::Receiver<Result<(), String>>,
}

impl Playback {
    pub fn start(meta: Metadata, start: f64, end: f64, volume: f32) -> Self {
        Self::start_with_gain(meta, start, end, volume, 1., None)
    }
    /// `device` is an [`OutputDevice::id`]; `None` plays on the system default.
    pub fn start_with_gain(
        meta: Metadata,
        start: f64,
        end: f64,
        volume: f32,
        gain: f32,
        device: Option<String>,
    ) -> Self {
        let fell_back = Arc::new(AtomicBool::new(false));
        let fell_back_thread = fell_back.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let tap = Arc::new(LiveTap::default());
        let tap_thread = tap.clone();
        let sample_rate = meta.sample_rate;
        let gain = Arc::new(AtomicU32::new(gain.clamp(0., 1.).to_bits()));
        let gain_thread = gain.clone();
        let stop = cancel.clone();
        let levels = Arc::new(PlaybackLevels::default());
        let levels_thread = levels.clone();
        let volume = Arc::new(AtomicU32::new(volume.clamp(0., 1.).to_bits()));
        let volume_thread = volume.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let result = play(
                &meta,
                (device.as_deref(), &fell_back_thread),
                (start, end),
                (volume_thread, gain_thread),
                &stop,
                levels_thread,
                tap_thread,
            )
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
        Self {
            cancel,
            volume,
            gain,
            levels,
            tap,
            sample_rate,
            fell_back,
            origin: start,
            thread: Some(thread),
            result: rx,
        }
    }
    /// True once, if the chosen output was missing and the default one is playing instead.
    pub fn took_fallback(&self) -> bool {
        self.fell_back.swap(false, Ordering::Relaxed)
    }
    /// Seconds of audio the output stage has consumed since `origin`.
    pub fn position(&self) -> f64 {
        self.tap.frames_played() as f64 / f64::from(self.sample_rate.max(1))
    }
    pub fn tap(&self) -> &Arc<LiveTap> {
        &self.tap
    }
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    pub fn levels(&self) -> (f32, f32) {
        let gain = f32::from_bits(self.volume.load(Ordering::Relaxed))
            * f32::from_bits(self.gain.load(Ordering::Relaxed));
        let (l, r) = self.levels.get();
        (l * gain, r * gain)
    }
    pub fn set_volume(&self, volume: f32) {
        if volume.is_finite() {
            self.volume
                .store(volume.clamp(0., 1.).to_bits(), Ordering::Relaxed);
        }
    }
    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop();
    }
}

fn play(
    meta: &Metadata,
    output: (Option<&str>, &AtomicBool),
    (start, end): (f64, f64),
    volumes: (Arc<AtomicU32>, Arc<AtomicU32>),
    cancel: &Cancel,
    levels: Arc<PlaybackLevels>,
    tap: Arc<LiveTap>,
) -> Result<()> {
    let (volume, gain) = volumes;
    if end <= start || start < 0. || !end.is_finite() {
        bail!("Vùng nghe không hợp lệ");
    }
    let stream = open_sink(output.0, output.1)?;
    let player = Player::connect_new(stream.mixer());
    let sync_volume = || apply_volume(&player, &volume, &gain);
    sync_volume();
    let backend = Backend::discover()?;
    let channels = meta.channels.max(1);
    let decoded = backend.pcm_region(meta, false, Some((start, end - start)), cancel, |pcm| {
        sync_volume();
        while player.len() >= 4 {
            sync_volume();
            if cancel.load(Ordering::Relaxed) {
                bail!("Đã dừng nghe");
            }
            std::thread::sleep(Duration::from_millis(30));
        }

        // Levels are measured as the output pulls samples (see `Metered`), not here: decoding
        // runs up to four chunks ahead of what is audible.
        player.append(Metered::new(
            SamplesBuffer::new(
                NonZero::new(channels as u16).unwrap(),
                NonZero::new(meta.sample_rate).unwrap(),
                pcm.to_vec(),
            ),
            levels.clone(),
            tap.clone(),
        ));
        Ok(())
    });
    if let Err(e) = decoded {
        player.stop();
        return Err(e);
    }
    while !player.empty() {
        sync_volume();
        if cancel.load(Ordering::Relaxed) {
            player.stop();
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    levels.set(0.0, 0.0);
    Ok(())
}

/// Wraps a queued buffer and publishes the sample peak of each ~20 ms block at the moment the
/// audio output consumes it, so the meters follow what is heard rather than what was decoded.
struct Metered {
    inner: SamplesBuffer,
    levels: Arc<PlaybackLevels>,
    tap: Arc<LiveTap>,
    /// Mono mix of the frames of the current block, handed to the live analyser.
    mono: Vec<f32>,
    frame_sum: f32,
    channels: usize,
    block_frames: usize,
    channel: usize,
    frames: usize,
    peak: [f32; 2],
}

impl Metered {
    fn new(inner: SamplesBuffer, levels: Arc<PlaybackLevels>, tap: Arc<LiveTap>) -> Self {
        let channels = usize::from(inner.channels().get());
        let block_frames = (inner.sample_rate().get() as usize / 50).max(1);
        Self {
            inner,
            levels,
            tap,
            mono: Vec::with_capacity(block_frames),
            frame_sum: 0.,
            channels,
            block_frames,
            channel: 0,
            frames: 0,
            peak: [0.; 2],
        }
    }
    fn publish(&mut self) {
        let right = if self.channels > 1 {
            self.peak[1]
        } else {
            self.peak[0]
        };
        self.levels.set(self.peak[0], right);
        self.tap.push_block(&self.mono, self.frames as u64);
        self.mono.clear();
        self.peak = [0.; 2];
        self.frames = 0;
    }
}

impl Iterator for Metered {
    type Item = Sample;
    fn next(&mut self) -> Option<Sample> {
        let Some(sample) = self.inner.next() else {
            if self.frames > 0 {
                self.publish();
            }
            return None;
        };
        if self.channel < 2 {
            self.peak[self.channel] = self.peak[self.channel].max(sample.abs());
        }
        self.frame_sum += sample;
        self.channel += 1;
        if self.channel == self.channels {
            self.channel = 0;
            self.mono.push(self.frame_sum / self.channels as f32);
            self.frame_sum = 0.;
            self.frames += 1;
            if self.frames >= self.block_frames {
                self.publish();
            }
        }
        Some(sample)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl Source for Metered {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

fn apply_volume(player: &Player, volume: &AtomicU32, gain: &AtomicU32) {
    player.set_volume(
        f32::from_bits(volume.load(Ordering::Relaxed))
            * f32::from_bits(gain.load(Ordering::Relaxed)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meters_follow_consumed_samples_not_queued_ones() {
        let levels = Arc::new(PlaybackLevels::default());
        // 20 ms blocks at 1000 Hz = 20 frames. Block 1 is quiet, block 2 is loud on L only.
        let mut pcm = vec![0.1f32; 2 * 20];
        pcm.extend((0..20).flat_map(|_| [0.8f32, 0.2]));
        let mut source = Metered::new(
            SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(1000).unwrap(), pcm),
            levels.clone(),
            Arc::new(LiveTap::default()),
        );
        assert_eq!(levels.get(), (0., 0.), "queuing must not move the meters");
        source.by_ref().take(2 * 20).for_each(drop);
        assert_eq!(levels.get(), (0.1, 0.1));
        source.by_ref().take(2 * 10).for_each(drop);
        assert_eq!(
            levels.get(),
            (0.1, 0.1),
            "half a block is not published yet"
        );
        source.by_ref().for_each(drop);
        assert_eq!(levels.get(), (0.8, 0.2));
    }
    #[test]
    fn mono_meter_feeds_both_needles() {
        let levels = Arc::new(PlaybackLevels::default());
        let source = Metered::new(
            SamplesBuffer::new(
                NonZero::new(1).unwrap(),
                NonZero::new(1000).unwrap(),
                vec![-0.5; 20],
            ),
            levels.clone(),
            Arc::new(LiveTap::default()),
        );
        source.for_each(drop);
        assert_eq!(levels.get(), (0.5, 0.5));
    }
    #[test]
    fn live_volume_changes_already_queued_audio_without_restarting() {
        let (player, mut output) = Player::new();
        let volume = AtomicU32::new(1.0_f32.to_bits());
        let gain = AtomicU32::new(1.0_f32.to_bits());
        player.append(SamplesBuffer::new(
            NonZero::new(1).unwrap(),
            NonZero::new(48000).unwrap(),
            vec![0.5; 48000],
        ));
        apply_volume(&player, &volume, &gain);
        let block: Vec<_> = output.by_ref().take(4800).collect();
        assert!(block.iter().any(|v| (*v - 0.5).abs() < 1e-5));
        volume.store(0.2_f32.to_bits(), Ordering::Relaxed);
        apply_volume(&player, &volume, &gain);
        let block: Vec<_> = output.by_ref().take(4800).collect();
        assert!((block.last().unwrap() - 0.1).abs() < 1e-5);
        volume.store(0.0_f32.to_bits(), Ordering::Relaxed);
        apply_volume(&player, &volume, &gain);
        let block: Vec<_> = output.by_ref().take(4800).collect();
        assert_eq!(*block.last().unwrap(), 0.0);
        assert!(
            !player.empty(),
            "the same queued source must still be playing"
        );
    }
}

#[cfg(test)]
mod position_tests {
    use super::*;
    #[test]
    fn consumed_frames_drive_the_position_and_the_live_tap() {
        let levels = Arc::new(PlaybackLevels::default());
        let tap = Arc::new(LiveTap::default());
        // 1000 Hz stereo, 100 frames; the tap receives the mono mix.
        let pcm: Vec<f32> = (0..100).flat_map(|_| [0.4f32, 0.2]).collect();
        let source = Metered::new(
            SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(1000).unwrap(), pcm),
            levels,
            tap.clone(),
        );
        source.for_each(drop);
        assert_eq!(tap.frames_played(), 100);
        let mut analyzer = crate::live::LiveAnalyzer::new();
        analyzer.update(&tap, 1000, 0.03);
        assert_eq!(analyzer.history.len(), 1);
    }
    #[test]
    fn gain_scales_the_player_volume() {
        let (player, _output) = Player::new();
        apply_volume(
            &player,
            &AtomicU32::new(0.5f32.to_bits()),
            &AtomicU32::new(0.5f32.to_bits()),
        );
        assert!((player.volume() - 0.25).abs() < 1e-6);
    }
}

#[cfg(test)]
mod device_tests {
    use super::*;

    fn device(id: &str) -> OutputDevice {
        OutputDevice {
            id: id.into(),
            name: format!("Device {id}"),
        }
    }

    #[test]
    fn the_chosen_device_is_used_while_it_exists() {
        let devices = [device("speakers"), device("usb-dac")];
        assert_eq!(
            pick(Some("usb-dac"), &devices).map(|d| d.id.as_str()),
            Some("usb-dac")
        );
    }

    #[test]
    fn an_unplugged_device_or_no_choice_means_the_default() {
        let devices = [device("speakers")];
        assert!(pick(Some("usb-dac"), &devices).is_none());
        assert!(pick(None, &devices).is_none());
    }
}
