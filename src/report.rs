use crate::{
    dsp::{Preview, palette_for},
    model::{IntegrityStatus, Report, clock},
    profiles::{self, Profile},
};
use anyhow::{Context, Result, bail};
use image::{Rgba, RgbaImage};
use std::{
    fs::{File, OpenOptions},
    io::{BufWriter, Write},
    path::Path,
};

pub fn system_font() -> Option<Vec<u8>> {
    let paths = [
        "C:/Windows/Fonts/segoeui.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    paths.iter().find_map(|path| std::fs::read(path).ok())
}

fn create(path: &Path, reports: &[&Report]) -> Result<BufWriter<File>> {
    if let Ok(target) = std::fs::canonicalize(path)
        && reports.iter().any(|r| target == r.metadata.path)
    {
        bail!("Không được ghi lên file nguồn");
    }
    // Always create a new file: preserves input and avoids silent overwrite.
    Ok(BufWriter::new(
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .context("Không tạo được file xuất. Chọn tên mới nếu file đã tồn tại")?,
    ))
}

pub fn json(path: &Path, reports: &[&Report]) -> Result<()> {
    json_with(path, reports, DEFAULT_PROFILE)
}
pub const DEFAULT_PROFILE: &str = "streaming";
fn profile_or_default(id: &str) -> &'static Profile {
    profiles::find(id)
        .or_else(|| profiles::find(DEFAULT_PROFILE))
        .expect("default profile exists")
}
pub fn json_with(path: &Path, reports: &[&Report], profile: &str) -> Result<()> {
    let profile = profile_or_default(profile);
    let mut writer = create(path, reports)?;
    let public: Vec<_> = reports
        .iter()
        .map(|r| {
            let mut value = serde_json::to_value(redact(r))?;
            value["source_assessment"] =
                serde_json::to_value(crate::assessment::source_assessment(r))?;
            value["source_assessment"]["note"] = crate::assessment::SOURCE_NOTE.into();
            value["source_verdict"] =
                serde_json::to_value(crate::assessment::source_verdict(r, false))?;
            value["profile_verdict"] = profile_json(r, profile);
            Ok::<_, serde_json::Error>(value)
        })
        .collect::<std::result::Result<_, _>>()?;
    serde_json::to_writer_pretty(&mut writer, &public)?;
    writer.flush()?;
    Ok(())
}

