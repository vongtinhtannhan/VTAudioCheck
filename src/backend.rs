use crate::model::{Metadata, StreamInfo};
use anyhow::{Context, Result, bail};
use crossbeam_channel::{RecvTimeoutError, bounded};
use serde_json::Value;
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

pub type Cancel = Arc<AtomicBool>;

#[derive(Clone, Debug)]
pub struct Backend {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

pub fn command(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd.stdin(Stdio::null());
    cmd
}

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A backend binary that hashed to `sha256` while it had this size and modification time.
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct VerifiedRecord {
    path: PathBuf,
    len: u64,
    modified_unix_ns: u128,
    sha256: String,
}
impl VerifiedRecord {
    fn new(path: &Path, info: &std::fs::Metadata, sha256: &str) -> Option<Self> {
        let modified_unix_ns = info
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some(Self {
            path: path.to_path_buf(),
            len: info.len(),
            modified_unix_ns,
            sha256: sha256.to_ascii_lowercase(),
        })
    }
}
fn verified_path() -> PathBuf {
    crate::storage::data_dir().join("backend-verified.json")
}
fn verified_records() -> Vec<VerifiedRecord> {
    std::fs::read(verified_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}
/// Best effort: if this cannot be written the binaries are simply hashed again next start.
fn remember_verified(record: VerifiedRecord) {
    let mut records = verified_records();
    records.retain(|r| r.path != record.path);
    records.push(record);
    let path = verified_path();
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    if let Some(dir) = path.parent()
        && std::fs::create_dir_all(dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec(&records)
        && std::fs::write(&temp, bytes).is_ok()
        && std::fs::rename(&temp, &path).is_err()
    {
        let _ = std::fs::remove_file(&temp);
    }
}

fn locate(name: &str) -> Result<PathBuf> {
    let executable = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("VT_AUDIO_BACKEND_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.join("tools"));
        dirs.push(parent.to_path_buf());
    }
    // Development/test builds run from the project root (`cargo test`). Release builds never
    // search the working directory: launching the app from an untrusted folder must not pick
    // up an unverified `tools\ffmpeg.exe` placed there.
    #[cfg(debug_assertions)]
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("tools"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for dir in dirs {
        let candidate = dir.join(&executable);
        if candidate.is_file() {
            return Ok(std::fs::canonicalize(&candidate).unwrap_or(candidate));
        }
    }
    bail!(
        "Không tìm thấy {executable}. Đặt ffmpeg.exe và ffprobe.exe trong thư mục tools cạnh ứng dụng, hoặc cấu hình VT_AUDIO_BACKEND_DIR."
    )
}

fn capture(mut cmd: Command, cancel: &Cancel) -> Result<Vec<u8>> {
    let mut child = ChildGuard(
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Không chạy được backend")?,
    );
    let stdout = child.0.stdout.take().unwrap();
    let stderr = child.0.stderr.take().unwrap();
    let out = thread::spawn(move || {
        let mut stdout = stdout;
        let mut bytes = Vec::new();
        (&mut stdout)
            .take(CAPTURE_LIMIT as u64)
            .read_to_end(&mut bytes)?;
        // Keep draining past the limit so the child never blocks on a full pipe (which used
        // to surface as a misleading 30 s timeout); oversized output is rejected below.
        let overflow = std::io::copy(&mut stdout, &mut std::io::sink())?;
        Ok::<_, std::io::Error>((bytes, overflow > 0))
    });
    let err = thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr
            .take(64 * 1024)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let start = Instant::now();
    let status = loop {
        if cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(30) {
            let _ = child.0.kill();
            let _ = child.0.wait();
            let _ = out.join();
            let _ = err.join();
            bail!("Đã dừng hoặc hết thời gian đọc thông tin (30 giây)");
        }
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        thread::sleep(Duration::from_millis(30));
    };
    let (output, overflow) = out
        .join()
        .map_err(|_| anyhow::anyhow!("Lỗi luồng đọc metadata"))??;
    let errors = err
        .join()
        .map_err(|_| anyhow::anyhow!("Lỗi luồng đọc log"))??;
    if !status.success() {
        bail!("Backend: {}", String::from_utf8_lossy(&errors));
    }
    if overflow {
        bail!(
            "Thông tin metadata vượt {} MB (quá nhiều stream/tag); không đọc được an toàn",
            CAPTURE_LIMIT / (1024 * 1024)
        );
    }
    Ok(output)
}
/// Maximum ffprobe/ffmpeg text output kept in memory.
const CAPTURE_LIMIT: usize = 8 * 1024 * 1024;

impl Backend {
    pub fn discover() -> Result<Self> {
        let backend = Self {
            ffmpeg: locate("ffmpeg")?,
            ffprobe: locate("ffprobe")?,
        };
        backend.verify_bundled()?;
        Ok(backend)
    }
    /// Whether both binaries are the ones shipped in `tools\` next to the executable — the
    /// only ones checked against `checksums.json`. Anything else (`VT_AUDIO_BACKEND_DIR`,
    /// `PATH`) runs unverified and its version may differ from what the measurements were
    /// validated with, so the UI and CLI warn about it.
    pub fn is_bundled(&self) -> bool {
        let Some(root) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
        else {
            return false;
        };
        [("ffmpeg", &self.ffmpeg), ("ffprobe", &self.ffprobe)]
            .iter()
            .all(|(name, binary)| {
                let bundled = root
                    .join("tools")
                    .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
                std::fs::canonicalize(bundled).ok().as_ref() == Some(*binary)
            })
    }
    /// One-line warning for an unbundled backend, `None` for the bundled one.
    pub fn external_warning(&self, en: bool) -> Option<String> {
        (!self.is_bundled()).then(|| {
            if en {
                format!(
                    "Using an FFmpeg outside the package ({}); it is not checksum-verified and its version may differ.",
                    self.ffmpeg.display()
                )
            } else {
                format!(
                    "Đang dùng FFmpeg ngoài gói cài đặt ({}); không được kiểm checksum và phiên bản có thể khác.",
                    self.ffmpeg.display()
                )
            }
        })
    }
    pub fn verify_bundled(&self) -> Result<()> {
        use sha2::{Digest, Sha256};
        use std::sync::{Mutex, OnceLock};
        type Checked = std::collections::HashMap<PathBuf, (u64, Option<std::time::SystemTime>)>;
        static CHECKED: OnceLock<Mutex<Checked>> = OnceLock::new();
        let exe = std::env::current_exe()?;
        let Some(root) = exe.parent() else {
            return Ok(());
        };
        let manifest = root.join("checksums.json");
        if !manifest.is_file() {
            return Ok(());
        }
        let bytes = std::fs::read(manifest)?;
        // package.ps1 writes this file with PowerShell's `-Encoding utf8`, which adds a BOM that
        // serde_json rejects; accept it rather than failing to find any backend.
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let records: Value = serde_json::from_slice(bytes)?;
        let mut checked = CHECKED
            .get_or_init(|| Mutex::new(Checked::new()))
            .lock()
            .map_err(|_| anyhow::anyhow!("Backend validation lock failed"))?;
        for (name, binary) in [("ffmpeg.exe", &self.ffmpeg), ("ffprobe.exe", &self.ffprobe)] {
            let bundled = root.join("tools").join(name);
            if std::fs::canonicalize(&bundled).ok().as_ref() != Some(binary) {
                continue;
            }
            let info = std::fs::metadata(binary)?;
            let stamp = (info.len(), info.modified().ok());
            if checked.get(binary) == Some(&stamp) {
                continue;
            }
            let expected = records
                .as_array()
                .context("Checksum manifest không hợp lệ")?
                .iter()
                .find(|r| {
                    r["path"]
                        .as_str()
                        .is_some_and(|p| p.replace('\\', "/") == format!("tools/{name}"))
                })
                .and_then(|r| r["sha256"].as_str())
                .context("Checksum manifest thiếu backend")?;
            // Hashing 2 × 222 MB took ~350 ms at every app/CLI start. A binary already verified
            // against this exact manifest entry, with unchanged size and modification time, is
            // trusted without re-hashing (same rule as the in-process cache above; this is an
            // integrity check against damaged/mismatched packages, not tamper-proofing).
            let record = VerifiedRecord::new(binary, &info, expected);
            if record
                .as_ref()
                .is_some_and(|r| verified_records().contains(r))
            {
                checked.insert(binary.clone(), stamp);
                continue;
            }
            let mut input = std::fs::File::open(binary)?;
            let mut digest = Sha256::new();
            let mut buffer = vec![0; 1024 * 1024];
            loop {
                let n = input.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                digest.update(&buffer[..n]);
            }
            if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(expected) {
                bail!(
                    "Checksum {name} khác manifest của gói. Hãy khôi phục backend đúng phiên bản."
                );
            }
            checked.insert(binary.clone(), stamp);
            if let Some(record) = record {
                remember_verified(record);
            }
        }
        Ok(())
    }
    /// First line of `ffmpeg -version`. Cached per binary (path, size, mtime): it used to spawn
    /// a 222 MB process for every analysed file and every zoom/detail render.
    pub fn version(&self, cancel: &Cancel) -> Result<String> {
        use std::sync::{Mutex, OnceLock};
        type Versions = std::collections::HashMap<PathBuf, ((u64, Option<SystemTime>), String)>;
        static VERSIONS: OnceLock<Mutex<Versions>> = OnceLock::new();
        let info = std::fs::metadata(&self.ffmpeg)?;
        let stamp = (info.len(), info.modified().ok());
        let versions = VERSIONS.get_or_init(Default::default);
        if let Ok(cache) = versions.lock()
            && let Some((cached, version)) = cache.get(&self.ffmpeg)
            && *cached == stamp
        {
            return Ok(version.clone());
        }
        let mut cmd = command(&self.ffmpeg);
        cmd.arg("-version");
        let version: String = String::from_utf8_lossy(&capture(cmd, cancel)?)
            .lines()
            .next()
            .unwrap_or("unknown")
            .into();
        if let Ok(mut cache) = versions.lock() {
            cache.insert(self.ffmpeg.clone(), (stamp, version.clone()));
        }
        Ok(version)
    }
    pub fn probe(&self, path: &Path, cancel: &Cancel) -> Result<Metadata> {
        self.probe_stream(path, None, cancel)
    }
    pub fn probe_stream(
        &self,
        path: &Path,
        selected: Option<u32>,
        cancel: &Cancel,
    ) -> Result<Metadata> {
        let canonical = std::fs::canonicalize(path).context("Không mở được file nguồn")?;
        if !canonical.is_file() {
            bail!("Đường dẫn không phải file");
        }
        let mut cmd = command(&self.ffprobe);
        cmd.args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(&canonical);
        let value: Value = serde_json::from_slice(&capture(cmd, cancel)?)?;
        let streams: Vec<_> = value["streams"]
            .as_array()
            .context("Không có stream")?
            .iter()
            .filter(|s| s["codec_type"] == "audio")
            .collect();
        let stream = if let Some(index) = selected {
            streams
                .iter()
                .find(|s| s["index"].as_u64() == Some(index as u64))
                .context("Audio stream đã chọn không còn tồn tại")?
        } else {
            streams.first().context("File không có audio stream")?
        };
        let number = |v: &Value| {
            v.as_f64()
                .or_else(|| v.as_str()?.parse().ok())
                .filter(|v| v.is_finite())
        };
        let rate = number(&stream["sample_rate"]).unwrap_or(0.0) as u32;
        let channels = number(&stream["channels"]).unwrap_or(0.0) as usize;
        if rate == 0 || channels == 0 {
            bail!("Sample rate hoặc số kênh không hợp lệ");
        }
        if channels > 8 {
            bail!("Hỗ trợ tối đa 8 kênh trong phiên bản này; file có {channels} kênh");
        }
        let codec = stream["codec_name"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        // Same codec classification as the format labels (includes TTA/TAK/TrueHD/MLP,
        // excludes companded pcm_alaw/pcm_mulaw).
        let bit_depth = if crate::assessment::reports_bit_depth(&codec) {
            number(&stream["bits_per_raw_sample"])
                .filter(|n| *n > 0.0)
                .or_else(|| number(&stream["bits_per_sample"]).filter(|n| *n > 0.0))
                .map(|n| n as u32)
        } else {
            None
        };
        let has_cover = value["streams"].as_array().is_some_and(|all| {
            all.iter().any(|s| {
                s["codec_type"] == "video" && s["disposition"]["attached_pic"].as_i64() == Some(1)
            })
        });
        let mut tags = crate::tags::parse(&value["format"]["tags"], &stream["tags"]);
        tags.has_cover = has_cover;
        Ok(Metadata {
            tags,
            start_time: number(&stream["start_time"]).filter(|v| *v > 0.),
            initial_padding: stream["initial_padding"].as_u64().filter(|v| *v > 0),
            bytes: std::fs::metadata(&canonical)?.len(),
            modified_unix_ms: std::fs::metadata(&canonical)?
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64),
            path: canonical,
            codec,
            container: value["format"]["format_name"]
                .as_str()
                .unwrap_or("unknown")
                .into(),
            duration: number(&stream["duration"])
                .or_else(|| number(&value["format"]["duration"]))
                .filter(|n| *n > 0.0),
            sample_rate: rate,
            channels,
            bit_depth,
            bit_rate: number(&stream["bit_rate"])
                .filter(|n| *n > 0.0)
                .map(|n| n as u64),
            stream_index: number(&stream["index"]).unwrap_or(0.0) as u32,
            audio_streams: streams.len(),
            channel_layout: stream["channel_layout"]
                .as_str()
                .unwrap_or("unknown")
                .into(),
            streams: streams
                .iter()
                .map(|s| StreamInfo {
                    index: s["index"].as_u64().unwrap_or(0) as u32,
                    codec: s["codec_name"].as_str().unwrap_or("unknown").into(),
                    channels: s["channels"].as_u64().unwrap_or(0) as usize,
                    title: s["tags"]["title"]
                        .as_str()
                        .or_else(|| s["tags"]["language"].as_str())
                        .unwrap_or("")
                        .into(),
                })
                .collect(),
        })
    }

    /// PCM is streamed in bounded chunks. The owner polls cancellation even if a decoder stops outputting.
    pub fn pcm(
        &self,
        meta: &Metadata,
        deep: bool,
        cancel: &Cancel,
        consume: impl FnMut(&[f32]) -> Result<()>,
    ) -> Result<String> {
        self.pcm_region(meta, deep, None, cancel, consume)
    }
    pub fn pcm_region(
        &self,
        meta: &Metadata,
        deep: bool,
        region: Option<(f64, f64)>,
        cancel: &Cancel,
        consume: impl FnMut(&[f32]) -> Result<()>,
    ) -> Result<String> {
        let options = DecodeOptions {
            deep,
            region,
            ..Default::default()
        };
        Ok(self.pcm_decode(meta, &options, cancel, consume)?.log)
    }
    /// General decode: optional region, optional EBU R128 pass, optional mono resample and extra
    /// FFmpeg input arguments (used by the integrity check).
    pub fn pcm_decode(
        &self,
        meta: &Metadata,
        options: &DecodeOptions,
        cancel: &Cancel,
        mut consume: impl FnMut(&[f32]) -> Result<()>,
    ) -> Result<PcmOutput> {
        let (deep, region) = (options.deep, options.region);
        if let Some((start, duration)) = region
            && (!start.is_finite() || !duration.is_finite() || start < 0. || duration <= 0.)
        {
            bail!("Vùng thời gian không hợp lệ");
        }
        let mut cmd = command(&self.ffmpeg);
        cmd.args([
            "-hide_banner",
            "-nostdin",
            "-v",
            if deep { "info" } else { "warning" },
            "-protocol_whitelist",
            "file,pipe",
            "-threads",
            "2",
        ]);
        if let Some((start, _)) = region {
            cmd.args(["-ss", &format!("{start:.9}")]);
        }
        cmd.args(&options.input_args);
        cmd.arg("-i").arg(&meta.path).args([
            "-map",
            &format!("0:{}", meta.stream_index),
            "-vn",
            "-sn",
            "-dn",
        ]);
        if let Some((_, duration)) = region {
            cmd.args(["-t", &format!("{duration:.9}")]);
        }
        if deep {
            // `framelog=info` (not `verbose`) so the per-frame lines reach stderr at `-v info`.
            cmd.args(["-af", "ebur128=peak=true:framelog=info"]);
        }
        if let Some(rate) = options.mono_rate {
            cmd.args(["-ac", "1", "-ar", &rate.to_string()]);
        }
        cmd.args([
            "-threads",
            "2",
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
            "pipe:1",
        ]);
        let mut child = ChildGuard(
            cmd.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .context("Không chạy được FFmpeg; kiểm tra backend và quyền thực thi")?,
        );
        let mut stdout = child.0.stdout.take().unwrap();
        let stderr = child.0.stderr.take().unwrap();
        let (tx, rx) = bounded::<std::io::Result<Vec<u8>>>(4);
        // Consumed chunk buffers travel back to the reader for reuse: no allocation and no
        // zeroing of a fresh 64 KiB vector per pipe read (Windows pipes return ~14 KiB/read).
        let (free_tx, free_rx) = bounded::<Vec<u8>>(8);
        let stop_reader = Arc::new(AtomicBool::new(false));
        let stop = stop_reader.clone();
        let reader = thread::spawn(move || {
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                let result = match stdout.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut bytes = free_rx.try_recv().unwrap_or_default();
                        bytes.clear();
                        bytes.extend_from_slice(&chunk[..n]);
                        Ok(bytes)
                    }
                    Err(e) => Err(e),
                };
                let last = result.is_err();
                let mut pending = result;
                loop {
                    match tx.send_timeout(pending, Duration::from_millis(100)) {
                        Ok(()) => break,
                        Err(crossbeam_channel::SendTimeoutError::Timeout(value))
                            if !stop.load(Ordering::Relaxed) =>
                        {
                            pending = value
                        }
                        _ => return,
                    }
                }
                if last {
                    break;
                }
            }
        });
        let log_reader = thread::spawn(move || {
            let mut tail = VecDeque::<String>::new();
            let mut frames = Vec::<crate::loudness::Frame>::new();
            let mut bytes = 0;
            // Split on bytes, not `lines()`: FFmpeg copies tags into the log unchanged, and
            // one in a legacy code page is not UTF-8. Stopping there lost the loudness lines.
            for line in BufReader::new(stderr)
                .split(b'\n')
                .map_while(std::io::Result::ok)
            {
                let line = line.strip_suffix(b"\r").unwrap_or(&line);
                let line = String::from_utf8_lossy(line).into_owned();
                // Per-frame loudness lines are collected apart: ten per second would push the
                // final EBU summary out of the bounded tail on long files.
                if deep && crate::loudness::is_frame_line(&line) {
                    frames.extend(crate::loudness::parse_frame(&line));
                    continue;
                }
                // Keep bounded diagnostics, including the final EBU summary.
                bytes += line.len();
                tail.push_back(line);
                while bytes > 64 * 1024 {
                    if let Some(line) = tail.pop_front() {
                        bytes -= line.len();
                    } else {
                        break;
                    }
                }
            }
            (tail.into_iter().collect::<Vec<_>>().join("\n"), frames)
        });
        let result = (|| -> Result<()> {
            let frame_bytes = 4 * if options.mono_rate.is_some() {
                1
            } else {
                meta.channels
            };
            // Bytes of an incomplete frame carried over to the next chunk.
            let mut pending = Vec::<u8>::new();
            let mut samples = Vec::<f32>::new();
            let mut last_data = Instant::now();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    bail!("Đã dừng");
                }
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(bytes) => {
                        last_data = Instant::now();
                        let bytes = bytes?;
                        // Common case: nothing carried over, decode straight from the chunk.
                        let source: &[u8] = if pending.is_empty() {
                            &bytes
                        } else {
                            pending.extend_from_slice(&bytes);
                            &pending
                        };
                        let usable = source.len() / frame_bytes * frame_bytes;
                        samples.clear();
                        samples.extend(
                            source[..usable]
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|v| f32::from_le_bytes(*v)),
                        );
                        let rest = source[usable..].to_vec();
                        if samples.iter().any(|s| !s.is_finite()) {
                            bail!("PCM chứa NaN hoặc Infinity; không thể đo tin cậy");
                        }
                        consume(&samples)?;
                        pending.clear();
                        pending.extend_from_slice(&rest);
                        let _ = free_tx.try_send(bytes);
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout)
                        if last_data.elapsed() > Duration::from_secs(30) =>
                    {
                        bail!("FFmpeg không xuất dữ liệu trong 30 giây")
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
            if !pending.is_empty() {
                bail!("PCM kết thúc giữa một mẫu hoặc một frame");
            }
            let deadline = Instant::now();
            loop {
                if let Some(status) = child.0.try_wait()? {
                    if !status.success() {
                        bail!("FFmpeg kết thúc với mã lỗi {status}");
                    }
                    break;
                }
                if cancel.load(Ordering::Relaxed) || deadline.elapsed() > Duration::from_secs(5) {
                    bail!("Backend không kết thúc đúng hạn");
                }
                thread::sleep(Duration::from_millis(30));
            }
            Ok(())
        })();
        stop_reader.store(true, Ordering::Relaxed);
        if result.is_err() {
            let _ = child.0.kill();
            let _ = child.0.wait();
        }
        drop(rx);
        let _ = reader.join();
        let (log, loudness) = log_reader.join().unwrap_or_default();
        result.with_context(|| {
            log.chars()
                .rev()
                .take(1500)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
                .to_string()
        })?;
        Ok(PcmOutput { log, loudness })
    }
}

/// Options of [`Backend::pcm_decode`].
#[derive(Clone, Debug, Default)]
pub struct DecodeOptions {
    /// Run the EBU R128 filter and collect its summary and per-frame log.
    pub deep: bool,
    /// `(start, duration)` in seconds.
    pub region: Option<(f64, f64)>,
    /// Down-mix to mono at this sample rate.
    pub mono_rate: Option<u32>,
    /// Extra FFmpeg arguments placed before `-i`.
    pub input_args: Vec<String>,
}

pub struct PcmOutput {
    pub log: String,
    /// Per-frame loudness (only when `deep`).
    pub loudness: Vec<crate::loudness::Frame>,
}
