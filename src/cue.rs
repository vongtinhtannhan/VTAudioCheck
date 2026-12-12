//! CUE sheets for albums ripped into a single file: parse, locate the audio, measure each track.
use crate::{
    backend::{Backend, Cancel, DecodeOptions},
    config::Rules,
    dr::DrMeter,
    dsp::Meter,
    model::{DeepResult, Metadata},
};
use anyhow::{Result, bail};
use std::path::{Component, Path, PathBuf};

/// Largest sheet that is read; real ones are a few kilobytes.
pub const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct CueTrack {
    pub number: u32,
    pub title: String,
    pub performer: String,
    /// Seconds from the start of the audio file (`INDEX 01`).
    pub start: f64,
    /// Start of the next track; `None` for the last one.
    pub end: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct CueSheet {
    pub title: String,
    pub performer: String,
    pub audio_file: String,
    pub tracks: Vec<CueTrack>,
}

#[derive(Clone, Debug)]
pub struct TrackResult {
    pub number: u32,
    pub title: String,
    pub start: f64,
    pub deep: DeepResult,
}

/// Why a sheet cannot be used. `Display` is Vietnamese; the GUI picks the language.
#[derive(Debug)]
pub enum CueError {
    MissingIndex(u32),
    NotIncreasing(u32),
    SeveralFiles,
    BadTrackNumber,
    BadTime(String),
    NoFile,
    NoTracks,
    OutsideFolder(String),
    MissingAudio(String),
    StartsAfterEnd(u32),
    TooLarge,
}

impl CueError {
    pub fn message(&self, en: bool) -> String {
        let pick = |vi: String, english: String| if en { english } else { vi };
        match self {
            Self::MissingIndex(n) => pick(
                format!("CUE: bài {n} thiếu INDEX 01"),
                format!("CUE: track {n} has no INDEX 01"),
            ),
            Self::NotIncreasing(n) => pick(
                format!("CUE: mốc thời gian của bài {n} không tăng"),
                format!("CUE: track {n} does not start after the previous one"),
            ),
            Self::SeveralFiles => pick(
                "CUE có nhiều dòng FILE: chưa hỗ trợ, chỉ nhận album gộp một file".into(),
                "The CUE sheet has several FILE lines; only single-file albums are supported"
                    .into(),
            ),
            Self::BadTrackNumber => pick(
                "CUE: số bài không hợp lệ".into(),
                "CUE: invalid track number".into(),
            ),
            Self::BadTime(time) => pick(
                format!("CUE: mốc thời gian không hợp lệ: {time}"),
                format!("CUE: invalid time: {time}"),
            ),
            Self::NoFile => pick(
                "CUE không có dòng FILE".into(),
                "The CUE sheet has no FILE line".into(),
            ),
            Self::NoTracks => pick(
                "CUE không có bài nào".into(),
                "The CUE sheet has no tracks".into(),
            ),
            Self::OutsideFolder(name) => pick(
                format!("CUE trỏ tới file ngoài thư mục của nó: {name}"),
                format!("The CUE sheet points outside its own folder: {name}"),
            ),
            Self::MissingAudio(name) => pick(
                format!("Không tìm thấy file âm thanh của CUE: {name}"),
                format!("The audio file named by the CUE sheet was not found: {name}"),
            ),
            Self::StartsAfterEnd(n) => pick(
                format!("CUE không khớp file: bài {n} bắt đầu sau khi file đã hết"),
                format!("The CUE sheet does not match the file: track {n} starts after its end"),
            ),
            Self::TooLarge => pick(
                "File CUE quá lớn".into(),
                "The CUE file is too large".into(),
            ),
        }
    }
}

impl std::fmt::Display for CueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message(false))
    }
}

impl std::error::Error for CueError {}

