use crate::{
    backend::{Backend, Cancel},
    config::Settings,
    dsp::Preview,
    model::{Metadata, Report},
};
use anyhow::{Context, Result, bail};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn data_dir() -> PathBuf {
    if std::env::var_os("VT_AUDIO_DATA_DIR").is_none()
        && let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
        && parent.join("portable-mode").is_file()
    {
        return parent.join("data");
    }
    std::env::var_os("VT_AUDIO_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .or_else(|| std::env::var_os("XDG_DATA_HOME"))
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("VT Audio Check")
        })
}
pub fn load_settings() -> Settings {
    let mut settings: Settings = std::fs::read(data_dir().join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default();
    settings.sanitize();
    crate::profiles::set_custom(&settings.custom_profiles);
    settings
}
fn temp_path(path: &Path) -> PathBuf {
    path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}
fn atomic_json(path: &Path, value: &impl Serialize) -> Result<()> {
    atomic_json_as(path, value, true)
}
fn atomic_json_as(path: &Path, value: &impl Serialize, pretty: bool) -> Result<()> {
    std::fs::create_dir_all(path.parent().context("Thiếu thư mục dữ liệu")?)?;
    let temp = temp_path(path);
    let result = (|| -> Result<()> {
        let file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        let mut writer = BufWriter::with_capacity(256 * 1024, file);
        if pretty {
            serde_json::to_writer_pretty(&mut writer, value)?;
        } else {
            serde_json::to_writer(&mut writer, value)?;
        }
        writer.flush()?;
        writer.get_ref().sync_all()?;
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}
pub fn save_settings(settings: &Settings) -> Result<()> {
    let mut clean = settings.clone();
    clean.sanitize();
    atomic_json(&data_dir().join("settings.json"), &clean)
}

#[derive(Serialize, Deserialize)]
pub struct Bundle {
    pub report: Report,
    pub preview: Preview,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct History {
    pub key: String,
    pub report: Report,
}
pub fn history() -> Vec<History> {
    std::fs::read(data_dir().join("history.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
/// Serialises read-modify-write of `history.json` across threads *and* processes (GUI, CLI,
/// a second instance): each caller opens its own handle on a lock file and takes an
/// exclusive OS lock, so no update is lost between reading and renaming the new file.
fn with_history_lock<T>(update: impl FnOnce() -> Result<T>) -> Result<T> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("history.lock"))?;
    lock.lock()?;
    let result = update();
    let _ = lock.unlock();
    result
}
pub fn record_history(key: &str, report: &Report) -> Result<()> {
    with_history_lock(|| {
        let mut records = history();
        records.retain(|r| r.key != key);
        records.insert(
            0,
            History {
                key: key.into(),
                report: report.clone(),
            },
        );
        records.truncate(200);
        // Compact: this file is rewritten after every analysed file.
        atomic_json_as(&data_dir().join("history.json"), &records, false)
    })
}
fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn cache_path(key: &str) -> Result<PathBuf> {
    if !valid_key(key) {
        bail!("Cache key không hợp lệ");
    }
    Ok(data_dir().join("cache").join(format!("{key}.json.gz")))
}
pub fn cache_key(
    meta: &Metadata,
    settings: &Settings,
    backend: &Backend,
    cancel: &Cancel,
) -> Result<String> {
    let info = std::fs::metadata(&meta.path)?;
    let mut digest = Sha256::new();
    digest.update(serde_json::to_vec(&(
        env!("CARGO_PKG_VERSION"),
        crate::config::ANALYSIS_REVISION,
        &meta.path,
        info.len(),
        info.modified().ok(),
        meta.stream_index,
        &settings.rules,
        // The colour range is repainted from stored levels; it must not invalidate analyses.
        settings.display.without_colors(),
        settings.auto_deep,
    ))?);
    for binary in [&backend.ffmpeg, &backend.ffprobe] {
        let info = std::fs::metadata(binary)?;
        digest.update(serde_json::to_vec(&(
            binary,
            info.len(),
            info.modified().ok(),
        ))?);
    }
    if settings.strong_hash {
        let mut file = std::fs::File::open(&meta.path)?;
        let mut buffer = vec![0u8; 1024 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("Đã dừng");
            }
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            digest.update(&buffer[..n]);
        }
    }
    Ok(format!("{:x}", digest.finalize()))
}
/// Cache bundle layout (inside gzip): `CACHE_MAGIC`, u64 LE length of the JSON header, the
/// JSON header (report + preview without pixels/levels), then each channel's level grid as
/// little-endian f32. Pixels are repainted on load. Compared with the former all-JSON bundle
/// (RGBA bytes and floats written as decimal text) this is smaller, needs no float parsing, and keeps levels bit-exact.
const CACHE_MAGIC: &[u8; 8] = b"VTACHE\x00\x02";
/// Upper bound for the JSON header of one bundle.
const CACHE_HEADER_LIMIT: u64 = 64 * 1024 * 1024;
pub fn read_cache(key: &str) -> Option<Bundle> {
    read_bundle(&cache_path(key).ok()?)
}
fn read_bundle(path: &Path) -> Option<Bundle> {
    let file = std::fs::File::open(path).ok()?;
    // Bound decompression of corrupt or externally replaced cache files.
    let mut input =
        BufReader::with_capacity(256 * 1024, GzDecoder::new(file).take(256 * 1024 * 1024));
    let mut magic = [0u8; 8];
    input.read_exact(&mut magic).ok()?;
    if &magic != CACHE_MAGIC {
        return None;
    }
    let mut length = [0u8; 8];
    input.read_exact(&mut length).ok()?;
    let length = u64::from_le_bytes(length);
    if length > CACHE_HEADER_LIMIT {
        return None;
    }
    let mut header = vec![0u8; length as usize];
    input.read_exact(&mut header).ok()?;
    let mut bundle: Bundle = serde_json::from_slice(&header).ok()?;
    let p = &mut bundle.preview;
    if p.width > 4096
        || p.width == 0
        || p.height == 0
        || !p.height.is_multiple_of(p.channels.max(1))
        || p.height > 8192
        || p.channels == 0
        || p.channels > 8
        || p.waveform.len() != p.channels
        || p.average_spectrum.len() != p.channels
        || p.channel_ids.len() != p.channels
        || !p.start.is_finite()
        || !p.extent.is_finite()
        || p.extent <= 0.
        || !p.display.db_min.is_finite()
        || !p.display.db_max.is_finite()
        || p.display.db_max <= p.display.db_min
    {
        return None;
    }
    let per_channel = p.width * (p.height / p.channels);
    let mut raw = vec![0u8; per_channel * 4];
    for _ in 0..p.channels {
        input.read_exact(&mut raw).ok()?;
        let levels: Vec<f32> = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes(*v))
            .collect();
        if levels.iter().any(|v| !v.is_finite()) {
            return None;
        }
        p.levels.push(levels);
    }
    // Trailing data means a foreign or corrupted file.
    if input.read(&mut [0u8; 1]).ok()? != 0 {
        return None;
    }
    p.repaint();
    // Mark as recently used so `trim_cache` evicts least-recently *used* bundles, not merely
    // the oldest written ones. Best effort: a read-only or locked file just keeps its time.
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some(bundle)
}
pub fn save_cache(key: &str, report: &Report, preview: &Preview, budget_mb: u64) -> Result<()> {
    write_bundle(&cache_path(key)?, report, preview)?;
    // The bundle is saved at this point; a partial trim is retried on the next save and must
    // not be reported as "cache not saved".
    let _ = trim_cache(budget_mb);
    Ok(())
}
fn write_bundle(path: &Path, report: &Report, preview: &Preview) -> Result<()> {
    std::fs::create_dir_all(path.parent().context("Thiếu thư mục cache")?)?;
    let temp = temp_path(path);
    #[derive(Serialize)]
    struct Borrowed<'a> {
        report: &'a Report,
        preview: &'a Preview,
    }
    let result = (|| -> Result<()> {
        let file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        let mut writer =
            BufWriter::with_capacity(256 * 1024, GzEncoder::new(file, Compression::fast()));
        if preview.levels.len() != preview.channels
            || preview
                .levels
                .iter()
                .any(|c| c.len() != preview.width * (preview.height / preview.channels.max(1)))
        {
            bail!("Dữ liệu phổ không hợp lệ để lưu cache");
        }
        let header = serde_json::to_vec(&Borrowed { report, preview })?;
        writer.write_all(CACHE_MAGIC)?;
        writer.write_all(&(header.len() as u64).to_le_bytes())?;
        writer.write_all(&header)?;
        for channel in &preview.levels {
            for value in channel {
                writer.write_all(&value.to_le_bytes())?;
            }
        }
        writer.flush()?;
        writer
            .into_inner()
            .map_err(|e| e.into_error())?
            .finish()?
            .sync_all()?;
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}
pub fn trim_cache(budget_mb: u64) -> Result<()> {
    trim_in(&data_dir().join("cache"), budget_mb)
}
/// Deletes least-recently-used bundles (oldest modification time, refreshed by
/// `read_cache`) until the directory fits `budget_mb`.
fn trim_in(dir: &Path, budget_mb: u64) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let mut files: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            (m.is_file() && e.path().extension().is_some_and(|x| x == "gz"))
                .then(|| (m.modified().ok(), m.len(), e.path()))
        })
        .collect();
    files.sort_by_key(|e| e.0);
    let mut bytes: u64 = files.iter().map(|f| f.1).sum();
    let limit = budget_mb * 1024 * 1024;
    let mut failed = 0;
    for (_, len, path) in files {
        if bytes <= limit {
            break;
        }
        // A bundle being read by another thread/process cannot be deleted on Windows; skip it
        // and keep evicting the next oldest instead of aborting the whole trim.
        if std::fs::remove_file(&path).is_ok() {
            bytes = bytes.saturating_sub(len);
        } else {
            failed += 1;
        }
    }
    if failed > 0 && bytes > limit {
        bail!("Không xóa được {failed} file cache đang được dùng; sẽ dọn lại ở lần sau");
    }
    Ok(())
}
pub fn clear_cache() -> Result<()> {
    trim_cache(0)
}
pub fn clear_history() -> Result<()> {
    with_history_lock(|| atomic_json(&data_dir().join("history.json"), &Vec::<History>::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_path_cannot_escape_cache_directory() {
        assert!(cache_path("../history").is_err());
        assert!(cache_path(&"a".repeat(64)).is_ok());
    }
    #[test]
    fn concurrent_history_writers_do_not_lose_records() {
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: test-only; other storage tests do not read this variable concurrently.
        unsafe { std::env::set_var("VT_AUDIO_DATA_DIR", dir.path()) };
        let report = |n: u32| {
            let mut r = Report::new(
                Metadata {
                    path: format!("file-{n}.wav").into(),
                    bytes: 1,
                    modified_unix_ms: None,
                    codec: "pcm_s16le".into(),
                    container: "wav".into(),
                    duration: Some(1.),
                    sample_rate: 48000,
                    channels: 2,
                    bit_rate: None,
                    bit_depth: Some(16),
                    stream_index: 0,
                    audio_streams: 1,
                    channel_layout: "stereo".into(),
                    streams: vec![],
                    ..Default::default()
                },
                4096,
                String::new(),
            );
            r.preview_seconds = f64::from(n);
            r
        };
        let threads: Vec<_> = (0..8u32)
            .map(|t| {
                std::thread::spawn(move || {
                    for i in 0..5 {
                        let n = t * 5 + i;
                        record_history(&format!("{n:064x}"), &report(n)).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(history().len(), 40, "every concurrent update must survive");
    }
    fn sample_report() -> Report {
        Report::new(
            Metadata {
                path: "tone.wav".into(),
                bytes: 1,
                modified_unix_ms: None,
                codec: "pcm_s16le".into(),
                container: "wav".into(),
                duration: Some(2.),
                sample_rate: 48000,
                channels: 2,
                bit_rate: None,
                bit_depth: Some(16),
                stream_index: 0,
                audio_streams: 1,
                channel_layout: "stereo".into(),
                streams: vec![],
                ..Default::default()
            },
            4096,
            String::new(),
        )
    }
    fn sample_preview() -> Preview {
        let mut spectrum = crate::dsp::Spectrogram::new(48000, 2, 2048, Some(2.));
        let pcm: Vec<f32> = (0..96000)
            .flat_map(|i| {
                let v = (i as f32 * 0.05).sin() * 0.4;
                [v, v * 0.3]
            })
            .collect();
        spectrum.push(&pcm);
        spectrum.finish();
        spectrum.snapshot()
    }
    #[test]
    fn binary_cache_bundle_round_trips_exactly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache").join("bundle.json.gz");
        let preview = sample_preview();
        write_bundle(&path, &sample_report(), &preview).unwrap();
        let loaded = read_bundle(&path).unwrap();
        assert_eq!(loaded.preview.levels, preview.levels);
        assert_eq!(
            loaded.preview.pixels, preview.pixels,
            "pixels repainted on load"
        );
        assert_eq!(loaded.preview.waveform, preview.waveform);
        assert_eq!(loaded.preview.average_spectrum, preview.average_spectrum);
        assert_eq!(loaded.preview.display, preview.display);
        assert_eq!(loaded.report.metadata.path, sample_report().metadata.path);
        // Smaller than the old JSON form (RGBA bytes + floats as decimal text), with no
        // precision loss: levels are stored as exact f32.
        let old_json = serde_json::to_vec(&(
            &preview.pixels,
            &preview.levels,
            &preview.waveform,
            &preview.average_spectrum,
        ))
        .unwrap();
        let mut old = GzEncoder::new(Vec::new(), Compression::fast());
        old.write_all(&old_json).unwrap();
        let old = old.finish().unwrap().len();
        let new = std::fs::metadata(&path).unwrap().len() as usize;
        assert!(new < old, "binary bundle {new} B vs JSON {old} B");
    }
    #[test]
    fn corrupt_or_foreign_cache_files_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bundle.json.gz");
        write_bundle(&path, &sample_report(), &sample_preview()).unwrap();
        let mut bytes = Vec::new();
        GzDecoder::new(std::fs::File::open(&path).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        let write = |payload: &[u8]| {
            let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
            gz.write_all(payload).unwrap();
            std::fs::write(&path, gz.finish().unwrap()).unwrap();
        };
        write(&bytes[..bytes.len() - 4]); // truncated levels
        assert!(read_bundle(&path).is_none());
        let mut extra = bytes.clone();
        extra.push(0); // trailing garbage
        write(&extra);
        assert!(read_bundle(&path).is_none());
        let mut nan = bytes.clone();
        let at = nan.len() - 4;
        nan[at..].copy_from_slice(&f32::NAN.to_le_bytes());
        write(&nan);
        assert!(read_bundle(&path).is_none());
        write(b"{\"report\":{}}"); // old all-JSON format
        assert!(read_bundle(&path).is_none());
        write(&bytes);
        assert!(read_bundle(&path).is_some());
    }
    #[test]
    fn trim_evicts_least_recently_used_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(3600);
        for (name, age) in [("a", 3), ("b", 2), ("c", 1)] {
            let path = cache.join(format!("{name}.json.gz"));
            std::fs::write(&path, vec![0u8; 600 * 1024]).unwrap();
            let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            file.set_modified(old - std::time::Duration::from_secs(age * 60))
                .unwrap();
        }
        // "a" is the oldest write but was just used.
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(cache.join("a.json.gz"))
            .unwrap();
        file.set_modified(SystemTime::now()).unwrap();
        drop(file);
        trim_in(&cache, 1).unwrap();
        assert!(cache.join("a.json.gz").exists());
        assert!(!cache.join("b.json.gz").exists());
    }
    #[test]
    fn settings_reject_nonfinite_and_invalid_ranges() {
        let mut s = Settings::default();
        s.display.db_min = f32::NAN;
        s.rules.silence_seconds = -2.;
        s.sanitize();
        assert_eq!(s.display.db_min, -100.);
        assert_eq!(s.rules.silence_seconds, 0.1);
    }
}
