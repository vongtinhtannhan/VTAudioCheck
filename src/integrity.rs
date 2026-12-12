//! Integrity checks for lossless files.
//!
//! * FLAC: the MD5 of the unencoded samples stored in STREAMINFO is compared with the MD5 of
//!   what the decoder actually produces (with FFmpeg's frame CRC checking enabled).
//! * Other lossless formats with block checksums (WavPack, APE, TAK, TTA …): a full decode with
//!   CRC/bitstream checking; any decoder complaint fails the check.
//! * PCM containers (WAV, AIFF …) carry no checksum: reported as not applicable.
//! * CD-rip databases (AccurateRip, CUETools DB) need an online lookup and track offsets; this
//!   offline tool does not attempt them.
use crate::{
    assessment::{Encoding, encoding},
    backend::{Backend, Cancel, DecodeOptions},
    md5::{self, Md5},
    model::{IntegrityResult, IntegrityStatus, Metadata},
};
use anyhow::{Result, bail};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// MD5 stored in the FLAC STREAMINFO block; `None` when absent or all zero (not computed).
pub fn flac_embedded_md5(path: &Path) -> Option<[u8; 16]> {
    let mut file = File::open(path).ok()?;
    let start = crate::tags::audio_start(path);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut head = [0u8; 4 + 4 + 34];
    file.read_exact(&mut head).ok()?;
    if &head[..4] != b"fLaC" || head[4] & 0x7f != 0 {
        return None;
    }
    let md5: [u8; 16] = head[8 + 18..8 + 34].try_into().ok()?;
    md5.iter().any(|b| *b != 0).then_some(md5)
}

/// Writes `value` (full scale ±1) as a signed little-endian integer of `bits` bits stored in
/// `(bits + 7) / 8` bytes — the layout FLAC's MD5 is defined over.
fn push_sample(out: &mut Vec<u8>, value: f32, bits: u32) {
    let scale = (1u64 << (bits - 1)) as f64;
    let max = scale - 1.;
    let v = (f64::from(value) * scale).round().clamp(-scale, max) as i64;
    out.extend_from_slice(&v.to_le_bytes()[..bits.div_ceil(8) as usize]);
}

