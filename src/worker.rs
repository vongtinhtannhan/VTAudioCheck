use crate::{
    backend::{Backend, Cancel, DecodeOptions},
    config::Settings,
    dr::DrMeter,
    dsp::{Meter, Preview, Spectrogram},
    experimental::Experimental,
    model::{Finding, Metadata, Report},
    storage,
};
use anyhow::{Result, anyhow, bail};
use crossbeam_channel::Sender;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

pub enum Event {
    Metadata(Box<Metadata>),
    Status(String, Option<f32>),
    Preview(Arc<Preview>),
    Report(Box<Report>),
    Done,
    Error(String),
}

/// What the concurrent deep pass hands back to the worker for finishing.
struct DeepPass {
    log: String,
    loudness: Vec<crate::loudness::Frame>,
    meter: Meter,
    dr: DrMeter,
    experimental: Option<Experimental>,
}

fn fingerprint(path: &std::path::Path) -> Result<(u64, Option<SystemTime>)> {
    let meta = std::fs::metadata(path)?;
    Ok((meta.len(), meta.modified().ok()))
}

pub fn run(path: PathBuf, size: usize, auto_deep: bool, cancel: Cancel, tx: Sender<Event>) {
    let mut settings = Settings {
        auto_deep,
        ..Settings::default()
    };
    settings.display.fft_size = size;
    run_config(path, settings, None, true, cancel, tx);
}
pub fn run_config(
    path: PathBuf,
    mut settings: Settings,
    selected: Option<u32>,
    force: bool,
    cancel: Cancel,
    tx: Sender<Event>,
) {
    settings.sanitize();
    let size = settings.display.fft_size;
    let auto_deep = settings.auto_deep;
    let mut cached_preview: Option<Arc<Preview>> = None;
    let mut key: Option<String> = None;
    let mut report: Option<Report> = None;
    let result = (|| -> Result<()> {
        let _ = tx.send(Event::Status("Đọc thông tin file".into(), None));
        let backend = Backend::discover()?;
        let meta = backend.probe_stream(&path, selected, &cancel)?;
        let initial = fingerprint(&meta.path)?;
        let _ = tx.send(Event::Metadata(Box::new(meta.clone())));
        key = storage::cache_key(&meta, &settings, &backend, &cancel).ok();
        if !force
            && let Some(bundle) = key.as_ref().and_then(|key| storage::read_cache(key))
            && bundle.report.preview_complete
            && (bundle.report.deep.is_some() || !auto_deep)
        {
            let _ = tx.send(Event::Status(
                "Đã khôi phục kết quả từ cache đã đối chiếu nguồn".into(),
                Some(1.),
            ));
            // The cache is keyed without the dB colour range; repaint if it was saved with
            // another one so previews and exported PNGs match the current settings.
            let mut preview = bundle.preview;
            if preview.display.db_min != settings.display.db_min
                || preview.display.db_max != settings.display.db_max
                || preview.display.colormap != settings.display.colormap
            {
                preview = preview.recolored_for(&settings.display);
            }
            let _ = tx.send(Event::Preview(Arc::new(preview)));
            report = Some(bundle.report);
            return Ok(());
        }
        let version = backend.version(&cancel)?;
        report = Some(Report::new(meta.clone(), size, version));
        let output = report.as_mut().unwrap();
        output.schema_version = 3;
        output.algorithm_version = crate::config::ANALYSIS_REVISION.into();
        output.rules = serde_json::to_value(&settings.rules)?;
        output.display_db_min = settings.display.db_min;
        let _ = tx.send(Event::Status("Đang tạo phổ".into(), Some(0.)));
        // The deep pass (ebur128 + meters) runs concurrently with the spectrogram pass instead
        // of after it: wall time becomes max(spectrum, deep) rather than their sum. The preview
        // still completes and is published first; stopping after that keeps it, as before.
        // `deep_cancel` is separate from the user's `cancel` so that a spectrogram failure can
        // stop the deep pass without being reported as a user stop.
        let deep_cancel: Cancel = Arc::new(AtomicBool::new(false));
        let deep_progress = AtomicU64::new(0f64.to_bits());
        std::thread::scope(|scope| -> Result<()> {
            let deep_job = auto_deep.then(|| {
                let (backend, meta, rules) = (&backend, &meta, &settings.rules);
                let (cancel, deep_cancel, deep_progress) = (&cancel, &deep_cancel, &deep_progress);
                scope.spawn(move || -> Result<DeepPass> {
                    let mut meter =
                        Meter::with_rules(meta.sample_rate, meta.channels, rules.clone());
                    let mut dr = DrMeter::new(meta.sample_rate, meta.channels);
                    let mut experimental = Some(Experimental::new(
                        meta.sample_rate,
                        meta.channels,
                        rules.clone(),
                    ));
                    let options = DecodeOptions {
                        deep: true,
                        ..Default::default()
                    };
                    let output = backend.pcm_decode(meta, &options, deep_cancel, |pcm| {
                        if cancel.load(Ordering::Relaxed) {
                            bail!("Đã dừng");
                        }
                        meter.push(pcm);
                        dr.push(pcm);
                        if let Some(experimental) = &mut experimental {
                            experimental.push(pcm);
                        }
                        deep_progress.store(meter.seconds().to_bits(), Ordering::Relaxed);
                        Ok(())
                    })?;
                    Ok(DeepPass {
                        log: output.log,
                        loudness: output.loudness,
                        meter,
                        dr,
                        experimental,
                    })
                })
            });
            let abort_deep = |error: anyhow::Error| {
                deep_cancel.store(true, Ordering::Relaxed);
                Err(error)
            };
            let mut spectrum = Spectrogram::with_display(
                meta.sample_rate,
                meta.channels,
                settings.display.clone(),
                meta.duration,
            );
            let mut last = Instant::now() - Duration::from_secs(1);
            let preview_result = backend.pcm(&meta, false, &cancel, |pcm| {
                spectrum.push(pcm);
                if last.elapsed() >= Duration::from_millis(180) {
                    if !tx.is_full() {
                        let _ = tx.try_send(Event::Preview(Arc::new(spectrum.snapshot())));
                    }
                    let progress = meta
                        .duration
                        .map(|d| (spectrum.seconds() / d).min(0.99) as f32);
                    let _ = tx.try_send(Event::Status("Đang tạo phổ".into(), progress));
                    last = Instant::now();
                }
                Ok(())
            });
            output.preview_seconds = spectrum.seconds();
            match preview_result {
                Err(error) => {
                    let _ = tx.send(Event::Preview(Arc::new(spectrum.snapshot())));
                    return abort_deep(error);
                }
                Ok(log) => {
                    let warnings = log
                        .lines()
                        .filter(|line| {
                            let line = line.to_lowercase();
                            ["error", "invalid", "corrupt", "failed"]
                                .iter()
                                .any(|word| line.contains(word))
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !warnings.is_empty() {
                        output
                            .errors
                            .push(format!("Thông báo decoder trong lượt tạo phổ: {warnings}"));
                    }
                }
            }
            if spectrum.seconds() == 0. {
                return abort_deep(anyhow!("Decoder không xuất mẫu âm thanh nào"));
            }
            match fingerprint(&meta.path) {
                Ok(now) if now == initial => {}
                Ok(_) => {
                    return abort_deep(anyhow!(
                        "File nguồn thay đổi khi đang tạo phổ. Hãy mở lại file."
                    ));
                }
                Err(error) => return abort_deep(error),
            }
            spectrum.finish();
            output.preview_complete = true;
            let preview = Arc::new(spectrum.snapshot());
            cached_preview = Some(preview.clone());
            let _ = tx.send(Event::Preview(preview.clone()));
            // Deep inspection only needs the completed spectrum, not its FFT working buffers.
            drop(spectrum);
            let Some(deep_job) = deep_job else {
                output.deep_status = "Chưa kiểm tra sâu (đã tắt tự động)".into();
                return Ok(());
            };
            if cancel.load(Ordering::Relaxed) {
                return abort_deep(anyhow!("Đã dừng"));
            }
            output.deep_status = "Đang kiểm tra sâu".into();
            let _ = tx.send(Event::Report(Box::new(output.clone())));
            let deep_status = |seconds: f64| {
                let progress = meta.duration.map(|d| (seconds / d).min(0.99) as f32);
                Event::Status("Đang kiểm tra sâu".into(), progress)
            };
            let _ = tx.send(deep_status(f64::from_bits(
                deep_progress.load(Ordering::Relaxed),
            )));
            // Wait for the deep pass, forwarding its progress and the user's stop request (which
            // also interrupts a decoder that has stalled without producing output).
            while !deep_job.is_finished() {
                if cancel.load(Ordering::Relaxed) {
                    deep_cancel.store(true, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(50));
                let _ = tx.try_send(deep_status(f64::from_bits(
                    deep_progress.load(Ordering::Relaxed),
                )));
            }
            let DeepPass {
                log,
                loudness,
                meter,
                dr,
                experimental,
            } = deep_job
                .join()
                .map_err(|_| anyhow!("Luồng kiểm tra sâu dừng bất thường"))??;
            if fingerprint(&meta.path)? != initial {
                bail!(
                    "File nguồn thay đổi khi kiểm tra sâu. Kết quả không còn hợp lệ; hãy mở lại."
                );
            }
            let mut deep = meter.finish_with(log, &loudness);
            deep.dr = dr.finish();
            let (timeline, bandwidth_findings) = crate::analysis::bandwidth_timeline(&preview);
            deep.bandwidth_timeline = timeline;
            deep.findings.extend(bandwidth_findings);
            deep.findings.extend(metadata_findings(&meta, &deep));
            if let Some(experimental) = experimental {
                let (findings, observations) =
                    experimental.finish_with_observations(&meta, &preview.average_spectrum);
                deep.findings.extend(findings);
                deep.source_observations = Some(observations);
            }
            if meta.channels > 2 && meta.channel_layout == "unknown" {
                deep.integrated_lufs = None;
                deep.loudness_range_lu = None;
                deep.findings.push(Finding{code:"unknown_channel_layout".into(),message:"Không rõ vị trí loa của file đa kênh; không công bố LUFS/LRA khi chưa xác định channel layout.".into(),start:None,end:None});
            }
            if let Some(duration) = meta.duration
                && (deep.measured_seconds - duration).abs() > 1f64.max(duration * 0.01)
            {
                deep.findings.push(Finding {
                code: "duration_mismatch".into(),
                message: format!(
                    "Thời lượng giải mã {:.2}s khác metadata {:.2}s; cần kiểm tra file/metadata.",
                    deep.measured_seconds, duration
                ),
                start: None,
                end: None,
            });
            }
            if deep.integrated_lufs.is_none()
                && deep.channels.iter().any(|c| c.sample_peak_dbfs.is_some())
            {
                deep.findings.push(Finding { code: "loudness_unavailable".into(), message: "Không đọc được integrated loudness hữu hạn. Tín hiệu có thể quá ngắn/nhỏ hoặc backend không cung cấp kết quả.".into(), start: None, end: None });
            }
            output.deep = Some(deep);
            output.deep_status = "Hoàn tất".into();
            Ok(())
        })
    })();
    if let Err(error) = result {
        let stopped = cancel.load(Ordering::Relaxed);
        let message = if stopped {
            "Đã dừng theo yêu cầu".into()
        } else {
            format!("{error:#}")
        };
        if let Some(output) = report.as_mut() {
            output.deep_status = if stopped {
                "Đã dừng".into()
            } else {
                "Thất bại / kết quả chưa đầy đủ".into()
            };
            output.errors.push(message.clone());
        }
        let _ = tx.send(Event::Error(message));
    }
    if let Some(output) = report {
        if let Some(key) = &key {
            let _ = storage::record_history(key, &output);
            if let Some(preview) = cached_preview
                && (output.deep.is_some() || !auto_deep)
                && output.preview_complete
                && let Err(error) = storage::save_cache(key, &output, &preview, settings.cache_mb)
            {
                let _ = tx.try_send(Event::Status(
                    format!("Không lưu được cache: {error}"),
                    None,
                ));
            }
        }
        let _ = tx.send(Event::Report(Box::new(output)));
    }
    let _ = tx.send(Event::Done);
}

/// Findings that come from container metadata combined with the measurement: MP3/AAC encoder
/// delay and ReplayGain tags that disagree with the measured loudness.
pub fn metadata_findings(meta: &Metadata, deep: &crate::model::DeepResult) -> Vec<Finding> {
    let mut findings = Vec::new();
    let lossy_delay = matches!(
        meta.codec.as_str(),
        "mp3" | "aac" | "mp2" | "opus" | "vorbis"
    );
    if lossy_delay && (meta.start_time.is_some() || meta.initial_padding.is_some()) {
        let declared_ms = meta.start_time.map(|t| t * 1000.);
        let measured = deep.leading_silence_seconds.map(|t| t * 1000.);
        findings.push(Finding {
            code: "encoder_delay".into(),
            message: format!(
                "Encoder delay khai báo: {}{}; im lặng đầu file đo được: {}. Trình phát không hỗ trợ gapless có thể để lộ khoảng cắt/tiếng lệch ở đầu và cuối bài.",
                declared_ms.map_or_else(|| "không rõ".into(), |v| format!("{v:.1} ms")),
                meta.initial_padding
                    .map_or_else(String::new, |n| format!(" ({n} mẫu)")),
                measured.map_or_else(|| "không rõ".into(), |v| format!("{v:.1} ms")),
            ),
            start: Some(0.),
            end: Some(deep.leading_silence_seconds.unwrap_or(0.).max(0.05)),
        });
    }
    if let Some(deviation) = crate::tags::replaygain_deviation(&meta.tags, deep.integrated_lufs)
        && deviation.abs() > 1.5
    {
        findings.push(Finding {
            code: "replaygain_mismatch".into(),
            message: format!(
                "ReplayGain trong tag ({:+.2} dB) lệch {:+.1} dB so với gain suy ra từ LUFS đo được (chuẩn −18 LUFS); tag có thể đã lỗi thời hoặc tính từ bản master khác.",
                meta.tags.track_gain_db.unwrap_or(0.),
                deviation
            ),
            start: None,
            end: None,
        });
    }
    findings
}
