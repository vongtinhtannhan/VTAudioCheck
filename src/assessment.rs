//! Conservative format labels and technical assessment, never a provenance certificate.
use crate::model::{Metadata, Report};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Lossless,
    Lossy,
    Unknown,
}
impl Encoding {
    pub fn label(self) -> &'static str {
        self.label_in(false)
    }
    pub fn label_in(self, en: bool) -> &'static str {
        match self {
            Self::Lossless => "Lossless",
            Self::Lossy => "Lossy",
            Self::Unknown if en => "Unclassified",
            Self::Unknown => "Chưa phân loại",
        }
    }
}
pub fn encoding(codec: &str) -> Encoding {
    let codec = codec.to_ascii_lowercase();
    if matches!(codec.as_str(), "pcm_alaw" | "pcm_mulaw") {
        return Encoding::Lossy;
    }
    if codec.starts_with("pcm_")
        || matches!(
            codec.as_str(),
            "flac"
                | "alac"
                | "ape"
                | "wavpack"
                | "tta"
                | "tak"
                | "shorten"
                | "mlp"
                | "truehd"
                | "wmalossless"
        )
    {
        // WavPack supports hybrid/lossy coding; ffprobe codec alone cannot distinguish it.
        if codec == "wavpack" {
            Encoding::Unknown
        } else {
            Encoding::Lossless
        }
    } else if matches!(
        codec.as_str(),
        "mp1"
            | "mp2"
            | "mp3"
            | "aac"
            | "aac_latm"
            | "vorbis"
            | "opus"
            | "ac3"
            | "eac3"
            | "wmav1"
            | "wmav2"
            | "wmapro"
            | "amr_nb"
            | "amr_wb"
            | "atrac3"
            | "atrac3p"
            | "musepack7"
            | "musepack8"
    ) {
        Encoding::Lossy
    } else {
        Encoding::Unknown
    }
}
/// File extensions offered in open dialogs and accepted by folder scans (GUI and CLI).
/// The decoder decides by content; this list only filters what is picked up.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "wav", "w64", "flac", "mp3", "mp2", "m4a", "aac", "ogg", "oga", "opus", "aiff", "aif", "ape",
    "dsf", "dff", "wv", "tta", "tak", "wma", "mka", "caf", "ac3",
];
pub fn is_audio_file(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_ascii_lowercase();
        AUDIO_EXTENSIONS.contains(&e.as_str())
    })
}
/// Whether ffprobe's bits-per-sample describes real PCM resolution for this codec: every
/// lossless codec, plus WavPack (whose lossless/hybrid mode is unknown, see [`encoding`]).
pub fn reports_bit_depth(codec: &str) -> bool {
    encoding(codec) == Encoding::Lossless || codec.eq_ignore_ascii_case("wavpack")
}
pub fn hi_res(meta: &Metadata) -> bool {
    encoding(&meta.codec) == Encoding::Lossless
        && meta.bit_depth.is_some_and(|n| n >= 24)
        && meta.sample_rate > 48_000
}
pub fn format_label(meta: &Metadata) -> String {
    format_label_in(meta, false)
}
pub fn format_label_in(meta: &Metadata, en: bool) -> String {
    let label = encoding(&meta.codec).label_in(en);
    if !hi_res(meta) {
        label.into()
    } else if en {
        format!("Hi-Res (by specs) · {label}")
    } else {
        format!("Hi-Res (thông số) · {label}")
    }
}
const FORMAT_NOTE_EN: &str = "Classified by codec, not by file extension. Hi-Res as this app defines it: lossless, 24 bit or more and a sample rate above 48 kHz (for example 24 bit at 88.2 or 96 kHz). This does not certify provenance: the file may have been converted from a lossy one or upsampled. Unknown codecs and WavPack hybrid are left unclassified.";
const SOURCE_NOTE_EN: &str = "Finding no sign does not mean the source is genuine. A limited spectrum can come from the recording, the instruments or deliberate filtering; noise, dither and processing can hide traces of conversion. No confidence percentage is given without a representative reference set.";
pub const FORMAT_NOTE: &str = "Phân loại theo codec, không theo đuôi file. Hi-Res theo quy ước ứng dụng: lossless, từ 24 bit và sample rate trên 48 kHz (ví dụ 24 bit/88,2 hoặc 96 kHz). Không chứng nhận nguồn gốc: file có thể đã chuyển từ lossy hoặc được upsample. Codec chưa rõ hoặc WavPack hybrid được để chưa phân loại.";
pub const SOURCE_NOTE: &str = "Chưa phát hiện dấu hiệu không có nghĩa là nguồn thật. Giới hạn phổ có thể do bản thu, nhạc cụ hoặc lọc chủ ý; nhiễu, dither và xử lý tín hiệu có thể che dấu nguồn chuyển đổi. Không công bố phần trăm tin cậy khi chưa có bộ mẫu đối chứng đại diện.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    SignsDetected,
    NoSignsDetected,
    InsufficientData,
    NotApplicable,
}
impl SourceStatus {
    /// "Nghi ngờ / Chưa thấy / Chưa đủ dữ liệu" (and "Không áp dụng" for out-of-scope checks).
    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (Self::SignsDetected, false) => "Nghi ngờ",
            (Self::NoSignsDetected, false) => "Chưa thấy",
            (Self::InsufficientData, false) => "Chưa đủ dữ liệu",
            (Self::NotApplicable, false) => "Không áp dụng",
            (Self::SignsDetected, true) => "Suspected",
            (Self::NoSignsDetected, true) => "Not seen",
            (Self::InsufficientData, true) => "Insufficient data",
            (Self::NotApplicable, true) => "Not applicable",
        }
    }
}
/// One plain-language reason per check, shown next to its status.
#[derive(Debug, Default, serde::Serialize)]
pub struct SourceReasons {
    pub lossy_origin: String,
    pub upsampling: String,
    pub padded_bit_depth: String,
    pub encoder_trace: String,
    pub recompression: String,
}
#[derive(Debug, serde::Serialize)]
pub struct SourceAssessment {
    pub lossy_origin: SourceStatus,
    pub upsampling: SourceStatus,
    pub padded_bit_depth: SourceStatus,
    /// Lossy encoder signature (LAME, FhG, libvorbis ...) in the tags of a lossless file.
    pub encoder_trace: SourceStatus,
    /// Lossy file whose spectrum is far narrower than its bitrate implies (encoded twice).
    pub recompression: SourceStatus,
    pub reasons: SourceReasons,
    pub reason: &'static str,
}

const SOURCE_GENERAL: &str = "Nghi ngờ nghĩa là có dấu hiệu cần đối chiếu; Chưa thấy không có nghĩa là nguồn thật. Mỗi phép dò chỉ xét một dấu hiệu và ghi rõ lý do. Không áp dụng nghĩa là ngoài phạm vi phép dò.";

const SOURCE_GENERAL_EN: &str = "Suspected means there is a sign worth checking; Not seen does not mean the source is genuine. Each check looks at one sign and states its reason. Not applicable means the check does not cover this file.";

/// Tokens that only lossy encoders put in an encoder tag. "Lavf" is deliberately absent: it
/// is the FFmpeg muxer and appears for lossless conversions as well.
const LOSSY_ENCODER_TOKENS: &[&str] = &[
    "mp3",
    "mp2",
    "aac",
    "vorbis",
    "opus",
    "wma",
    "xing",
    "fhg",
    "faac",
    "twolame",
    "toolame",
    "neroaac",
    "fraunhofer",
    "libmp3lame",
    "libvorbis",
    "libopus",
    "libfdk",
    "oggenc",
    "atrac",
    "ac3",
    "mpeg",
];

