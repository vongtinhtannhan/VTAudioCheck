//! Windows shell integration: the Explorer right-click entry ("Kiểm tra bằng VT Audio Check")
//! and a single running window that receives files opened from Explorer.
//!
//! The menu entries live under `HKCU\Software\Classes` (no administrator rights, removable by
//! the same code). Several files selected in Explorer launch several processes; the second and
//! later ones hand their paths to the first over a loopback socket and exit.
use anyhow::{Result, bail};
use std::{
    io::{BufRead, BufReader, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, channel},
    },
    time::Duration,
};

const MENU_KEY: &str = "VTAudioCheck";
const PORT: u16 = 47831;
const HELLO: &str = "VTAC1";
const READY: &str = "VTAC-OK";

pub fn menu_label(en: bool) -> &'static str {
    if en {
        "Check with VT Audio Check"
    } else {
        "Kiểm tra bằng VT Audio Check"
    }
}

/// Registry keys (without the `HKCU\` prefix) that carry the menu entry.
pub fn menu_keys() -> Vec<String> {
    let mut keys: Vec<String> = crate::assessment::AUDIO_EXTENSIONS
        .iter()
        .map(|ext| format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\{MENU_KEY}"))
        .collect();
    keys.push(format!(r"Software\Classes\Directory\shell\{MENU_KEY}"));
    keys
}

/// A path as people write it: without the `\\?\` prefix that `canonicalize` adds, which
/// Explorer does not accept.
pub fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
    }
}

/// Opens Explorer on the file's folder with the file selected.
#[cfg(windows)]
pub fn reveal(path: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    // Explorer parses its own command line: the path is quoted inside the /select argument
    // (a Windows file name cannot contain a quote).
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", display_path(path)))
        .spawn()?;
    Ok(())
}
#[cfg(not(windows))]
pub fn reveal(_path: &Path) -> Result<()> {
    bail!("Chỉ hỗ trợ trên Windows")
}