pub fn check(backend: &Backend, meta: &Metadata, cancel: &Cancel) -> Result<IntegrityResult> {
    let codec = meta.codec.as_str();
    let crc_args = vec!["-err_detect".to_string(), "+crccheck+bitstream".to_string()];
    let options = DecodeOptions {
        input_args: crc_args,
        ..Default::default()
    };
    if codec == "flac" {
        let embedded = flac_embedded_md5(&meta.path);
        let Some(bits) = meta.bit_depth.filter(|b| (1..=32).contains(b)) else {
            bail!("Không rõ bit depth của FLAC; không đối chiếu MD5 được");
        };
        let mut hasher = Md5::new();
        let mut bytes = Vec::new();
        let decoded = backend.pcm_decode(meta, &options, cancel, |pcm| {
            bytes.clear();
            for &sample in pcm {
                push_sample(&mut bytes, sample, bits);
            }
            hasher.update(&bytes);
            Ok(())
        });
        let log = match decoded {
            Ok(output) => output.log,
            Err(error) => {
                // A stop request says nothing about the file.
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    bail!("Đã dừng");
                }
                return Ok(IntegrityResult {
                    method: "FLAC frame CRC + MD5".into(),
                    status: IntegrityStatus::Fail,
                    detail: format!("Giải mã thất bại hoặc phát hiện frame lỗi: {error:#}"),
                    embedded_md5: embedded.map(|m| md5::hex(&m)),
                    decoded_md5: None,
                });
            }
        };
        // Samples arrive as f32, which cannot hold more than 24 bits exactly: an MD5 of
        // deeper audio would differ even for a perfect file.
        let exact = bits <= 24;
        let decoded_md5 = exact.then(|| md5::hex(&hasher.finish()));
        let problems = decoder_problems(&log);
        let (status, detail) = match (&embedded, problems.is_empty()) {
            (_, false) => (
                IntegrityStatus::Fail,
                format!("Decoder báo lỗi: {problems}"),
            ),
            (Some(_), true) if !exact => (
                IntegrityStatus::NotApplicable,
                "FLAC trên 24 bit: không đối chiếu MD5 được; frame CRC vẫn hợp lệ.".into(),
            ),
            (Some(m), true) if decoded_md5.as_deref() == Some(md5::hex(m).as_str()) => (
                IntegrityStatus::Pass,
                "MD5 nhúng khớp với dữ liệu giải mã; mọi frame CRC hợp lệ.".into(),
            ),
            (Some(_), true) => (
                IntegrityStatus::Fail,
                "MD5 nhúng KHÁC dữ liệu giải mã: file có thể bị hỏng hoặc chỉnh sửa sau khi mã hóa."
                    .into(),
            ),
            (None, true) => (
                IntegrityStatus::NotApplicable,
                "File không có MD5 nhúng (encoder không ghi); frame CRC vẫn hợp lệ.".into(),
            ),
        };
        return Ok(IntegrityResult {
            method: "FLAC frame CRC + MD5".into(),
            status,
            detail,
            embedded_md5: embedded.map(|m| md5::hex(&m)),
            decoded_md5,
        });
    }
    let has_block_crc = matches!(
        codec,
        "wavpack" | "ape" | "tak" | "tta" | "alac" | "shorten" | "truehd" | "mlp" | "wmalossless"
    );
    if encoding(codec) == Encoding::Lossless && !has_block_crc {
        return Ok(IntegrityResult {
            method: "—".into(),
            status: IntegrityStatus::NotApplicable,
            detail: "Định dạng PCM không có checksum nhúng để đối chiếu.".into(),
            embedded_md5: None,
            decoded_md5: None,
        });
    }
    let outcome = backend.pcm_decode(meta, &options, cancel, |_| Ok(()));
    let method = if has_block_crc {
        "Giải mã + CRC khối"
    } else {
        "Giải mã toàn bộ"
    };
    Ok(match outcome {
        Ok(output) => {
            let problems = decoder_problems(&output.log);
            if problems.is_empty() {
                IntegrityResult {
                    method: method.into(),
                    status: IntegrityStatus::Pass,
                    detail: if has_block_crc {
                        "Giải mã toàn bộ file, không có lỗi CRC/bitstream.".into()
                    } else {
                        "Giải mã không báo lỗi (định dạng lossy không có checksum PCM để đối chiếu)."
                            .into()
                    },
                    embedded_md5: None,
                    decoded_md5: None,
                }
            } else {
                IntegrityResult {
                    method: method.into(),
                    status: IntegrityStatus::Fail,
                    detail: format!("Decoder báo lỗi: {problems}"),
                    embedded_md5: None,
                    decoded_md5: None,
                }
            }
        }
        Err(error) => {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                bail!("Đã dừng");
            }
            IntegrityResult {
                method: method.into(),
                status: IntegrityStatus::Fail,
                detail: format!("Giải mã thất bại: {error:#}"),
                embedded_md5: None,
                decoded_md5: None,
            }
        }
    })
}

fn decoder_problems(log: &str) -> String {
    log.lines()
        .filter(|line| {
            let line = line.to_lowercase();
            ["error", "crc", "invalid", "corrupt", "failed", "mismatch"]
                .iter()
                .any(|word| line.contains(word))
        })
        .take(5)
        .collect::<Vec<_>>()
        .join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_are_packed_like_flac_md5_input() {
        let mut out = Vec::new();
        push_sample(&mut out, 0.5, 16);
        push_sample(&mut out, -1., 16);
        assert_eq!(out, [0x00, 0x40, 0x00, 0x80]);
        out.clear();
        push_sample(&mut out, 0.5, 24);
        assert_eq!(out, [0x00, 0x00, 0x40]);
        out.clear();
        push_sample(&mut out, 1., 16); // clamps to +32767
        assert_eq!(out, [0xff, 0x7f]);
    }
    #[test]
    fn all_zero_md5_means_not_computed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.flac");
        let mut file = b"fLaC".to_vec();
        file.extend([0x80, 0, 0, 34]);
        file.extend([0u8; 18]);
        file.extend([0u8; 16]);
        std::fs::write(&path, &file).unwrap();
        assert_eq!(flac_embedded_md5(&path), None);
        let n = file.len();
        file[n - 1] = 7;
        std::fs::write(&path, &file).unwrap();
        assert_eq!(flac_embedded_md5(&path).unwrap()[15], 7);
    }
}
