use anyhow::{Context, Result, bail};
use std::{
    collections::{HashMap, VecDeque},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use vt_audio_check::{
    assessment::{Severity, assess},
    backend::Backend,
    config::{ColorMap, FreqWarp, Settings},
    cue, detail, integrity,
    model::{IntegrityStatus, Report},
    profiles, report,
    watch::{Stamp, ready_files, scan},
    worker::{self, Event},
};

const HELP: &str = "VT Audio Check CLI
  analyze <file|folder>... --out <folder> [--no-deep] [--experimental] [--force] [--stream N] [--jobs N]
          [--jsonl] [--no-reports] [--pdf] [--integrity]
          [--profile streaming|apple|ebu_r128|atsc|podcast|cd] [--fail-on findings|profile]
          [--lang vi|en]   language of the HTML, PNG and PDF reports (default vi)
  render <file> --out <png> [--start seconds] [--end seconds] [--width 3840] [--log]
          [--axis linear|log|mel|bark] [--colormap classic|inferno|viridis|cividis|gray]
  integrity <file|folder>... [--jsonl]
  cue <album.cue> --out <folder>   measure every track of a single-file album
  watch <folder> --out <folder> --seconds 60 [--jobs N] (accepts the analyze options)
  profiles
  backend
Options:
  --jsonl       one JSON object per analysed file on stdout (JSON Lines) for CI; logs stay on stderr
  --no-reports  do not write json/csv/html/png files (use with --jsonl)
  --fail-on     exit 2 when a file has findings / does not pass the selected profile
                (a file that could not be measured does not pass)
Exit: 0 success, 1 processing error, 2 policy failure (--fail-on, integrity FAIL).
Detectors are observational, not lossless certification.";

/// `cue album.cue`: one CSV row per track.
fn cue_command(
    sheet_path: &Path,
    out: &Path,
    rules: &vt_audio_check::config::Rules,
    stop: &Arc<AtomicBool>,
) -> Result<()> {
    if std::fs::metadata(sheet_path)?.len() > cue::MAX_BYTES {
        bail!("CUE file is too large");
    }
    let sheet = cue::parse(&std::fs::read(sheet_path)?)?;
    let audio = cue::resolve_audio(sheet_path, &sheet)?;
    let backend = Backend::discover()?;
    let meta = backend.probe(&audio, stop)?;
    let tracks = cue::measure(&backend, &meta, &sheet, rules, stop)?;
    std::fs::create_dir_all(out)?;
    let stem = sheet_path.file_stem().unwrap_or_default().to_string_lossy();
    let path = report::available_path(&out.join(format!("{stem}-tracks.csv")));
    report::cue_csv(&path, &tracks)?;
    println!("{} tracks -> {}", tracks.len(), path.display());
    Ok(())
}

fn main() -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help") {
        println!("{HELP}");
        return Ok(());
    }
    let mut settings = vt_audio_check::storage::load_settings();
    let mut selected = None;
    let mut out = PathBuf::from("audio-reports");
    let mut paths = Vec::new();
    let mut force = false;
    let mut start = 0.;
    let mut end = None;
    let mut width = 3840usize;
    let mut watch_seconds = 60u64;
    // Files analysed concurrently. Default 1 keeps per-file timing lines on stderr in order.
    let mut jobs = 1usize;
    let mut jsonl = false;
    let mut no_reports = false;
    let mut pdf = false;
    let mut check_integrity = false;
    let mut profile = settings.profile.clone();
    let mut fail_on = String::new();
    let mut english = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "--stream" | "--start" | "--end" | "--width" | "--seconds" | "--jobs"
            | "--profile" | "--fail-on" | "--axis" | "--colormap" | "--lang" => {
                let key = &args[i];
                i += 1;
                let value = args.get(i).context("Missing flag value")?;
                match key.as_str() {
                    "--out" => out = value.into(),
                    "--jobs" => {
                        jobs = value.parse()?;
                        if !(1..=16).contains(&jobs) {
                            bail!("--jobs must be 1..16");
                        }
                    }
                    "--stream" => selected = Some(value.parse()?),
                    "--start" => start = value.parse()?,
                    "--end" => end = Some(value.parse()?),
                    "--width" => width = value.parse()?,
                    "--profile" => {
                        if profiles::find(value).is_none() {
                            bail!("Unknown profile {value}; run `profiles` to list them");
                        }
                        profile = value.clone();
                    }
                    "--lang" => {
                        english = match value.as_str() {
                            "vi" => false,
                            "en" => true,
                            other => bail!("--lang must be vi or en, not {other}"),
                        }
                    }
                    "--fail-on" => {
                        if !["findings", "profile"].contains(&value.as_str()) {
                            bail!("--fail-on must be findings or profile");
                        }
                        fail_on = value.clone();
                    }
                    "--axis" => match value.as_str() {
                        "linear" => {
                            (settings.display.logarithmic, settings.display.warp) =
                                (false, FreqWarp::None)
                        }
                        "log" => {
                            (settings.display.logarithmic, settings.display.warp) =
                                (true, FreqWarp::None)
                        }
                        "mel" => settings.display.warp = FreqWarp::Mel,
                        "bark" => settings.display.warp = FreqWarp::Bark,
                        other => bail!("Unknown axis {other}"),
                    },
                    "--colormap" => {
                        settings.display.colormap = match value.as_str() {
                            "classic" => ColorMap::Classic,
                            "inferno" => ColorMap::Inferno,
                            "viridis" => ColorMap::Viridis,
                            "cividis" => ColorMap::Cividis,
                            "gray" | "grey" => ColorMap::Gray,
                            other => bail!("Unknown colormap {other}"),
                        }
                    }
                    _ => watch_seconds = value.parse()?,
                }
            }
            "--no-deep" => settings.auto_deep = false,
            "--experimental" => settings.rules.experimental = true,
            "--force" => force = true,
            "--log" => settings.display.logarithmic = true,
            "--jsonl" => jsonl = true,
            "--no-reports" => no_reports = true,
            "--pdf" => pdf = true,
            "--integrity" => check_integrity = true,
            flag if flag.starts_with('-') => bail!("Unknown option {flag}"),
            path => paths.push(PathBuf::from(path)),
        }
        i += 1;
    }
    settings.sanitize();
    if args[0] == "profiles" {
        for p in profiles::all() {
            println!("{:<10} {}", p.id, p.name_en);
        }
        return Ok(());
    }
    if args[0] == "backend" {
        let b = Backend::discover()?;
        println!(
            "{}\nffmpeg: {}\nffprobe: {}\nsource: {}",
            b.version(&Arc::new(AtomicBool::new(false)))?,
            b.ffmpeg.display(),
            b.ffprobe.display(),
            if b.is_bundled() {
                "bundled (checksum-verified when checksums.json is present)"
            } else {
                "external (not checksum-verified)"
            }
        );
        return Ok(());
    }
    if args[0] == "cue" {
        let sheet = paths.first().context("Missing .cue file")?;
        if paths.len() > 1 {
            bail!("cue takes one .cue file at a time");
        }
        return cue_command(sheet, &out, &settings.rules, &stop);
    }
    if args[0] == "integrity" {
        return integrity_command(&paths, selected, jsonl, &stop, settings.recursive);
    }
    if args[0] == "render" {
        let backend = Backend::discover()?;
        let cancel = stop.clone();
        let meta =
            backend.probe_stream(paths.first().context("Missing file")?, selected, &cancel)?;
        let end = end
            .or(meta.duration)
            .context("Specify --end for unknown duration")?;
        if !(640..=4096).contains(&width) {
            bail!("PNG width must be 640..4096");
        }
        settings.display.width = width - 180;
        settings.display.height = 512;
        let preview = detail::render_cached(
            &meta,
            start,
            end,
            settings.display.clone(),
            &settings,
            &cancel,
        )?;
        let mut report = vt_audio_check::model::Report::new(
            meta,
            settings.display.fft_size,
            backend.version(&cancel)?,
        );
        report.preview_complete = true;
        report.preview_seconds = preview.seconds;
        let target = report::available_path(&out);
        report::png(&target, &report, &preview, english)?;
        println!("{}", target.display());
        return Ok(());
    }
    if args[0] != "analyze" && args[0] != "watch" {
        bail!("Unknown command");
    }
    if paths.is_empty() {
        bail!("Missing source file/folder");
    }
    if !no_reports {
        std::fs::create_dir_all(&out)?;
    }
    if let Some(warning) = Backend::discover()?.external_warning(true) {
        eprintln!("warning: {warning}");
    }
    let output = Output {
        dir: (!no_reports).then_some(out.as_path()),
        jsonl,
        pdf,
        integrity: check_integrity,
        profile: &profile,
        english,
        fail_on: &fail_on,
    };
    let watch = args[0] == "watch";
    let mut seen: HashMap<PathBuf, Stamp> = HashMap::new();
    let mut pending = HashMap::new();
    let started = Instant::now();
    let failures = AtomicUsize::new(0);
    let policy = AtomicUsize::new(0);
    loop {
        let candidates: Vec<(PathBuf, Stamp)> = paths
            .iter()
            .flat_map(|p| scan(p, settings.recursive, usize::MAX))
            .collect();
        let stamps: HashMap<_, _> = candidates.iter().cloned().collect();
        let ready = ready_files(&candidates, &seen, &mut pending, watch);
        for path in &ready {
            seen.insert(path.clone(), stamps[path]);
        }
        // A small pool of workers pulling from one queue; each runs a full worker pipeline.
        let queue = Mutex::new(VecDeque::from(ready));
        std::thread::scope(|scope| {
            for _ in 0..jobs.min(queue.lock().map(|q| q.len()).unwrap_or(0)).max(1) {
                scope.spawn(|| {
                    loop {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let Some(path) = queue.lock().ok().and_then(|mut q| q.pop_front()) else {
                            break;
                        };
                        match analyze(
                            &path,
                            &output,
                            settings.clone(),
                            selected,
                            force,
                            stop.clone(),
                        ) {
                            Ok(true) => {}
                            Ok(false) => {
                                policy.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(error) => {
                                eprintln!("{}: {error:#}", path.display());
                                failures.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                });
            }
        });
        if stop.load(Ordering::Relaxed)
            || !watch
            || started.elapsed() >= Duration::from_secs(watch_seconds)
        {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    let failures = failures.into_inner();
    if failures > 0 {
        bail!("{failures} file(s) did not complete");
    }
    let policy = policy.into_inner();
    if policy > 0 {
        eprintln!("{policy} file(s) failed the --fail-on policy");
        std::process::exit(2);
    }
    Ok(())
}

/// What to produce for each analysed file.
struct Output<'a> {
    dir: Option<&'a Path>,
    jsonl: bool,
    pdf: bool,
    integrity: bool,
    profile: &'a str,
    english: bool,
    fail_on: &'a str,
}

fn integrity_command(
    paths: &[PathBuf],
    selected: Option<u32>,
    jsonl: bool,
    stop: &Arc<AtomicBool>,
    recursive: bool,
) -> Result<()> {
    if paths.is_empty() {
        bail!("Missing source file/folder");
    }
    let backend = Backend::discover()?;
    let mut failed = 0;
    let mut unreadable = 0;
    for path in paths.iter().flat_map(|p| scan(p, recursive, usize::MAX)) {
        let checked = backend
            .probe_stream(&path.0, selected, stop)
            .and_then(|meta| integrity::check(&backend, &meta, stop));
        if stop.load(Ordering::Relaxed) {
            bail!("Stopped");
        }
        // One bad file must not hide the results of the others.
        let result = match checked {
            Ok(result) => result,
            Err(error) => {
                eprintln!("{}: {error:#}", path.0.display());
                unreadable += 1;
                continue;
            }
        };
        if result.status == IntegrityStatus::Fail {
            failed += 1;
        }
        if jsonl {
            println!(
                "{}",
                serde_json::json!({"file": path.0, "integrity": result})
            );
        } else {
            println!(
                "{:?}\t{}\t{}\t{}",
                result.status,
                path.0.display(),
                result.method,
                result.detail
            );
        }
    }
    if unreadable > 0 {
        bail!("{unreadable} file(s) could not be checked");
    }
    if failed > 0 {
        std::process::exit(2);
    }
    Ok(())
}

/// Analyses one file. `Ok(true)`: policy satisfied; `Ok(false)`: `--fail-on` violated.
fn analyze(
    path: &Path,
    output: &Output,
    settings: Settings,
    selected: Option<u32>,
    force: bool,
    cancel: Arc<AtomicBool>,
) -> Result<bool> {
    let (tx, rx) = crossbeam_channel::bounded(8);
    let path = path.to_path_buf();
    let source = path.clone();
    let worker_cancel = cancel.clone();
    let handle = std::thread::spawn(move || {
        worker::run_config(source, settings, selected, force, worker_cancel, tx)
    });
    let start = Instant::now();
    let mut first = false;
    let mut preview = None;
    let mut report = None;
    let mut error = None;
    while let Ok(event) = rx.recv() {
        match event {
            Event::Metadata(_) => eprintln!("metadata_ms={}", start.elapsed().as_millis()),
            Event::Preview(p) => {
                if !first {
                    eprintln!("first_spectrum_ms={}", start.elapsed().as_millis());
                    first = true;
                }
                if p.complete {
                    eprintln!("spectrum_complete_ms={}", start.elapsed().as_millis());
                }
                preview = Some(p);
            }
            Event::Report(r) => report = Some(r),
            Event::Error(e) => error = Some(e),
            Event::Done => break,
            _ => {}
        }
    }
    handle
        .join()
        .map_err(|_| anyhow::anyhow!("Worker panicked"))?;
    eprintln!("total_ms={}", start.elapsed().as_millis());
    let mut report: Box<Report> =
        report.context(error.clone().unwrap_or_else(|| "No report".into()))?;
    if output.integrity && error.is_none() {
        let backend = Backend::discover()?;
        let meta = report.metadata.clone();
        report.integrity = Some(integrity::check(&backend, &meta, &cancel)?);
    }
    let mut policy_ok = true;
    if error.is_none() {
        match output.fail_on {
            "findings" => policy_ok = assess(&report).severity == Severity::Clean,
            "profile" => {
                let profile = profiles::find(output.profile).context("Unknown profile")?;
                // A gate only opens on a measured pass: "not measured" is not "fine".
                policy_ok = report
                    .deep
                    .as_ref()
                    .is_some_and(|d| profiles::evaluate(profile, d).pass == Some(true));
            }
            _ => {}
        }
        if report
            .integrity
            .as_ref()
            .is_some_and(|i| i.status == IntegrityStatus::Fail)
        {
            policy_ok = false;
        }
    }
    if output.jsonl {
        // One write per record so parallel jobs never interleave lines.
        let line = format!("{}\n", report::jsonl_record(&report, output.profile));
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(line.as_bytes())?;
        stdout.flush()?;
    }
    if let Some(dir) = output.dir {
        // Parallel jobs can produce the same output name (same stem in different folders):
        // pick the free names and create the files one job at a time.
        static EXPORT: Mutex<()> = Mutex::new(());
        let _export = EXPORT.lock().unwrap_or_else(|e| e.into_inner());
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        for kind in ["json", "csv", "html"] {
            let target = report::available_path(&dir.join(format!("{stem}.{kind}")));
            match kind {
                "json" => report::json_with(&target, &[&report], output.profile)?,
                "csv" => report::csv_with(&target, &[&report], output.profile)?,
                _ => {
                    let image = preview
                        .as_ref()
                        .and_then(|p| report::png_bytes(&report, p, output.english).ok());
                    report::html_with(
                        &target,
                        &[&report],
                        &report::HtmlOptions {
                            images: &[image],
                            profile: output.profile,
                            english: output.english,
                        },
                    )?
                }
            }
        }
        if let Some(preview) = &preview {
            report::png(
                &report::available_path(&dir.join(format!("{stem}.png"))),
                &report,
                preview,
                output.english,
            )?;
        }
        if output.pdf {
            let target = report::available_path(&dir.join(format!("{stem}.pdf")));
            report::pdf(
                &target,
                &[&report],
                &[preview.as_ref().map(|p| p.as_ref().clone())],
                output.profile,
                output.english,
            )?;
        }
    }
    if let Some(error) = error {
        bail!("{error}");
    }
    Ok(policy_ok)
}