/// The `command` value: executable and the clicked file.
pub fn command_line(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

#[cfg(windows)]
fn reg(args: &[&str]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("reg.exe")
        .args(args)
        .creation_flags(0x08000000)
        .output()?;
    if !output.status.success() {
        bail!(
            "reg.exe: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(windows)]
pub fn is_registered() -> bool {
    reg(&[
        "query",
        &format!(r"HKCU\Software\Classes\Directory\shell\{MENU_KEY}"),
    ])
    .is_ok()
}
#[cfg(not(windows))]
pub fn is_registered() -> bool {
    false
}

#[cfg(windows)]
pub fn register(exe: &Path, en: bool) -> Result<()> {
    let command = command_line(exe);
    let icon = format!("\"{}\",0", exe.display());
    for key in menu_keys() {
        let full = format!(r"HKCU\{key}");
        reg(&["add", &full, "/ve", "/d", menu_label(en), "/f"])?;
        reg(&["add", &full, "/v", "Icon", "/d", &icon, "/f"])?;
        reg(&[
            "add",
            &format!(r"{full}\command"),
            "/ve",
            "/d",
            &command,
            "/f",
        ])?;
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn register(_exe: &Path, _en: bool) -> Result<()> {
    bail!("Chỉ hỗ trợ trên Windows")
}

#[cfg(windows)]
pub fn unregister() -> Result<()> {
    for key in menu_keys() {
        // Missing keys are fine: the goal is that none remain.
        let _ = reg(&["delete", &format!(r"HKCU\{key}"), "/f"]);
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn unregister() -> Result<()> {
    Ok(())
}

// ---- single instance -----------------------------------------------------------------------

/// Called by the listener thread whenever paths arrive, e.g. to wake the UI.
pub type Waker = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

pub enum Instance {
    /// This process is the window; `paths` arrive here from later launches.
    Primary {
        rx: Receiver<Vec<PathBuf>>,
        waker: Waker,
    },
    /// The paths were handed to a running window; exit.
    Forwarded,
}

fn serve(listener: TcpListener, tx: std::sync::mpsc::Sender<Vec<PathBuf>>, waker: Waker) {
    for stream in listener.incoming().flatten() {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut writer = match stream.try_clone() {
            Ok(w) => w,
            Err(_) => continue,
        };
        let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
        if lines.next().as_deref() != Some(HELLO) {
            continue;
        }
        let _ = writeln!(writer, "{READY}");
        // Only existing files and folders are accepted; the line count is bounded.
        let paths: Vec<PathBuf> = lines
            .take(2000)
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect();
        if !paths.is_empty()
            && tx.send(paths).is_ok()
            && let Ok(waker) = waker.lock()
            && let Some(wake) = waker.as_ref()
        {
            wake();
        }
    }
}

/// Becomes the primary instance, or forwards `paths` to an existing one. With no paths a second
/// window is always allowed.
pub fn acquire(paths: &[PathBuf]) -> Instance {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    let waker: Waker = Arc::new(Mutex::new(None));
    let (tx, rx) = channel();
    match TcpListener::bind(address) {
        Ok(listener) => {
            let waker = waker.clone();
            std::thread::spawn({
                let waker = waker.clone();
                move || serve(listener, tx, waker)
            });
            Instance::Primary { rx, waker }
        }
        Err(_) if !paths.is_empty() => {
            if forward(address, paths).is_ok() {
                Instance::Forwarded
            } else {
                // Port taken by something else: just run standalone.
                Instance::Primary { rx, waker }
            }
        }
        Err(_) => Instance::Primary { rx, waker },
    }
}

fn forward(address: SocketAddr, paths: &[PathBuf]) -> Result<()> {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500))?;
    stream.set_read_timeout(Some(Duration::from_millis(800)))?;
    writeln!(stream, "{HELLO}")?;
    let mut reply = String::new();
    BufReader::new(stream.try_clone()?).read_line(&mut reply)?;
    if reply.trim() != READY {
        bail!("Không phải VT Audio Check");
    }
    for path in paths {
        if let Some(text) = path.to_str() {
            writeln!(stream, "{text}")?;
        }
    }
    stream.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verbatim_prefixes_are_removed_for_explorer() {
        assert_eq!(
            display_path(Path::new(r"\\?\D:\Nhạc, hay\bài 1.flac")),
            r"D:\Nhạc, hay\bài 1.flac"
        );
        assert_eq!(
            display_path(Path::new(r"\\?\UNC\nas\music\a.flac")),
            r"\\nas\music\a.flac"
        );
        assert_eq!(display_path(Path::new(r"D:\a.flac")), r"D:\a.flac");
    }
    /// The list holds canonicalized paths, so check against what Windows really produces
    /// rather than a hand-written prefix.
    #[cfg(windows)]
    #[test]
    fn a_canonicalized_path_is_shown_the_way_people_write_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bài 1, hay.flac");
        std::fs::write(&file, b"x").unwrap();
        let shown = display_path(&std::fs::canonicalize(&file).unwrap());
        assert_eq!(shown.chars().nth(1), Some(':'), "{shown}");
        assert!(Path::new(&shown).is_file(), "{shown}");
    }
    #[test]
    fn menu_covers_every_extension_and_folders() {
        let keys = menu_keys();
        assert_eq!(keys.len(), crate::assessment::AUDIO_EXTENSIONS.len() + 1);
        assert!(keys.iter().any(|k| k.contains(r"\.flac\shell\")));
        assert!(keys.last().unwrap().contains("Directory"));
        assert_eq!(
            command_line(Path::new(r"C:\App\vt.exe")),
            r#""C:\App\vt.exe" "%1""#
        );
    }
    #[test]
    fn paths_reach_the_listener_and_strangers_are_ignored() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let (tx, rx) = channel();
        let woken = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let waker: Waker = Arc::new(Mutex::new(Some(Box::new({
            let woken = woken.clone();
            move || woken.store(true, std::sync::atomic::Ordering::Relaxed)
        }))));
        std::thread::spawn(move || serve(listener, tx, waker));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.flac");
        std::fs::write(&file, b"x").unwrap();
        // A client that does not speak the protocol is dropped.
        let mut stranger = TcpStream::connect(address).unwrap();
        writeln!(stranger, "GET / HTTP/1.1").unwrap();
        drop(stranger);
        forward(address, &[file.clone(), dir.path().join("missing.flac")]).unwrap();
        let received = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(received, vec![file]);
        // The waker runs right after the paths are queued, on the listener thread.
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !woken.load(std::sync::atomic::Ordering::Relaxed)
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(woken.load(std::sync::atomic::Ordering::Relaxed));
    }
}