/// The lossy-encoder token found in `text`, if any (whole alphanumeric words only).
pub fn lossy_encoder_token(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .find(|t| t.starts_with("lame") || LOSSY_ENCODER_TOKENS.contains(t))
        .map(str::to_string)
}

fn encoder_trace(meta: &Metadata, en: bool) -> (SourceStatus, String) {
    use SourceStatus::*;
    let tr = |vi: &str, english: &str| String::from(if en { english } else { vi });
    if encoding(&meta.codec) == Encoding::Lossy {
        return (
            NotApplicable,
            tr("Chỉ xét file lossless.", "Only checks lossless files."),
        );
    }
    let mut texts = meta.tags.provenance.clone();
    if !meta.tags.encoder.is_empty() && !texts.contains(&meta.tags.encoder) {
        texts.push(meta.tags.encoder.clone());
    }
    if texts.is_empty() {
        return (
            InsufficientData,
            tr(
                "File không có tag encoder/software để đối chiếu.",
                "The file has no encoder/software tag to compare.",
            ),
        );
    }
    for text in &texts {
        if let Some(token) = lossy_encoder_token(text) {
            let why = if en {
                format!(
                    "A tag reads «{text}» (matches «{token}»): trace of a lossy encoder in a lossless file."
                )
            } else {
                format!(
                    "Tag ghi «{text}» (khớp «{token}»): dấu vết bộ mã hóa lossy trong file lossless."
                )
            };
            return (SignsDetected, why);
        }
    }
    let joined = texts.join(" · ");
    let note = if !joined.to_ascii_lowercase().contains("lavf") {
        String::new()
    } else {
        tr(
            " «Lavf» chỉ cho biết file đã qua FFmpeg, không chứng minh nguồn lossy.",
            " «Lavf» only means the file went through FFmpeg; it does not prove a lossy source.",
        )
    };
    let why = if en {
        format!("The tag «{joined}» holds no trace of a lossy encoder.{note}")
    } else {
        format!("Tag «{joined}» không chứa dấu vết bộ mã hóa lossy.{note}")
    };
    (NoSignsDetected, why)
}

/// Lowest low-pass (Hz) a normal encode at this bitrate keeps; only used for >= 192 kb/s.
const RECOMPRESSION_MAX_EXPECTED_CLIFF_HZ: f64 = 17_500.;
const RECOMPRESSION_MIN_KBPS: f64 = 192.;

fn recompression(
    report: &Report,
    observed: Option<&crate::model::SourceObservations>,
    en: bool,
) -> (SourceStatus, String) {
    use SourceStatus::*;
    let tr = |vi: &str, english: &str| String::from(if en { english } else { vi });
    let pick = |vi: String, english: String| if en { english } else { vi };
    let meta = &report.metadata;
    if encoding(&meta.codec) != Encoding::Lossy {
        return (
            NotApplicable,
            tr("Chỉ xét file lossy.", "Only checks lossy files."),
        );
    }
    if !matches!(meta.codec.as_str(), "mp3" | "mp2" | "aac" | "vorbis") {
        return (
            InsufficientData,
            pick(
                format!("Chưa có bảng băng thông–bitrate cho codec {}.", meta.codec),
                format!(
                    "No bandwidth/bitrate table for the {} codec yet.",
                    meta.codec
                ),
            ),
        );
    }
    let Some(bits) = meta.bit_rate.filter(|b| *b > 0) else {
        return (
            InsufficientData,
            tr(
                "File không khai báo bitrate.",
                "The file declares no bitrate.",
            ),
        );
    };
    // A mono stream at N kb/s gets the per-channel budget of a stereo stream at 2N.
    let kbps = bits as f64 / 1000. * if meta.channels == 1 { 2. } else { 1. };
    if kbps < RECOMPRESSION_MIN_KBPS {
        return (
            InsufficientData,
            pick(
                format!(
                    "Bitrate {kbps:.0} kb/s dưới {RECOMPRESSION_MIN_KBPS:.0}: phổ hẹp là bình thường nên không kết luận được."
                ),
                format!(
                    "At {kbps:.0} kb/s, below {RECOMPRESSION_MIN_KBPS:.0}, a narrow spectrum is normal, so nothing can be concluded."
                ),
            ),
        );
    }
    let Some(obs) = observed else {
        return (
            InsufficientData,
            tr(
                "Chưa có số đo phổ toàn bài.",
                "The whole-track spectrum has not been measured.",
            ),
        );
    };
    match obs.cliff_hz {
        Some(hz) if hz < RECOMPRESSION_MAX_EXPECTED_CLIFF_HZ => (
            SignsDetected,
            pick(
                format!(
                    "Bitrate {kbps:.0} kb/s thường giữ phổ tới ≥18 kHz nhưng vách phổ dốc ở {hz:.0} Hz: phù hợp với nguồn đã nén ở bitrate thấp hơn rồi nén lại."
                ),
                format!(
                    "{kbps:.0} kb/s usually keeps the spectrum up to 18 kHz or more, but it drops sharply at {hz:.0} Hz: consistent with a source compressed at a lower bitrate and encoded again."
                ),
            ),
        ),
        Some(hz) => (
            NoSignsDetected,
            pick(
                format!("Vách phổ ở {hz:.0} Hz, phù hợp với bitrate {kbps:.0} kb/s."),
                format!("Spectral edge at {hz:.0} Hz, consistent with {kbps:.0} kb/s."),
            ),
        ),
        None => match obs.bandwidth_hz {
            Some(bw) if bw >= RECOMPRESSION_MAX_EXPECTED_CLIFF_HZ => (
                NoSignsDetected,
                pick(
                    format!("Phổ kéo tới {bw:.0} Hz, phù hợp với bitrate {kbps:.0} kb/s."),
                    format!("The spectrum reaches {bw:.0} Hz, consistent with {kbps:.0} kb/s."),
                ),
            ),
            _ => (
                InsufficientData,
                tr(
                    "Không đo được vách phổ rõ ràng.",
                    "No clear spectral edge could be measured.",
                ),
            ),
        },
    }
}

pub fn source_assessment(report: &Report) -> SourceAssessment {
    source_assessment_in(report, false)
}

