param([switch]$SkipChecks)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$expectedCompiler = (Get-Content -LiteralPath 'toolchain-version.txt' -Raw).Trim()
$actualCompiler = rustc --version
if (-not $actualCompiler.StartsWith($expectedCompiler + ' ')) {throw "Expected $expectedCompiler; found $actualCompiler"}
if (-not $SkipChecks) {
    cargo fmt --check
    if ($LASTEXITCODE -ne 0) { throw 'Formatting failed' }
    cargo clippy --all-targets --locked -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw 'Clippy failed' }
    $savedTestData = $env:VT_AUDIO_DATA_DIR
    $savedBackend = $env:VT_AUDIO_BACKEND_DIR
    try {
        $env:VT_AUDIO_DATA_DIR = Join-Path $PSScriptRoot 'target\test-profile'
        # tools\ holds the minimal runtime FFmpeg (decode only). The tests also need encoders to
        # create their fixtures: use the test build of the same FFmpeg unless one was given.
        $testBackend = Join-Path $PSScriptRoot 'tools\test-backend'
        if (-not $env:VT_AUDIO_BACKEND_DIR) {
            if (Test-Path -LiteralPath (Join-Path $testBackend 'ffmpeg.exe')) { $env:VT_AUDIO_BACKEND_DIR = $testBackend }
            else { throw 'tools\test-backend is missing: build it with scripts/build-ffmpeg-audio.sh --with-test-encoders, or set VT_AUDIO_BACKEND_DIR to an FFmpeg with flac/aac/libmp3lame/libvorbis/libopus encoders' }
        }
        cargo test --locked
        if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
    } finally { $env:VT_AUDIO_DATA_DIR = $savedTestData; $env:VT_AUDIO_BACKEND_DIR = $savedBackend }
}
$savedReleaseFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
try {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --release --bins --target x86_64-pc-windows-msvc --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
} finally { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $savedReleaseFlags }
$binarySource = Join-Path $PSScriptRoot 'target\x86_64-pc-windows-msvc\release\vt-audio-check.exe'
$binaryDestination = Join-Path $PSScriptRoot 'VT Audio Check.exe'
try { Copy-Item -LiteralPath $binarySource -Destination $binaryDestination -Force }
catch { $binaryDestination = Join-Path $PSScriptRoot 'VT Audio Check 0.6.1.exe';Copy-Item -LiteralPath $binarySource -Destination $binaryDestination -Force }
Write-Output "Built: $binaryDestination"
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'target\x86_64-pc-windows-msvc\release\vt-audio-check-cli.exe') -Destination (Join-Path $PSScriptRoot 'vt-audio-check-cli.exe') -Force
