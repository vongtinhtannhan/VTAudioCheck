use std::{
    io::Write,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use vt_audio_check::{
    backend::Backend,
    dsp::{Meter, Spectrogram},
    model::Report,
    report,
    worker::{self, Event},
};

fn wav(path: &Path, seconds: u32) {
    let rate = 48000u32;
    let bytes = seconds * rate * 4;
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(36 + bytes).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&2u16.to_le_bytes()).unwrap();
    file.write_all(&rate.to_le_bytes()).unwrap();
    file.write_all(&(rate * 4).to_le_bytes()).unwrap();
    file.write_all(&4u16.to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&bytes.to_le_bytes()).unwrap();
    for i in 0..rate * seconds {
        for hz in [1000., 2000.] {
            let value = ((std::f64::consts::TAU * hz * i as f64 / rate as f64).sin() * 16384.)
                .round() as i16;
            file.write_all(&value.to_le_bytes()).unwrap();
        }
    }
}

fn backend() -> Option<Backend> {
    match Backend::discover() {
        Ok(b) => Some(b),
        Err(e) => {
            eprintln!("Backend unavailable, integration test skipped: {e}");
            None
        }
    }
}

#[test]
fn the_deep_pass_reports_a_dr_score() {
    if backend().is_none() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("steady.wav");
    wav(&source, 12);
    let (tx, rx) = crossbeam_channel::unbounded();
    let cancel = Arc::new(AtomicBool::new(false));
    worker::run(source, 4096, true, cancel, tx);
    let report = rx
        .try_iter()
        .filter_map(|event| match event {
            Event::Report(report) => Some(*report),
            _ => None,
        })
        .last()
        .unwrap();
    let dr = report.deep.unwrap().dr.expect("12 s is long enough");
    // A steady sine has no dynamic range.
    assert_eq!(dr.score, 0, "{dr:?}");
    assert_eq!(dr.per_channel.len(), 2);
}

#[test]
fn real_backend_measurements_exports_and_source_preservation() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("Nhạc thử & ' stereo.wav");
    wav(&source, 3);
    let original = std::fs::read(&source).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let meta = backend.probe(&source, &cancel).unwrap();
    assert_eq!(
        (meta.sample_rate, meta.channels, meta.bit_depth),
        (48000, 2, Some(16))
    );
    let mut spectrum = Spectrogram::new(meta.sample_rate, meta.channels, 4096, meta.duration);
    backend
        .pcm(&meta, false, &cancel, |pcm| {
            spectrum.push(pcm);
            Ok(())
        })
        .unwrap();
    spectrum.finish();
    let mut meter = Meter::new(meta.sample_rate, meta.channels);
    let log = backend
        .pcm(&meta, true, &cancel, |pcm| {
            meter.push(pcm);
            Ok(())
        })
        .unwrap();
    let deep = meter.finish(log);
    assert!((deep.measured_seconds - 3.).abs() < 0.001);
    assert!((deep.channels[0].rms_dbfs.unwrap() + 9.0309).abs() < 0.01);
    assert!(
        deep.integrated_lufs.is_some(),
        "EBU summary not parsed: {deep:?}"
    );
    assert!(deep.true_peak_dbtp.is_some());
    assert!(deep.decoder_log.is_empty());
    let mut report = Report::new(meta, 4096, backend.version(&cancel).unwrap());
    report.preview_complete = true;
    report.preview_seconds = 3.;
    report.deep = Some(deep);
    report.deep_status = "Hoàn tất".into();
    let png = temp.path().join("spectrum.png");
    report::png(&png, &report, &spectrum.snapshot(), false).unwrap();
    let output = image::open(&png).unwrap();
    assert_eq!(output.width(), 1460);
    assert_eq!(output.height(), 728);
    report::json(&temp.path().join("report.json"), &[&report]).unwrap();
    report::csv(&temp.path().join("report.csv"), &[&report]).unwrap();
    report::html(&temp.path().join("report.html"), &[&report]).unwrap();
    let exported: serde_json::Value =
        serde_json::from_slice(&std::fs::read(temp.path().join("report.json")).unwrap()).unwrap();
    assert_eq!(
        exported[0]["source_assessment"]["lossy_origin"],
        "insufficient_data"
    );
    assert!(
        std::fs::read_to_string(temp.path().join("report.html"))
            .unwrap()
            .contains("Dấu hiệu nguồn — Lossless / Hi-Res")
    );
    assert!(
        std::fs::read_to_string(temp.path().join("report.csv"))
            .unwrap()
            .contains("lossy_origin_signs")
    );
    assert!(report::json(&source, &[&report]).is_err());
    assert!(report::png(&png, &report, &spectrum.snapshot(), false).is_err());
    assert_eq!(original, std::fs::read(source).unwrap());
}