/// The source checks with their reasons in Vietnamese or English.
pub fn source_assessment_in(report: &Report, en: bool) -> SourceAssessment {
    use SourceStatus::*;
    let tr = |vi: &str, english: &str| String::from(if en { english } else { vi });
    let pick = |vi: String, english: String| if en { english } else { vi };
    let meta = &report.metadata;
    let enc = encoding(&meta.codec);
    let (encoder_status, encoder_reason) = encoder_trace(meta, en);
    let mut result = SourceAssessment {
        lossy_origin: InsufficientData,
        upsampling: InsufficientData,
        padded_bit_depth: InsufficientData,
        encoder_trace: encoder_status,
        recompression: InsufficientData,
        reasons: SourceReasons {
            encoder_trace: encoder_reason,
            ..Default::default()
        },
        reason: if en {
            SOURCE_GENERAL_EN
        } else {
            SOURCE_GENERAL
        },
    };
    let blocked = if !complete_measurement(report) || has_decode_errors(report) {
        Some(tr(
            "Chưa có số đo toàn bài hợp lệ hoặc decoder ghi nhận lỗi/cảnh báo; chưa kết luận nguồn.",
            "No valid whole-track measurement, or the decoder reported errors or warnings; no source conclusion.",
        ))
    } else if report
        .deep
        .as_ref()
        .and_then(|d| d.source_observations.as_ref())
        .is_none()
    {
        Some(tr(
            "Chưa có số đo nguồn (kết quả cũ hoặc kiểm tra sâu chưa chạy); hãy kiểm tra lại.",
            "No source measurements (old result or deep analysis not run); analyze the file again.",
        ))
    } else {
        None
    };
    if let Some(why) = blocked {
        result.reasons.lossy_origin.clone_from(&why);
        result.reasons.upsampling.clone_from(&why);
        result.reasons.padded_bit_depth.clone_from(&why);
        result.reasons.recompression = why;
        if enc != Encoding::Lossy {
            result.recompression = NotApplicable;
            result.reasons.recompression = tr("Chỉ xét file lossy.", "Only checks lossy files.");
        }
        return result;
    }
    let deep = report.deep.as_ref().unwrap();
    let observations = deep.source_observations.as_ref().unwrap();
    let bandwidth = observations
        .bandwidth_hz
        .filter(|v| v.is_finite() && *v > 0.);
    let message = |code: &str| {
        deep.findings.iter().find(|f| f.code == code).map(|f| {
            if en {
                crate::i18n::finding(code).to_string()
            } else {
                f.message.clone()
            }
        })
    };
    let status = |enough: bool, detected: bool| {
        if !enough {
            InsufficientData
        } else if detected {
            SignsDetected
        } else {
            NoSignsDetected
        }
    };
    let bw_text = bandwidth.map_or("?".to_string(), |v| format!("{v:.0} Hz"));

    (result.lossy_origin, result.reasons.lossy_origin) = match enc {
        Encoding::Lossless => {
            let s = status(
                bandwidth.is_some() && meta.sample_rate >= 44100,
                message("band_limit_observation").is_some(),
            );
            let why = match s {
                SignsDetected => message("band_limit_observation").unwrap_or_default(),
                NoSignsDetected => pick(
                    format!(
                        "Không thấy vách phổ dốc dưới 19,5 kHz (băng thông {bw_text}). Bản lossy từ ~192 kb/s trở lên cắt cao hơn mức này nên có thể không bị phát hiện."
                    ),
                    format!(
                        "No sharp spectral edge below 19.5 kHz (bandwidth {bw_text}). Lossy sources from about 192 kb/s up cut higher than that, so they may go unnoticed."
                    ),
                ),
                _ => tr(
                    "Chưa đo được băng thông (file quá ngắn, im lặng hoặc sample rate thấp).",
                    "Bandwidth could not be measured (file too short, silent, or low sample rate).",
                ),
            };
            (s, why)
        }
        Encoding::Lossy => (
            NotApplicable,
            tr(
                "File lossy, không phải lossy chuyển sang lossless.",
                "A lossy file, not a lossy one converted to lossless.",
            ),
        ),
        Encoding::Unknown => (
            InsufficientData,
            tr(
                "Codec chưa phân loại được lossless/lossy.",
                "The codec could not be classified as lossless or lossy.",
            ),
        ),
    };
    (result.upsampling, result.reasons.upsampling) = if meta.sample_rate > 48000 {
        let s = status(bandwidth.is_some(), message("upsample_suspect").is_some());
        let why = match s {
            SignsDetected => message("upsample_suspect").unwrap_or_default(),
            NoSignsDetected => pick(
                format!("Phổ kéo tới {bw_text}, không thấy vách khớp nguồn 44,1/48 kHz."),
                format!("The spectrum reaches {bw_text}; no edge matching a 44.1/48 kHz source."),
            ),
            _ => tr(
                "Chưa đo được băng thông (file quá ngắn hoặc im lặng).",
                "Bandwidth could not be measured (file too short or silent).",
            ),
        };
        (s, why)
    } else {
        (
            NotApplicable,
            tr(
                "Sample rate ≤ 48 kHz: không có dải trên 24 kHz để kiểm tra.",
                "Sample rate ≤ 48 kHz: there is no band above 24 kHz to check.",
            ),
        )
    };
    (result.padded_bit_depth, result.reasons.padded_bit_depth) = match meta.bit_depth {
        Some(bits) if bits > 16 => {
            let enough = observations.active_samples > 20000
                && observations
                    .grid16_fraction
                    .is_some_and(|v| v.is_finite() && (0.0..=1.0).contains(&v));
            let s = status(enough, message("quantization_grid").is_some());
            let why = match s {
                SignsDetected => message("quantization_grid").unwrap_or_default(),
                NoSignsDetected => match observations.effective_bits {
                    Some(n) => pick(
                        format!("Mẫu dùng đủ khoảng {n} bit có nghĩa (khai báo {bits} bit)."),
                        format!("Samples use about {n} meaningful bits ({bits} declared)."),
                    ),
                    None => pick(
                        format!("Mẫu không nằm trên lưới bit thấp hơn khai báo {bits} bit."),
                        format!(
                            "Samples do not sit on a grid coarser than the declared {bits} bits."
                        ),
                    ),
                },
                _ => tr(
                    "Quá ít mẫu có tín hiệu (dưới 20.000) hoặc file im lặng.",
                    "Too few samples carry signal (under 20,000), or the file is silent.",
                ),
            };
            (s, why)
        }
        Some(_) => (
            NotApplicable,
            tr(
                "Khai báo ≤ 16 bit: không có bit dư để kiểm tra.",
                "Declared 16 bit or less: there are no spare bits to check.",
            ),
        ),
        None => (
            InsufficientData,
            tr(
                "Codec không báo bit depth.",
                "The codec reports no bit depth.",
            ),
        ),
    };
    (result.recompression, result.reasons.recompression) =
        recompression(report, Some(observations), en);
    result
}

/// Plain-language overall answer to "is this lossless real or fake?", built from the
/// individual checks of [`source_assessment`]. Colours in the UI must use `level`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictLevel {
    /// Lossless and no check found a sign.
    LikelyGenuine,
    /// Real lossless audio, but the Hi-Res part (sample rate / bit depth) is inflated.
    FakeHiRes,
    /// Only a weak sign (e.g. an encoder tag): worth checking, not conclusive.
    Suspicious,
    /// Spectrum cut like a lossy encoder: very likely converted from MP3/AAC.
    LikelyFake,
    /// The codec itself is lossy; it never was lossless.
    Lossy,
    /// Measurement missing, incomplete or not conclusive.
    Unknown,
}
impl VerdictLevel {
    /// Stable machine-readable name, identical to the serialised form.
    pub fn code(self) -> &'static str {
        match self {
            Self::LikelyGenuine => "likely_genuine",
            Self::FakeHiRes => "fake_hi_res",
            Self::Suspicious => "suspicious",
            Self::LikelyFake => "likely_fake",
            Self::Lossy => "lossy",
            Self::Unknown => "unknown",
        }
    }
    /// Sort key from "nothing wrong" (0) to "most likely fake" (5).
    pub fn rank(self) -> u8 {
        match self {
            Self::LikelyGenuine => 0,
            Self::Lossy => 1,
            Self::Unknown => 2,
            Self::Suspicious => 3,
            Self::FakeHiRes => 4,
            Self::LikelyFake => 5,
        }
    }
    /// Short badge text for file lists.
    pub fn badge(self, en: bool) -> &'static str {
        match (self, en) {
            (Self::LikelyGenuine, false) => "Lossless thật",
            (Self::FakeHiRes, false) => "Hi-Res giả",
            (Self::Suspicious, false) => "Nghi ngờ",
            (Self::LikelyFake, false) => "Lossless giả",
            (Self::Lossy, false) => "File nén lossy",
            (Self::Unknown, false) => "Chưa rõ",
            (Self::LikelyGenuine, true) => "Real lossless",
            (Self::FakeHiRes, true) => "Fake Hi-Res",
            (Self::Suspicious, true) => "Suspicious",
            (Self::LikelyFake, true) => "Fake lossless",
            (Self::Lossy, true) => "Lossy file",
            (Self::Unknown, true) => "Unknown",
        }
    }
}
/// One check rewritten as a yes/no question a non-expert can follow.
#[derive(Debug, serde::Serialize)]
pub struct VerdictCheck {
    pub question: &'static str,
    pub status: SourceStatus,
    pub reason: String,
}
#[derive(Debug, serde::Serialize)]
pub struct SourceVerdict {
    pub level: VerdictLevel,
    pub title: String,
    pub summary: String,
    pub advice: String,
    /// Rough guess of the original lossy bitrate, from the spectral edge (lossy origin only).
    pub estimated_source: Option<String>,
    /// Highest frequency that really carries sound, and the most the file format can hold.
    pub audio_up_to_hz: Option<f64>,
    pub format_limit_hz: f64,
    pub checks: Vec<VerdictCheck>,
    /// Applicable checks that found nothing / applicable checks in total.
    pub clean_checks: usize,
    pub applicable_checks: usize,
}

