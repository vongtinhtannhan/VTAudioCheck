//! Tags / ReplayGain from `ffprobe` JSON and cover-art extraction.
//!
//! The bundled FFmpeg is audio-only (no image decoders or muxers), so embedded pictures are
//! located by reading the container structure directly (FLAC PICTURE block, ID3v2 APIC, MP4
//! `covr`). The raw JPEG/PNG bytes are decoded by the `image` crate in the UI.
use crate::model::Tags;
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// Case-insensitive tag lookup across the format and stream tag objects.
fn get(sources: &[&Value], keys: &[&str]) -> Option<String> {
    for source in sources {
        let Some(map) = source.as_object() else {
            continue;
        };
        for (name, value) in map {
            if keys.iter().any(|k| name.eq_ignore_ascii_case(k))
                && let Some(text) = value.as_str()
                && !text.trim().is_empty()
            {
                return Some(text.trim().to_string());
            }
        }
    }
    None
}

/// Every non-empty value of the given keys across the tag objects, trimmed and de-duplicated.
fn collect(sources: &[&Value], keys: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for source in sources {
        let Some(map) = source.as_object() else {
            continue;
        };
        for (name, value) in map {
            if keys.iter().any(|k| name.eq_ignore_ascii_case(k))
                && let Some(text) = value.as_str()
            {
                let text: String = text.trim().chars().take(200).collect();
                if !text.is_empty() && !out.contains(&text) {
                    out.push(text);
                }
            }
        }
    }
    out
}

