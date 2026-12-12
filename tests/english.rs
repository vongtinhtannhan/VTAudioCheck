//! English reports must not leak Vietnamese text, whatever the analysis found.
use vt_audio_check::{
    i18n,
    model::{
        DeepResult, Finding, IntegrityResult, IntegrityStatus, LoudnessPoint, Metadata, Report,
        SourceObservations, Tags,
    },
    report::{self, HtmlOptions},
};

const VIETNAMESE: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ";

/// Every finding code the analysis can emit.
const CODES: &[&str] = &[
    "band_limit_observation",
    "band_mono",
    "bandwidth_drop",
    "click_suspect",
    "clipping",
    "dc_offset",
    "decoder_warning",
    "dropout_suspect",
    "duration_mismatch",
    "encoder_delay",
    "identical_channels",
    "imbalance",
    "intersample_clip",
    "loudness_unavailable",
    "near_full_scale",
    "near_silent_channel",
    "negative_correlation",
    "quantization_grid",
    "replaygain_mismatch",
    "silence",
    "stuck_samples",
    "true_peak",
    "true_peak_region",
    "unknown_channel_layout",
    "upsample_suspect",
];

fn finding(code: &str) -> Finding {
    Finding {
        code: code.into(),
        message: "Thông báo tiếng Việt từ bộ đo".into(),
        start: Some(1.),
        end: Some(2.),
    }
}

fn report(codec: &str, rate: u32, bits: Option<u32>, codes: &[&str], cliff: Option<f64>) -> Report {
    let meta = Metadata {
        path: "song.bin".into(),
        codec: codec.into(),
        sample_rate: rate,
        channels: 2,
        bit_depth: bits,
        bit_rate: Some(320_000),
        duration: Some(30.),
        ..Default::default()
    };
    let mut report = Report::new(meta, 4096, "ffmpeg test".into());
    report.deep_status = "Hoàn tất".into();
    report.deep = Some(DeepResult {
        measured_seconds: 30.,
        channels: vec![Default::default(); 2],
        integrated_lufs: Some(-9.),
        true_peak_dbtp: Some(-2.),
        findings: codes.iter().map(|c| finding(c)).collect(),
        source_observations: Some(SourceObservations {
            bandwidth_hz: Some(cliff.unwrap_or(f64::from(rate) / 2.)),
            cliff_hz: cliff,
            active_samples: 50_000,
            grid16_fraction: Some(0.1),
            effective_bits: bits,
            ..Default::default()
        }),
        loudness_series: vec![
            LoudnessPoint {
                t: 0.,
                momentary: -10.,
                short_term: -10.,
                true_peak: -2.,
            },
            LoudnessPoint {
                t: 1.,
                momentary: -11.,
                short_term: -10.,
                true_peak: -2.,
            },
        ],
        band_correlation: vec![Some(0.5); 4],
        dr: Some(vt_audio_check::dr::DrResult {
            score: 9,
            per_channel: vec![9.],
        }),
        ..Default::default()
    });
    report
}