/// Rough original bitrate for a lossy encoder low-pass at `hz` (LAME/FhG/AAC defaults).
pub fn estimate_lossy_source(hz: f64, en: bool) -> String {
    let range = if hz < 11_500. {
        "≤ 64 kb/s"
    } else if hz < 15_500. {
        "~96–112 kb/s"
    } else if hz < 17_000. {
        "~128 kb/s"
    } else if hz < 18_500. {
        "~160–192 kb/s"
    } else {
        "~224–256 kb/s"
    };
    if en {
        format!("MP3/AAC {range} (estimate)")
    } else {
        format!("MP3/AAC {range} (ước đoán)")
    }
}

/// "19,5 kHz" (Vietnamese decimal comma) or "19.5 kHz".
pub fn khz_label(hz: f64, en: bool) -> String {
    let text = format!("{:.1} kHz", hz / 1000.);
    if en { text } else { text.replace('.', ",") }
}

/// The overall verdict of a report, or `None` while it has no whole-track measurement.
pub fn verdict_level(report: &Report) -> Option<VerdictLevel> {
    report.deep.as_ref()?;
    Some(source_verdict(report, false).level)
}

pub fn source_verdict(report: &Report, en: bool) -> SourceVerdict {
    use SourceStatus::*;
    let source = source_assessment_in(report, en);
    let meta = &report.metadata;
    let enc = encoding(&meta.codec);
    let obs = report
        .deep
        .as_ref()
        .and_then(|d| d.source_observations.as_ref());
    let format_limit_hz = meta.sample_rate as f64 / 2.;
    // A brick-wall edge is where the sound really stops; otherwise the 99.9999% bandwidth.
    let audio_up_to_hz = obs.and_then(|o| {
        let bw = o.bandwidth_hz.filter(|v| v.is_finite() && *v > 0.);
        let edge = o.cliff_hz.filter(|v| v.is_finite() && *v > 0.);
        match (edge, bw) {
            (Some(c), Some(b)) => Some(c.min(b)),
            (c, b) => c.or(b),
        }
        .map(|v| v.min(format_limit_hz))
    });
    let q = |vi: &'static str, english: &'static str| if en { english } else { vi };
    let checks: Vec<VerdictCheck> = [
        (
            q(
                "Dải tần cao có bị cắt cụt như MP3/AAC?",
                "Are the highs cut off like MP3/AAC?",
            ),
            source.lossy_origin,
            source.reasons.lossy_origin,
        ),
        (
            q(
                "Tag có ghi tên bộ nén MP3/AAC?",
                "Do the tags name an MP3/AAC encoder?",
            ),
            source.encoder_trace,
            source.reasons.encoder_trace,
        ),
        (
            q(
                "File nén có bị nén lại nhiều lần?",
                "Was the lossy file encoded twice?",
            ),
            source.recompression,
            source.reasons.recompression,
        ),
        (
            q(
                "Sample rate có bị nâng ảo (upsample)?",
                "Is the sample rate inflated (upsampled)?",
            ),
            source.upsampling,
            source.reasons.upsampling,
        ),
        (
            q(
                "Bit depth có bị độn bit rỗng?",
                "Is the bit depth padded with empty bits?",
            ),
            source.padded_bit_depth,
            source.reasons.padded_bit_depth,
        ),
    ]
    .into_iter()
    .enumerate()
    // Bit depth means nothing for MP3/AAC (the decoder picks it), so do not list it there.
    .filter(|(i, c)| c.1 != NotApplicable && !(enc == Encoding::Lossy && *i == 4))
    .map(|(_, (question, status, reason))| VerdictCheck {
        question,
        status,
        reason,
    })
    .collect();
    let applicable_checks = checks.len();
    let clean_checks = checks
        .iter()
        .filter(|c| c.status == NoSignsDetected)
        .count();
    let khz = |hz: f64| khz_label(hz, en);
    let s = |vi: &str, english: &str| {
        if en {
            english.to_string()
        } else {
            vi.to_string()
        }
    };
    let mut estimated_source = None;

    let (level, title, summary, advice) = if enc == Encoding::Lossy {
        if source.recompression == SignsDetected {
            (
                VerdictLevel::Lossy,
                s(
                    "File nén lossy — có dấu hiệu nén lại",
                    "Lossy file — signs of re-encoding",
                ),
                s(
                    "Đây là file nén có mất dữ liệu (MP3/AAC…), không phải lossless. Ngoài ra dải tần hẹp hơn nhiều so với bitrate khai báo: có thể đã được nén từ một file chất lượng thấp hơn rồi nâng bitrate.",
                    "This is a lossy file (MP3/AAC…), not lossless. Its spectrum is also much narrower than its bitrate suggests: it may have been re-encoded from a lower-quality file.",
                ),
                s(
                    "Bitrate cao trên file này không mang lại chất lượng thật. Hãy tìm bản gốc tốt hơn.",
                    "The high bitrate adds no real quality here. Look for a better original.",
                ),
            )
        } else {
            (
                VerdictLevel::Lossy,
                s(
                    "File nén lossy (không phải lossless)",
                    "Lossy file (not lossless)",
                ),
                s(
                    "Định dạng này nén bằng cách bỏ bớt dữ liệu âm thanh. Điều này bình thường với MP3/AAC/Opus; chỉ là nó không phải lossless.",
                    "This format compresses by discarding audio data. That is normal for MP3/AAC/Opus; it just is not lossless.",
                ),
                s(
                    "Đổi đuôi hay chuyển file này sang FLAC/WAV sẽ không làm nó thành lossless thật.",
                    "Renaming or converting this file to FLAC/WAV will not make it real lossless.",
                ),
            )
        }
    } else if enc == Encoding::Unknown {
        (
            VerdictLevel::Unknown,
            s("Chưa xác định được", "Cannot tell yet"),
            s(
                "Không phân loại được codec là lossless hay lossy nên chưa thể kết luận.",
                "The codec could not be classified as lossless or lossy, so there is no verdict yet.",
            ),
            s(
                "Thử kiểm tra codec bằng công cụ khác.",
                "Check the codec with another tool.",
            ),
        )
    } else if source.lossy_origin == SignsDetected {
        estimated_source = obs
            .and_then(|o| o.cliff_hz)
            .map(|hz| estimate_lossy_source(hz, en));
        let cut = audio_up_to_hz.map(khz).unwrap_or_else(|| "?".into());
        let codec = meta.codec.to_uppercase();
        (
            VerdictLevel::LikelyFake,
            s(
                "Lossless GIẢ — nhiều khả năng chuyển từ MP3/AAC",
                "FAKE lossless — very likely converted from MP3/AAC",
            ),
            if en {
                format!(
                    "The sound stops abruptly at {cut}, the typical cut of a lossy encoder. A real CD or studio master usually keeps going up to about 20–22 kHz. Converting MP3 to {codec} cannot bring the lost highs back."
                )
            } else {
                format!(
                    "Âm thanh bị cắt cụt ở {cut} — đúng kiểu cắt của bộ nén MP3/AAC. Bản CD hoặc phòng thu thật thường kéo dài tới khoảng 20–22 kHz. Chuyển MP3 sang {codec} không lấy lại được phần âm cao đã mất."
                )
            },
            s(
                "Chất lượng thực chỉ ngang file MP3/AAC gốc, dù dung lượng lớn. Nên tìm bản gốc khác. (Một số bản thu cũ hoặc lọc chủ ý cũng có thể bị cắt tần — xem phổ để chắc chắn.)",
                "Real quality equals the original MP3/AAC despite the file size. Look for another source. (Some old recordings or deliberate filtering can also cut the highs — check the spectrogram.)",
            ),
        )
    } else if source.lossy_origin == InsufficientData {
        (
            VerdictLevel::Unknown,
            s(
                "Chưa đủ dữ liệu để kết luận",
                "Not enough data for a verdict",
            ),
            s(
                "Cần đo phổ toàn bài trước khi nói file là thật hay giả.",
                "The whole-file spectrum must be measured before calling the file real or fake.",
            ),
            s(
                "Chờ kiểm tra sâu chạy xong, hoặc bấm Kiểm tra lại. File quá ngắn hoặc im lặng sẽ không đo được.",
                "Wait for the deep check to finish, or run it again. Very short or silent files cannot be measured.",
            ),
        )
    } else if source.upsampling == SignsDetected || source.padded_bit_depth == SignsDetected {
        let mut fakes = Vec::new();
        if source.upsampling == SignsDetected {
            let rate = khz(meta.sample_rate as f64);
            fakes.push(if en {
                format!("the {rate} sample rate was raised from 44.1/48 kHz")
            } else {
                format!("sample rate {rate} được nâng lên từ 44,1/48 kHz")
            });
        }
        if source.padded_bit_depth == SignsDetected {
            let real = obs.and_then(|o| o.effective_bits).unwrap_or(16);
            let declared = meta.bit_depth.unwrap_or_default();
            fakes.push(if en {
                format!("only ~{real} of the {declared} bits carry sound")
            } else {
                format!("chỉ ~{real} trên {declared} bit có dữ liệu thật")
            });
        }
        let list = fakes.join("; ");
        let real = match (
            source.upsampling == SignsDetected,
            source.padded_bit_depth == SignsDetected,
        ) {
            (true, true) => s("CD (16 bit / 44,1 kHz)", "CD (16 bit / 44.1 kHz)"),
            (true, false) => s("bản gốc 44,1/48 kHz", "the original 44.1/48 kHz version"),
            _ => s("bản 16 bit", "a 16-bit version"),
        };
        (
            VerdictLevel::FakeHiRes,
            s(
                "Lossless thật, nhưng Hi-Res GIẢ",
                "Real lossless, but FAKE Hi-Res",
            ),
            if en {
                format!(
                    "Not converted from MP3, but the \"Hi-Res\" part is inflated: {list}. Real quality is about that of {real}."
                )
            } else {
                format!(
                    "Không phải chuyển từ MP3, nhưng phần \"Hi-Res\" bị làm phồng: {list}. Chất lượng thực tương đương {real}."
                )
            },
            s(
                "Nghe vẫn tốt như bản gốc, nhưng file lớn hơn mức cần thiết và không phải Hi-Res thật.",
                "It still sounds as good as the original, but it is bigger than needed and not real Hi-Res.",
            ),
        )
    } else if source.encoder_trace == SignsDetected {
        (
            VerdictLevel::Suspicious,
            s(
                "Nghi ngờ — tag có tên bộ nén MP3/AAC",
                "Suspicious — tags name an MP3/AAC encoder",
            ),
            s(
                "Phổ âm thanh trông bình thường, nhưng tag của file ghi tên một bộ nén lossy. Có thể file từng là MP3 chất lượng cao (320 kb/s), hoặc chỉ là tag bị chép nhầm.",
                "The spectrum looks normal, but the tags name a lossy encoder. The file may once have been a high-bitrate MP3 (320 kb/s), or the tag was just copied over.",
            ),
            s(
                "Đối chiếu với nơi tải/bản gốc trước khi tin là lossless thật.",
                "Compare with where you got it before trusting it as real lossless.",
            ),
        )
    } else {
        let up_to = audio_up_to_hz.map(khz).unwrap_or_else(|| "?".into());
        (
            VerdictLevel::LikelyGenuine,
            s("Có vẻ là lossless THẬT", "Looks like REAL lossless"),
            if en {
                format!(
                    "Sound reaches {up_to} with no lossy-style cut, and none of the checks found a sign of conversion or inflated specs."
                )
            } else {
                format!(
                    "Âm thanh kéo tới {up_to}, không bị cắt cụt kiểu MP3, và không phép dò nào thấy dấu hiệu chuyển đổi hay làm phồng thông số."
                )
            },
            s(
                "Lưu ý: không công cụ nào phân biệt chắc chắn được với MP3 320 kb/s chất lượng rất cao. Kết quả này là \"không thấy dấu hiệu giả\", không phải giấy chứng nhận.",
                "Note: no tool can reliably tell this apart from a very high quality 320 kb/s MP3. This means \"no fake signs found\", not a certificate.",
            ),
        )
    };
    SourceVerdict {
        level,
        title,
        summary,
        advice,
        estimated_source,
        audio_up_to_hz,
        format_limit_hz,
        checks,
        clean_checks,
        applicable_checks,
    }
}

