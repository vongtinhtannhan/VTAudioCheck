use crate::{
    backend::{Backend, Cancel},
    config::Display,
    dsp::{Preview, Spectrogram},
    model::Metadata,
};
use crate::{config::Settings, model::Report, storage};
use anyhow::{Result, bail};
use sha2::{Digest, Sha256};

pub fn render_cached(
    meta: &Metadata,
    start: f64,
    end: f64,
    display: Display,
    settings: &Settings,
    cancel: &Cancel,
) -> Result<Preview> {
    let backend = Backend::discover()?;
    let key = storage::cache_key(meta, settings, &backend, cancel)?;
    let key = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(
            key,
            start,
            end,
            &display,
            "detail-v2"
        ))?)
    );
    if let Some(bundle) = storage::read_cache(&key) {
        return Ok(bundle.preview);
    }
    let result = render(meta, start, end, display.clone(), cancel)?;
    let mut report = Report::new(meta.clone(), display.fft_size, backend.version(cancel)?);
    report.preview_complete = true;
    report.preview_seconds = result.seconds;
    report.deep_status = "Phổ chi tiết; chưa đo sâu".into();
    let _ = storage::save_cache(&key, &report, &result, settings.cache_mb);
    Ok(result)
}
/// Re-decodes only the requested region, retaining bounded STFT/image buffers.
pub fn render(
    meta: &Metadata,
    start: f64,
    end: f64,
    display: Display,
    cancel: &Cancel,
) -> Result<Preview> {
    if !start.is_finite() || !end.is_finite() || start < 0. || end <= start {
        bail!("Vùng xem không hợp lệ");
    }
    if display.width > 4096 || display.height > 1024 || meta.channels > 8 {
        bail!("Vượt giới hạn kích thước phổ");
    }
    let before = std::fs::metadata(&meta.path)?;
    let backend = Backend::discover()?;
    let mut spectrum =
        Spectrogram::with_display(meta.sample_rate, meta.channels, display, Some(end - start));
    backend.pcm_region(meta, false, Some((start, end - start)), cancel, |pcm| {
        spectrum.push(pcm);
        Ok(())
    })?;
    if spectrum.seconds() == 0. {
        bail!("Vùng chọn không có mẫu âm thanh");
    }
    let after = std::fs::metadata(&meta.path)?;
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        bail!("Nguồn thay đổi trong lúc tạo phổ chi tiết");
    }
    spectrum.finish();
    let mut preview = spectrum.snapshot();
    preview.start = start;
    Ok(preview)
}