/// One report for every branch of the assessment text.
fn every_kind() -> Vec<Report> {
    let mut tagged = report("flac", 44100, Some(16), &[], None);
    tagged.metadata.tags = Tags {
        encoder: "LAME3.100".into(),
        ..Default::default()
    };
    let mut ffmpeg_tag = report("flac", 44100, Some(16), &[], None);
    ffmpeg_tag.metadata.tags.encoder = "Lavf62".into();
    let mut no_deep = report("flac", 44100, Some(16), &[], None);
    no_deep.deep = None;
    no_deep.deep_status = "Chưa kiểm tra sâu (đã tắt tự động)".into();
    let mut short = report("flac", 44100, Some(16), &[], None);
    short.deep.as_mut().unwrap().measured_seconds = 3.;
    short.deep_status = "Đã dừng".into();
    let mut old = report("flac", 96000, Some(24), &[], None);
    old.deep.as_mut().unwrap().source_observations = None;
    old.deep_status = "Thất bại / kết quả chưa đầy đủ".into();
    let mut peak = report("flac", 44100, Some(16), &[], None);
    peak.deep.as_mut().unwrap().true_peak_dbtp = Some(1.);
    peak.integrity = Some(IntegrityResult {
        status: IntegrityStatus::Fail,
        method: "FLAC frame CRC + MD5".into(),
        detail: "Giải mã thất bại".into(),
        embedded_md5: None,
        decoded_md5: None,
    });
    let mut low_bitrate = report("mp3", 44100, None, &[], Some(16000.));
    low_bitrate.metadata.bit_rate = Some(128_000);
    let mut no_bitrate = report("mp3", 44100, None, &[], None);
    no_bitrate.metadata.bit_rate = None;
    vec![
        report("flac", 44100, Some(16), &[], None),
        report(
            "flac",
            44100,
            Some(16),
            &["band_limit_observation"],
            Some(16000.),
        ),
        report(
            "flac",
            96000,
            Some(24),
            &["upsample_suspect", "quantization_grid"],
            Some(22000.),
        ),
        report("flac", 96000, Some(24), &[], None),
        report("flac", 44100, Some(16), CODES, None),
        report("mp3", 44100, None, &[], Some(16000.)),
        report("mp3", 44100, None, &[], Some(19500.)),
        report("mp3", 44100, None, &[], None),
        report("opus", 48000, None, &[], None),
        report("wavpack", 44100, Some(16), &[], None),
        report("flac", 44100, None, &["decoder_warning"], None),
        tagged,
        ffmpeg_tag,
        no_deep,
        short,
        old,
        peak,
        low_bitrate,
        no_bitrate,
    ]
}

fn export(reports: &[Report], english: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.html");
    let refs: Vec<_> = reports.iter().collect();
    report::html_with(
        &path,
        &refs,
        &HtmlOptions {
            english,
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn the_english_html_report_has_no_vietnamese() {
    let html = export(&every_kind(), true);
    assert!(html.contains("<html lang=en"));
    let lower: Vec<char> = html.to_lowercase().chars().collect();
    let leaks: Vec<String> = lower
        .iter()
        .enumerate()
        .filter(|(_, c)| VIETNAMESE.contains(**c))
        .map(|(i, _)| {
            lower[i.saturating_sub(30)..(i + 30).min(lower.len())]
                .iter()
                .collect()
        })
        .take(8)
        .collect();
    assert!(leaks.is_empty(), "{leaks:#?}");
}

#[test]
fn the_default_report_stays_vietnamese() {
    let html = export(&every_kind()[..2], false);
    assert!(html.contains("<html lang=vi"));
    assert!(html.contains("Đánh giá file nhạc"));
}

#[test]
fn every_finding_code_has_its_own_english_text() {
    let fallback = i18n::finding("no such code");
    for code in CODES {
        assert_ne!(i18n::finding(code), fallback, "{code}");
    }
}

#[test]
fn pdf_pages_follow_the_language() {
    let report = report("flac", 44100, Some(16), &["clipping"], None);
    let vi = report::pdf_pages(&report, None, "streaming", false).unwrap();
    let en = report::pdf_pages(&report, None, "streaming", true).unwrap();
    assert_ne!(vi[0].as_raw(), en[0].as_raw());
}

#[test]
fn the_spectrum_image_follows_the_language() {
    let report = report("flac", 44100, Some(16), &[], None);
    let mut spectrum = vt_audio_check::dsp::Spectrogram::new(44100, 2, 4096, Some(30.));
    spectrum.push(&vec![0.1; 44100]);
    spectrum.finish();
    let preview = spectrum.snapshot();
    let vi = report::render_png_image(&report, &preview, false).unwrap();
    let en = report::render_png_image(&report, &preview, true).unwrap();
    assert_ne!(vi.as_raw(), en.as_raw());
}

#[test]
fn the_cli_writes_english_reports_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("tone.wav");
    let samples = 44100u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 0x0001_0001, 44100, 88200, 0x0010_0002] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(samples * 2).to_le_bytes());
    for i in 0..samples {
        let v = ((i as f32 * 0.14).sin() * 8000.) as i16;
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(&wav, bytes).unwrap();
    let run = |lang: &str, out: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_vt-audio-check-cli"))
            .env("VT_AUDIO_DATA_DIR", dir.path().join("profile"))
            .arg("analyze")
            .arg(&wav)
            .args(["--force", "--lang", lang, "--out"])
            .arg(dir.path().join(out))
            .output()
            .unwrap()
    };
    let output = run("en", "en");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let html = std::fs::read_to_string(dir.path().join("en/tone.html")).unwrap();
    assert!(html.contains("<html lang=en"), "{}", &html[..200]);
    assert!(!run("fr", "fr").status.success());
}