fn has_decode_errors(report: &Report) -> bool {
    !report.errors.is_empty()
        || report.deep.as_ref().is_some_and(|d| {
            d.findings
                .iter()
                .any(|f| f.code == "decoder_warning" || f.code == "duration_mismatch")
        })
}
fn complete_measurement(report: &Report) -> bool {
    report.deep.as_ref().is_some_and(|deep| {
        deep.measured_seconds.is_finite()
            && deep.measured_seconds > 0.
            && report.metadata.channels > 0
            && deep.channels.len() == report.metadata.channels
            && !report.metadata.duration.is_some_and(|duration| {
                duration.is_finite()
                    && deep.measured_seconds + 0.5_f64.max(duration * 0.005) < duration
            })
    })
}
pub const TERMS: &[(&str, &str)] = &[
    ("Lossless / Lossy / Hi-Res", FORMAT_NOTE),
    (
        "Sample rate (Hz, kHz)",
        "Số mẫu âm thanh mỗi giây. 44.100 Hz = 44,1 kHz; tần số cao nhất biểu diễn được xấp xỉ một nửa sample rate (Nyquist). Sample rate lớn không tự chứng minh chất lượng tốt hơn.",
    ),
    (
        "Bit depth / Bitrate",
        "Bit depth là độ phân giải mỗi mẫu PCM (16/24 bit). Bitrate là lượng dữ liệu mỗi giây (kb/s). Đây là hai thông số khác nhau; bitrate cao không chứng minh nguồn lossless.",
    ),
    (
        "LUFS / Integrated loudness",
        "Độ lớn cảm nhận trung bình toàn bài có trọng số thính giác. Giá trị gần 0 hơn thường lớn tiếng hơn: −8 LUFS lớn hơn −18 LUFS. Không có một mức LUFS tối ưu cho mọi thể loại và mục đích.",
    ),
    (
        "LRA (LU)",
        "Loudness range: độ biến thiên độ lớn của bài nhạc theo phép đo EBU. Giá trị thấp thường đều tiếng hơn; cao thường biến thiên hơn. Không phải thang điểm chất lượng và không đồng nhất với dải động phần cứng.",
    ),
    (
        "Sample peak / dBFS",
        "Đỉnh lớn nhất trong các mẫu số. 0 dBFS là mốc full scale; −1 dBFS thấp hơn mốc đó 1 dB. Nhiều mẫu gần 0 có thể cần nghe lại, nhưng không đủ để kết luận clipping.",
    ),
    (
        "DR (Dynamic Range)",
        "Chênh lệch giữa đỉnh và độ lớn của những đoạn to nhất, tính theo khối 3 giây như các máy đo DR14. DR14 trở lên thường là bản master thoáng; DR6 trở xuống thường bị nén mạnh. Dùng để so các bản phát hành của cùng một album; có thể lệch ±1 so với công cụ khác. Không có điểm khi file im lặng hoặc ngắn hơn 6 giây.",
    ),
    (
        "True peak / dBTP",
        "Ước tính đỉnh của tín hiệu khi tái tạo giữa các mẫu. Có thể lớn hơn sample peak. Vượt 0 dBTP gợi ý nguy cơ quá tải khi tái tạo; nên nghe và kiểm tra lại trước khi xử lý.",
    ),
    (
        "RMS",
        "Mức năng lượng trung bình của tín hiệu. RMS không có trọng số cảm nhận như LUFS; RMS thấp có thể là nhạc nhẹ hoặc khoảng lặng chủ ý.",
    ),
    (
        "DC offset",
        "Độ lệch trung bình của tín hiệu khỏi 0. Độ lệch lớn có thể làm giảm khoảng trống đến đỉnh. Ngưỡng cảnh báo tùy cấu hình, không tự chứng minh file bị hỏng.",
    ),
    (
        "Tương quan L/R và mono",
        "Tương quan từ −1 đến +1 mô tả quan hệ giữa hai kênh. Gần +1: giống nhau; gần −1: đối pha mạnh, có thể triệt tiêu khi gộp mono. Cần xét hiệu ứng stereo và dụng ý bản phối.",
    ),
    (
        "Phổ, FFT và thang log",
        "Phổ thể hiện thời gian ngang, tần số dọc và biên độ qua màu. FFT lớn tăng chi tiết tần số nhưng giảm chi tiết thời gian. Thang log giúp quan sát vùng trầm. Vệt cắt phổ cũng có thể do nhạc cụ hoặc lọc chủ ý.",
    ),
    (
        "LUFS-S, PLR và PSR",
        "LUFS-M (momentary, cửa sổ 400 ms) và LUFS-S (short-term, 3 s) cho thấy độ lớn thay đổi theo thời gian. PLR = true peak − loudness tích hợp; PSR = true peak − LUFS-S cao nhất. PLR/PSR thấp thường là master bị nén mạnh, không tự nó là lỗi.",
    ),
    (
        "Hồ sơ chuẩn (Streaming, EBU R128, Podcast, CD)",
        "Mỗi hồ sơ là một bộ giới hạn loudness và true peak thường dùng khi phát hành. Đạt hoặc Không đạt chỉ nói file có nằm trong giới hạn đó hay không; nền tảng có thể chuẩn hóa lại âm lượng và dụng ý nghệ thuật vẫn là yếu tố quyết định.",
    ),
    (
        "Upsample / Clipping / Dropout",
        "Upsample tăng sample rate mà không đảm bảo thêm thông tin. Clipping là cắt đỉnh do quá tải. Dropout là gián đoạn tín hiệu. Các bộ dò thử nghiệm chỉ nêu dấu hiệu; transient, khoảng lặng hay bản phối có thể gây nhận xét nhầm.",
    ),
];
pub fn format_note(en: bool) -> &'static str {
    if en { FORMAT_NOTE_EN } else { FORMAT_NOTE }
}
pub fn source_note(en: bool) -> &'static str {
    if en { SOURCE_NOTE_EN } else { SOURCE_NOTE }
}

