//! EBU R128 frame log (`ebur128=framelog=info`) parsing and the measurements derived from it:
//! the momentary / short-term loudness curve, PLR / PSR and true-peak regions.
use crate::{
    config::Rules,
    model::{Finding, LoudnessPoint},
};

/// One 100 ms line of the ebur128 log. Levels are floored at [`FLOOR`] (the filter prints
/// `-inf` / `-120.7` for "no signal").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub t: f64,
    pub momentary: f32,
    pub short_term: f32,
    /// Highest per-channel frame true peak in dBTP.
    pub true_peak: f32,
}

pub const FLOOR: f32 = -70.;
/// Maximum number of points kept per file.
pub const MAX_POINTS: usize = 1500;

/// Whether `line` is a per-frame measurement line (cheap pre-check for the log reader).
pub fn is_frame_line(line: &str) -> bool {
    line.contains("Parsed_ebur128") && line.contains(" t:") && line.contains("TARGET")
}

fn level(token: &str) -> f32 {
    token
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map_or(FLOOR, |v| v.max(FLOOR))
}

/// Parses e.g. `t: 0.1  TARGET:-23 LUFS  M:-120.7 S:-120.7  I: -70.0 LUFS  LRA: 0.0 LU
/// FTPK: -8.0 -8.0 dBFS  TPK: -8.0 -8.0 dBFS`. `M:-20.1` and `M: -20.1` both occur.
pub fn parse_frame(line: &str) -> Option<Frame> {
    if !is_frame_line(line) {
        return None;
    }
    let body = &line[line.find(" t:")? + 3..];
    let t: f64 = body.split_whitespace().next()?.parse().ok()?;
    let value_after = |key: &str| -> Option<f32> {
        let rest = &body[body.find(key)? + key.len()..];
        Some(level(rest.split_whitespace().next()?))
    };
    // `M:` and `S:` must not match the tail of another key (`TARGET:`, `FTPK:`): they are
    // preceded by whitespace in the log, so look for " M:" / " S:".
    let momentary = value_after(" M:")?;
    let short_term = value_after(" S:")?;
    // FTPK has one value per channel, ending at "dBFS".
    let ftpk = body.find("FTPK:").map(|i| &body[i + 5..])?;
    let true_peak = ftpk
        .split_whitespace()
        .take_while(|token| *token != "dBFS")
        .map(|token| token.parse::<f32>().ok().filter(|v| v.is_finite()))
        .map(|v| v.unwrap_or(f32::NEG_INFINITY))
        .fold(f32::NEG_INFINITY, f32::max);
    Some(Frame {
        t,
        momentary,
        short_term,
        true_peak,
    })
}

/// Result of [`analyse`].
#[derive(Default)]
pub struct Analysis {
    pub series: Vec<LoudnessPoint>,
    pub plr_db: Option<f64>,
    pub psr_db: Option<f64>,
    pub max_short_term: Option<f64>,
    pub max_momentary: Option<f64>,
    pub findings: Vec<Finding>,
}

/// Merges runs of frames satisfying `hit` into `(start, end)` intervals (frame `t` is the
/// end of its 100 ms window).
fn regions(frames: &[Frame], hit: impl Fn(&Frame) -> bool) -> Vec<(f64, f64)> {
    let mut result = Vec::<(f64, f64)>::new();
    let mut open: Option<(f64, f64)> = None;
    for frame in frames {
        if hit(frame) {
            let start = (frame.t - 0.1).max(0.);
            match &mut open {
                Some((_, end)) => *end = frame.t,
                None => open = Some((start, frame.t)),
            }
        } else if let Some(region) = open.take() {
            result.push(region);
        }
    }
    result.extend(open);
    result
}