#[test]
fn padded_24bit_flac_exports_observations_without_certifying_authenticity() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("original16.wav");
    let padded = temp.path().join("padded24.flac");
    wav(&source, 6);
    let status = vt_audio_check::backend::command(&backend.ffmpeg)
        .args(["-hide_banner", "-nostdin", "-v", "error", "-i"])
        .arg(&source)
        .args(["-c:a", "flac", "-sample_fmt", "s32"])
        .arg(&padded)
        .status()
        .unwrap();
    assert!(status.success());
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vt-audio-check-cli"))
        .env("VT_AUDIO_DATA_DIR", temp.path().join("profile"))
        .arg("analyze")
        .arg(&padded)
        .args(["--experimental", "--force", "--out"])
        .arg(temp.path().join("out"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let exported: serde_json::Value =
        serde_json::from_slice(&std::fs::read(temp.path().join("out/padded24.json")).unwrap())
            .unwrap();
    let r = &exported[0];
    assert_eq!(r["metadata"]["bit_depth"], 24);
    assert_eq!(r["schema_version"], 3);
    assert_eq!(r["source_assessment"]["padded_bit_depth"], "signs_detected");
    assert_eq!(r["source_assessment"]["lossy_origin"], "signs_detected");
    assert_eq!(r["source_assessment"]["upsampling"], "not_applicable");
    assert_eq!(r["deep"]["source_observations"]["grid16_fraction"], 1.0);
    assert!(
        r["source_assessment"]["note"]
            .as_str()
            .unwrap()
            .contains("không có nghĩa là nguồn thật")
    );
}

#[test]
fn worker_delivers_preview_before_deep_and_retains_it_when_stopped() {
    if backend().is_none() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("pipeline.wav");
    wav(&source, 4);
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let (tx, rx) = crossbeam_channel::bounded(8);
    let handle = std::thread::spawn(move || worker::run(source, 2048, true, cancel, tx));
    let mut complete_preview = false;
    let mut final_report = None;
    let deadline = Instant::now();
    loop {
        assert!(deadline.elapsed() < Duration::from_secs(20));
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Event::Preview(p) if p.complete => {
                complete_preview = true;
                stop.store(true, Ordering::Relaxed);
            }
            Event::Status(status, _) if status == "Đang kiểm tra sâu" => {
                assert!(complete_preview)
            }
            Event::Report(r) => final_report = Some(r),
            Event::Done => break,
            _ => {}
        }
    }
    handle.join().unwrap();
    assert!(complete_preview);
    let report = final_report.unwrap();
    assert!(report.preview_complete);
    assert!(report.deep.is_none());
    assert_eq!(report.deep_status, "Đã dừng");
}

#[test]
fn cancellation_stops_a_running_decoder_promptly() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("cancel.wav");
    wav(&source, 10);
    let cancel = Arc::new(AtomicBool::new(false));
    let meta = backend.probe(&source, &cancel).unwrap();
    let start = Instant::now();
    let result = backend.pcm(&meta, false, &cancel, |_| {
        cancel.store(true, Ordering::Relaxed);
        Ok(())
    });
    assert!(result.is_err());
    assert!(start.elapsed() < Duration::from_secs(3));
    std::fs::remove_file(&source).unwrap(); // no decoder handle remains open
}

#[test]
fn malformed_input_is_not_reported_as_success() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("broken.flac");
    std::fs::write(&source, b"not an audio file").unwrap();
    assert!(
        backend
            .probe(&source, &Arc::new(AtomicBool::new(false)))
            .is_err()
    );
}

#[test]
fn common_lossless_and_lossy_formats_decode_without_inventing_bit_depth() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.wav");
    wav(&source, 1);
    let cancel = Arc::new(AtomicBool::new(false));
    for (extension, codec) in [
        ("flac", "flac"),
        ("mp3", "libmp3lame"),
        ("m4a", "aac"),
        ("ogg", "libvorbis"),
        ("opus", "libopus"),
    ] {
        let target = temp.path().join(format!("encoded.{extension}"));
        let status = vt_audio_check::backend::command(&backend.ffmpeg)
            .args(["-hide_banner", "-nostdin", "-v", "error", "-i"])
            .arg(&source)
            .args(["-c:a", codec])
            .arg(&target)
            .status()
            .unwrap();
        assert!(status.success(), "encoding {extension}");
        let meta = backend.probe(&target, &cancel).unwrap();
        if extension != "flac" {
            assert_eq!(meta.bit_depth, None);
        }
        let mut samples = 0;
        backend
            .pcm(&meta, false, &cancel, |pcm| {
                samples += pcm.len();
                Ok(())
            })
            .unwrap();
        assert!(samples > 48000, "no decoded audio for {extension}");
    }
}