/// The glossary in the chosen language.
pub fn terms(en: bool) -> &'static [(&'static str, &'static str)] {
    if en { TERMS_EN } else { TERMS }
}
const TERMS_EN: &[(&str, &str)] = &[
    ("Lossless / Lossy / Hi-Res", FORMAT_NOTE_EN),
    (
        "Sample rate (Hz, kHz)",
        "Audio samples per second. 44,100 Hz = 44.1 kHz; the highest frequency that can be represented is about half the sample rate (Nyquist). A higher sample rate does not by itself mean better quality.",
    ),
    (
        "Bit depth / Bitrate",
        "Bit depth is the resolution of each PCM sample (16/24 bit). Bitrate is the amount of data per second (kb/s). They are different things; a high bitrate does not prove a lossless source.",
    ),
    (
        "LUFS / Integrated loudness",
        "Perceived average loudness of the whole track. Values closer to 0 are usually louder: -8 LUFS is louder than -18 LUFS. No single LUFS value is best for every genre and purpose.",
    ),
    (
        "LRA (LU)",
        "Loudness range: how much the loudness of a track varies, per the EBU measurement. Low values are usually more even, high values more varied. It is not a quality score and not the same as hardware dynamic range.",
    ),
    (
        "Sample peak / dBFS",
        "The largest sample value. 0 dBFS is full scale; -1 dBFS is 1 dB below it. Many samples near 0 may be worth a listen but do not prove clipping.",
    ),
    (
        "DR (Dynamic Range)",
        "Difference between the peak and the loudness of the loudest passages, computed in 3-second blocks like DR14 meters. DR14 and above is usually an open master; DR6 and below is usually heavily compressed. Use it to compare releases of the same album; it can differ by ±1 from other tools. No score for silent files or files shorter than 6 seconds.",
    ),
    (
        "True peak / dBTP",
        "Estimated peak of the signal as reconstructed between samples. It can exceed the sample peak. Above 0 dBTP suggests a risk of overload on playback; listen and check before processing.",
    ),
    (
        "RMS",
        "Average signal energy. Unlike LUFS it is not weighted for hearing; a low RMS can simply be quiet music or intended silence.",
    ),
    (
        "DC offset",
        "Average offset of the signal from zero. A large offset reduces headroom. The warning threshold is configurable and does not by itself mean the file is broken.",
    ),
    (
        "L/R correlation and mono",
        "Correlation from -1 to +1 describes how the two channels relate. Near +1 they are alike; near -1 they are strongly out of phase and may cancel in mono. Consider stereo effects and the intent of the mix.",
    ),
    (
        "Spectrogram, FFT and log scale",
        "The spectrogram shows time across, frequency upwards and level as colour. A larger FFT gives more frequency detail but less time detail. The log scale helps with the low end. A cut-off in the spectrum can also come from instruments or deliberate filtering.",
    ),
    (
        "LUFS-S, PLR and PSR",
        "LUFS-M (momentary, 400 ms window) and LUFS-S (short-term, 3 s) show how loudness changes over time. PLR = true peak - integrated loudness; PSR = true peak - highest LUFS-S. Low PLR/PSR usually means a heavily compressed master, which is not in itself a fault.",
    ),
    (
        "Delivery profiles (Streaming, EBU R128, Podcast, CD)",
        "Each profile is a set of loudness and true-peak limits commonly used for release. Pass or Fail only says whether the file is within them; platforms may normalise loudness again, and artistic intent still decides.",
    ),
    (
        "Upsample / Clipping / Dropout",
        "Upsampling raises the sample rate without adding information. Clipping is cut-off peaks from overload. A dropout is a gap in the signal. The experimental detectors only point at signs; transients, silence or the mix can mislead them.",
    ),
];

/// Machine-readable outcome of [`assess`]; UI colours must use this, never the title text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Full measurement, no technical findings.
    Clean,
    /// Findings or true-peak overs that need listening.
    Attention,
    /// Decoder errors/warnings: data may be missing or concealed.
    DecodeProblem,
    /// No complete deep measurement yet.
    Incomplete,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Assessment {
    pub severity: Severity,
    pub title: &'static str,
    pub explanation: &'static str,
    pub action: &'static str,
}
pub fn assess(report: &Report) -> Assessment {
    assess_in(report, false)
}

