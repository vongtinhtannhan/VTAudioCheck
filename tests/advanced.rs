use std::{
    io::Write,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};
use vt_audio_check::{
    backend::Backend,
    config::{Display, Rules},
    detail,
    dsp::Meter,
    experimental::Experimental,
    model::Report,
    report,
};

fn source(path: &Path, rate: u32, channels: u16, seconds: u32, signal: impl Fn(u32, u16) -> f64) {
    let bytes = rate * seconds * channels as u32 * 2;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(bytes + 36).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&channels.to_le_bytes()).unwrap();
    f.write_all(&rate.to_le_bytes()).unwrap();
    f.write_all(&(rate * channels as u32 * 2).to_le_bytes())
        .unwrap();
    f.write_all(&(channels * 2).to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&bytes.to_le_bytes()).unwrap();
    for i in 0..rate * seconds {
        for ch in 0..channels {
            f.write_all(&((signal(i, ch).clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes())
                .unwrap();
        }
    }
}
fn tone(i: u32, rate: u32, hz: f64) -> f64 {
    (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin() * 0.5
}
fn cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
fn backend() -> Backend {
    Backend::discover().expect("Integration tests require FFmpeg/ffprobe")
}

#[test]
fn zoom_redecodes_selected_audio_and_four_k_export_has_real_columns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("regions.wav");
    source(&path, 48000, 2, 2, |i, _| {
        tone(i, 48000, if i < 48000 { 1000. } else { 4000. })
    });
    let meta = backend().probe(&path, &cancel()).unwrap();
    let display = Display {
        width: 3660,
        height: 512,
        logarithmic: true,
        ..Display::default()
    };
    let preview = detail::render(&meta, 1.1, 1.8, display, &cancel()).unwrap();
    assert!((preview.seconds - 0.7).abs() < 0.001);
    assert_eq!(preview.start, 1.1);
    assert_eq!(preview.width, 3660);
    let bins = &preview.average_spectrum[0];
    let peak = bins
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap()
        .0;
    assert!((peak as f64 * 48000. / 4096. - 4000.).abs() < 12.);
    assert!(
        bins[85] < bins[peak] - 30.,
        "the 1 kHz section must not leak into a 4 kHz-only region"
    );
    let mut report = Report::new(meta, 4096, "test".into());
    report.preview_complete = true;
    let png = dir.path().join("region.png");
    report::png(&png, &report, &preview.select_channel(Some(1)), false).unwrap();
    let image = image::open(&png).unwrap();
    assert_eq!(image.width(), 3840);
    assert_eq!(image.height(), 728);
    assert_eq!(preview.select_channel(Some(1)).channel_ids, vec![1]);
}

#[test]
fn configurable_silence_and_stereo_correlation() {
    let rules = Rules {
        silence_db: -30.,
        silence_seconds: 0.2,
        ..Rules::default()
    };
    let mut meter = Meter::with_rules(1000, 2, rules);
    let pcm: Vec<_> = (0..1000)
        .flat_map(|i| {
            let x = if i < 500 { 0.01 } else { 0.1 };
            [x, -x]
        })
        .collect();
    meter.push(&pcm);
    let result = meter.finish(String::new());
    assert!(result.findings.iter().any(|f| f.code == "silence"));
    assert!((result.correlation.unwrap() + 1.).abs() < 1e-9);
    assert!(!result.identical_channels);
}

#[test]
fn loudness_and_true_peak_agree_with_independent_rust_implementation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reference.wav");
    source(&path, 48000, 2, 12, |i, ch| {
        tone(i, 48000, if ch == 0 { 997. } else { 2003. }) * (0.2 + 0.8 * (i / 48000) as f64 / 12.)
    });
    let b = backend();
    let stop = cancel();
    let meta = b.probe(&path, &stop).unwrap();
    let mut reference = ebur128::EbuR128::new(
        2,
        48000,
        ebur128::Mode::I | ebur128::Mode::LRA | ebur128::Mode::TRUE_PEAK,
    )
    .unwrap();
    let mut meter = Meter::new(48000, 2);
    let log = b
        .pcm(&meta, true, &stop, |pcm| {
            reference.add_frames_f32(pcm).unwrap();
            meter.push(pcm);
            Ok(())
        })
        .unwrap();
    let result = meter.finish(log);
    assert!((result.integrated_lufs.unwrap() - reference.loudness_global().unwrap()).abs() < 0.2);
    let reference_tp = 20.
        * reference
            .true_peak(0)
            .unwrap()
            .max(reference.true_peak(1).unwrap())
            .log10();
    assert!((result.true_peak_dbtp.unwrap() - reference_tp).abs() < 0.3);
    assert!((result.loudness_range_lu.unwrap() - reference.loudness_range().unwrap()).abs() < 1.0);
}

