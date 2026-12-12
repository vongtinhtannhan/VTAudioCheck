//! Regressions found in code review: log decoding, integrity checks and CLI exit behaviour.
use std::{
    path::Path,
    process::{Command, Output},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use vt_audio_check::{
    backend::{Backend, Cancel, DecodeOptions},
    integrity,
    model::IntegrityStatus,
};

fn backend() -> Option<Backend> {
    match Backend::discover() {
        Ok(b) => Some(b),
        Err(e) => {
            eprintln!("Backend unavailable, integration test skipped: {e}");
            None
        }
    }
}

fn cancel() -> Cancel {
    Arc::new(AtomicBool::new(false))
}

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// Mono 44.1 kHz tone of `bits` (16 or 32) per sample, optionally with a RIFF title tag.
fn wav(path: &Path, bits: u16, seconds: u32, title: Option<&[u8]>) {
    let rate = 44100u32;
    let width = u32::from(bits / 8);
    let mut format = Vec::new();
    format.extend(1u16.to_le_bytes());
    format.extend(1u16.to_le_bytes());
    format.extend(rate.to_le_bytes());
    format.extend((rate * width).to_le_bytes());
    format.extend((bits / 8).to_le_bytes());
    format.extend(bits.to_le_bytes());
    let mut data = Vec::new();
    for i in 0..rate * seconds {
        let value = (f64::from(i) * 0.1371).sin() * 0.25;
        if bits == 16 {
            data.extend(((value * 32767.) as i16).to_le_bytes());
        } else {
            data.extend(((value * f64::from(i32::MAX)) as i32).to_le_bytes());
        }
    }
    let mut body = b"WAVE".to_vec();
    body.extend(chunk(b"fmt ", &format));
    if let Some(title) = title {
        let mut info = b"INFO".to_vec();
        let mut text = title.to_vec();
        text.push(0);
        info.extend(chunk(b"INAM", &text));
        body.extend(chunk(b"LIST", &info));
    }
    body.extend(chunk(b"data", &data));
    std::fs::write(path, chunk(b"RIFF", &body)).unwrap();
}

fn flac(backend: &Backend, source: &Path, target: &Path, extra: &[&str]) {
    let status = vt_audio_check::backend::command(&backend.ffmpeg)
        .args(["-hide_banner", "-nostdin", "-v", "error", "-i"])
        .arg(source)
        .args(["-c:a", "flac"])
        .args(extra)
        .arg(target)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "the test FFmpeg must be able to write FLAC"
    );
}

fn cli(data: &Path, args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vt-audio-check-cli"))
        .env("VT_AUDIO_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn a_tag_that_is_not_utf8_does_not_cut_off_the_loudness_log() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("latin1.wav");
    // "Bài hát" in Latin-1: FFmpeg copies these bytes into its log unchanged.
    wav(&source, 16, 4, Some(b"B\xE0i h\xE1t"));
    let meta = backend.probe(&source, &cancel()).unwrap();
    let options = DecodeOptions {
        deep: true,
        ..Default::default()
    };
    let output = backend
        .pcm_decode(&meta, &options, &cancel(), |_| Ok(()))
        .unwrap();
    assert!(!output.loudness.is_empty(), "per-frame loudness was lost");
    assert!(output.log.contains("Summary:"), "the EBU summary was lost");
}

#[test]
fn a_sound_32_bit_flac_is_not_reported_as_damaged() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.wav");
    let target = temp.path().join("deep.flac");
    wav(&source, 32, 2, None);
    flac(
        &backend,
        &source,
        &target,
        &[
            "-strict",
            "experimental",
            "-sample_fmt",
            "s32",
            "-bits_per_raw_sample",
            "32",
        ],
    );
    let meta = backend.probe(&target, &cancel()).unwrap();
    assert_eq!(meta.bit_depth, Some(32));
    let result = integrity::check(&backend, &meta, &cancel()).unwrap();
    assert_eq!(
        result.status,
        IntegrityStatus::NotApplicable,
        "{}",
        result.detail
    );
}

#[test]
fn stopping_a_flac_check_is_not_reported_as_damage() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.wav");
    let target = temp.path().join("ok.flac");
    wav(&source, 16, 2, None);
    flac(&backend, &source, &target, &[]);
    let stop = cancel();
    let meta = backend.probe(&target, &stop).unwrap();
    stop.store(true, Ordering::Relaxed);
    let result = integrity::check(&backend, &meta, &stop);
    assert!(
        result.is_err(),
        "got a verdict: {:?}",
        result.map(|r| r.status)
    );
}

#[test]
fn integrity_goes_on_after_a_file_it_cannot_read() {
    let Some(backend) = backend() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.wav");
    wav(&source, 16, 2, None);
    let folder = temp.path().join("album");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a_broken.flac"), b"not audio").unwrap();
    flac(&backend, &source, &folder.join("b_good.flac"), &[]);
    let output = cli(
        &temp.path().join("profile"),
        &["integrity".as_ref(), folder.as_os_str()],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("b_good.flac"), "{stdout}\n{stderr}");
    assert!(stderr.contains("a_broken.flac"), "{stderr}");
    assert_eq!(
        output.status.code(),
        Some(1),
        "an unreadable file is an error"
    );
}

#[test]
fn the_profile_gate_does_not_pass_a_file_that_was_not_measured() {
    if backend().is_none() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("tone.wav");
    wav(&source, 16, 2, None);
    let output = cli(
        &temp.path().join("profile"),
        &[
            "analyze".as_ref(),
            source.as_os_str(),
            "--no-deep".as_ref(),
            "--no-reports".as_ref(),
            "--fail-on".as_ref(),
            "profile".as_ref(),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
