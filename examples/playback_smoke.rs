use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};
use vt_audio_check::{backend::Backend, playback::Playback};
fn main() -> anyhow::Result<()> {
    let meta = Backend::discover()?.probe(
        std::path::Path::new("fixtures/test-tone.wav"),
        &Arc::new(AtomicBool::new(false)),
    )?;
    let playback = Playback::start(meta, 0., 0.3, 0.);
    playback
        .result
        .recv_timeout(Duration::from_secs(10))?
        .map_err(anyhow::Error::msg)?;
    println!("Audio output opened and 300 ms of zero-volume playback completed.");
    let devices = vt_audio_check::playback::output_devices();
    println!("{} output device(s) found.", devices.len());
    let backend = Backend::discover()?;
    let meta = backend.probe(
        std::path::Path::new("fixtures/test-tone.wav"),
        &Arc::new(AtomicBool::new(false)),
    )?;
    // Each listed device must open; a missing one must fall back to the default.
    let missing = (Some("no-such-device".to_string()), true);
    let listed = devices.iter().map(|d| (Some(d.id.clone()), false));
    for (device, expect_fallback) in listed.chain([missing]) {
        let playback = Playback::start_with_gain(meta.clone(), 0., 0.2, 0., 1., device.clone());
        playback
            .result
            .recv_timeout(Duration::from_secs(10))?
            .map_err(anyhow::Error::msg)?;
        let fell_back = playback.took_fallback();
        println!("{device:?}: fallback = {fell_back}");
        if expect_fallback {
            anyhow::ensure!(fell_back, "a missing device was not reported");
        }
    }
    Ok(())
}