/// UTF-16 when the sheet says so with a byte order mark, otherwise UTF-8 with replacement
/// characters for anything else (old rips often use a legacy code page).
fn decode(bytes: &[u8]) -> String {
    let utf16 = |data: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|&c| unit(c)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The value of a command: the quoted text, or the whole remainder when unquoted.
fn value(rest: &str) -> String {
    let rest = rest.trim();
    match rest.strip_prefix('"') {
        Some(quoted) => quoted
            .rsplit_once('"')
            .map_or(quoted, |(inside, _)| inside)
            .to_string(),
        None => rest.to_string(),
    }
}

/// `mm:ss:ff`, 75 frames per second.
fn timestamp(text: &str) -> Option<f64> {
    let mut parts = text.trim().split(':').map(|p| p.parse::<u32>().ok());
    let (minutes, seconds, frames) = (parts.next()??, parts.next()??, parts.next()??);
    (parts.next().is_none() && seconds < 60 && frames < 75)
        .then(|| f64::from(minutes) * 60. + f64::from(seconds) + f64::from(frames) / 75.)
}

/// Reads a sheet with one `FILE` and at least one audio track.
pub fn parse(bytes: &[u8]) -> Result<CueSheet> {
    let text = decode(bytes);
    let mut sheet = CueSheet {
        title: String::new(),
        performer: String::new(),
        audio_file: String::new(),
        tracks: Vec::new(),
    };
    // The track being read; `None` start until its INDEX 01 line.
    let mut current: Option<(CueTrack, bool)> = None;
    // Inside a data track: its TITLE and PERFORMER are not the album's.
    let mut skipping = false;
    let finished = |track: Option<(CueTrack, bool)>, tracks: &mut Vec<CueTrack>| {
        let Some((track, has_start)) = track else {
            return Ok(());
        };
        if !has_start {
            bail!(CueError::MissingIndex(track.number));
        }
        if tracks.last().is_some_and(|last| track.start <= last.start) {
            bail!(CueError::NotIncreasing(track.number));
        }
        tracks.push(track);
        Ok(())
    };
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        let (command, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match command.to_ascii_uppercase().as_str() {
            "FILE" => {
                if !sheet.audio_file.is_empty() {
                    bail!(CueError::SeveralFiles);
                }
                sheet.audio_file = match rest.strip_prefix('"') {
                    Some(_) => value(rest.rsplit_once('"').map_or(rest, |(name, _)| name)),
                    // Unquoted: the last word is the file type.
                    None => rest
                        .rsplit_once(char::is_whitespace)
                        .map_or(rest, |(name, _)| name)
                        .to_string(),
                };
            }
            "TRACK" => {
                finished(current.take(), &mut sheet.tracks)?;
                let mut words = rest.split_whitespace();
                let number = words.next().and_then(|n| n.parse().ok());
                let number = number.ok_or(CueError::BadTrackNumber)?;
                skipping = !words
                    .next()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("AUDIO"));
                if !skipping {
                    current = Some((
                        CueTrack {
                            number,
                            title: String::new(),
                            performer: String::new(),
                            start: 0.,
                            end: None,
                        },
                        false,
                    ));
                }
            }
            "TITLE" | "PERFORMER" if skipping => {}
            "TITLE" => match &mut current {
                Some((track, _)) => track.title = value(rest),
                None => sheet.title = value(rest),
            },
            "PERFORMER" => match &mut current {
                Some((track, _)) => track.performer = value(rest),
                None => sheet.performer = value(rest),
            },
            "INDEX" => {
                if let Some((track, has_start)) = &mut current
                    && let Some((index, time)) = rest.split_once(char::is_whitespace)
                    && index.parse::<u32>() == Ok(1)
                {
                    track.start = timestamp(time).ok_or_else(|| CueError::BadTime(time.into()))?;
                    *has_start = true;
                }
            }
            _ => {}
        }
    }
    finished(current.take(), &mut sheet.tracks)?;
    if sheet.audio_file.is_empty() {
        bail!(CueError::NoFile);
    }
    if sheet.tracks.is_empty() {
        bail!(CueError::NoTracks);
    }
    for index in 0..sheet.tracks.len() {
        sheet.tracks[index].end = sheet.tracks.get(index + 1).map(|next| next.start);
        if sheet.tracks[index].performer.is_empty() {
            sheet.tracks[index].performer.clone_from(&sheet.performer);
        }
    }
    Ok(sheet)
}

/// The audio file named by the sheet. Only a plain file name in the sheet's own folder is
/// accepted: a sheet downloaded from elsewhere must not be able to point at other files.
pub fn resolve_audio(cue_path: &Path, sheet: &CueSheet) -> Result<PathBuf> {
    let name = Path::new(&sheet.audio_file);
    let mut components = name.components();
    let plain = matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    ) && !sheet.audio_file.contains(['/', '\\', ':']);
    if !plain {
        bail!(CueError::OutsideFolder(sheet.audio_file.clone()));
    }
    let path = cue_path.parent().unwrap_or(Path::new("")).join(name);
    if !path.is_file() {
        bail!(CueError::MissingAudio(sheet.audio_file.clone()));
    }
    Ok(path)
}

/// Decodes and measures every track of `meta` as laid out by the sheet.
pub fn measure(
    backend: &Backend,
    meta: &Metadata,
    sheet: &CueSheet,
    rules: &Rules,
    cancel: &Cancel,
) -> Result<Vec<TrackResult>> {
    let mut results = Vec::with_capacity(sheet.tracks.len());
    for track in &sheet.tracks {
        if meta.duration.is_some_and(|d| track.start >= d) {
            bail!(CueError::StartsAfterEnd(track.number));
        }
        let end = track.end.or(meta.duration);
        // Unknown total length: a day is more than any album, and decoding stops at the end.
        let length = end.map_or(86_400., |end| end - track.start);
        let options = DecodeOptions {
            deep: true,
            region: Some((track.start, length)),
            ..Default::default()
        };
        let mut meter = Meter::with_rules(meta.sample_rate, meta.channels, rules.clone());
        let mut dr = DrMeter::new(meta.sample_rate, meta.channels);
        let output = backend.pcm_decode(meta, &options, cancel, |pcm| {
            meter.push(pcm);
            dr.push(pcm);
            Ok(())
        })?;
        let mut deep = meter.finish_with(output.log, &output.loudness);
        deep.dr = dr.finish();
        results.push(TrackResult {
            number: track.number,
            title: track.title.clone(),
            start: track.start,
            deep,
        });
    }
    Ok(results)
}