pub fn assess_in(report: &Report, en: bool) -> Assessment {
    // Each text is `[title, explanation, action]`.
    let result = |severity, vi: [&'static str; 3], english: [&'static str; 3]| {
        let [title, explanation, action] = if en { english } else { vi };
        Assessment {
            severity,
            title,
            explanation,
            action,
        }
    };
    if has_decode_errors(report) {
        return result(
            Severity::DecodeProblem,
            [
                "Cần kiểm tra khả năng giải mã",
                "Quá trình đọc ghi nhận lỗi hoặc cảnh báo decoder; dữ liệu có thể thiếu hoặc đã được che lỗi.",
                "Xem log, nghe tại vùng bất thường và đối chiếu bản gốc trước khi sử dụng.",
            ],
            [
                "Check that the file decodes",
                "Reading it raised decoder errors or warnings; data may be missing or concealed.",
                "Read the log, listen to the affected parts and compare with the original before using it.",
            ],
        );
    }
    let Some(deep) = report.deep.as_ref() else {
        return result(
            Severity::Incomplete,
            [
                "Chưa đủ dữ liệu đánh giá",
                "Chưa có kết quả kiểm tra sâu toàn bài.",
                "Chờ kiểm tra sâu hoàn tất hoặc chạy Kiểm tra lại.",
            ],
            [
                "Not enough data to assess",
                "There is no whole-track deep analysis yet.",
                "Wait for the deep analysis to finish, or analyze again.",
            ],
        );
    };
    if !complete_measurement(report) {
        return result(
            Severity::Incomplete,
            [
                "Chưa đủ dữ liệu đánh giá",
                "Thời lượng hoặc số kênh đo được chưa bao phủ file.",
                "Chạy lại kiểm tra toàn bài; chưa dùng các số đo này để kết luận.",
            ],
            [
                "Not enough data to assess",
                "The measured duration or channel count does not cover the file.",
                "Analyze the whole track again; do not draw conclusions from these figures.",
            ],
        );
    }
    if deep.true_peak_dbtp.is_some_and(|v| v > 0.)
        || deep.findings.iter().any(|f| f.code == "true_peak")
    {
        return result(
            Severity::Attention,
            [
                "Cần kiểm tra đỉnh tín hiệu",
                "True peak vượt 0 dBTP, có nguy cơ quá tải khi tái tạo âm thanh.",
                "Nghe lại các đoạn lớn tiếng; cân nhắc giảm gain khi phát hoặc xuất bản.",
            ],
            [
                "Check the signal peaks",
                "True peak is above 0 dBTP, so playback may overload.",
                "Listen to the loud passages; consider lowering the gain when playing or publishing.",
            ],
        );
    }
    if deep.findings.iter().any(|f| {
        !matches!(
            f.code.as_str(),
            "band_limit_observation"
                | "upsample_suspect"
                | "quantization_grid"
                // Informational / observational: they describe the file, not a defect.
                | "true_peak_region"
                | "encoder_delay"
                | "replaygain_mismatch"
                | "bandwidth_drop"
                | "band_mono"
        )
    }) {
        return result(
            Severity::Attention,
            [
                "Có điểm cần nghe lại",
                "Các quy tắc ghi nhận dấu hiệu cần đối chiếu. Khoảng lặng, lệch kênh hoặc đặc điểm phổ có thể là dụng ý nghệ thuật.",
                "Đọc từng nhận xét và mở vùng tương ứng trên phổ; không tự kết luận file hỏng.",
            ],
            [
                "Some parts are worth a listen",
                "The rules found signs to check. Silence, channel imbalance or spectral traits can be artistic choices.",
                "Read each finding and open that region on the spectrogram; do not assume the file is broken.",
            ],
        );
    }
    result(
        Severity::Clean,
        [
            "Chưa ghi nhận bất thường kỹ thuật",
            "Đã đo toàn bài và chưa có cảnh báo kỹ thuật theo cấu hình hiện tại. Xem riêng dấu hiệu nguồn; kết quả này không xác nhận nguồn gốc hoặc chất lượng nghe.",
            "Nghe thử để đánh giá bản thu và bản phối; tham khảo định dạng, LUFS, LRA và true peak bên dưới.",
        ],
        [
            "No technical anomaly found",
            "The whole track was measured and nothing was flagged under the current settings. See the source checks separately; this does not certify provenance or listening quality.",
            "Listen to judge the recording and mix; see the format, LUFS, LRA and true peak below.",
        ],
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Report {
        Report::new(
            Metadata {
                path: "x.wav".into(),
                bytes: 1,
                modified_unix_ms: None,
                codec: "flac".into(),
                container: "flac".into(),
                duration: Some(10.),
                sample_rate: 96000,
                channels: 2,
                bit_rate: None,
                bit_depth: Some(24),
                stream_index: 0,
                audio_streams: 1,
                channel_layout: String::new(),
                streams: vec![],
                ..Default::default()
            },
            4096,
            String::new(),
        )
    }
    #[test]
    fn labels_use_codec_and_require_known_resolution() {
        let mut r = report();
        assert!(hi_res(&r.metadata));
        r.metadata.codec = "mp3".into();
        assert_eq!(encoding(&r.metadata.codec), Encoding::Lossy);
        assert!(!hi_res(&r.metadata));
        r.metadata.path = "misleading.flac".into();
        assert_eq!(format_label(&r.metadata), "Lossy");
        r.metadata.codec = "flac".into();
        r.metadata.bit_depth = None;
        assert!(!hi_res(&r.metadata));
        r.metadata.bit_depth = Some(24);
        r.metadata.sample_rate = 48000;
        assert!(!hi_res(&r.metadata));
        assert_eq!(encoding("wavpack"), Encoding::Unknown);
        assert_eq!(encoding("dts"), Encoding::Unknown);
        assert_eq!(encoding("pcm_s24le"), Encoding::Lossless);
    }
    #[test]
    fn unfinished_and_failed_analysis_never_gets_clean_assessment() {
        let mut r = report();
        assert_eq!(assess(&r).title, "Chưa đủ dữ liệu đánh giá");
        assert_eq!(assess(&r).severity, Severity::Incomplete);
        r.deep = Some(crate::model::DeepResult {
            measured_seconds: 2.,
            channels: vec![Default::default(); 2],
            ..Default::default()
        });
        assert_eq!(assess(&r).title, "Chưa đủ dữ liệu đánh giá");
        assert_eq!(assess(&r).severity, Severity::Incomplete);
        r.deep.as_mut().unwrap().measured_seconds = 10.;
        assert_eq!(assess(&r).title, "Chưa ghi nhận bất thường kỹ thuật");
        assert_eq!(assess(&r).severity, Severity::Clean);
        r.deep.as_mut().unwrap().true_peak_dbtp = Some(0.4);
        assert_eq!(assess(&r).title, "Cần kiểm tra đỉnh tín hiệu");
        assert_eq!(assess(&r).severity, Severity::Attention);
        r.errors.push("decode failed".into());
        assert_eq!(assess(&r).title, "Cần kiểm tra khả năng giải mã");
        assert_eq!(assess(&r).severity, Severity::DecodeProblem);
    }

    fn observed_report() -> Report {
        let mut r = report();
        r.deep = Some(crate::model::DeepResult {
            measured_seconds: 10.,
            channels: vec![Default::default(); 2],
            source_observations: Some(crate::model::SourceObservations {
                bandwidth_hz: Some(30000.),
                active_samples: 50000,
                grid16_fraction: Some(0.1),
                ..Default::default()
            }),
            ..Default::default()
        });
        r
    }

    #[test]
    fn missing_or_legacy_observations_never_implies_authenticity() {
        let mut r = observed_report();
        r.deep.as_mut().unwrap().source_observations = None;
        let s = source_assessment(&r);
        assert_eq!(s.lossy_origin, SourceStatus::InsufficientData);
        assert_eq!(s.upsampling, SourceStatus::InsufficientData);
        assert_eq!(s.padded_bit_depth, SourceStatus::InsufficientData);
        let mut json = serde_json::to_value(&r).unwrap();
        json["deep"]
            .as_object_mut()
            .unwrap()
            .remove("source_observations");
        let legacy: Report = serde_json::from_value(json).unwrap();
        assert_eq!(
            source_assessment(&legacy).lossy_origin,
            SourceStatus::InsufficientData
        );
    }

    #[test]
    fn source_findings_are_separate_from_technical_health() {
        let mut r = observed_report();
        let no_signs = source_assessment(&r);
        assert_eq!(no_signs.lossy_origin, SourceStatus::NoSignsDetected);
        assert_eq!(no_signs.upsampling, SourceStatus::NoSignsDetected);
        assert_eq!(no_signs.padded_bit_depth, SourceStatus::NoSignsDetected);
        for code in [
            "band_limit_observation",
            "upsample_suspect",
            "quantization_grid",
        ] {
            r.deep
                .as_mut()
                .unwrap()
                .findings
                .push(crate::model::Finding {
                    code: code.into(),
                    message: String::new(),
                    start: None,
                    end: None,
                });
        }
        let s = source_assessment(&r);
        assert_eq!(s.lossy_origin, SourceStatus::SignsDetected);
        assert_eq!(s.upsampling, SourceStatus::SignsDetected);
        assert_eq!(s.padded_bit_depth, SourceStatus::SignsDetected);
        assert_eq!(assess(&r).title, "Chưa ghi nhận bất thường kỹ thuật");
        assert!(format_label(&r.metadata).contains("thông số"));
    }

    #[test]
    fn short_silent_incomplete_or_failed_analysis_cannot_clear_source_checks() {
        let mut r = observed_report();
        let obs = r
            .deep
            .as_mut()
            .unwrap()
            .source_observations
            .as_mut()
            .unwrap();
        obs.bandwidth_hz = None;
        obs.grid16_fraction = None;
        obs.active_samples = 0;
        let s = source_assessment(&r);
        assert_eq!(s.lossy_origin, SourceStatus::InsufficientData);
        assert_eq!(s.upsampling, SourceStatus::InsufficientData);
        assert_eq!(s.padded_bit_depth, SourceStatus::InsufficientData);
        r = observed_report();
        r.deep.as_mut().unwrap().measured_seconds = 2.;
        assert_eq!(
            source_assessment(&r).upsampling,
            SourceStatus::InsufficientData
        );
        r = observed_report();
        r.errors.push("decoder failed".into());
        assert_eq!(
            source_assessment(&r).padded_bit_depth,
            SourceStatus::InsufficientData
        );
        r = observed_report();
        r.deep
            .as_mut()
            .unwrap()
            .findings
            .push(crate::model::Finding {
                code: "decoder_warning".into(),
                message: String::new(),
                start: None,
                end: None,
            });
        assert_eq!(
            source_assessment(&r).lossy_origin,
            SourceStatus::InsufficientData
        );
    }

    #[test]
    fn checks_respect_codec_resolution_and_detector_scope() {
        let mut r = observed_report();
        r.metadata.sample_rate = 44100;
        r.metadata.bit_depth = Some(16);
        let s = source_assessment(&r);
        assert_eq!(s.upsampling, SourceStatus::NotApplicable);
        assert_eq!(s.padded_bit_depth, SourceStatus::NotApplicable);
        r.metadata.codec = "mp3".into();
        assert_eq!(
            source_assessment(&r).lossy_origin,
            SourceStatus::NotApplicable
        );
        r.metadata.codec = "unknown".into();
        r.metadata.bit_depth = None;
        let s = source_assessment(&r);
        assert_eq!(s.lossy_origin, SourceStatus::InsufficientData);
        assert_eq!(s.padded_bit_depth, SourceStatus::InsufficientData);
        assert_eq!(encoding("pcm_alaw"), Encoding::Lossy);
        assert_eq!(encoding("pcm_mulaw"), Encoding::Lossy);
    }

    #[test]
    fn encoder_tags_flag_lossy_encoders_but_not_ffmpeg_or_flac() {
        for text in [
            "LAME3.100",
            "Lavc60.3.100 libmp3lame",
            "Nero AAC Codec",
            "libfdk_aac",
            "FhG IIS",
        ] {
            assert!(lossy_encoder_token(text).is_some(), "{text}");
        }
        for text in [
            "Lavf60.16.100",
            "reference libFLAC 1.3.4 20220220",
            "Exact Audio Copy",
            "Isaac Hayes",
            "iTunes 12",
        ] {
            assert!(lossy_encoder_token(text).is_none(), "{text}");
        }
        let mut r = report();
        r.metadata.tags.provenance.clear();
        assert_eq!(
            source_assessment(&r).encoder_trace,
            SourceStatus::InsufficientData
        );
        r.metadata.tags.provenance = vec!["Lavf60.16.100".into()];
        let s = source_assessment(&r);
        assert_eq!(s.encoder_trace, SourceStatus::NoSignsDetected);
        assert!(s.reasons.encoder_trace.contains("FFmpeg"));
        r.metadata.tags.provenance.push("LAME3.99r".into());
        assert_eq!(
            source_assessment(&r).encoder_trace,
            SourceStatus::SignsDetected
        );
        r.metadata.codec = "mp3".into();
        assert_eq!(
            source_assessment(&r).encoder_trace,
            SourceStatus::NotApplicable
        );
    }

    #[test]
    fn recompression_compares_bitrate_with_spectral_edge() {
        let mut r = observed_report();
        r.metadata.codec = "mp3".into();
        r.metadata.bit_depth = None;
        r.metadata.sample_rate = 44100;
        r.metadata.bit_rate = Some(320_000);
        let edge = |r: &mut Report, hz: Option<f64>| {
            let o = r
                .deep
                .as_mut()
                .unwrap()
                .source_observations
                .as_mut()
                .unwrap();
            o.cliff_hz = hz;
            o.bandwidth_hz = hz;
        };
        edge(&mut r, Some(16_000.));
        assert_eq!(
            source_assessment(&r).recompression,
            SourceStatus::SignsDetected
        );
        edge(&mut r, Some(20_300.));
        assert_eq!(
            source_assessment(&r).recompression,
            SourceStatus::NoSignsDetected
        );
        r.metadata.bit_rate = Some(128_000);
        edge(&mut r, Some(16_000.));
        assert_eq!(
            source_assessment(&r).recompression,
            SourceStatus::InsufficientData
        );
        r.metadata.bit_rate = None;
        assert_eq!(
            source_assessment(&r).recompression,
            SourceStatus::InsufficientData
        );
        r.metadata.codec = "flac".into();
        assert_eq!(
            source_assessment(&r).recompression,
            SourceStatus::NotApplicable
        );
        assert_eq!(SourceStatus::SignsDetected.label(false), "Nghi ngờ");
        assert_eq!(SourceStatus::NoSignsDetected.label(false), "Chưa thấy");
    }

    #[test]
    fn verdict_rank_orders_from_clean_to_fake() {
        use VerdictLevel::*;
        let ordered = [
            LikelyGenuine,
            Lossy,
            Unknown,
            Suspicious,
            FakeHiRes,
            LikelyFake,
        ];
        assert_eq!(ordered.map(VerdictLevel::rank), [0, 1, 2, 3, 4, 5]);
    }
}