#[test]
fn every_deep_status_a_report_can_carry_has_an_english_text() {
    for status in [
        "Chưa kiểm tra sâu",
        "Chưa kiểm tra sâu (đã tắt tự động)",
        "Đang kiểm tra sâu",
        "Hoàn tất",
        "Đã dừng",
        "Thất bại / kết quả chưa đầy đủ",
        "Phổ chi tiết; chưa đo sâu",
        "Chờ phân tích lại (đã ưu tiên file khác)",
    ] {
        let english = i18n::t(status, true);
        assert!(
            !english
                .to_lowercase()
                .chars()
                .any(|c| VIETNAMESE.contains(c)),
            "{status} -> {english}"
        );
    }
}

#[test]
fn english_integrity_text_says_what_the_vietnamese_says() {
    use IntegrityStatus::{Fail, NotApplicable, Pass};
    let flac = "FLAC frame CRC + MD5";
    // (method, status, stored detail, words the English report must contain)
    let cases = [
        (
            flac,
            Pass,
            "MD5 nhúng khớp với dữ liệu giải mã; mọi frame CRC hợp lệ.",
            "MD5 matches",
        ),
        (
            flac,
            Fail,
            "MD5 nhúng KHÁC dữ liệu giải mã: file có thể bị hỏng hoặc chỉnh sửa sau khi mã hóa.",
            "does NOT match",
        ),
        (
            flac,
            NotApplicable,
            "File không có MD5 nhúng (encoder không ghi); frame CRC vẫn hợp lệ.",
            "no embedded MD5",
        ),
        (
            flac,
            Fail,
            "Giải mã thất bại hoặc phát hiện frame lỗi: bad frame 7",
            "bad frame 7",
        ),
        (
            "—",
            NotApplicable,
            "Định dạng PCM không có checksum nhúng để đối chiếu.",
            "no embedded checksum",
        ),
        (
            "Giải mã + CRC khối",
            Pass,
            "Giải mã toàn bộ file, không có lỗi CRC/bitstream.",
            "no CRC or bitstream errors",
        ),
        (
            "Giải mã toàn bộ",
            Pass,
            "Giải mã không báo lỗi (định dạng lossy không có checksum PCM để đối chiếu).",
            "lossy formats have no PCM checksum",
        ),
        (
            "Giải mã toàn bộ",
            Fail,
            "Decoder báo lỗi: invalid sync",
            "invalid sync",
        ),
        (
            "Giải mã toàn bộ",
            Fail,
            "Giải mã thất bại: truncated",
            "truncated",
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (index, (method, status, detail, expected)) in cases.into_iter().enumerate() {
        let mut one = report("flac", 44100, Some(16), &[], None);
        one.integrity = Some(IntegrityResult {
            method: method.into(),
            status,
            detail: detail.into(),
            embedded_md5: None,
            decoded_md5: None,
        });
        let path = dir.path().join(format!("{index}.html"));
        let options = HtmlOptions {
            english: true,
            ..Default::default()
        };
        report::html_with(&path, &[&one], &options).unwrap();
        let page = std::fs::read_to_string(&path).unwrap();
        assert!(page.contains(expected), "case {index}: missing {expected}");
        assert!(!page.contains(detail), "case {index}: Vietnamese detail");
        if method.starts_with("Giải") {
            assert!(!page.contains(method), "case {index}: Vietnamese method");
        }
    }
}