#[test]
fn eight_channel_audio_is_preserved_without_downmixing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("surround.wav");
    source(&path, 48000, 8, 1, |i, ch| {
        tone(i, 48000, 500. + ch as f64 * 100.) * (ch + 1) as f64 / 8.
    });
    let b = backend();
    let meta = b.probe(&path, &cancel()).unwrap();
    assert_eq!(meta.channels, 8);
    let mut meter = Meter::new(meta.sample_rate, 8);
    let log = b
        .pcm(&meta, false, &cancel(), |p| {
            meter.push(p);
            Ok(())
        })
        .unwrap();
    let result = meter.finish(log);
    assert_eq!(result.channels.len(), 8);
    for ch in 0..8 {
        let expected = -9.0309 + 20. * ((ch + 1) as f64 / 8.).log10();
        assert!((result.channels[ch].rms_dbfs.unwrap() - expected).abs() < 0.02);
    }
}

#[test]
fn selectable_audio_stream_is_mapped_by_absolute_index() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    source(&a, 48000, 1, 1, |i, _| tone(i, 48000, 1000.));
    source(&b, 48000, 1, 1, |i, _| tone(i, 48000, 4000.));
    let backend = backend();
    let output = dir.path().join("streams.mka");
    assert!(
        vt_audio_check::backend::command(&backend.ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&a)
            .arg("-i")
            .arg(&b)
            .args(["-map", "0:a", "-map", "1:a", "-c:a", "flac"])
            .arg(&output)
            .status()
            .unwrap()
            .success()
    );
    let meta = backend.probe_stream(&output, Some(1), &cancel()).unwrap();
    assert_eq!(meta.streams.len(), 2);
    assert_eq!(meta.stream_index, 1);
    let p = detail::render(&meta, 0., 1., Display::default(), &cancel()).unwrap();
    let peak = p.average_spectrum[0]
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap()
        .0;
    assert!((peak as f64 * 48000. / 4096. - 4000.).abs() < 12.);
}

#[test]
fn experimental_clicks_detect_isolated_spikes_but_not_a_sine() {
    let rules = Rules {
        experimental: true,
        ..Rules::default()
    };
    let mut clean = Experimental::new(48000, 1, rules.clone());
    let mut broken = Experimental::new(48000, 1, rules);
    let pcm: Vec<_> = (0..48000).map(|i| tone(i, 48000, 1000.) as f32).collect();
    clean.push(&pcm);
    let mut with_click = pcm.clone();
    with_click[12000] = 1.;
    broken.push(&with_click);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meta.wav");
    source(&path, 48000, 1, 1, |i, _| tone(i, 48000, 1000.));
    let meta = backend().probe(&path, &cancel()).unwrap();
    assert!(
        !clean
            .finish(&meta, &[])
            .iter()
            .any(|f| f.code == "click_suspect")
    );
    assert!(
        broken
            .finish(&meta, &[])
            .iter()
            .any(|f| f.code == "click_suspect")
    );
}

#[test]
fn logarithmic_axis_is_monotonic_and_invertible() {
    let d = Display {
        logarithmic: true,
        ..Display::default()
    };
    for f in [20., 100., 1000., 10000., 24000.] {
        let p = d.fraction_at(f, 48000);
        assert!((d.hz_at(p, 48000) - f).abs() < 0.02);
    }
}

#[test]
fn ebu_lra_step_signal_matches_published_test_case() {
    // EBU Tech 3342 test 1: stereo 1 kHz peak -20 dBFS for 20 s, then -30 for 20 s; LRA 10 +/-1 LU.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lra.wav");
    source(&path, 48000, 2, 40, |i, _| {
        tone(i, 48000, 1000.) * if i < 20 * 48000 { 0.2 } else { 0.0632455532 }
    });
    let b = backend();
    let stop = cancel();
    let meta = b.probe(&path, &stop).unwrap();
    let mut meter = Meter::new(48000, 2);
    let log = b
        .pcm(&meta, true, &stop, |p| {
            meter.push(p);
            Ok(())
        })
        .unwrap();
    let result = meter.finish(log);
    assert!((result.loudness_range_lu.unwrap() - 10.).abs() <= 1.);
}

