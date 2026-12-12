//! Album-level view of analysed tracks.
use crate::{
    assessment::{VerdictLevel, verdict_level},
    model::Report,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

/// The loudness meter reports this when nothing passes its gate (silence, sub-second audio).
const LOUDNESS_FLOOR_LUFS: f64 = -70.;
/// Track numbers above this are junk tags (years, catalogue numbers), not gaps to report.
const MAX_TRACK: u32 = 199;

#[derive(Clone, Debug)]
pub struct AlbumSummary {
    pub title: String,
    pub folder: PathBuf,
    /// Positions in the slice given to `summarize`, in disc and track order; untagged last.
    pub members: Vec<usize>,
    /// Duration-weighted energy average of the track loudness: an estimate, not a gated
    /// measurement of the whole album.
    pub loudness_lufs: Option<f64>,
    /// Loudest minus quietest track, in LU.
    pub loudness_spread_lu: Option<f64>,
    pub dr: Option<u32>,
    pub sample_rates: Vec<u32>,
    pub bit_depths: Vec<u32>,
    /// `(disc, track)` numbers absent between 1 and the highest number on that disc.
    pub missing_tracks: Vec<(u32, u32)>,
    /// How many measured tracks got each verdict, worst first.
    pub verdicts: Vec<(VerdictLevel, usize)>,
}

/// Groups reports by folder and album tag (the folder name when there is no tag).
pub fn summarize(reports: &[&Report]) -> Vec<AlbumSummary> {
    let mut groups: BTreeMap<(PathBuf, String), Vec<usize>> = BTreeMap::new();
    for (index, report) in reports.iter().enumerate() {
        let folder = report
            .metadata
            .path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_default();
        let album = report.metadata.tags.album.trim().to_lowercase();
        groups.entry((folder, album)).or_default().push(index);
    }
    groups
        .into_iter()
        .map(|((folder, _), members)| summary(reports, folder, members))
        .collect()
}

fn summary(reports: &[&Report], folder: PathBuf, mut members: Vec<usize>) -> AlbumSummary {
    members.sort_by_key(|&i| {
        let tags = &reports[i].metadata.tags;
        (tags.track.is_none(), tags.disc.unwrap_or(1), tags.track, i)
    });
    let tracks: Vec<&Report> = members.iter().map(|&i| reports[i]).collect();
    let title = tracks
        .iter()
        .map(|r| r.metadata.tags.album.trim())
        .find(|album| !album.is_empty())
        .map(str::to_string)
        .or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();

    // (loudness, seconds) of every track that has a loudness measurement.
    let measured: Vec<(f64, f64)> = tracks
        .iter()
        .filter_map(|r| {
            let deep = r.deep.as_ref()?;
            let lufs = deep
                .integrated_lufs
                .filter(|v| v.is_finite() && *v > LOUDNESS_FLOOR_LUFS)?;
            (deep.measured_seconds > 0.).then_some((lufs, deep.measured_seconds))
        })
        .collect();
    let seconds: f64 = measured.iter().map(|m| m.1).sum();
    let loudness_lufs = (seconds > 0.).then(|| {
        let energy: f64 = measured
            .iter()
            .map(|(lufs, seconds)| seconds * 10f64.powf(lufs / 10.))
            .sum();
        10. * (energy / seconds).log10()
    });
    let loudness_spread_lu = measured
        .iter()
        .map(|m| m.0)
        .fold(None::<(f64, f64)>, |range, v| {
            Some(range.map_or((v, v), |(low, high)| (low.min(v), high.max(v))))
        })
        .map(|(low, high)| high - low);

    let scores: Vec<u32> = tracks
        .iter()
        .filter_map(|r| r.deep.as_ref()?.dr.as_ref().map(|dr| dr.score))
        .collect();
    let dr = (!scores.is_empty())
        .then(|| (f64::from(scores.iter().sum::<u32>()) / scores.len() as f64).round() as u32);

    let unique = |values: Vec<u32>| -> Vec<u32> {
        values
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    let sample_rates = unique(tracks.iter().map(|r| r.metadata.sample_rate).collect());
    let bit_depths = unique(tracks.iter().filter_map(|r| r.metadata.bit_depth).collect());

    let mut discs: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for report in &tracks {
        let tags = &report.metadata.tags;
        if let Some(number) = tags.track.filter(|n| (1..=MAX_TRACK).contains(n)) {
            discs
                .entry(tags.disc.unwrap_or(1))
                .or_default()
                .insert(number);
        }
    }
    let missing_tracks = discs
        .iter()
        .flat_map(|(&disc, present)| {
            let highest = present.last().copied().unwrap_or(0);
            (1..highest)
                .filter(|n| !present.contains(n))
                .map(move |n| (disc, n))
        })
        .collect();

    let mut verdicts: Vec<(VerdictLevel, usize)> = Vec::new();
    for level in tracks.iter().filter_map(|r| verdict_level(r)) {
        match verdicts.iter_mut().find(|v| v.0 == level) {
            Some(entry) => entry.1 += 1,
            None => verdicts.push((level, 1)),
        }
    }
    verdicts.sort_by_key(|v| std::cmp::Reverse(v.0.rank()));

    AlbumSummary {
        title,
        folder,
        members,
        loudness_lufs,
        loudness_spread_lu,
        dr,
        sample_rates,
        bit_depths,
        missing_tracks,
        verdicts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dr::DrResult,
        model::{DeepResult, Metadata, Report, Tags},
    };

    fn track(path: &str, album: &str, number: Option<u32>, lufs: Option<f64>) -> Report {
        let meta = Metadata {
            path: path.into(),
            codec: "flac".into(),
            sample_rate: 44100,
            channels: 2,
            bit_depth: Some(16),
            duration: Some(100.),
            tags: Tags {
                album: album.into(),
                track: number,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut report = Report::new(meta, 4096, "t".into());
        report.deep = Some(DeepResult {
            measured_seconds: 100.,
            integrated_lufs: lufs,
            ..Default::default()
        });
        report
    }
    fn with_dr(mut report: Report, score: u32) -> Report {
        report.deep.as_mut().unwrap().dr = Some(DrResult {
            score,
            per_channel: vec![f64::from(score)],
        });
        report
    }
    fn summaries(reports: &[Report]) -> Vec<AlbumSummary> {
        summarize(&reports.iter().collect::<Vec<_>>())
    }

    #[test]
    fn album_loudness_is_the_energy_average_and_spread_the_range() {
        let albums = summaries(&[
            track("m/A/1.flac", "X", Some(1), Some(-10.)),
            track("m/A/2.flac", "X", Some(2), Some(-20.)),
        ]);
        assert_eq!(albums.len(), 1);
        assert!((albums[0].loudness_lufs.unwrap() + 12.596).abs() < 0.05);
        assert!((albums[0].loudness_spread_lu.unwrap() - 10.).abs() < 1e-9);
        assert_eq!(albums[0].members, [0, 1]);
        assert_eq!(albums[0].sample_rates, [44100]);
        assert_eq!(albums[0].bit_depths, [16]);
    }

    #[test]
    fn a_gap_in_the_numbering_is_a_missing_track_per_disc() {
        let mut second_disc = track("m/A/5.flac", "X", Some(2), None);
        second_disc.metadata.tags.disc = Some(2);
        let albums = summaries(&[
            track("m/A/1.flac", "X", Some(1), None),
            track("m/A/2.flac", "X", Some(2), None),
            track("m/A/4.flac", "X", Some(4), None),
            second_disc,
        ]);
        assert_eq!(albums[0].missing_tracks, [(1, 3), (2, 1)]);
    }

    #[test]
    fn a_nonsense_track_number_does_not_report_thousands_of_gaps() {
        let albums = summaries(&[
            track("m/A/1.flac", "X", Some(1), None),
            track("m/A/2.flac", "X", Some(2024), None),
        ]);
        assert!(albums[0].missing_tracks.is_empty());
    }

    #[test]
    fn tracks_without_a_measurement_do_not_move_the_averages() {
        let albums = summaries(&[
            with_dr(track("m/A/1.flac", "X", None, Some(-14.)), 10),
            track("m/A/2.flac", "X", None, None),
        ]);
        assert!((albums[0].loudness_lufs.unwrap() + 14.).abs() < 1e-9);
        assert_eq!(albums[0].dr, Some(10));
    }

    #[test]
    fn a_track_at_the_meter_floor_does_not_count_towards_loudness() {
        // -70 LUFS is what the meter reports for dithered silence or a sub-second track.
        let albums = summaries(&[
            track("m/A/1.flac", "X", None, Some(-14.)),
            track("m/A/2.flac", "X", None, Some(-70.)),
        ]);
        assert!((albums[0].loudness_lufs.unwrap() + 14.).abs() < 1e-9);
        assert!(albums[0].loudness_spread_lu.unwrap().abs() < 1e-9);
        assert_eq!(albums[0].members.len(), 2);
    }

    #[test]
    fn members_are_in_disc_and_track_order() {
        let mut second_disc = track("m/A/a.flac", "X", Some(1), None);
        second_disc.metadata.tags.disc = Some(2);
        let albums = summaries(&[
            second_disc,
            track("m/A/b.flac", "X", None, None),
            track("m/A/c.flac", "X", Some(2), None),
            track("m/A/d.flac", "X", Some(1), None),
        ]);
        assert_eq!(albums[0].members, [3, 2, 0, 1]);
    }

    #[test]
    fn the_same_album_tag_in_two_folders_is_two_albums() {
        let albums = summaries(&[
            track("m/A/1.flac", "X", None, None),
            track("m/B/1.flac", "x", None, None),
        ]);
        assert_eq!(albums.len(), 2);
    }

    #[test]
    fn untagged_files_are_grouped_under_their_folder_name() {
        let albums = summaries(&[
            track("m/Live 1999/a.flac", "", None, None),
            track("m/Live 1999/b.flac", "", None, None),
        ]);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].title, "Live 1999");
    }

    #[test]
    fn verdicts_are_counted_worst_first() {
        let mut lossy = track("m/A/3.mp3", "X", None, None);
        lossy.metadata.codec = "mp3".into();
        let mut unmeasured = track("m/A/4.flac", "X", None, None);
        unmeasured.deep = None;
        let albums = summaries(&[lossy, unmeasured]);
        assert_eq!(albums[0].verdicts, [(VerdictLevel::Lossy, 1)]);
    }
}
