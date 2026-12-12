//! User-defined delivery profiles. The registry is process-wide, so the one test that fills it
//! lives alone in this binary.
use vt_audio_check::{
    config::Settings,
    model::DeepResult,
    profiles::{self, CustomProfile},
};

fn custom(id: &str, name: &str) -> CustomProfile {
    CustomProfile {
        id: id.into(),
        name: name.into(),
        target_lufs: Some((-18., 1.)),
        max_true_peak: -1.,
        no_clipping: false,
    }
}

#[test]
fn a_selected_custom_profile_survives_sanitising_and_is_evaluated() {
    let mut settings = Settings {
        custom_profiles: vec![custom("custom-1", "Của tôi")],
        profile: "custom-1".into(),
        ..Default::default()
    };
    settings.sanitize();
    assert_eq!(settings.profile, "custom-1");

    profiles::set_custom(&settings.custom_profiles);
    let found = profiles::find("custom-1").expect("registered");
    assert_eq!(found.name, "Của tôi");
    assert_eq!(profiles::all().len(), profiles::PROFILES.len() + 1);
    let deep = DeepResult {
        integrated_lufs: Some(-14.),
        true_peak_dbtp: Some(-2.),
        ..Default::default()
    };
    assert_eq!(profiles::evaluate(found, &deep).pass, Some(false));

    // Registering the same list again hands out the same profile (nothing new is allocated).
    profiles::set_custom(&settings.custom_profiles);
    assert!(std::ptr::eq(profiles::find("custom-1").unwrap(), found));

    profiles::set_custom(&[]);
    assert!(profiles::find("custom-1").is_none());
}

#[test]
fn an_unknown_profile_falls_back_to_streaming() {
    let mut settings = Settings {
        profile: "custom-9".into(),
        ..Default::default()
    };
    settings.sanitize();
    assert_eq!(settings.profile, "streaming");
}

#[test]
fn settings_written_by_an_older_version_have_no_custom_profiles() {
    let settings: Settings = serde_json::from_str("{}").unwrap();
    assert!(settings.custom_profiles.is_empty());
}

#[test]
fn custom_profiles_are_clamped_named_and_kept_apart_from_built_ins() {
    let mut wild = custom("custom-1", "  ");
    wild.target_lufs = Some((f64::NAN, 99.));
    wild.max_true_peak = -40.;
    let mut list = vec![
        wild,
        custom("streaming", "giả mạo"),
        custom("custom-1", "trùng"),
    ];
    list.extend((2..40).map(|i| custom(&format!("custom-{i}"), "x")));
    let mut settings = Settings {
        custom_profiles: list,
        ..Default::default()
    };
    settings.sanitize();
    let kept = &settings.custom_profiles;
    assert_eq!(kept.len(), profiles::MAX_CUSTOM);
    assert_eq!(kept[0].name, "Hồ sơ 1");
    assert_eq!(kept[0].target_lufs, Some((-18., 5.)));
    assert_eq!(kept[0].max_true_peak, -9.);
    // The built-in id and the duplicate were dropped.
    assert_eq!(kept[1].id, "custom-2");
}

#[test]
fn a_new_profile_gets_the_first_free_id() {
    assert_eq!(profiles::next_id(&[]), "custom-1");
    let list = [custom("custom-1", "a"), custom("custom-3", "b")];
    assert_eq!(profiles::next_id(&list), "custom-2");
}

#[test]
fn unnamed_profiles_and_their_note_follow_the_interface_language() {
    use vt_audio_check::{config::Settings, profiles};
    let unnamed = || profiles::CustomProfile {
        id: "custom-7".into(),
        name: " ".into(),
        target_lufs: None,
        max_true_peak: -1.,
        no_clipping: false,
    };
    for (language, expected) in [("en", "Profile 1"), ("vi", "Hồ sơ 1")] {
        let mut settings = Settings {
            language: language.into(),
            custom_profiles: vec![unnamed()],
            ..Default::default()
        };
        settings.sanitize();
        assert_eq!(settings.custom_profiles[0].name, expected);
    }
    // Built by hand: the registry is shared with the other tests in this file.
    let profile = profiles::Profile {
        id: "custom-7",
        name: "Mine",
        name_en: "Mine",
        target_lufs: None,
        max_true_peak: -1.,
        no_clipping: false,
        note: "Hồ sơ tự tạo.",
    };
    assert_eq!(profile.note_for(true), "Custom profile.");
    assert_eq!(profile.note_for(false), "Hồ sơ tự tạo.");
}