#[test]
fn cache_round_trip_history_and_content_hash_invalidation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cached.wav");
    let profile = dir.path().join("profile");
    std::fs::create_dir(&profile).unwrap();
    source(&path, 48000, 1, 1, |i, _| tone(i, 48000, 1000.));
    let original_time = std::fs::metadata(&path).unwrap().modified().unwrap();
    let settings = vt_audio_check::config::Settings {
        strong_hash: true,
        ..Default::default()
    };
    std::fs::write(
        profile.join("settings.json"),
        serde_json::to_vec(&settings).unwrap(),
    )
    .unwrap();
    let cli = env!("CARGO_BIN_EXE_vt-audio-check-cli");
    let run = |folder: &str| {
        let output = std::process::Command::new(cli)
            .env("VT_AUDIO_DATA_DIR", &profile)
            .args(["analyze"])
            .arg(&path)
            .arg("--out")
            .arg(dir.path().join(folder))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run("first");
    let cache_files = || {
        std::fs::read_dir(profile.join("cache"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "gz"))
            .map(|e| e.path())
            .collect::<Vec<_>>()
    };
    let first = cache_files();
    assert_eq!(first.len(), 1);
    // A cache hit must not rewrite the bundle. Compare bytes, not mtime: reading a bundle
    // deliberately refreshes its mtime so the cache trims least-recently-used entries.
    let cache_bytes = std::fs::read(&first[0]).unwrap();
    let cache_stamp = std::fs::metadata(&first[0]).unwrap().modified().unwrap();
    run("second");
    assert_eq!(cache_files().len(), 1);
    assert_eq!(cache_bytes, std::fs::read(&first[0]).unwrap());
    assert!(
        std::fs::metadata(&first[0]).unwrap().modified().unwrap() >= cache_stamp,
        "a cache hit marks the bundle as recently used"
    );
    let historical: Vec<vt_audio_check::storage::History> =
        serde_json::from_slice(&std::fs::read(profile.join("history.json")).unwrap()).unwrap();
    assert_eq!(historical.len(), 1);
    assert!(historical[0].report.deep.is_some());
    source(&path, 48000, 1, 1, |i, _| tone(i, 48000, 4000.) * 0.5);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(original_time))
        .unwrap();
    run("changed");
    assert_eq!(
        cache_files().len(),
        2,
        "full content hashing must detect same-size, same-mtime replacement"
    );
    let changed: Vec<Report> =
        serde_json::from_slice(&std::fs::read(dir.path().join("changed/cached.json")).unwrap())
            .unwrap();
    assert!(
        (changed[0].deep.as_ref().unwrap().channels[0]
            .sample_peak_dbfs
            .unwrap()
            + 12.0412)
            .abs()
            < 0.01
    );
}

#[test]
fn experimental_bandwidth_observation_exposes_legitimate_lowpass_false_positive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legitimate-tone.wav");
    source(&path, 48000, 1, 6, |i, _| tone(i, 48000, 1000.));
    let meta = backend().probe(&path, &cancel()).unwrap();
    let pcm: Vec<_> = (0..6 * 48000)
        .map(|i| tone(i, 48000, 1000.) as f32)
        .collect();
    let mut spectrum = vt_audio_check::dsp::Spectrogram::new(48000, 1, 4096, Some(6.));
    spectrum.push(&pcm);
    spectrum.finish();
    let mut observer = Experimental::new(
        48000,
        1,
        Rules {
            experimental: true,
            ..Default::default()
        },
    );
    observer.push(&pcm);
    let (findings, observations) =
        observer.finish_with_observations(&meta, &spectrum.snapshot().average_spectrum);
    assert!(observations.bandwidth_hz.is_some_and(|hz| hz < 18000.));
    assert!(
        findings.iter().any(|f| f.code == "band_limit_observation"),
        "a genuine tone also has narrow bandwidth; this test prevents treating the heuristic as proof of lossy source"
    );
}

#[test]
fn quantization_observations_distinguish_padding_from_off_grid_samples_and_silence() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("grid.wav");
    source(&path, 96000, 1, 1, |i, _| tone(i, 96000, 1000.));
    let mut meta = backend().probe(&path, &cancel()).unwrap();
    meta.bit_depth = Some(24);
    for (offset, expected) in [(0., true), (1. / 8388608., false)] {
        let pcm: Vec<f32> = (0..96000)
            .map(|i| ((tone(i, 96000, 1000.) * 32768.).round() / 32768. + offset) as f32)
            .collect();
        let mut observer = Experimental::new(96000, 1, Rules::default());
        observer.push(&pcm);
        let (findings, observations) = observer.finish_with_observations(&meta, &[]);
        assert_eq!(
            findings.iter().any(|f| f.code == "quantization_grid"),
            expected
        );
        assert!(observations.grid16_fraction.is_some());
        assert!(observations.bandwidth_hz.is_none());
    }
    let mut observer = Experimental::new(96000, 1, Rules::default());
    observer.push(&vec![0.; 96000]);
    let (findings, observations) = observer.finish_with_observations(&meta, &[]);
    assert!(findings.is_empty());
    assert!(observations.grid16_fraction.is_none());
    assert_eq!(observations.active_samples, 0);
}

