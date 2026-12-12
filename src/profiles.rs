//! Delivery profiles (loudness / true-peak targets) with pass/fail evaluation.
use crate::model::DeepResult;
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

/// Most user-defined profiles that are kept.
pub const MAX_CUSTOM: usize = 16;

/// A profile the user made, as stored in the settings file.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CustomProfile {
    /// `custom-N`; never one of the built-in ids.
    pub id: String,
    pub name: String,
    /// Integrated loudness target in LUFS and the accepted deviation in LU.
    pub target_lufs: Option<(f64, f64)>,
    pub max_true_peak: f64,
    pub no_clipping: bool,
}

/// The registered custom profiles next to the `Profile` built for each of them.
static CUSTOM: RwLock<Vec<(CustomProfile, &'static Profile)>> = RwLock::new(Vec::new());

fn custom_entries() -> Vec<(CustomProfile, &'static Profile)> {
    CUSTOM.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Makes `list` the custom profiles that `find` and `all` know about.
///
/// A `Profile` is leaked for each new or edited entry so that every caller can keep using
/// `&'static Profile`; unchanged entries are reused, so calling this repeatedly costs nothing.
pub fn set_custom(list: &[CustomProfile]) {
    let unchanged = |registry: &[(CustomProfile, &Profile)]| {
        registry.len() == list.len() && registry.iter().zip(list).all(|((old, _), new)| old == new)
    };
    // The GUI calls this often: only lock for writing when something differs.
    if unchanged(&CUSTOM.read().unwrap_or_else(|e| e.into_inner())) {
        return;
    }
    let mut registry = CUSTOM.write().unwrap_or_else(|e| e.into_inner());
    if unchanged(&registry) {
        return;
    }
    let next: Vec<_> = list
        .iter()
        .map(|item| {
            let profile = registry
                .iter()
                .find(|(old, _)| old == item)
                .map(|(_, profile)| *profile)
                .unwrap_or_else(|| leak(item));
            (item.clone(), profile)
        })
        .collect();
    *registry = next;
}

fn leak(item: &CustomProfile) -> &'static Profile {
    let name: &'static str = item.name.clone().leak();
    Box::leak(Box::new(Profile {
        id: item.id.clone().leak(),
        name,
        name_en: name,
        target_lufs: item.target_lufs,
        max_true_peak: item.max_true_peak,
        no_clipping: item.no_clipping,
        note: "Hồ sơ tự tạo.",
    }))
}

/// Built-in profiles followed by the registered custom ones.
pub fn all() -> Vec<&'static Profile> {
    PROFILES
        .iter()
        .chain(custom_entries().into_iter().map(|(_, profile)| profile))
        .collect()
}

/// Drops entries with a foreign or repeated id, clamps numbers and fills in empty names.
pub fn sanitize_custom(list: &mut Vec<CustomProfile>, en: bool) {
    let mut seen = std::collections::HashSet::new();
    list.retain(|p| p.id.starts_with("custom-") && seen.insert(p.id.clone()));
    list.truncate(MAX_CUSTOM);
    let finite = |value: f64, fallback: f64| if value.is_finite() { value } else { fallback };
    for (index, profile) in list.iter_mut().enumerate() {
        if let Some((target, tolerance)) = &mut profile.target_lufs {
            *target = finite(*target, -18.).clamp(-40., 0.);
            *tolerance = finite(*tolerance, 1.).clamp(0.1, 5.);
        }
        profile.max_true_peak = finite(profile.max_true_peak, -1.).clamp(-9., 0.);
        if profile.name.trim().is_empty() {
            let word = if en { "Profile" } else { "Hồ sơ" };
            profile.name = format!("{word} {}", index + 1);
        }
    }
}

/// The first `custom-N` not used by `list`.
pub fn next_id(list: &[CustomProfile]) -> String {
    (1..)
        .map(|n| format!("custom-{n}"))
        .find(|id| list.iter().all(|p| &p.id != id))
        .expect("a free id")
}

#[derive(Debug)]
pub struct Profile {
    pub id: &'static str,
    pub name: &'static str,
    pub name_en: &'static str,
    /// Integrated loudness target in LUFS and the accepted deviation in LU.
    pub target_lufs: Option<(f64, f64)>,
    /// Highest accepted true peak in dBTP.
    pub max_true_peak: f64,
    /// Whether any clipping / inter-sample-over region fails the profile.
    pub no_clipping: bool,
    pub note: &'static str,
}

impl Profile {
    /// The note in the interface language. Built-in notes are only written in Vietnamese.
    pub fn note_for(&self, en: bool) -> &'static str {
        if en && self.id.starts_with("custom-") {
            "Custom profile."
        } else {
            self.note
        }
    }
}

