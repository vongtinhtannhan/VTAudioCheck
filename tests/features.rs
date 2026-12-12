//! End-to-end checks of the measurement features added on top of the original pipeline. They
//! only need WAV sources (written here) except the FLAC test, which skips itself when the
//! available FFmpeg cannot encode FLAC.
use std::{
    io::Write,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};
use vt_audio_check::{
    backend::{Backend, DecodeOptions},
    compare,
    config::Rules,
    dsp::Meter,
    integrity,
    model::{DeepResult, IntegrityStatus},
};

fn write_wav(path: &Path, rate: u32, channels: u16, frames: &[Vec<f32>]) {
    let count = frames.len() as u32;
    let bytes = count * channels as u32 * 2;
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
    for frame in frames {
        for v in frame {
            f.write_all(&((v.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes())
                .unwrap();
        }
    }
}

fn cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

fn backend() -> Backend {
    Backend::discover().expect("Integration tests require FFmpeg/ffprobe")
}

/// Decodes `path` with the EBU R128 pass and runs the meter exactly like the worker does.
fn deep(path: &Path) -> DeepResult {
    let backend = backend();
    let meta = backend.probe(path, &cancel()).unwrap();
    let mut meter = Meter::with_rules(meta.sample_rate, meta.channels, Rules::default());
    let output = backend
        .pcm_decode(
            &meta,
            &DecodeOptions {
                deep: true,
                ..Default::default()
            },
            &cancel(),
            |pcm| {
                meter.push(pcm);
                Ok(())
            },
        )
        .unwrap();
    assert!(
        !output.loudness.is_empty(),
        "no per-frame loudness parsed from the log"
    );
    meter.finish_with(output.log, &output.loudness)
}

fn sine(i: usize, rate: u32, hz: f64, amplitude: f64) -> f32 {
    ((std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin() * amplitude) as f32
}

#[test]
fn loudness_curve_clipping_regions_and_true_peak_regions_are_timed() {
    let rate = 48000u32;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clipped.wav");
    // 8 s stereo: quiet, a hard-clipped second at 3–4 s, quiet again.
    let frames: Vec<Vec<f32>> = (0..rate as usize * 8)
        .map(|i| {
            let loud = (rate as usize * 3..rate as usize * 4).contains(&i);
            let v = sine(i, rate, 440., if loud { 2.0 } else { 0.1 });
            vec![v, v]
        })
        .collect();
    write_wav(&path, rate, 2, &frames);
    let result = deep(&path);

    assert!(
        result.loudness_series.len() >= 70,
        "{}",
        result.loudness_series.len()
    );
    let end = result.loudness_series.last().unwrap().t;
    assert!((end - 8.0).abs() < 0.3, "series ends at {end}");
    let max_s = result.max_short_term_lufs.expect("short-term maximum");
    assert!(max_s > -12. && max_s < 0., "{max_s}");
    assert!(result.plr_db.is_some() && result.psr_db.is_some());

    let clipping: Vec<_> = result
        .findings
        .iter()
        .filter(|f| f.code == "clipping")
        .collect();
    assert!(!clipping.is_empty(), "no clipping region found");
    let (start, stop) = (
        clipping[0].start.unwrap(),
        clipping.last().unwrap().end.unwrap(),
    );
    assert!((2.9..3.3).contains(&start), "clipping starts at {start}");
    assert!(stop > 3.7 && stop <= 4.1, "clipping ends at {stop}");
    // A square-ish wave at full scale also overshoots between samples.
    assert!(
        result
            .findings
            .iter()
            .any(|f| f.code == "intersample_clip" || f.code == "true_peak_region"),
        "no true-peak region reported"
    );
    // Silent-to-audible timing of the file edges.
    assert!(result.leading_silence_seconds.unwrap() < 0.05);
}

#[test]
fn stuck_samples_and_band_limited_fake_stereo_are_reported() {
    let rate = 48000u32;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stereo.wav");
    // 300 Hz identical on both channels; 5 kHz in quadrature (really stereo). Frames 2.0–2.1 s
    // of the left channel are stuck at one value.
    let frames: Vec<Vec<f32>> = (0..rate as usize * 4)
        .map(|i| {
            let t = i as f64 / f64::from(rate);
            let low = sine(i, rate, 300., 0.2);
            let l = low + (std::f64::consts::TAU * 5000. * t).sin() as f32 * 0.2;
            let r = low + (std::f64::consts::TAU * 5000. * t).cos() as f32 * 0.2;
            let stuck = (rate as usize * 2..rate as usize * 2 + 4800).contains(&i);
            vec![if stuck { 0.123 } else { l }, r]
        })
        .collect();
    write_wav(&path, rate, 2, &frames);
    let result = deep(&path);

    let stuck = result
        .findings
        .iter()
        .find(|f| f.code == "stuck_samples")
        .expect("stuck samples not reported");
    assert!((stuck.start.unwrap() - 2.0).abs() < 0.01, "{stuck:?}");
    assert!((stuck.end.unwrap() - 2.1).abs() < 0.02, "{stuck:?}");

    assert_eq!(result.band_correlation.len(), 4);
    // The stuck stretch lowers the 300 Hz correlation a little, so allow some margin.
    assert!(
        result.band_correlation[1].unwrap() > 0.9,
        "{:?}",
        result.band_correlation
    );
    assert!(
        result.band_correlation[2].unwrap().abs() < 0.6,
        "{:?}",
        result.band_correlation
    );
}

#[test]
fn time_alignment_finds_a_delayed_copy_through_the_real_decoder() {
    let rate = 44100u32;
    let dir = tempfile::tempdir().unwrap();
    let mut state = 99u32;
    let noise: Vec<f32> = (0..rate as usize * 6)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 8) as f32 / (1 << 24) as f32 - 0.5) * 0.6
        })
        .collect();
    let a_path = dir.path().join("a.wav");
    let b_path = dir.path().join("b.wav");
    write_wav(
        &a_path,
        rate,
        1,
        &noise.iter().map(|v| vec![*v]).collect::<Vec<_>>(),
    );
    // B = A preceded by half a second of silence.
    let mut delayed = vec![vec![0f32]; rate as usize / 2];
    delayed.extend(noise.iter().map(|v| vec![*v]));
    write_wav(&b_path, rate, 1, &delayed);

    let backend = backend();
    let a_meta = backend.probe(&a_path, &cancel()).unwrap();
    let b_meta = backend.probe(&b_path, &cancel()).unwrap();
    let a = compare::decode_mono(&backend, &a_meta, &cancel()).unwrap();
    let b = compare::decode_mono(&backend, &b_meta, &cancel()).unwrap();
    // 6 s at 8 kHz (resampled from 44.1 kHz by the decoder).
    assert!((a.len() as i64 - 48000).abs() < 400, "{}", a.len());
    let alignment = compare::estimate_lag(&a, &b, compare::ALIGN_RATE).unwrap();
    assert!((alignment.lag_seconds + 0.5).abs() < 0.01, "{alignment:?}");
    assert!(alignment.confidence > 0.3, "{alignment:?}");
    assert_eq!(alignment.starts().0, 0.);
}