fn synthetic_db(rate: u32, bins: usize, edge: f64, width: f64) -> Vec<f64> {
    let hz = rate as f64 / 2. / (bins - 1) as f64;
    (0..bins)
        .map(|i| {
            let f = i as f64 * hz;
            // Gently sloping passband, then a linear-in-dB roll-off of `width` Hz to a -110 dB floor.
            let level = -20. - f / 2000.;
            let t = ((f - edge) / width).clamp(0., 1.);
            level * (1. - t) + -110. * t
        })
        .collect()
}

#[test]
fn spectral_cliff_finds_brick_walls_but_not_natural_rolloff() {
    use vt_audio_check::experimental::{spectral_cliff, upsample_source};
    // Sharp 44.1k-style edge inside a 96 kHz file.
    let sharp = synthetic_db(96000, 2049, 21500., 400.);
    let (edge, drop, _) = spectral_cliff(&sharp, 96000).unwrap();
    assert!((edge - 21700.).abs() < 700. && drop > 25.);
    assert_eq!(upsample_source(96000, edge), Some(44100));
    // Wide (swr-like) roll-off is matched through the knee.
    let mut soft = synthetic_db(96000, 2049, 25500., 400.);
    for (i, v) in soft.iter_mut().enumerate() {
        let f = i as f64 * 48000. / 2048.;
        if (20000. ..25500.).contains(&f) {
            *v -= (f - 20000.) / 5500. * 35.;
        }
    }
    let (edge, _, knee) = spectral_cliff(&soft, 96000).unwrap();
    assert!(upsample_source(96000, edge).is_some() || upsample_source(96000, knee).is_some());
    // A smooth 12 dB/oct style roll-off to 48 kHz is a normal recording, not an edge.
    let natural: Vec<f64> = (0..2049)
        .map(|i| -20. - 80. * (i as f64 / 2048.).powf(0.7))
        .collect();
    assert!(spectral_cliff(&natural, 96000).is_none());
    // Edges at or above 20 kHz are not lossy evidence; sources must be below the file rate.
    assert_eq!(upsample_source(44100, 21500.), None);
    assert_eq!(upsample_source(96000, 30000.), None);
}

#[test]
fn effective_bits_survive_gain_and_ignore_float_noise() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bits.wav");
    source(&path, 96000, 1, 1, |i, _| tone(i, 96000, 1000.));
    let mut meta = backend().probe(&path, &cancel()).unwrap();
    meta.bit_depth = Some(24);
    // 16-bit material attenuated by exactly 0.5 sits on a 17-bit grid.
    let half: Vec<f32> = (0..96000)
        .map(|i| (((tone(i, 96000, 1000.) * 32768.).round() / 32768.) * 0.5) as f32)
        .collect();
    let mut observer = Experimental::new(96000, 1, Rules::default());
    observer.push(&half);
    let (findings, obs) = observer.finish_with_observations(&meta, &[]);
    assert_eq!(obs.effective_bits, Some(17));
    assert!(findings.iter().any(|f| f.code == "quantization_grid"));
    // Dense full-resolution samples are reported as 24 bit and not flagged.
    let dense: Vec<f32> = (0..96000)
        .map(|i| (tone(i, 96000, 997.) * 0.5) as f32)
        .collect();
    let mut observer = Experimental::new(96000, 1, Rules::default());
    observer.push(&dense);
    let (findings, obs) = observer.finish_with_observations(&meta, &[]);
    assert_eq!(obs.effective_bits, Some(24));
    assert!(!findings.iter().any(|f| f.code == "quantization_grid"));
}

#[test]
fn clicks_must_stand_out_from_broadband_noise() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noise.wav");
    source(&path, 48000, 1, 1, |i, _| tone(i, 48000, 1000.));
    let meta = backend().probe(&path, &cancel()).unwrap();
    let mut seed = 12345u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 8388608. - 1.
    };
    let pcm: Vec<f32> = (0..48000 * 3).map(|_| noise() * 0.5).collect();
    let rules = Rules {
        experimental: true,
        ..Default::default()
    };
    let mut observer = Experimental::new(48000, 1, rules);
    observer.push(&pcm);
    let findings = observer.finish(&meta, &[]);
    assert!(
        findings
            .iter()
            .filter(|f| f.code == "click_suspect")
            .count()
            < 3,
        "white noise must not produce a stream of click findings"
    );
}