pub const PROFILES: &[Profile] = &[
    Profile {
        id: "streaming",
        name: "Streaming (−14 LUFS, −1 dBTP)",
        name_en: "Streaming (−14 LUFS, −1 dBTP)",
        target_lufs: Some((-14., 1.)),
        max_true_peak: -1.,
        no_clipping: false,
        note: "Spotify, YouTube, Tidal: nền tảng chuẩn hóa về khoảng −14 LUFS.",
    },
    Profile {
        id: "apple",
        name: "Apple Music (−16 LUFS, −1 dBTP)",
        name_en: "Apple Music (−16 LUFS, −1 dBTP)",
        target_lufs: Some((-16., 1.)),
        max_true_peak: -1.,
        no_clipping: false,
        note: "Sound Check chuẩn hóa về khoảng −16 LUFS.",
    },
    Profile {
        id: "ebu_r128",
        name: "Phát thanh EBU R128 (−23 LUFS, −1 dBTP)",
        name_en: "Broadcast EBU R128 (−23 LUFS, −1 dBTP)",
        target_lufs: Some((-23., 0.5)),
        max_true_peak: -1.,
        no_clipping: false,
        note: "EBU R128: −23 LUFS ±0,5 LU, true peak tối đa −1 dBTP.",
    },
    Profile {
        id: "atsc",
        name: "Truyền hình ATSC A/85 (−24 LKFS, −2 dBTP)",
        name_en: "TV ATSC A/85 (−24 LKFS, −2 dBTP)",
        target_lufs: Some((-24., 2.)),
        max_true_peak: -2.,
        no_clipping: false,
        note: "ATSC A/85: −24 LKFS ±2 LU, true peak tối đa −2 dBTP.",
    },
    Profile {
        id: "podcast",
        name: "Podcast (−16 LUFS, −1 dBTP)",
        name_en: "Podcast (−16 LUFS, −1 dBTP)",
        target_lufs: Some((-16., 1.)),
        max_true_peak: -1.,
        no_clipping: false,
        note: "Khuyến nghị phổ biến cho podcast stereo: −16 LUFS.",
    },
    Profile {
        id: "cd",
        name: "Master CD (không clipping, ≤ 0 dBTP)",
        name_en: "CD master (no clipping, ≤ 0 dBTP)",
        target_lufs: None,
        max_true_peak: 0.,
        no_clipping: true,
        note: "Không đặt mục tiêu loudness; không được có vùng clipping hoặc true peak > 0 dBTP.",
    },
];

pub fn find(id: &str) -> Option<&'static Profile> {
    all().into_iter().find(|p| p.id == id)
}

#[derive(Debug, Clone)]
pub struct Check {
    pub label: &'static str,
    pub label_en: &'static str,
    pub value: Option<f64>,
    pub unit: &'static str,
    pub limit: String,
    /// `None`: not measurable.
    pub pass: Option<bool>,
}

#[derive(Debug)]
pub struct Verdict {
    pub profile: &'static Profile,
    pub checks: Vec<Check>,
    /// `Some(false)` as soon as one check fails; `None` when something is missing and nothing failed.
    pub pass: Option<bool>,
}

impl Verdict {
    pub fn label(&self, en: bool) -> &'static str {
        match (self.pass, en) {
            (Some(true), false) => "Đạt",
            (Some(true), true) => "Pass",
            (Some(false), false) => "Không đạt",
            (Some(false), true) => "Fail",
            (None, false) => "Chưa đủ dữ liệu",
            (None, true) => "Insufficient data",
        }
    }
}

pub fn evaluate(profile: &'static Profile, deep: &DeepResult) -> Verdict {
    let mut checks = Vec::new();
    if let Some((target, tolerance)) = profile.target_lufs {
        checks.push(Check {
            label: "Loudness tích hợp",
            label_en: "Integrated loudness",
            value: deep.integrated_lufs,
            unit: "LUFS",
            limit: format!("{target:.1} ± {tolerance:.1}"),
            pass: deep
                .integrated_lufs
                .map(|v| (v - target).abs() <= tolerance + 1e-9),
        });
    }
    checks.push(Check {
        label: "True peak",
        label_en: "True peak",
        value: deep.true_peak_dbtp,
        unit: "dBTP",
        limit: format!("≤ {:.1}", profile.max_true_peak),
        pass: deep
            .true_peak_dbtp
            .map(|v| v <= profile.max_true_peak + 1e-9),
    });
    if profile.no_clipping {
        let regions = deep
            .findings
            .iter()
            .filter(|f| f.code == "clipping" || f.code == "intersample_clip")
            .count();
        checks.push(Check {
            label: "Vùng clipping",
            label_en: "Clipping regions",
            value: Some(regions as f64),
            unit: "",
            limit: "0".into(),
            pass: Some(regions == 0),
        });
    }
    let pass = if checks.iter().any(|c| c.pass == Some(false)) {
        Some(false)
    } else if checks.iter().all(|c| c.pass == Some(true)) {
        Some(true)
    } else {
        None
    };
    Verdict {
        profile,
        checks,
        pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn deep(lufs: f64, tp: f64) -> DeepResult {
        DeepResult {
            integrated_lufs: Some(lufs),
            true_peak_dbtp: Some(tp),
            ..Default::default()
        }
    }
    #[test]
    fn streaming_and_broadcast_disagree_on_the_same_master() {
        let d = deep(-14.4, -1.2);
        assert_eq!(evaluate(find("streaming").unwrap(), &d).pass, Some(true));
        assert_eq!(evaluate(find("ebu_r128").unwrap(), &d).pass, Some(false));
    }
    #[test]
    fn peak_limit_fails_independently_of_loudness() {
        assert_eq!(
            evaluate(find("streaming").unwrap(), &deep(-14., -0.3)).pass,
            Some(false)
        );
    }
    #[test]
    fn cd_master_fails_on_a_clipping_region() {
        let mut d = deep(-9., -0.2);
        assert_eq!(evaluate(find("cd").unwrap(), &d).pass, Some(true));
        d.findings.push(crate::model::Finding {
            code: "clipping".into(),
            message: String::new(),
            start: Some(1.),
            end: Some(1.1),
        });
        assert_eq!(evaluate(find("cd").unwrap(), &d).pass, Some(false));
    }
    #[test]
    fn missing_measurements_are_not_a_pass() {
        let d = DeepResult::default();
        assert_eq!(evaluate(find("streaming").unwrap(), &d).pass, None);
    }
}
