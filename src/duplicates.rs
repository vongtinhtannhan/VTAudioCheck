//! Finds files that are probably the same recording, and which copy is worth keeping.
//!
//! This compares tags, names and lengths only; it does not listen to the audio, so results are
//! "likely duplicates".
use crate::{
    assessment::{Encoding, VerdictLevel, encoding, verdict_level},
    model::Report,
};
use std::collections::BTreeMap;

/// Two copies of a recording differ by at most this much in length.
const DURATION_TOLERANCE: f64 = 2.;

#[derive(Clone, Debug)]
pub struct DuplicateGroup {
    /// Positions in the slice given to `find`, ascending.
    pub members: Vec<usize>,
    /// The member with the best quality.
    pub best: usize,
}

/// Unicode NFC, so that "letter + combining accent" (as macOS stores names) equals the
/// precomposed letter.
#[cfg(windows)]
fn compose(text: &str) -> String {
    #[link(name = "normaliz")]
    unsafe extern "system" {
        fn NormalizeString(
            form: i32,
            source: *const u16,
            source_len: i32,
            target: *mut u16,
            target_len: i32,
        ) -> i32;
    }
    const FORM_C: i32 = 1;
    let source: Vec<u16> = text.encode_utf16().collect();
    let Ok(length) = i32::try_from(source.len()) else {
        return text.to_string();
    };
    // NFC of UTF-16 text is at most three times as long.
    let mut target = vec![0u16; source.len().saturating_mul(3)];
    let Ok(capacity) = i32::try_from(target.len()) else {
        return text.to_string();
    };
    // SAFETY: both pointers are valid for the lengths passed with them.
    let written = unsafe {
        NormalizeString(
            FORM_C,
            source.as_ptr(),
            length,
            target.as_mut_ptr(),
            capacity,
        )
    };
    match usize::try_from(written) {
        Ok(n) if n > 0 => String::from_utf16_lossy(&target[..n]),
        _ => text.to_string(),
    }
}

#[cfg(not(windows))]
fn compose(text: &str) -> String {
    text.to_string()
}