#[test]
fn flac_md5_matches_and_a_damaged_file_fails() {
    let rate = 44100u32;
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("source.wav");
    let flac = dir.path().join("source.flac");
    let mut state = 7u32;
    let frames: Vec<Vec<f32>> = (0..rate as usize * 3)
        .map(|i| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((state >> 8) as f32 / (1 << 24) as f32 - 0.5) * 0.05;
            vec![
                sine(i, rate, 330., 0.4) + noise,
                sine(i, rate, 550., 0.3) - noise,
            ]
        })
        .collect();
    write_wav(&wav, rate, 2, &frames);
    let backend = backend();
    let encoded = vt_audio_check::backend::command(&backend.ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(&wav)
        .args(["-c:a", "flac"])
        .arg(&flac)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !encoded {
        eprintln!("skipped: this FFmpeg cannot encode FLAC");
        return;
    }
    let meta = backend.probe(&flac, &cancel()).unwrap();
    let embedded = integrity::flac_embedded_md5(&flac);
    let good = integrity::check(&backend, &meta, &cancel()).unwrap();
    match embedded {
        Some(_) => {
            assert_eq!(good.status, IntegrityStatus::Pass, "{good:?}");
            assert_eq!(good.embedded_md5, good.decoded_md5);
        }
        None => assert_ne!(good.status, IntegrityStatus::Fail, "{good:?}"),
    }
    // Damage audio bytes in the middle of the file.
    let mut bytes = std::fs::read(&flac).unwrap();
    let middle = bytes.len() / 2;
    for byte in &mut bytes[middle..middle + 64] {
        *byte ^= 0xA5;
    }
    let damaged = dir.path().join("damaged.flac");
    std::fs::write(&damaged, bytes).unwrap();
    let meta = backend.probe(&damaged, &cancel()).unwrap();
    let bad = integrity::check(&backend, &meta, &cancel()).unwrap();
    assert_eq!(bad.status, IntegrityStatus::Fail, "{bad:?}");
}