pub fn analyse(
    frames: &[Frame],
    rules: &Rules,
    integrated: Option<f64>,
    true_peak: Option<f64>,
) -> Analysis {
    let mut out = Analysis::default();
    if frames.is_empty() {
        return out;
    }
    let loud = |v: f32| (v > FLOOR + 0.5).then_some(f64::from(v));
    out.max_short_term = frames
        .iter()
        .filter_map(|f| loud(f.short_term))
        .reduce(f64::max);
    out.max_momentary = frames
        .iter()
        .filter_map(|f| loud(f.momentary))
        .reduce(f64::max);
    if let (Some(tp), Some(i)) = (true_peak, integrated) {
        out.plr_db = Some(tp - i);
    }
    if let (Some(tp), Some(s)) = (true_peak, out.max_short_term) {
        out.psr_db = Some(tp - s);
    }
    let group = frames.len().div_ceil(MAX_POINTS).max(1);
    out.series = frames
        .chunks(group)
        .map(|chunk| {
            let n = chunk.len() as f32;
            LoudnessPoint {
                t: chunk.last().map_or(0., |f| f.t as f32),
                momentary: chunk.iter().map(|f| f.momentary).sum::<f32>() / n,
                short_term: chunk.iter().map(|f| f.short_term).sum::<f32>() / n,
                true_peak: chunk
                    .iter()
                    .map(|f| f.true_peak)
                    .fold(f32::NEG_INFINITY, f32::max)
                    .max(-200.),
            }
        })
        .collect();
    // Regions above 0 dBTP are inter-sample overs; regions between the configured level and
    // 0 dBTP only exceed a delivery headroom limit.
    let over = regions(frames, |f| f.true_peak > 0.);
    let loud_peak = regions(frames, |f| {
        f.true_peak > rules.true_peak_db as f32 && f.true_peak <= 0.
    });
    let cap = |v: Vec<(f64, f64)>| v.into_iter().take(300).collect::<Vec<_>>();
    for (start, end) in cap(over) {
        out.findings.push(Finding {
            code: "intersample_clip".into(),
            message: "Inter-sample clipping: true peak vượt 0 dBTP trong khoảng này; bộ DAC/codec có thể bị quá tải.".into(),
            start: Some(start),
            end: Some(end),
        });
    }
    for (start, end) in cap(loud_peak) {
        out.findings.push(Finding {
            code: "true_peak_region".into(),
            message: format!(
                "True peak vượt {:.1} dBTP trong khoảng này (chưa vượt 0 dBTP).",
                rules.true_peak_db
            ),
            start: Some(start),
            end: Some(end),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const LINE: &str = "[Parsed_ebur128_0 @ 000001f0067dd1c0] t: 0.0999792  TARGET:-23 LUFS    M:-120.7 S:-120.7     I: -70.0 LUFS       LRA:   0.0 LU  FTPK:  -8.0  -3.5 dBFS  TPK:  -8.0  -3.5 dBFS";
    #[test]
    fn parses_a_real_frame_line() {
        let f = parse_frame(LINE).unwrap();
        assert!((f.t - 0.0999792).abs() < 1e-9);
        assert_eq!(f.momentary, FLOOR);
        assert_eq!(f.true_peak, -3.5);
        let g = parse_frame("[Parsed_ebur128_0 @ 00] t: 11.9  TARGET:-23 LUFS    M: -6.0 S:  -6.5     I:  -6.3 LUFS       LRA:   0.7 LU  FTPK: -inf -inf dBFS  TPK:  -8.0 -8.0 dBFS").unwrap();
        assert_eq!((g.momentary, g.short_term), (-6.0, -6.5));
        assert_eq!(g.true_peak, f32::NEG_INFINITY);
    }
    #[test]
    fn summary_lines_are_not_frames() {
        assert!(parse_frame("[Parsed_ebur128_0 @ 00] Summary:").is_none());
        assert!(parse_frame("    I:          -6.3 LUFS").is_none());
    }
    #[test]
    fn regions_and_ratios() {
        let frames: Vec<Frame> = (1..=40)
            .map(|i| Frame {
                t: i as f64 * 0.1,
                momentary: -20.,
                short_term: if i > 10 { -18. } else { FLOOR },
                true_peak: if (11..=15).contains(&i) {
                    0.4
                } else if i == 30 {
                    -0.5
                } else {
                    -6.
                },
            })
            .collect();
        let a = analyse(&frames, &Rules::default(), Some(-20.), Some(0.4));
        assert_eq!(a.max_short_term, Some(-18.));
        assert!((a.plr_db.unwrap() - 20.4).abs() < 1e-9);
        assert!((a.psr_db.unwrap() - 18.4).abs() < 1e-9);
        let over: Vec<_> = a
            .findings
            .iter()
            .filter(|f| f.code == "intersample_clip")
            .collect();
        assert_eq!(over.len(), 1);
        assert!(
            (over[0].start.unwrap() - 1.0).abs() < 1e-9
                && (over[0].end.unwrap() - 1.5).abs() < 1e-9
        );
        assert_eq!(
            a.findings
                .iter()
                .filter(|f| f.code == "true_peak_region")
                .count(),
            1
        );
        assert_eq!(a.series.len(), 40);
    }
    #[test]
    fn long_files_are_decimated() {
        let frames: Vec<Frame> = (1..=36000)
            .map(|i| Frame {
                t: i as f64 * 0.1,
                momentary: -20.,
                short_term: -20.,
                true_peak: -3.,
            })
            .collect();
        let a = analyse(&frames, &Rules::default(), None, None);
        assert!(a.series.len() <= MAX_POINTS);
        assert!((a.series.last().unwrap().t - 3600.).abs() < 0.2);
    }
}
