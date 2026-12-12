//! CUE sheets: parsing, safety of the referenced file name, and per-track measurement.
use std::{
    io::Write,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};
use vt_audio_check::{backend::Backend, config::Rules, cue};

const SHEET: &str = r#"REM GENRE "Rock"
PERFORMER "Ban nhạc"
TITLE "Album thử"
FILE "album.wav" WAVE
  TRACK 01 AUDIO
    TITLE "Mở đầu"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Kết"
    PERFORMER "Khách mời"
    INDEX 00 03:23:00
    INDEX 01 03:25:37
"#;

#[test]
fn tracks_start_at_index_01_and_end_where_the_next_begins() {
    let sheet = cue::parse(SHEET.as_bytes()).unwrap();
    assert_eq!(sheet.title, "Album thử");
    assert_eq!(sheet.performer, "Ban nhạc");
    assert_eq!(sheet.audio_file, "album.wav");
    assert_eq!(sheet.tracks.len(), 2);
    let second = &sheet.tracks[1];
    assert_eq!((second.number, second.title.as_str()), (2, "Kết"));
    assert_eq!(second.performer, "Khách mời");
    assert!((second.start - (205. + 37. / 75.)).abs() < 1e-9);
    assert_eq!(sheet.tracks[0].end, Some(second.start));
    assert_eq!(second.end, None);
    // A track without its own performer takes the album's.
    assert_eq!(sheet.tracks[0].performer, "Ban nhạc");
}

#[test]
fn a_byte_order_mark_and_legacy_encoding_are_tolerated() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"TITLE \"Caf\xE9\"\r\nFILE \"a.flac\" WAVE\r\n");
    bytes.extend_from_slice(b"TRACK 01 AUDIO\r\nINDEX 01 00:00:00\r\n");
    let sheet = cue::parse(&bytes).unwrap();
    assert!(sheet.title.starts_with("Caf"));
    assert_eq!(sheet.tracks.len(), 1);
}

#[test]
fn unusable_sheets_are_errors() {
    let bad = [
        "TITLE \"x\"\nFILE \"a.wav\" WAVE\n",
        "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\n",
        "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 aa:00:00\n",
        // Two audio files in one sheet are not supported.
        "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\nFILE \"b.wav\" WAVE\nTRACK 02 AUDIO\nINDEX 01 00:00:00\n",
        // Starts must move forward.
        "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 01:00:00\nTRACK 02 AUDIO\nINDEX 01 00:30:00\n",
    ];
    for text in bad {
        assert!(cue::parse(text.as_bytes()).is_err(), "{text}");
    }
}

#[test]
fn the_audio_file_must_sit_next_to_the_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("album");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(dir.path().join("x.flac"), b"x").unwrap();
    std::fs::write(folder.join("ok.flac"), b"x").unwrap();
    let sheet_for = |name: &str| {
        let text = format!("FILE \"{name}\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n");
        cue::parse(text.as_bytes()).unwrap()
    };
    let cue_path = folder.join("a.cue");
    let outside = dir.path().join("x.flac").display().to_string();
    for name in [r"..\x.flac", "../x.flac", outside.as_str(), "missing.flac"] {
        assert!(
            cue::resolve_audio(&cue_path, &sheet_for(name)).is_err(),
            "{name}"
        );
    }
    assert_eq!(
        cue::resolve_audio(&cue_path, &sheet_for("ok.flac")).unwrap(),
        folder.join("ok.flac")
    );
}

/// Mono WAV: 10 s at amplitude 0.5, then 10 s at 0.05.
fn two_level_wav(path: &Path) {
    let rate = 44100u32;
    let bytes = 20 * rate * 2;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(bytes + 36).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&rate.to_le_bytes()).unwrap();
    f.write_all(&(rate * 2).to_le_bytes()).unwrap();
    f.write_all(&2u16.to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&bytes.to_le_bytes()).unwrap();
    for i in 0..20 * rate {
        let amp = if i < 10 * rate { 0.5 } else { 0.05 };
        let v = amp * (std::f64::consts::TAU * 1000. * f64::from(i) / f64::from(rate)).sin();
        f.write_all(&((v * 32767.).round() as i16).to_le_bytes())
            .unwrap();
    }
}
const TWO_TRACKS: &str = "FILE \"album.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Loud\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Quiet\"\n    INDEX 01 00:10:00\n";