pub fn available_path(path: &Path) -> std::path::PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    for n in 2..10000 {
        let name = if ext.is_empty() {
            format!("{stem} ({n})")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let candidate = path.with_file_name(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}
pub fn redact(report: &Report) -> Report {
    let mut result = report.clone();
    let path = report.metadata.path.to_string_lossy();
    let name = report
        .metadata
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    result.metadata.path = std::path::PathBuf::from(name.as_ref());
    result.errors = result
        .errors
        .iter()
        .map(|e| e.replace(path.as_ref(), name.as_ref()))
        .collect();
    if let Some(deep) = &mut result.deep {
        deep.decoder_log = deep.decoder_log.replace(path.as_ref(), name.as_ref());
    }
    result
}
fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
pub fn html(path: &Path, reports: &[&Report]) -> Result<()> {
    html_with(path, reports, &HtmlOptions::default())
}
#[derive(Default)]
pub struct HtmlOptions<'a> {
    /// Optional PNG per report (same order), embedded as a base64 data URI so the report stays
    /// a single file.
    pub images: &'a [Option<Vec<u8>>],
    pub profile: &'a str,
    /// Write the report in English instead of Vietnamese.
    pub english: bool,
}

/// A stored finding in the report language.
fn finding_text(finding: &crate::model::Finding, en: bool) -> &str {
    if en {
        crate::i18n::finding(&finding.code)
    } else {
        &finding.message
    }
}
pub fn html_with(path: &Path, reports: &[&Report], options: &HtmlOptions) -> Result<()> {
    let profile = profile_or_default(options.profile);
    let en = options.english;
    let tr = |vi: &'static str, english: &'static str| if en { english } else { vi };
    let mut writer = create(path, reports)?;
    write!(
        writer,
        "<!doctype html><html lang={}><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>VT Audio Check</title><style>body{{font:16px system-ui;background:#111b29;color:#dfe8f3;margin:32px;max-width:1200px}}section{{border-top:1px solid #47586b;padding:24px 0}}table{{border-collapse:collapse}}td,th{{padding:10px 20px;text-align:left;border-bottom:1px solid #354458}}small{{color:#a7b8ca}}li{{margin:10px 0}}h1,h2{{font-weight:600}}summary{{cursor:pointer}}</style><h1>VT Audio Check</h1><p>{} — {} file. {}</p>",
        tr("vi", "en"),
        tr("Báo cáo phân tích kỹ thuật", "Technical analysis report"),
        reports.len(),
        tr(
            "Không chứng nhận nguồn gốc lossless hoặc chất lượng nghe.",
            "It does not certify lossless provenance or listening quality."
        )
    )?;
    for (index, source) in reports.iter().enumerate() {
        let report = redact(source);
        let m = &report.metadata;
        write!(
            writer,
            "<section><h2>{}</h2><p>{} · {} Hz · {} {} · {} · {}</p>",
            html_escape(&m.path.to_string_lossy()),
            html_escape(&m.codec),
            m.sample_rate,
            m.channels,
            tr("kênh", "channels"),
            html_escape(crate::i18n::t(&report.deep_status, en)),
            m.duration.map(clock).unwrap_or_default()
        )?;
        html_extras(
            &mut writer,
            &report,
            profile,
            options.images.get(index).and_then(|i| i.as_deref()),
            en,
        )?;
        let evaluation = crate::assessment::assess_in(&report, en);
        write!(
            writer,
            "<p><strong>{}</strong></p><h3>{}: {}</h3><p>{}</p><p>{}</p>",
            html_escape(&crate::assessment::format_label_in(m, en)),
            tr("Đánh giá file nhạc", "File assessment"),
            html_escape(evaluation.title),
            html_escape(evaluation.explanation),
            html_escape(evaluation.action)
        )?;
        let verdict = crate::assessment::source_verdict(&report, en);
        write!(
            writer,
            "<h3>{}: {}</h3><p>{}</p>{}<p>{}</p>",
            tr("Lossless thật hay giả", "Real or fake lossless"),
            html_escape(&verdict.title),
            html_escape(&verdict.summary),
            verdict
                .estimated_source
                .as_deref()
                .map(|e| format!(
                    "<p><strong>{}:</strong> {}</p>",
                    tr("Nguồn gốc có thể là", "Possible original"),
                    html_escape(e)
                ))
                .unwrap_or_default(),
            html_escape(&verdict.advice)
        )?;
        let source = crate::assessment::source_assessment_in(&report, en);
        let rows: String = [
            (
                tr(
                    "Lossy chuyển sang lossless (vách phổ)",
                    "Lossy converted to lossless (spectral edge)",
                ),
                source.lossy_origin,
                &source.reasons.lossy_origin,
            ),
            (
                tr("Dấu vết encoder trong tag", "Encoder trace in tags"),
                source.encoder_trace,
                &source.reasons.encoder_trace,
            ),
            (
                tr(
                    "Lossy nén lại (bitrate so với phổ)",
                    "Lossy re-encoded (bitrate against spectrum)",
                ),
                source.recompression,
                &source.reasons.recompression,
            ),
            ("Upsample", source.upsampling, &source.reasons.upsampling),
            (
                tr(
                    "Bit depth thực thấp hơn khai báo",
                    "Real bit depth below declared",
                ),
                source.padded_bit_depth,
                &source.reasons.padded_bit_depth,
            ),
        ]
        .iter()
        .filter(|row| row.1 != crate::assessment::SourceStatus::NotApplicable)
        .map(|(label, status, why)| {
            format!(
                "<tr><td>{}<td>{}<td>{}",
                html_escape(label),
                status.label(en),
                html_escape(why)
            )
        })
        .collect();
        write!(
            writer,
            "<h3>{}</h3><p>{}</p><table><tr><th>{}<th>{}<th>{}{}</table><p>{}</p><p>{}</p>",
            tr(
                "Dấu hiệu nguồn — Lossless / Hi-Res",
                "Source signs — Lossless / Hi-Res"
            ),
            html_escape(crate::assessment::format_note(en)),
            tr("Phép dò", "Check"),
            tr("Kết quả", "Result"),
            tr("Lý do", "Reason"),
            rows,
            html_escape(source.reason),
            html_escape(crate::assessment::source_note(en))
        )?;
        if let Some(deep) = &report.deep {
            let val = |v: Option<f64>| {
                v.map(|n| format!("{n:.2}"))
                    .unwrap_or_else(|| tr("Không xác định", "Unknown").into())
            };
            write!(
                writer,
                "<p>Integrated: {} LUFS · LRA: {} LU · True peak: {} dBTP</p><table><tr><th>{}<th>Peak dBFS<th>RMS dBFS<th>DC offset<th>{}",
                val(deep.integrated_lufs),
                val(deep.loudness_range_lu),
                val(deep.true_peak_dbtp),
                tr("Kênh", "Channel"),
                tr("Mẫu gần đỉnh", "Near-peak samples")
            )?;
            for (i, c) in deep.channels.iter().enumerate() {
                write!(
                    writer,
                    "<tr><td>{}<td>{}<td>{}<td>{:.6}<td>{}",
                    i + 1,
                    val(c.sample_peak_dbfs),
                    val(c.rms_dbfs),
                    c.dc_offset,
                    c.near_full_scale_samples
                )?;
            }
            write!(
                writer,
                "</table><h3>{}</h3><ul>",
                tr("Điểm cần kiểm tra", "Findings to review")
            )?;
            for f in &deep.findings {
                write!(
                    writer,
                    "<li>{} {}{}</li>",
                    html_escape(finding_text(f, en)),
                    f.start.map(clock).unwrap_or_default(),
                    f.end
                        .map(|t| format!(" – {}", clock(t)))
                        .unwrap_or_default()
                )?;
            }
            if deep.findings.is_empty() {
                write!(
                    writer,
                    "<li>{}</li>",
                    tr(
                        "Chưa phát hiện bất thường theo cấu hình hiện tại.",
                        "No anomalies detected under the current settings."
                    )
                )?;
            }
            write!(writer, "</ul>")?;
        }
        for error in &report.errors {
            write!(writer, "<p>{}</p>", html_escape(error))?;
        }
        write!(
            writer,
            "<details><summary>{}</summary><pre>{}</pre><p>{}</p></details><small>v{} · {} · {}: {}</small></section>",
            tr("Cấu hình và phương pháp", "Settings and method"),
            html_escape(&serde_json::to_string_pretty(&report.rules)?),
            html_escape(&report.window),
            html_escape(&report.app_version),
            html_escape(&report.backend_version),
            tr("Thời điểm Unix", "Unix time"),
            report.analyzed_at_unix_seconds
        )?;
    }
    write!(
        writer,
        "<details><summary>{}</summary>",
        tr("Giải thích thuật ngữ", "Glossary")
    )?;
    for (term, description) in crate::assessment::terms(en) {
        write!(
            writer,
            "<h3>{}</h3><p>{}</p>",
            html_escape(term),
            html_escape(description)
        )?;
    }
    write!(
        writer,
        "</details><footer><p>{} <a href='http://vppdangngoan.shop'>{}</a></p><small>{}</small></footer></html>",
        tr(
            "Phần mềm VT Audio Check viết bởi Vong Tình Tán Nhân —",
            "VT Audio Check is written by Vong Tinh Tan Nhan —"
        ),
        tr("VPP Đặng Ngoan", "VPP Dang Ngoan"),
        tr(
            "© 2026 Vong Tình Tán Nhân. Ứng dụng: MIT; thành phần bên thứ ba theo giấy phép riêng.",
            "© 2026 Vong Tinh Tan Nhan. App: MIT; third-party components under their own licences."
        )
    )?;
    writer.flush()?;
    Ok(())
}

pub fn csv(path: &Path, reports: &[&Report]) -> Result<()> {
    csv_with(path, reports, DEFAULT_PROFILE)
}
pub fn csv_with(path: &Path, reports: &[&Report], profile: &str) -> Result<()> {
    let profile = profile_or_default(profile);
    let mut writer = create(path, reports)?;
    writer.write_all(b"\xEF\xBB\xBF")?;
    writeln!(
        writer,
        "file,codec,sample_rate,channels,duration_seconds,preview_complete,deep_status,integrated_lufs,true_peak_dbtp,findings,errors,format,hi_res_specs,lossy_origin_signs,upsampling_signs,padded_bit_depth_signs,encoder_trace_signs,recompression_signs,source_note,{}",
        CSV_EXTRA_HEADER
    )?;
    for report in reports {
        let meta = &report.metadata;
        let source = crate::assessment::source_assessment(report);
        let values = [
            meta.path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            meta.codec.clone(),
            meta.sample_rate.to_string(),
            meta.channels.to_string(),
            meta.duration.map(|v| v.to_string()).unwrap_or_default(),
            report.preview_complete.to_string(),
            report.deep_status.clone(),
            report
                .deep
                .as_ref()
                .and_then(|d| d.integrated_lufs)
                .map(|v| v.to_string())
                .unwrap_or_default(),
            report
                .deep
                .as_ref()
                .and_then(|d| d.true_peak_dbtp)
                .map(|v| v.to_string())
                .unwrap_or_default(),
            report
                .deep
                .as_ref()
                .map(|d| d.findings.len().to_string())
                .unwrap_or_default(),
            redact(report).errors.join(" | "),
            crate::assessment::format_label(meta),
            crate::assessment::hi_res(meta).to_string(),
            source.lossy_origin.label(false).into(),
            source.upsampling.label(false).into(),
            source.padded_bit_depth.label(false).into(),
            source.encoder_trace.label(false).into(),
            source.recompression.label(false).into(),
            format!("{} {}", source.reason, crate::assessment::SOURCE_NOTE),
        ]
        .into_iter()
        .chain(csv_extra(report, profile))
        .collect::<Vec<_>>();
        writeln!(
            writer,
            "{}",
            values
                .iter()
                .map(|s| csv_cell(s))
                .collect::<Vec<_>>()
                .join(",")
        )?;
    }
    writer.flush()?;
    Ok(())
}

/// One row per album. Folders are written by name only, like file names in the other exports.
pub fn albums_csv(path: &Path, albums: &[crate::album::AlbumSummary]) -> Result<()> {
    let mut writer = create(path, &[])?;
    writer.write_all(b"\xEF\xBB\xBF")?;
    writeln!(
        writer,
        "album,folder,tracks,loudness_lufs_estimate,loudness_spread_lu,dr,sample_rates,bit_depths,missing_tracks,verdicts"
    )?;
    let numbers = |values: &[u32]| {
        values
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    for album in albums {
        let values = [
            album.title.clone(),
            album
                .folder
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            album.members.len().to_string(),
            number(album.loudness_lufs),
            number(album.loudness_spread_lu),
            album.dr.map(|v| v.to_string()).unwrap_or_default(),
            numbers(&album.sample_rates),
            numbers(&album.bit_depths),
            album
                .missing_tracks
                .iter()
                .map(|(disc, track)| format!("CD{disc} #{track}"))
                .collect::<Vec<_>>()
                .join(" "),
            album
                .verdicts
                .iter()
                .map(|(level, count)| format!("{}={count}", level.code()))
                .collect::<Vec<_>>()
                .join(" "),
        ];
        writeln!(
            writer,
            "{}",
            values
                .iter()
                .map(|s| csv_cell(s))
                .collect::<Vec<_>>()
                .join(",")
        )?;
    }
    writer.flush()?;
    Ok(())
}

/// One row per track of a CUE sheet.
pub fn cue_csv(path: &Path, tracks: &[crate::cue::TrackResult]) -> Result<()> {
    let mut writer = create(path, &[])?;
    writer.write_all(&[0xEF, 0xBB, 0xBF])?;
    writeln!(
        writer,
        "track,title,start_s,duration_s,integrated_lufs,true_peak_dbtp,loudness_range_lu,dr,findings"
    )?;
    for track in tracks {
        let deep = &track.deep;
        let values = [
            track.number.to_string(),
            track.title.clone(),
            number(Some(track.start)),
            number(Some(deep.measured_seconds)),
            number(deep.integrated_lufs),
            number(deep.true_peak_dbtp),
            number(deep.loudness_range_lu),
            deep.dr
                .as_ref()
                .map(|dr| dr.score.to_string())
                .unwrap_or_default(),
            deep.findings.len().to_string(),
        ];
        writeln!(
            writer,
            "{}",
            values
                .iter()
                .map(|s| csv_cell(s))
                .collect::<Vec<_>>()
                .join(",")
        )?;
    }
    writer.flush()?;
    Ok(())
}

fn csv_cell(value: &str) -> String {
    // A plain number such as -12.5 cannot be a formula; keep it a number in the spreadsheet.
    let dangerous = value.trim_start().starts_with(['=', '+', '-', '@'])
        && !value.parse::<f64>().is_ok_and(f64::is_finite);
    let prefix = if dangerous { "'" } else { "" };
    format!("\"{prefix}{}\"", value.replace('"', "\"\""))
}

fn text(
    image: &mut RgbaImage,
    font: &fontdue::Font,
    x: u32,
    y: u32,
    value: &str,
    size: f32,
    color: [u8; 3],
) {
    let mut pen = x as i32;
    for ch in value.chars() {
        let (metrics, bitmap) = font.rasterize(ch, size);
        let top = y as i32 + size.ceil() as i32 - metrics.height as i32 - metrics.ymin;
        for row in 0..metrics.height {
            for col in 0..metrics.width {
                let xx = pen + metrics.xmin + col as i32;
                let yy = top + row as i32;
                if xx >= 0 && yy >= 0 && xx < image.width() as i32 && yy < image.height() as i32 {
                    let alpha = bitmap[row * metrics.width + col] as f32 / 255.;
                    let pixel = image.get_pixel_mut(xx as u32, yy as u32);
                    for c in 0..3 {
                        pixel[c] = (pixel[c] as f32 * (1. - alpha) + color[c] as f32 * alpha) as u8;
                    }
                }
            }
        }
        pen += metrics.advance_width.ceil() as i32;
        if pen >= image.width() as i32 - 10 {
            break;
        }
    }
}

pub fn png(path: &Path, report: &Report, preview: &Preview, english: bool) -> Result<()> {
    let output = render_png_image(report, preview, english)?;
    let mut writer = create(path, &[report])?;
    write_png(&mut writer, &output)?;
    writer.flush()?;
    Ok(())
}
fn write_png(writer: &mut impl Write, output: &RgbaImage) -> Result<()> {
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(writer).write_image(
        output.as_raw(),
        output.width(),
        output.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(())
}
/// The annotated spectrogram image as PNG bytes (for embedding in HTML).
pub fn png_bytes(report: &Report, preview: &Preview, english: bool) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    write_png(&mut bytes, &render_png_image(report, preview, english)?)?;
    Ok(bytes)
}
pub fn render_png_image(report: &Report, preview: &Preview, english: bool) -> Result<RgbaImage> {
    let tr = |vi: &'static str, en: &'static str| if english { en } else { vi };
    let font_bytes = system_font().context("Thiếu font hệ thống để ghi chú tiếng Việt trên ảnh")?;
    let font = fontdue::Font::from_bytes(font_bytes, fontdue::FontSettings::default())
        .map_err(|e| anyhow::anyhow!(e))?;
    let left = 84u32;
    let top = 116u32;
    let mut output = RgbaImage::from_pixel(
        preview.width as u32 + 180,
        preview.height as u32 + top + 100,
        Rgba([14, 21, 32, 255]),
    );
    let source = RgbaImage::from_raw(
        preview.width as u32,
        preview.height as u32,
        preview.pixels.clone(),
    )
    .context("Dữ liệu phổ không hợp lệ")?;
    image::imageops::overlay(&mut output, &source, left as i64, top as i64);
    let white = [225, 233, 243];
    let muted = [155, 174, 195];
    let name = report
        .metadata
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    text(
        &mut output,
        &font,
        left,
        14,
        &format!("VT Audio Check — {name}"),
        23.,
        white,
    );
    text(
        &mut output,
        &font,
        left,
        48,
        &format!(
            "{} | {} Hz | {} {} | {}",
            report.metadata.codec.to_uppercase(),
            report.metadata.sample_rate,
            report.metadata.channels,
            tr("kênh", "channels"),
            if preview.complete {
                tr("Phổ hoàn tất", "Spectrum complete")
            } else {
                tr("CHƯA HOÀN TẤT", "INCOMPLETE")
            }
        ),
        17.,
        muted,
    );
    text(
        &mut output,
        &font,
        left,
        76,
        &format!(
            "FFT {} · Hann · overlap 75% · {} · {:.0}…{:.0} dBFS · {}",
            preview.display.fft_size,
            match (preview.display.warp, preview.display.logarithmic) {
                (crate::config::FreqWarp::Mel, _) => "Mel",
                (crate::config::FreqWarp::Bark, _) => "Bark",
                (_, true) => "Log 20 Hz–Nyquist",
                _ => tr("Tuyến tính", "Linear"),
            },
            preview.display.db_min,
            preview.display.db_max,
            crate::i18n::t(&report.deep_status, english)
        ),
        16.,
        muted,
    );
    let channel_height = preview.height / preview.channels;
    for ch in 0..preview.channels {
        let y0 = top + (ch * channel_height) as u32;
        for tick in 0..=4 {
            let y = y0 + (tick * (channel_height - 1) / 4) as u32;
            let freq = preview
                .display
                .hz_at(1. - tick as f32 / 4., report.metadata.sample_rate);
            text(
                &mut output,
                &font,
                5,
                y.saturating_sub(8),
                &format!("{:.1}k", freq / 1000.),
                14.,
                muted,
            );
        }
        text(
            &mut output,
            &font,
            left + 8,
            y0 + 6,
            &format!("{} {}", tr("Kênh", "Channel"), preview.channel_ids[ch] + 1),
            16.,
            white,
        );
    }
    let bottom = top + preview.height as u32;
    for tick in 0..=5 {
        let x = left + (tick * (preview.width - 1) / 5) as u32;
        text(
            &mut output,
            &font,
            x.saturating_sub(20),
            bottom + 10,
            &clock(preview.start + preview.extent * tick as f64 / 5.),
            14.,
            muted,
        );
    }
    let bar_x = left + preview.width as u32 + 18;
    for y in 0..preview.height as u32 {
        let color = palette_for(
            preview.display.colormap,
            -100. * y as f32 / (preview.height - 1) as f32,
        );
        for x in bar_x..bar_x + 14 {
            output.put_pixel(x, top + y, Rgba([color[0], color[1], color[2], 255]));
        }
    }
    for tick in 0..=5 {
        text(
            &mut output,
            &font,
            bar_x + 20,
            top + tick * (preview.height as u32 - 1) / 5,
            &format!(
                "{:.0}",
                preview.display.db_max
                    + (preview.display.db_min - preview.display.db_max) * tick as f32 / 5.
            ),
            13.,
            muted,
        );
    }
    text(
        &mut output,
        &font,
        left,
        bottom + 40,
        &format!(
            "{} {} / {} {} · {}",
            tr("Đã xử lý", "Processed"),
            clock(preview.seconds),
            tr("vùng", "region"),
            clock(preview.extent),
            tr(
                "Biên độ đỉnh một phía, bù Hann; gộp cực đại theo ô ảnh.",
                "One-sided peak amplitude, Hann corrected; maximum per pixel."
            )
        ),
        15.,
        muted,
    );
    text(
        &mut output,
        &font,
        left,
        bottom + 66,
        &format!(
            "v{} · {}",
            report.app_version,
            tr(
                "Phổ không xác nhận nguồn gốc lossless. Không tìm thấy lỗi không đảm bảo chất lượng nghe.",
                "A spectrum does not certify lossless origin. Finding no fault does not guarantee listening quality."
            )
        ),
        14.,
        muted,
    );
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_escapes_quotes_formulas_and_newlines() {
        assert_eq!(csv_cell("  =1+1"), "\"'  =1+1\"");
        assert_eq!(csv_cell("a\"b\nc"), "\"a\"\"b\nc\"");
    }
}

// ---- extra exports ---------------------------------------------------------------------------

const CSV_EXTRA_HEADER: &str = "loudness_range_lu,plr_db,psr_db,max_short_term_lufs,max_momentary_lufs,sample_peak_dbfs_per_channel,rms_dbfs_per_channel,dc_offset_per_channel,bandwidth_hz,bit_depth,bit_rate,l_r_correlation,clipping_regions,intersample_clip_regions,true_peak_regions,finding_codes,leading_silence_s,trailing_silence_s,artist,album,title,replaygain_track_gain_db,integrity,profile,profile_result,analyzed_at_unix,source_verdict,source_verdict_label,dr_score";

fn number(value: Option<f64>) -> String {
    value.map(|v| format!("{v:.3}")).unwrap_or_default()
}

fn csv_extra(report: &Report, profile: &'static Profile) -> Vec<String> {
    let deep = report.deep.as_ref();
    let per_channel = |f: &dyn Fn(&crate::model::ChannelMetrics) -> String| {
        deep.map(|d| d.channels.iter().map(f).collect::<Vec<_>>().join(";"))
            .unwrap_or_default()
    };
    let count = |code: &str| {
        deep.map(|d| {
            d.findings
                .iter()
                .filter(|f| f.code == code)
                .count()
                .to_string()
        })
        .unwrap_or_default()
    };
    let mut codes: Vec<&str> = deep
        .map(|d| d.findings.iter().map(|f| f.code.as_str()).collect())
        .unwrap_or_default();
    codes.sort_unstable();
    codes.dedup();
    let meta = &report.metadata;
    let verdict = crate::assessment::verdict_level(report);
    vec![
        number(deep.and_then(|d| d.loudness_range_lu)),
        number(deep.and_then(|d| d.plr_db)),
        number(deep.and_then(|d| d.psr_db)),
        number(deep.and_then(|d| d.max_short_term_lufs)),
        number(deep.and_then(|d| d.max_momentary_lufs)),
        per_channel(&|c| number(c.sample_peak_dbfs)),
        per_channel(&|c| number(c.rms_dbfs)),
        per_channel(&|c| format!("{:.6}", c.dc_offset)),
        deep.and_then(|d| d.source_observations.as_ref())
            .and_then(|o| o.bandwidth_hz)
            .map(|v| format!("{v:.0}"))
            .unwrap_or_default(),
        meta.bit_depth.map(|v| v.to_string()).unwrap_or_default(),
        meta.bit_rate.map(|v| v.to_string()).unwrap_or_default(),
        number(deep.and_then(|d| d.correlation)),
        count("clipping"),
        count("intersample_clip"),
        count("true_peak_region"),
        codes.join(" "),
        number(deep.and_then(|d| d.leading_silence_seconds)),
        number(deep.and_then(|d| d.trailing_silence_seconds)),
        meta.tags.artist.clone(),
        meta.tags.album.clone(),
        meta.tags.title.clone(),
        number(meta.tags.track_gain_db),
        report
            .integrity
            .as_ref()
            .map(|i| format!("{:?}", i.status).to_lowercase())
            .unwrap_or_default(),
        profile.id.to_string(),
        deep.map(|d| match profiles::evaluate(profile, d).pass {
            Some(true) => "pass",
            Some(false) => "fail",
            None => "unknown",
        })
        .unwrap_or_default()
        .to_string(),
        report.analyzed_at_unix_seconds.to_string(),
        verdict.map(|v| v.code().to_string()).unwrap_or_default(),
        verdict
            .map(|v| v.badge(false).to_string())
            .unwrap_or_default(),
        deep.and_then(|d| d.dr.as_ref())
            .map(|dr| dr.score.to_string())
            .unwrap_or_default(),
    ]
}

/// Pass/fail checks of `profile` as JSON (shared by the JSON export and JSON Lines).
pub fn profile_json(report: &Report, profile: &'static Profile) -> serde_json::Value {
    let Some(deep) = &report.deep else {
        return serde_json::json!({"id": profile.id, "pass": null, "checks": []});
    };
    let verdict = profiles::evaluate(profile, deep);
    serde_json::json!({
        "id": profile.id,
        "name": profile.name_en,
        "pass": verdict.pass,
        "checks": verdict.checks.iter().map(|c| serde_json::json!({
            "check": c.label_en, "value": c.value, "unit": c.unit,
            "limit": c.limit, "pass": c.pass,
        })).collect::<Vec<_>>(),
    })
}

/// One compact record per analysed file for CI pipelines (`analyze --jsonl`).
pub fn jsonl_record(report: &Report, profile: &str) -> serde_json::Value {
    use crate::assessment::{Severity, assess};
    let profile = profile_or_default(profile);
    let meta = &report.metadata;
    let deep = report.deep.as_ref();
    let severity = match assess(report).severity {
        Severity::Clean => "clean",
        Severity::Attention => "attention",
        Severity::DecodeProblem => "decode_problem",
        Severity::Incomplete => "incomplete",
    };
    let mut counts = serde_json::Map::new();
    for finding in deep.map(|d| d.findings.as_slice()).unwrap_or_default() {
        let entry = counts.entry(finding.code.clone()).or_insert(0.into());
        *entry = (entry.as_u64().unwrap_or(0) + 1).into();
    }
    serde_json::json!({
        "file": meta.path,
        "status": severity,
        "errors": report.errors,
        "codec": meta.codec,
        "sample_rate": meta.sample_rate,
        "channels": meta.channels,
        "bit_depth": meta.bit_depth,
        "duration_seconds": meta.duration,
        "integrated_lufs": deep.and_then(|d| d.integrated_lufs),
        "loudness_range_lu": deep.and_then(|d| d.loudness_range_lu),
        "true_peak_dbtp": deep.and_then(|d| d.true_peak_dbtp),
        "plr_db": deep.and_then(|d| d.plr_db),
        "psr_db": deep.and_then(|d| d.psr_db),
        "finding_counts": counts,
        "source_assessment": crate::assessment::source_assessment(report),
        "source_observations": deep.and_then(|d| d.source_observations.as_ref()),
        "findings": deep.map(|d| d.findings.iter().map(|f| serde_json::json!({
            "code": f.code, "start": f.start, "end": f.end, "message": f.message,
        })).collect::<Vec<_>>()).unwrap_or_default(),
        "profile": profile_json(report, profile),
        "integrity": report.integrity,
    })
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Inline SVG of the momentary / short-term loudness curve (no script, prints and mails fine).
fn loudness_svg(series: &[crate::model::LoudnessPoint], en: bool) -> String {
    let legend = if en {
        "Blue: momentary (400 ms) · Orange: short-term (3 s) · Dashed: −14 and −23 LUFS"
    } else {
        "Xanh: momentary (400 ms) · Cam: short-term (3 s) · Nét đứt: −14 và −23 LUFS"
    };
    const W: f32 = 900.;
    const H: f32 = 150.;
    let end = series.last().map_or(1., |p| p.t).max(0.1);
    let x = |t: f32| t / end * W;
    let y = |db: f32| (-db.clamp(-50., 0.) / 50.) * H;
    let line = |f: &dyn Fn(&crate::model::LoudnessPoint) -> f32| {
        series
            .iter()
            .filter(|p| f(p) > crate::loudness::FLOOR + 0.5)
            .map(|p| format!("{:.1},{:.1}", x(p.t), y(f(p))))
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        "<svg viewBox='0 0 {W} {H}' width='100%' style='max-width:900px;background:#0e1520;border:1px solid #354458'>\
<line x1='0' x2='{W}' y1='{:.1}' y2='{:.1}' stroke='#4b6' stroke-dasharray='4'/><line x1='0' x2='{W}' y1='{:.1}' y2='{:.1}' stroke='#68c' stroke-dasharray='4'/>\
<polyline fill='none' stroke='#4bc1f4' stroke-width='1' points='{}'/><polyline fill='none' stroke='#f3a04a' stroke-width='1.6' points='{}'/>\
<text x='4' y='12' fill='#a7b8ca' font-size='11'>0 LUFS</text><text x='4' y='{:.0}' fill='#a7b8ca' font-size='11'>−50</text></svg>\
<p><small>{legend}</small></p>",
        y(-14.),
        y(-14.),
        y(-23.),
        y(-23.),
        line(&|p| p.momentary),
        line(&|p| p.short_term),
        H - 4.,
    )
}

fn html_extras(
    writer: &mut impl Write,
    report: &Report,
    profile: &Profile,
    image: Option<&[u8]>,
    en: bool,
) -> Result<()> {
    let tr = |vi: &'static str, english: &'static str| if en { english } else { vi };
    let m = &report.metadata;
    let tags = &m.tags;
    if !(tags.title.is_empty() && tags.artist.is_empty() && tags.album.is_empty()) {
        write!(
            writer,
            "<p>{} — {} · {}{}</p>",
            html_escape(&tags.artist),
            html_escape(&tags.title),
            html_escape(&tags.album),
            tags.track_gain_db
                .map(|g| format!(" · ReplayGain {g:+.2} dB"))
                .unwrap_or_default()
        )?;
    }
    if let Some(png) = image {
        write!(
            writer,
            "<p><img alt='{}' style='max-width:100%' src='data:image/png;base64,{}'></p>",
            tr("Phổ", "Spectrogram"),
            base64(png)
        )?;
    }
    let Some(deep) = &report.deep else {
        return Ok(());
    };
    if !deep.loudness_series.is_empty() {
        write!(
            writer,
            "<h3>{}</h3>{}",
            tr("Loudness theo thời gian", "Loudness over time"),
            loudness_svg(&deep.loudness_series, en)
        )?;
        write!(
            writer,
            "<p>PLR: {} dB · PSR: {} dB · {}: {} · {}: {}</p>",
            number(deep.plr_db),
            number(deep.psr_db),
            tr("LUFS-S cao nhất", "Max LUFS-S"),
            number(deep.max_short_term_lufs),
            tr("LUFS-M cao nhất", "Max LUFS-M"),
            number(deep.max_momentary_lufs)
        )?;
    }
    if let Some(dr) = &deep.dr {
        write!(
            writer,
            "<p>{}: <b>DR{}</b></p>",
            tr("Điểm dải động", "Dynamic range score"),
            dr.score
        )?;
    }
    write!(
        writer,
        "<h3>{}</h3><table><tr><th>{}<th>{}<th>{}",
        tr("Hồ sơ chuẩn phát hành", "Delivery profiles"),
        tr("Hồ sơ", "Profile"),
        tr("Kết quả", "Result"),
        tr("Chi tiết", "Details")
    )?;
    for p in profiles::all() {
        let verdict = profiles::evaluate(p, deep);
        let details = verdict
            .checks
            .iter()
            .map(|c| {
                format!(
                    "{}: {} {} ({} {}) {}",
                    if en { c.label_en } else { c.label },
                    c.value
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "N/A".into()),
                    c.unit,
                    tr("giới hạn", "limit"),
                    c.limit,
                    match c.pass {
                        Some(true) => "✓",
                        Some(false) => "✗",
                        None => "?",
                    }
                )
            })
            .collect::<Vec<_>>()
            .join(" · ");
        write!(
            writer,
            "<tr{}><td>{}<td>{}<td>{}",
            if p.id == profile.id {
                " style='background:#1d2c3f'"
            } else {
                ""
            },
            html_escape(if en { p.name_en } else { p.name }),
            verdict.label(en),
            html_escape(&details)
        )?;
    }
    write!(writer, "</table>")?;
    if deep.band_correlation.iter().any(Option::is_some) {
        write!(
            writer,
            "<p>{}: ",
            tr("Tương quan L/R theo dải", "L/R correlation by band")
        )?;
        for (name, value) in crate::dsp::BAND_NAMES.iter().zip(&deep.band_correlation) {
            write!(
                writer,
                "{} = {} · ",
                name,
                value
                    .map(|v| format!("{v:+.3}"))
                    .unwrap_or_else(|| "N/A".into())
            )?;
        }
        write!(writer, "</p>")?;
    }
    if let Some(integrity) = &report.integrity {
        write!(
            writer,
            "<h3>{}</h3><p>{} — {}: {}</p>",
            tr("Toàn vẹn dữ liệu", "Data integrity"),
            html_escape(integrity_method(&integrity.method, en)),
            integrity_word(integrity.status, en),
            html_escape(&integrity_detail(integrity, en))
        )?;
    }
    Ok(())
}

fn integrity_word(status: IntegrityStatus, en: bool) -> &'static str {
    match (status, en) {
        (IntegrityStatus::Pass, false) => "ĐẠT",
        (IntegrityStatus::Fail, false) => "KHÔNG ĐẠT",
        (IntegrityStatus::NotApplicable, false) => "không áp dụng",
        (IntegrityStatus::Pass, true) => "PASS",
        (IntegrityStatus::Fail, true) => "FAIL",
        (IntegrityStatus::NotApplicable, true) => "not applicable",
    }
}

/// Method names written by `integrity::check`; the others are already language-neutral.
fn integrity_method(method: &str, en: bool) -> &str {
    match method {
        "Giải mã + CRC khối" if en => "Decode + block CRC",
        "Giải mã toàn bộ" if en => "Full decode",
        _ => method,
    }
}

/// The stored detail is Vietnamese. English translates each sentence `integrity::check` writes
/// and keeps the decoder's own message; an unknown one gets a sentence for the outcome.
fn integrity_detail(integrity: &crate::model::IntegrityResult, en: bool) -> String {
    let detail = integrity.detail.as_str();
    if !en {
        return detail.into();
    }
    const SENTENCES: &[(&str, &str)] = &[
        (
            "MD5 nhúng khớp",
            "The embedded MD5 matches the decoded audio; every frame CRC is valid.",
        ),
        (
            "MD5 nhúng KHÁC",
            "The embedded MD5 does NOT match the decoded audio: the file may be damaged or was changed after encoding.",
        ),
        (
            "FLAC trên 24 bit",
            "FLAC deeper than 24 bits: the MD5 cannot be compared; frame CRCs are valid.",
        ),
        (
            "File không có MD5 nhúng",
            "The file has no embedded MD5 (the encoder did not write one); frame CRCs are valid.",
        ),
        (
            "Định dạng PCM không có checksum",
            "This PCM format has no embedded checksum to compare against.",
        ),
        (
            "Giải mã toàn bộ file",
            "The whole file decoded with no CRC or bitstream errors.",
        ),
        (
            "Giải mã không báo lỗi",
            "Decoding reported no errors (lossy formats have no PCM checksum to compare against).",
        ),
    ];
    const WITH_MESSAGE: &[(&str, &str)] = &[
        (
            "Giải mã thất bại hoặc phát hiện frame lỗi: ",
            "Decoding failed or a damaged frame was found: ",
        ),
        ("Giải mã thất bại: ", "Decoding failed: "),
        ("Decoder báo lỗi: ", "The decoder reported errors: "),
    ];
    for (start, english) in WITH_MESSAGE {
        if let Some(message) = detail.strip_prefix(start) {
            return format!("{english}{message}");
        }
    }
    for (start, english) in SENTENCES {
        if detail.starts_with(start) {
            return (*english).into();
        }
    }
    match integrity.status {
        IntegrityStatus::Pass => "The decoded audio passed the check.",
        IntegrityStatus::Fail => "The check found damaged or mismatching data.",
        IntegrityStatus::NotApplicable => "There is no checksum to verify.",
    }
    .into()
}

// ---- PDF -------------------------------------------------------------------------------------

/// Page size: A4 at 150 dpi.
const PAGE_W: u32 = 1240;
const PAGE_H: u32 = 1754;

/// Minimal PDF writer: every page is one full-page RGB image (FlateDecode). Text is therefore
/// not selectable, but it renders identically everywhere with the Vietnamese system font and
/// needs no font embedding.
///
/// Pages are taken one at a time and written at once: an uncompressed page is about 9 MB, so a
/// report of a few hundred files would not fit in memory.
pub fn write_pdf(
    out: &mut impl Write,
    pages: impl IntoIterator<Item = Result<RgbaImage>>,
) -> Result<()> {
    use flate2::{Compression, write::ZlibEncoder};
    let header: &[u8] = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n";
    out.write_all(header)?;
    // Bytes written so far, and where each object starts (by id).
    let mut length = header.len();
    let mut offsets = Vec::<usize>::new();
    let mut object = |out: &mut dyn Write, id: usize, content: &[u8]| -> Result<()> {
        if offsets.len() < id {
            offsets.resize(id, 0);
        }
        offsets[id - 1] = length;
        let start = format!("{id} 0 obj\n");
        let end = b"\nendobj\n";
        out.write_all(start.as_bytes())?;
        out.write_all(content)?;
        out.write_all(end)?;
        length += start.len() + content.len() + end.len();
        Ok(())
    };
    object(out, 1, b"<< /Type /Catalog /Pages 2 0 R >>")?;
    let mut count = 0;
    for (i, page) in pages.into_iter().enumerate() {
        let page = page?;
        count += 1;
        let (page_id, content_id, image_id) = (3 + 3 * i, 4 + 3 * i, 5 + 3 * i);
        let (w_pt, h_pt) = (
            f64::from(page.width()) * 72. / 150.,
            f64::from(page.height()) * 72. / 150.,
        );
        object(
            out,
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.2} {h_pt:.2}] /Resources << /XObject << /Im0 {image_id} 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .as_bytes(),
        )?;
        let stream = format!("q {w_pt:.2} 0 0 {h_pt:.2} 0 0 cm /Im0 Do Q");
        object(
            out,
            content_id,
            format!(
                "<< /Length {} >>\nstream\n{stream}\nendstream",
                stream.len()
            )
            .as_bytes(),
        )?;
        let rgb: Vec<u8> = page.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&rgb)?;
        let data = encoder.finish()?;
        let mut content = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
            page.width(),
            page.height(),
            data.len()
        )
        .into_bytes();
        content.extend(&data);
        content.extend(b"\nendstream");
        object(out, image_id, &content)?;
    }
    // The page list needs every page, so it comes last; the cross-reference table finds it.
    let kids: String = (0..count).map(|i| format!("{} 0 R ", 3 + 3 * i)).collect();
    object(
        out,
        2,
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>").as_bytes(),
    )?;
    let xref = length;
    write!(out, "xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1)?;
    for offset in &offsets {
        writeln!(out, "{offset:010} 00000 n ")?;
    }
    write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        offsets.len() + 1
    )?;
    Ok(())
}

