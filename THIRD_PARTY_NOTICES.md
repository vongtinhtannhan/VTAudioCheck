# Third-party components

## Rust application

The application source is MIT licensed. The exact Rust dependency graph is recorded in Cargo.lock. Each dependency retains its own license; inventory and include applicable notices before public distribution. This document is a development inventory, not a completed release license bundle.

Primary components:

- egui/eframe — https://github.com/emilk/egui
- RustFFT — https://github.com/ejmahler/RustFFT
- rfd — https://github.com/PolyMeilex/rfd
- image — https://github.com/image-rs/image
- fontdue — https://github.com/mooman219/fontdue
- serde / serde_json — https://serde.rs/
- crossbeam-channel — https://github.com/crossbeam-rs/crossbeam
- walkdir — https://github.com/BurntSushi/walkdir
- arboard (system clipboard, through egui) — https://github.com/1Password/arboard
- webbrowser (opening links, through egui) — https://github.com/amodm/webbrowser-rs
- ureq with rustls (optional update check) — https://github.com/algesten/ureq

## FFmpeg and FFprobe

`tools\ffmpeg.exe` and `tools\ffprobe.exe` are a minimal, audio-only, static build of FFmpeg made from source by `scripts/build-ffmpeg-audio.sh` (run in MSYS2 MINGW64, gcc 16.2). They are separate programs started as child processes, not application source or Rust dependencies.

- Source: FFmpeg release tag `n9.0.1` — https://git.ffmpeg.org/ffmpeg.git (commit `bf1b838f2ab88b4f8fd83443325c782ea0e0f7fa`). The binaries identify themselves as `ffmpeg version n9.0.1`.
- Configuration: the exact `./configure` command is in `scripts/build-ffmpeg-audio.sh` (runtime variant, without `--with-test-encoders`): `--disable-everything --disable-autodetect`, then only the audio demuxers, decoders and parsers the app accepts, the filters `aformat aresample anull atrim ebur128`, the `pcm_f32le` encoder/muxer and the `file`/`pipe` protocols. No external libraries, nothing `--enable-gpl` or `--enable-nonfree`.
- License: **LGPL version 2.1 or later** (FFmpeg reports `License: LGPL version 2.1 or later` for this configuration). The license text ships as `tools\LICENSE-FFmpeg.txt`.
- Corresponding source: the tag above plus `scripts/build-ffmpeg-audio.sh` reproduce the binaries. When distributing them, make that source available as the LGPL requires (for example, link to the FFmpeg tag and include the build script, which is part of the source archive made by package.ps1).
- FFmpeg project and legal guidance: https://ffmpeg.org/ and https://ffmpeg.org/legal.html

### Test-only FFmpeg build (not distributed)

`tools\test-backend\` holds the same FFmpeg release built with `--with-test-encoders`. It additionally links libmp3lame (LGPL), libvorbis and libogg (BSD), libopus (BSD) and libmpg123 (LGPL) statically so `cargo test` can create fixtures. build.ps1 uses it for tests only; package.ps1 does not copy it and it must not be shipped.

### Previous backend

Until 16 November 2026, `tools` held `ffmpeg version 9.0.1-full_build-www.gyan.dev` (GPLv3 configuration with many external libraries, 222 MB per binary), copied from a local WinGet installation. It was kept in `tools\backup-full-9.0.1-gyan\` (not distributed). On test files (FLAC, 24-bit FLAC, MP3, AAC) the minimal build produced identical measurements (64/64 values) and byte-identical spectrogram images.

## Fonts

The application reads Segoe UI from the installed Windows system to display Vietnamese and annotate exported images. No Microsoft font file is included in this repository/package. On systems without that font, the UI falls back to egui's fonts; annotated PNG export requires an available supported system font.