#[test]
fn each_track_is_measured_on_its_own() {
    let backend = Backend::discover().expect("Integration tests require FFmpeg/ffprobe");
    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("album.wav");
    two_level_wav(&audio);
    let cancel = Arc::new(AtomicBool::new(false));
    let meta = backend.probe(&audio, &cancel).unwrap();
    let sheet = cue::parse(TWO_TRACKS.as_bytes()).unwrap();
    let results = cue::measure(&backend, &meta, &sheet, &Rules::default(), &cancel).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[1].title, "Quiet");
    for result in &results {
        assert!((result.deep.measured_seconds - 10.).abs() < 0.05);
    }
    let lufs = |i: usize| results[i].deep.integrated_lufs.unwrap();
    assert!(
        (lufs(0) - lufs(1) - 20.).abs() < 1.,
        "{} {}",
        lufs(0),
        lufs(1)
    );
}

#[test]
fn the_cli_writes_one_csv_row_per_track() {
    let dir = tempfile::tempdir().unwrap();
    two_level_wav(&dir.path().join("album.wav"));
    let sheet = dir.path().join("album.cue");
    std::fs::write(&sheet, TWO_TRACKS).unwrap();
    let out = dir.path().join("out");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vt-audio-check-cli"))
        .env("VT_AUDIO_DATA_DIR", dir.path().join("profile"))
        .arg("cue")
        .arg(&sheet)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let csv = std::fs::read_to_string(out.join("album-tracks.csv")).unwrap();
    let lines: Vec<_> = csv.lines().collect();
    assert_eq!(lines.len(), 3, "{csv}");
    assert!(lines[0].contains("track,title,start_s,duration_s,integrated_lufs"));
    assert!(lines[2].starts_with("\"2\",\"Quiet\",\"10.000\""), "{csv}");
}

#[test]
fn utf16_sheets_are_read() {
    let text =
        "FILE \"a.wav\" WAVE\r\nTRACK 01 AUDIO\r\nTITLE \"Bài một\"\r\nINDEX 01 00:00:00\r\n";
    for big_endian in [false, true] {
        let mut bytes: Vec<u8> = if big_endian {
            vec![0xFE, 0xFF]
        } else {
            vec![0xFF, 0xFE]
        };
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            });
        }
        let sheet = cue::parse(&bytes).unwrap();
        assert_eq!(sheet.tracks[0].title, "Bài một");
    }
}

#[test]
fn a_data_track_does_not_rename_the_album() {
    let text = "TITLE \"Album\"\nPERFORMER \"Band\"\nFILE \"a.wav\" WAVE\nTRACK 01 MODE1/2352\nTITLE \"Data\"\nPERFORMER \"Nobody\"\nINDEX 01 00:00:00\nTRACK 02 AUDIO\nINDEX 01 00:10:00\n";
    let sheet = cue::parse(text.as_bytes()).unwrap();
    assert_eq!(sheet.title, "Album");
    assert_eq!(sheet.performer, "Band");
    assert_eq!(sheet.tracks.len(), 1);
    assert_eq!(sheet.tracks[0].performer, "Band");
}

#[test]
fn errors_can_be_shown_in_english() {
    let error = cue::parse(b"TITLE \"x\"\n").unwrap_err();
    let error = error.downcast_ref::<cue::CueError>().unwrap();
    assert_eq!(error.message(true), "The CUE sheet has no FILE line");
    assert_eq!(error.message(false), "CUE không có dòng FILE");
}

#[test]
fn the_cli_rejects_a_second_sheet_instead_of_ignoring_it() {
    let dir = tempfile::tempdir().unwrap();
    two_level_wav(&dir.path().join("album.wav"));
    let sheet = dir.path().join("album.cue");
    std::fs::write(&sheet, TWO_TRACKS).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vt-audio-check-cli"))
        .env("VT_AUDIO_DATA_DIR", dir.path().join("profile"))
        .arg("cue")
        .arg(&sheet)
        .arg(&sheet)
        .arg("--out")
        .arg(dir.path().join("out"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!dir.path().join("out").exists());
}