fn fill_line(image: &mut RgbaImage, (x0, y0): (i32, i32), (x1, y1): (i32, i32), color: [u8; 3]) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=steps {
        let x = x0 + (x1 - x0) * i / steps;
        let y = y0 + (y1 - y0) * i / steps;
        if x >= 0 && y >= 0 && (x as u32) < image.width() && (y as u32) < image.height() {
            image.put_pixel(
                x as u32,
                y as u32,
                Rgba([color[0], color[1], color[2], 255]),
            );
        }
    }
}

/// Greedy word wrap to `columns` characters (long words are split).
fn wrap(value: &str, columns: usize) -> Vec<String> {
    let columns = columns.max(8);
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in value.split_whitespace() {
        let mut word = word.to_string();
        while word.chars().count() > columns {
            let head: String = word.chars().take(columns).collect();
            word = word.chars().skip(columns).collect();
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            lines.push(head);
        }
        let extra = usize::from(!current.is_empty());
        if current.chars().count() + extra + word.chars().count() > columns {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(&word);
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

/// Report pages (printable: dark text on white) for one file.
pub fn pdf_pages(
    report: &Report,
    preview: Option<&Preview>,
    profile: &str,
    english: bool,
) -> Result<Vec<RgbaImage>> {
    let tr = |vi: &'static str, en: &'static str| if english { en } else { vi };
    let font_bytes = system_font().context("Thiếu font hệ thống để ghi chú tiếng Việt trên PDF")?;
    let font = fontdue::Font::from_bytes(font_bytes, fontdue::FontSettings::default())
        .map_err(|e| anyhow::anyhow!(e))?;
    let report = redact(report);
    let profile = profile_or_default(profile);
    let (ink, muted, accent, bad) = ([20, 28, 40], [95, 108, 124], [20, 110, 160], [190, 40, 40]);
    let new_page = || RgbaImage::from_pixel(PAGE_W, PAGE_H, Rgba([255, 255, 255, 255]));
    let m = &report.metadata;
    let name = m
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let mut page = new_page();
    let left = 70u32;
    let mut y = 60u32;
    let line = |page: &mut RgbaImage, y: &mut u32, value: &str, size: f32, color: [u8; 3]| {
        let columns = ((PAGE_W - 2 * left) as f32 / (size * 0.5)) as usize;
        for part in wrap(value, columns) {
            text(page, &font, left, *y, &part, size, color);
            *y += size as u32 + 10;
        }
    };
    line(
        &mut page,
        &mut y,
        &format!("VT Audio Check — {name}"),
        32.,
        ink,
    );
    line(
        &mut page,
        &mut y,
        &format!(
            "{} · {} Hz · {} {} · {} · {}",
            crate::assessment::format_label_in(m, english),
            m.sample_rate,
            m.channels,
            tr("kênh", "channels"),
            m.duration.map(clock).unwrap_or_default(),
            crate::i18n::t(&report.deep_status, english)
        ),
        19.,
        muted,
    );
    if !(m.tags.artist.is_empty() && m.tags.title.is_empty()) {
        line(
            &mut page,
            &mut y,
            &format!("{} — {} · {}", m.tags.artist, m.tags.title, m.tags.album),
            19.,
            muted,
        );
    }
    y += 10;
    if let Some(preview) = preview
        && let Ok(image) = render_png_image(&report, preview, english)
    {
        let width = PAGE_W - 2 * left;
        let height = (image.height() as f32 * width as f32 / image.width() as f32) as u32;
        let scaled =
            image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut page, &scaled, i64::from(left), i64::from(y));
        y += height + 20;
    }
    let evaluation = crate::assessment::assess_in(&report, english);
    line(
        &mut page,
        &mut y,
        &format!("{}: {}", tr("Đánh giá", "Assessment"), evaluation.title),
        24.,
        accent,
    );
    line(&mut page, &mut y, evaluation.explanation, 16., ink);
    y += 6;
    let mut findings: Vec<String> = Vec::new();
    if let Some(deep) = &report.deep {
        let value = |v: Option<f64>, unit: &str| {
            v.map(|v| format!("{v:.2} {unit}"))
                .unwrap_or_else(|| "N/A".into())
        };
        line(
            &mut page,
            &mut y,
            &format!(
                "Loudness: {} · LRA: {} · True peak: {}",
                value(deep.integrated_lufs, "LUFS"),
                value(deep.loudness_range_lu, "LU"),
                value(deep.true_peak_dbtp, "dBTP")
            ),
            19.,
            ink,
        );
        line(
            &mut page,
            &mut y,
            &format!(
                "PLR: {} · PSR: {} · {}: {}",
                value(deep.plr_db, "dB"),
                value(deep.psr_db, "dB"),
                tr("LUFS-S cao nhất", "Max LUFS-S"),
                value(deep.max_short_term_lufs, "LUFS")
            ),
            17.,
            muted,
        );
        if deep.loudness_series.len() > 1 {
            let (bx, by, bw, bh) = (
                left as i32,
                y as i32 + 8,
                (PAGE_W - 2 * left) as i32,
                150i32,
            );
            let end = deep.loudness_series.last().map_or(1., |p| p.t).max(0.1);
            let to = |t: f32, db: f32| {
                (
                    bx + (t / end * bw as f32) as i32,
                    by + ((-db.clamp(-50., 0.) / 50.) * bh as f32) as i32,
                )
            };
            fill_line(&mut page, (bx, by + bh), (bx + bw, by + bh), muted);
            fill_line(&mut page, (bx, by), (bx, by + bh), muted);
            for target in [-14f32, -23.] {
                let (_, ty) = to(0., target);
                fill_line(&mut page, (bx, ty), (bx + bw, ty), [190, 200, 210]);
            }
            // Values at the floor mean "not measured yet" (short-term needs 3 s): leave a gap.
            let valid = |v: f32| v > crate::loudness::FLOOR + 0.5;
            for pair in deep.loudness_series.windows(2) {
                if valid(pair[0].momentary) && valid(pair[1].momentary) {
                    fill_line(
                        &mut page,
                        to(pair[0].t, pair[0].momentary),
                        to(pair[1].t, pair[1].momentary),
                        [120, 190, 230],
                    );
                }
                if valid(pair[0].short_term) && valid(pair[1].short_term) {
                    fill_line(
                        &mut page,
                        to(pair[0].t, pair[0].short_term),
                        to(pair[1].t, pair[1].short_term),
                        [230, 130, 40],
                    );
                }
            }
            y += bh as u32 + 14;
            line(
                &mut page,
                &mut y,
                tr(
                    "Xanh: LUFS-M · Cam: LUFS-S · Đường mờ: −14 và −23 LUFS",
                    "Blue: LUFS-M · Orange: LUFS-S · Faint lines: −14 and −23 LUFS",
                ),
                13.,
                muted,
            );
        }
        let verdict = profiles::evaluate(profile, deep);
        line(
            &mut page,
            &mut y,
            &format!(
                "{}: {} → {}",
                tr("Hồ sơ", "Profile"),
                if english {
                    profile.name_en
                } else {
                    profile.name
                },
                verdict.label(english)
            ),
            19.,
            if verdict.pass == Some(false) {
                bad
            } else {
                ink
            },
        );
        for check in &verdict.checks {
            line(
                &mut page,
                &mut y,
                &format!(
                    "   {}: {} {} ({} {}) {}",
                    if english { check.label_en } else { check.label },
                    check
                        .value
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "N/A".into()),
                    check.unit,
                    tr("giới hạn", "limit"),
                    check.limit,
                    match check.pass {
                        Some(true) => tr("đạt", "pass"),
                        Some(false) => tr("KHÔNG ĐẠT", "FAIL"),
                        None => tr("chưa rõ", "unknown"),
                    }
                ),
                16.,
                if check.pass == Some(false) {
                    bad
                } else {
                    muted
                },
            );
        }
        for (i, c) in deep.channels.iter().enumerate() {
            line(
                &mut page,
                &mut y,
                &format!(
                    "{} {}: peak {} · RMS {} · DC {:.5}",
                    tr("Kênh", "Channel"),
                    i + 1,
                    value(c.sample_peak_dbfs, "dBFS"),
                    value(c.rms_dbfs, "dBFS"),
                    c.dc_offset
                ),
                15.,
                muted,
            );
        }
        findings = deep
            .findings
            .iter()
            .map(|f| {
                format!(
                    "{} {} {}",
                    f.start.map(clock).unwrap_or_else(|| "—".into()),
                    f.code,
                    finding_text(f, english)
                )
            })
            .collect();
    }
    if let Some(integrity) = &report.integrity {
        line(
            &mut page,
            &mut y,
            &format!(
                "{} ({}): {} — {}",
                tr("Toàn vẹn", "Integrity"),
                integrity_method(&integrity.method, english),
                integrity_word(integrity.status, english),
                integrity_detail(integrity, english)
            ),
            15.,
            if integrity.status == IntegrityStatus::Fail {
                bad
            } else {
                muted
            },
        );
    }
    y += 8;
    line(
        &mut page,
        &mut y,
        &format!(
            "{} ({})",
            tr("Điểm cần kiểm tra", "Findings to review"),
            findings.len()
        ),
        20.,
        accent,
    );
    let mut pages = Vec::new();
    let mut remaining = findings.into_iter();
    let mut current = page;
    let mut shown = 0usize;
    loop {
        match remaining.next() {
            Some(item) if y < PAGE_H - 90 => {
                line(&mut current, &mut y, &format!("• {item}"), 14., ink);
                shown += 1;
            }
            Some(item) => {
                pages.push(std::mem::replace(&mut current, new_page()));
                y = 60;
                line(
                    &mut current,
                    &mut y,
                    &format!("{name} — {}", tr("tiếp theo", "continued")),
                    18.,
                    muted,
                );
                line(&mut current, &mut y, &format!("• {item}"), 14., ink);
                shown += 1;
            }
            None => break,
        }
    }
    let _ = shown;
    line(
        &mut current,
        &mut y,
        &format!(
            "VT Audio Check v{} · {} · {}",
            report.app_version,
            report.backend_version,
            tr(
                "Báo cáo kỹ thuật, không chứng nhận nguồn gốc lossless hay chất lượng nghe.",
                "Technical report; it does not certify lossless origin or listening quality."
            )
        ),
        12.,
        muted,
    );
    pages.push(current);
    Ok(pages)
}

/// PDF report: one section per file (`previews` is aligned with `reports`).
pub fn pdf(
    path: &Path,
    reports: &[&Report],
    previews: &[Option<Preview>],
    profile: &str,
    english: bool,
) -> Result<()> {
    pdf_with(
        path,
        reports,
        |index| previews.get(index).cloned().flatten(),
        profile,
        english,
    )
}

/// Like [`pdf`], but asks for each spectrum only when its pages are being drawn.
pub fn pdf_with(
    path: &Path,
    reports: &[&Report],
    mut preview_at: impl FnMut(usize) -> Option<Preview>,
    profile: &str,
    english: bool,
) -> Result<()> {
    let pages = reports.iter().enumerate().flat_map(|(index, report)| {
        match pdf_pages(report, preview_at(index).as_ref(), profile, english) {
            Ok(pages) => pages.into_iter().map(Ok).collect(),
            Err(error) => vec![Err(error)],
        }
    });
    let mut writer = create(path, reports)?;
    let result = write_pdf(&mut writer, pages).and_then(|()| Ok(writer.flush()?));
    if result.is_err() {
        // Do not leave half a report behind.
        drop(writer);
        let _ = std::fs::remove_file(path);
    }
    result
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    #[test]
    fn long_lines_wrap_on_words() {
        let lines = wrap("một hai ba bốn năm sáu bảy tám chín mười", 15);
        assert!(lines.iter().all(|l| l.chars().count() <= 15), "{lines:?}");
        assert_eq!(lines.join(" "), "một hai ba bốn năm sáu bảy tám chín mười");
        assert_eq!(wrap("x".repeat(20).as_str(), 8).len(), 3);
    }

    #[test]
    fn base64_matches_the_rfc_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    /// A long report must not hold every page in memory before writing the file.
    #[test]
    fn each_pdf_page_is_written_before_the_next_is_drawn() {
        struct Sink<'a>(&'a std::cell::Cell<usize>);
        impl Write for Sink<'_> {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.set(self.0.get() + bytes.len());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let written = std::cell::Cell::new(0);
        let mut written_when_drawn = Vec::new();
        let pages = (0..3).map(|_| {
            written_when_drawn.push(written.get());
            Ok(RgbaImage::from_pixel(30, 40, Rgba([255, 255, 255, 255])))
        });
        write_pdf(&mut Sink(&written), pages).unwrap();
        assert!(
            written_when_drawn.windows(2).all(|w| w[0] < w[1]),
            "{written_when_drawn:?}"
        );
    }

    #[test]
    fn pdf_has_a_consistent_cross_reference_table() {
        let pages = vec![
            RgbaImage::from_pixel(30, 40, Rgba([255, 255, 255, 255])),
            RgbaImage::from_pixel(30, 40, Rgba([0, 0, 0, 255])),
        ];
        let mut bytes = Vec::new();
        write_pdf(&mut bytes, pages.into_iter().map(Ok)).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&bytes);
        // `startxref` also ends in "xref\n": look for the table's own line start.
        let xref = text.rfind("\nxref\n").unwrap() + 1;
        let entries: Vec<&str> = text[xref..]
            .lines()
            .skip(3)
            .take_while(|l| l.len() == 19 || l.len() == 20)
            .collect();
        assert_eq!(entries.len(), 2 + 3 * 2);
        for (i, entry) in entries.iter().enumerate() {
            let offset: usize = entry[..10].parse().unwrap();
            assert!(
                bytes[offset..].starts_with(format!("{} 0 obj", i + 1).as_bytes()),
                "object {} is not at offset {offset}",
                i + 1
            );
        }
        assert!(text.contains("/Count 2"));
    }
}
