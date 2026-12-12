//! Regression suite for the source detectors against `fixtures/source-detection`.
//! Expected statuses and measured ranges live in that folder's manifest.json.
use serde_json::Value;
use std::{collections::BTreeSet, path::PathBuf};
use vt_audio_check::backend::Backend;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/source-detection")
}

#[test]
fn source_detectors_match_the_fixture_manifest() {
    if let Err(e) = Backend::discover() {
        eprintln!("Backend unavailable, fixture test skipped: {e}");
        return;
    }
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(folder().join("manifest.json")).unwrap()).unwrap();
    let files = manifest["files"].as_object().unwrap();

    // Every fixture on disk must be described, so new samples cannot be added without expectations.
    let on_disk: BTreeSet<String> = std::fs::read_dir(folder())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n != "manifest.json")
        .collect();
    let described: BTreeSet<String> = files.keys().cloned().collect();
    assert_eq!(on_disk, described, "manifest.json and fixture files differ");

    let temp = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vt-audio-check-cli"))
        .env("VT_AUDIO_DATA_DIR", temp.path().join("profile"))
        .arg("analyze")
        .arg(folder())
        .args(["--force", "--out"])
        .arg(temp.path().join("out"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut failures = Vec::new();
    for (name, spec) in files {
        let stem = name.rsplit_once('.').unwrap().0;
        let report: Value = serde_json::from_slice(
            &std::fs::read(temp.path().join(format!("out/{stem}.json"))).unwrap(),
        )
        .unwrap();
        let report = &report[0];
        for (check, expected) in spec["expect"].as_object().unwrap() {
            let actual = &report["source_assessment"][check];
            if actual != expected {
                failures.push(format!(
                    "{name}: {check} expected {expected} got {actual} ({})",
                    report["source_assessment"]["reasons"][check]
                ));
            }
        }
        // Plain-language overall verdict shown to users ("real / fake lossless").
        if let Some(expected) = spec.get("verdict") {
            let actual = &report["source_verdict"]["level"];
            if actual != expected {
                failures.push(format!("{name}: verdict expected {expected} got {actual}"));
            }
        }
        let observed = &report["deep"]["source_observations"];
        if let Some(ranges) = spec["observations"].as_object() {
            for (field, range) in ranges {
                let (lo, hi) = (range[0].as_f64().unwrap(), range[1].as_f64().unwrap());
                match observed[field].as_f64() {
                    Some(v) if (lo..=hi).contains(&v) => {}
                    other => failures.push(format!("{name}: {field} {other:?} not in {lo}..={hi}")),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