/// Lower case, punctuation turned into single spaces.
fn normalize(text: &str) -> String {
    compose(text)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// "01 - Song" → "Song". A number is a track number when punctuation follows it or it starts
/// with a zero; "99 Luftballons" keeps its number.
fn without_track_number(name: &str) -> &str {
    let digits = name.chars().take_while(char::is_ascii_digit).count();
    if !(1..=3).contains(&digits) {
        return name;
    }
    let rest = &name[digits..];
    let trimmed = rest.trim_start();
    let punctuated = trimmed.starts_with(['-', '.', '_', ')']);
    let zero_padded = name.starts_with('0') && rest.starts_with(char::is_whitespace);
    if punctuated || zero_padded {
        trimmed.trim_start_matches(['-', '.', '_', ')', ' '])
    } else {
        name
    }
}

/// What two copies of a recording have in common, or `None` when the file says too little.
fn key(report: &Report) -> Option<(String, String)> {
    let tags = &report.metadata.tags;
    let (artist, title) = (normalize(&tags.artist), normalize(&tags.title));
    if !artist.is_empty() && !title.is_empty() {
        return Some((artist, title));
    }
    let stem = report.metadata.path.file_stem()?.to_string_lossy();
    let name = normalize(without_track_number(&stem));
    // "07" or "Track 07" name a position on a disc, not a song.
    let generic = name
        .split(' ')
        .all(|w| w == "track" || w.chars().all(|c| c.is_ascii_digit()));
    (!generic).then(|| (String::new(), name))
}

/// Greater is better: lossless, then the cleanest verdict, then resolution and bitrate.
fn quality(report: &Report) -> (bool, std::cmp::Reverse<u8>, u32, u32, u64) {
    let meta = &report.metadata;
    let verdict = verdict_level(report).unwrap_or(VerdictLevel::Unknown);
    (
        encoding(&meta.codec) != Encoding::Lossy,
        std::cmp::Reverse(verdict.rank()),
        meta.bit_depth.unwrap_or(0),
        meta.sample_rate,
        meta.bit_rate.unwrap_or(0),
    )
}

pub fn find(reports: &[&Report]) -> Vec<DuplicateGroup> {
    let mut named: BTreeMap<(String, String), Vec<(f64, usize)>> = BTreeMap::new();
    for (index, report) in reports.iter().enumerate() {
        if let (Some(key), Some(duration)) = (key(report), report.metadata.duration) {
            named.entry(key).or_default().push((duration, index));
        }
    }
    let mut groups = Vec::new();
    for mut files in named.into_values() {
        files.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut rest = files.as_slice();
        while let Some(&(shortest, _)) = rest.first() {
            let count = rest
                .iter()
                .take_while(|f| f.0 - shortest <= DURATION_TOLERANCE)
                .count();
            let (cluster, others) = rest.split_at(count.max(1));
            rest = others;
            if cluster.len() < 2 {
                continue;
            }
            let mut members: Vec<usize> = cluster.iter().map(|f| f.1).collect();
            members.sort_unstable();
            // On a tie the file listed first wins.
            let best = members
                .iter()
                .rev()
                .copied()
                .max_by_key(|&i| quality(reports[i]))
                .expect("two or more members");
            groups.push(DuplicateGroup { members, best });
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        assessment::{VerdictLevel, verdict_level},
        model::{DeepResult, Metadata, Report, SourceObservations, Tags},
    };

    fn file(path: &str, codec: &str, seconds: f64) -> Report {
        Report::new(
            Metadata {
                path: path.into(),
                codec: codec.into(),
                sample_rate: 44100,
                channels: 2,
                bit_depth: (codec == "flac").then_some(16),
                duration: Some(seconds),
                ..Default::default()
            },
            4096,
            String::new(),
        )
    }
    fn tagged(mut report: Report, artist: &str, title: &str) -> Report {
        report.metadata.tags = Tags {
            artist: artist.into(),
            title: title.into(),
            ..Default::default()
        };
        report
    }
    /// A completed analysis whose samples use `effective_bits`.
    fn measured(mut report: Report, effective_bits: u32) -> Report {
        // The padding detector reports through this finding.
        let padded = report.metadata.bit_depth.unwrap_or(0) >= effective_bits + 4;
        let findings = padded
            .then(|| crate::model::Finding {
                code: "quantization_grid".into(),
                message: "padded".into(),
                start: None,
                end: None,
            })
            .into_iter()
            .collect();
        report.deep = Some(DeepResult {
            findings,
            measured_seconds: report.metadata.duration.unwrap(),
            channels: vec![Default::default(); 2],
            source_observations: Some(SourceObservations {
                bandwidth_hz: Some(f64::from(report.metadata.sample_rate) / 2.),
                active_samples: 50_000,
                grid16_fraction: Some(if effective_bits == 16 { 1. } else { 0.01 }),
                effective_bits: Some(effective_bits),
                ..Default::default()
            }),
            ..Default::default()
        });
        report
    }
    fn groups(reports: &[Report]) -> Vec<DuplicateGroup> {
        find(&reports.iter().collect::<Vec<_>>())
    }

    #[test]
    fn a_lossless_copy_beats_a_lossy_one() {
        let found = groups(&[
            tagged(file("a/x.mp3", "mp3", 200.), "Ban", "Bài Hát"),
            tagged(file("b/y.flac", "flac", 201.), "ban", "bài  hát"),
        ]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].members, [0, 1]);
        assert_eq!(found[0].best, 1);
    }

    #[test]
    fn a_genuine_cd_copy_beats_a_padded_hi_res_one() {
        let mut inflated = file("a/big.flac", "flac", 200.);
        inflated.metadata.sample_rate = 96000;
        inflated.metadata.bit_depth = Some(24);
        let reports = [
            tagged(measured(inflated, 16), "A", "S"),
            tagged(measured(file("b/cd.flac", "flac", 200.), 16), "A", "S"),
        ];
        assert_eq!(verdict_level(&reports[0]), Some(VerdictLevel::FakeHiRes));
        assert_eq!(
            verdict_level(&reports[1]),
            Some(VerdictLevel::LikelyGenuine)
        );
        assert_eq!(groups(&reports)[0].best, 1);
    }

    #[test]
    fn a_much_longer_version_is_not_a_duplicate() {
        let found = groups(&[
            tagged(file("studio.flac", "flac", 200.), "A", "S"),
            tagged(file("live.flac", "flac", 230.), "A", "S"),
        ]);
        assert!(found.is_empty());
    }

    #[test]
    fn untagged_files_match_by_name_without_the_track_number() {
        let found = groups(&[
            file("a/01 - Song.flac", "flac", 100.),
            file("b/Song.mp3", "mp3", 100.),
        ]);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn numbers_that_belong_to_the_title_are_kept_and_bare_numbers_never_match() {
        assert!(
            groups(&[
                file("a/99 Luftballons.mp3", "mp3", 100.),
                file("b/Luftballons.mp3", "mp3", 100.),
            ])
            .is_empty()
        );
        // Unnamed rips: "01.flac" or "Track 01" in two albums are not the same song.
        assert!(
            groups(&[
                file("a/01.flac", "flac", 100.),
                file("b/01.flac", "flac", 100.),
                file("c/Track 01.flac", "flac", 100.),
                file("d/Track 01.flac", "flac", 100.),
            ])
            .is_empty()
        );
    }

    #[test]
    fn composed_and_decomposed_unicode_are_the_same_title() {
        // "Bài hát" typed on Windows, and as macOS stores it (letter + combining accent).
        let found = groups(&[
            tagged(file("a.flac", "flac", 100.), "A", "B\u{e0}i h\u{e1}t"),
            tagged(file("b.flac", "flac", 100.), "A", "Ba\u{300}i ha\u{301}t"),
        ]);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn different_artists_with_the_same_title_are_not_duplicates() {
        let found = groups(&[
            tagged(file("a.flac", "flac", 100.), "A", "Intro"),
            tagged(file("b.flac", "flac", 100.), "B", "Intro"),
        ]);
        assert!(found.is_empty());
    }
}