/// `"-6.50 dB"` → `-6.5`.
pub fn parse_number(text: &str) -> Option<f64> {
    text.split_whitespace()
        .next()?
        .trim_end_matches(|c: char| c.is_alphabetic())
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

pub fn parse(format_tags: &Value, stream_tags: &Value) -> Tags {
    let sources = [format_tags, stream_tags];
    let text = |keys: &[&str]| get(&sources, keys).unwrap_or_default();
    let number = |keys: &[&str]| get(&sources, keys).and_then(|t| parse_number(&t));
    // "3" or "3/12".
    let position = |keys: &[&str]| {
        get(&sources, keys)
            .and_then(|t| t.split('/').next()?.trim().parse::<u32>().ok())
            .filter(|&n| n > 0)
    };
    Tags {
        track: position(&["track", "tracknumber"]),
        disc: position(&["disc", "discnumber"]),
        title: text(&["title"]),
        artist: text(&["artist", "album_artist"]),
        album: text(&["album"]),
        encoder: text(&["encoder", "encoded_by"]),
        provenance: collect(
            &sources,
            &[
                "encoder",
                "encoded_by",
                "encoded_with",
                "encoding_settings",
                "encodersettings",
                "software",
                "tool",
            ],
        ),
        track_gain_db: number(&["replaygain_track_gain"]),
        track_peak: number(&["replaygain_track_peak"]),
        album_gain_db: number(&["replaygain_album_gain"]),
        has_cover: false,
    }
}

/// ReplayGain 2.0 reference loudness.
pub const REPLAYGAIN_REFERENCE_LUFS: f64 = -18.;

/// Difference between the gain stored in the tags and the gain that would bring the measured
/// loudness to the ReplayGain reference, in dB. `None` without a tag or a measurement.
pub fn replaygain_deviation(tags: &Tags, integrated_lufs: Option<f64>) -> Option<f64> {
    let tagged = tags.track_gain_db?;
    let expected = REPLAYGAIN_REFERENCE_LUFS - integrated_lufs?;
    Some(tagged - expected)
}

// ---- Cover art ---------------------------------------------------------------------------

const MAX_PICTURE: usize = 16 * 1024 * 1024;

fn be32(bytes: &[u8]) -> usize {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
}

fn read_exact_at(file: &mut File, offset: u64, len: usize) -> Option<Vec<u8>> {
    if len > MAX_PICTURE {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buffer = vec![0; len];
    file.read_exact(&mut buffer).ok()?;
    Some(buffer)
}

/// Skips a leading ID3v2 tag and returns `(offset after tag, tag size incl. header, version)`.
fn id3v2(file: &mut File) -> Option<(u64, u8)> {
    let head = read_exact_at(file, 0, 10)?;
    if &head[..3] != b"ID3" {
        return None;
    }
    let size = head[6..10]
        .iter()
        .fold(0usize, |acc, b| (acc << 7) | (*b as usize & 0x7f));
    Some((10 + size as u64, head[3]))
}

/// Offset of the first byte after an optional ID3v2 tag.
pub fn audio_start(path: &Path) -> u64 {
    File::open(path)
        .ok()
        .and_then(|mut f| id3v2(&mut f))
        .map_or(0, |(end, _)| end)
}

fn flac_picture(file: &mut File, start: u64) -> Option<Vec<u8>> {
    if read_exact_at(file, start, 4)? != b"fLaC" {
        return None;
    }
    let mut offset = start + 4;
    let (mut best, mut best_type) = (None, 255u32);
    loop {
        let header = read_exact_at(file, offset, 4)?;
        let last = header[0] & 0x80 != 0;
        let kind = header[0] & 0x7f;
        let length = u32::from_be_bytes([0, header[1], header[2], header[3]]) as usize;
        if kind == 6 && length <= MAX_PICTURE {
            let block = read_exact_at(file, offset + 4, length)?;
            // type, mime, description, w, h, depth, colours, data
            let mut at = 0;
            let picture_type = be32(block.get(at..at + 4)?) as u32;
            at += 4;
            let mime = be32(block.get(at..at + 4)?);
            at += 4 + mime;
            let description = be32(block.get(at..at + 4)?);
            at += 4 + description + 16;
            let size = be32(block.get(at..at + 4)?);
            at += 4;
            let data = block.get(at..at + size)?.to_vec();
            // Prefer the front cover (type 3).
            let rank = if picture_type == 3 {
                0
            } else {
                picture_type + 1
            };
            if rank < best_type {
                best_type = rank;
                best = Some(data);
            }
        }
        if last {
            return best;
        }
        offset += 4 + length as u64;
    }
}

fn id3_picture(file: &mut File) -> Option<Vec<u8>> {
    let (end, version) = id3v2(file)?;
    let tag = read_exact_at(file, 10, (end - 10) as usize)?;
    let (id_len, header_len) = if version == 2 { (3, 6) } else { (4, 10) };
    let mut at = 0;
    while at + header_len <= tag.len() {
        let id = &tag[at..at + id_len];
        if id[0] == 0 {
            break;
        }
        let size = match version {
            2 => (tag[at + 3] as usize) << 16 | (tag[at + 4] as usize) << 8 | tag[at + 5] as usize,
            4 => tag[at + 4..at + 8]
                .iter()
                .fold(0usize, |a, b| (a << 7) | (*b as usize & 0x7f)),
            _ => be32(&tag[at + 4..at + 8]),
        };
        let body = tag.get(at + header_len..at + header_len + size)?;
        if id == b"APIC" || id == b"PIC" {
            let encoding = *body.first()?;
            let mut p = 1;
            // MIME (v2.3+: NUL-terminated; v2.2: three bytes), picture type, description.
            if version == 2 {
                p += 3;
            } else {
                p += body.get(p..)?.iter().position(|b| *b == 0)? + 1;
            }
            p += 1;
            let wide = matches!(encoding, 1 | 2);
            if wide {
                while body.get(p..p + 2)? != [0, 0] {
                    p += 2;
                }
                p += 2;
            } else {
                p += body.get(p..)?.iter().position(|b| *b == 0)? + 1;
            }
            return body.get(p..).map(<[u8]>::to_vec);
        }
        at += header_len + size;
    }
    None
}

fn mp4_cover(file: &mut File) -> Option<Vec<u8>> {
    // Find `moov/udta/meta/ilst/covr/data` by walking atoms.
    fn walk(file: &mut File, start: u64, end: u64, path: &[&[u8; 4]]) -> Option<Vec<u8>> {
        let mut offset = start;
        while offset + 8 <= end {
            let head = read_exact_at(file, offset, 8)?;
            let mut size = be32(&head[..4]) as u64;
            let kind: [u8; 4] = head[4..8].try_into().ok()?;
            let mut header = 8;
            if size == 1 {
                let big = read_exact_at(file, offset + 8, 8)?;
                size = u64::from_be_bytes(big.try_into().ok()?);
                header = 16;
            } else if size == 0 {
                size = end - offset;
            }
            if size < header {
                return None;
            }
            if let Some((first, rest)) = path.split_first()
                && &kind == *first
            {
                // `meta` is a full box: 4 extra bytes before its children.
                let skip = if &kind == b"meta" { 4 } else { 0 };
                if let Some(found) = walk(file, offset + header + skip, offset + size, rest) {
                    return Some(found);
                }
            } else if path.is_empty() && &kind == b"data" {
                return read_exact_at(file, offset + header + 8, (size - header - 8) as usize);
            }
            offset += size;
        }
        None
    }
    let length = file.metadata().ok()?.len();
    walk(
        file,
        0,
        length,
        &[b"moov", b"udta", b"meta", b"ilst", b"covr"],
    )
}

/// Raw image bytes (JPEG or PNG) of the embedded front cover, if any.
pub fn extract_cover(path: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let start = id3v2(&mut file).map_or(0, |(end, _)| end);
    let picture = flac_picture(&mut file, start)
        .or_else(|| id3_picture(&mut file))
        .or_else(|| mp4_cover(&mut file))?;
    let looks_like_image = picture.starts_with(&[0xFF, 0xD8]) || picture.starts_with(b"\x89PNG");
    looks_like_image.then_some(picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn track_and_disc_numbers_accept_the_of_total_form() {
        let tags = parse(
            &serde_json::json!({"track": "3/12", "DISCNUMBER": "2"}),
            &Value::Null,
        );
        assert_eq!((tags.track, tags.disc), (Some(3), Some(2)));
        let none = parse(
            &serde_json::json!({"track": "A1", "disc": "0"}),
            &Value::Null,
        );
        assert_eq!((none.track, none.disc), (None, None));
    }
    #[test]
    fn replaygain_values_and_deviation() {
        let tags = parse(
            &serde_json::json!({"REPLAYGAIN_TRACK_GAIN": "-6.50 dB", "ARTIST": "A", "replaygain_track_peak": "0.988"}),
            &Value::Null,
        );
        assert_eq!(tags.track_gain_db, Some(-6.5));
        assert_eq!(tags.track_peak, Some(0.988));
        assert_eq!(tags.artist, "A");
        // Measured -11.5 LUFS → expected gain -6.5 dB: no deviation.
        assert!(replaygain_deviation(&tags, Some(-11.5)).unwrap().abs() < 1e-9);
        assert!((replaygain_deviation(&tags, Some(-9.5)).unwrap() - 2.).abs() < 1e-9);
        assert_eq!(replaygain_deviation(&Tags::default(), Some(-9.5)), None);
    }
    #[test]
    fn flac_front_cover_is_found_after_an_id3_tag() {
        let mut picture = Vec::new();
        for value in [3u32, 9] {
            picture.extend(value.to_be_bytes());
            if value == 9 {
                picture.extend(b"image/png");
            }
        }
        picture.extend(0u32.to_be_bytes()); // empty description
        picture.extend([0u8; 16]);
        let data = b"\x89PNG-fake";
        picture.extend((data.len() as u32).to_be_bytes());
        picture.extend(data);
        let mut file = Vec::new();
        file.extend(b"ID3\x04\x00\x00\x00\x00\x00\x00");
        file.extend(b"fLaC");
        file.extend([0x00, 0, 0, 0]); // STREAMINFO header, length 0 (not last)
        file.extend([0x86, 0, (picture.len() >> 8) as u8, picture.len() as u8]);
        file.extend(&picture);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.flac");
        std::fs::write(&path, file).unwrap();
        assert_eq!(extract_cover(&path).unwrap(), data);
    }
}
