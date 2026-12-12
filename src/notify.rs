//! Desktop notification when a batch finishes (Windows balloon/toast via the .NET `NotifyIcon`,
//! driven through PowerShell). The text travels in environment variables, never in the script,
//! so file names cannot inject commands. Best effort: failures are ignored.

#[cfg(windows)]
pub fn toast(title: &str, body: &str) {
    use std::os::windows::process::CommandExt;
    const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;\
        $n = New-Object System.Windows.Forms.NotifyIcon;\
        $n.Icon = [System.Drawing.SystemIcons]::Information;\
        $n.Visible = $true;\
        $n.ShowBalloonTip(8000, $env:VT_NOTIFY_TITLE, $env:VT_NOTIFY_TEXT, [System.Windows.Forms.ToolTipIcon]::Info);\
        Start-Sleep -Seconds 9;\
        $n.Dispose()";
    let _ = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            SCRIPT,
        ])
        .env("VT_NOTIFY_TITLE", title)
        .env("VT_NOTIFY_TEXT", body)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(not(windows))]
pub fn toast(_title: &str, _body: &str) {}