#[test]
fn csv_ends_with_the_source_verdict_columns() {
    use vt_audio_check::model::{DeepResult, Metadata, Report};
    let meta = Metadata {
        path: "a.mp3".into(),
        codec: "mp3".into(),
        sample_rate: 44100,
        channels: 2,
        ..Default::default()
    };
    let mut done = Report::new(meta.clone(), 4096, "t".into());
    done.deep = Some(DeepResult {
        dr: Some(vt_audio_check::dr::DrResult {
            score: 12,
            per_channel: vec![12.3],
        }),
        ..Default::default()
    });
    let pending = Report::new(meta, 4096, "t".into());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.csv");
    vt_audio_check::report::csv(&path, &[&done, &pending]).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert!(lines[0].ends_with("analyzed_at_unix,source_verdict,source_verdict_label,dr_score"));
    assert!(lines[1].ends_with("\"lossy\",\"File nén lossy\",\"12\""));
    assert!(lines[2].ends_with("\"\",\"\",\"\""));
}

#[test]
fn a_deep_result_saved_without_a_dr_score_still_loads() {
    use vt_audio_check::model::DeepResult;
    let mut value = serde_json::to_value(DeepResult::default()).unwrap();
    value.as_object_mut().unwrap().remove("dr");
    let loaded: DeepResult = serde_json::from_value(value).unwrap();
    assert!(loaded.dr.is_none());
}

#[test]
fn csv_keeps_negative_numbers_as_numbers_but_still_blocks_formulas() {
    use vt_audio_check::cue::TrackResult;
    let track = TrackResult {
        number: 1,
        title: "-2+cmd".into(),
        start: 0.,
        deep: DeepResult {
            integrated_lufs: Some(-12.5),
            ..Default::default()
        },
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.csv");
    vt_audio_check::report::cue_csv(&path, &[track]).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(",\"-12.5"), "{text}");
    assert!(text.contains("\"'-2+cmd\""), "{text}");
}

#[test]
fn album_csv_lists_one_row_per_album_without_full_paths_or_formulas() {
    use vt_audio_check::model::{Metadata, Report, Tags};
    let meta = Metadata {
        path: "secret-root/My Album/1.flac".into(),
        codec: "flac".into(),
        sample_rate: 44100,
        tags: Tags {
            album: "=cmd".into(),
            track: Some(2),
            ..Default::default()
        },
        ..Default::default()
    };
    let report = Report::new(meta, 4096, "t".into());
    let albums = vt_audio_check::album::summarize(&[&report]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("albums.csv");
    vt_audio_check::report::albums_csv(&path, &albums).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("album,folder,tracks,loudness_lufs_estimate"));
    assert!(
        lines[1].starts_with("\"'=cmd\",\"My Album\",\"1\""),
        "{}",
        lines[1]
    );
    // "1-1" would open in Excel as a date.
    assert!(
        lines[1].contains("\"CD1 #1\""),
        "missing track: {}",
        lines[1]
    );
    assert!(!text.contains("secret-root"));
}
