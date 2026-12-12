#!/usr/bin/env bash
# Builds a minimal, audio-only, static FFmpeg + ffprobe for VT Audio Check (Windows x64).
#
# Run it in an
# MSYS2 "MINGW64" shell (https://www.msys2.org), then validate as described at the bottom.
#
# Why: the bundled full build is 222 MB per binary. Every analysis spawns ffprobe and two
# ffmpeg processes, a cold start (first run after boot) took 11–15 s just to load them, and the
# package hashes both binaries on first launch. The app only needs: probing, decoding audio
# from local files, an optional seek/trim, the ebur128 filter and raw f32 output to a pipe.
#
# Usage:
#   scripts/build-ffmpeg-audio.sh [FFMPEG_VERSION] [--with-test-encoders]
#     FFMPEG_VERSION        release tag to build (default below)
#     --with-test-encoders  also build the encoders/muxers `cargo test` uses to create
#                           fixtures (flac, aac, libmp3lame, libvorbis, libopus). Without it
#                           the result is runtime-only and the test suite must be pointed at
#                           a full FFmpeg via VT_AUDIO_BACKEND_DIR.
#
# Prerequisites (MINGW64 shell). pkg-config must be the MINGW64 one so it finds the mingw
# libraries; FFmpeg's configure also needs `cmp` from diffutils:
#   pacman -S --needed git make diffutils mingw-w64-x86_64-nasm mingw-w64-x86_64-pkgconf \
#       mingw-w64-x86_64-gcc
#   # only for --with-test-encoders:
#   pacman -S --needed mingw-w64-x86_64-lame mingw-w64-x86_64-mpg123 mingw-w64-x86_64-libvorbis \
#       mingw-w64-x86_64-opus
#
# FFmpeg's configure cannot build from or into a path containing spaces (the project lives in
# "VT Audio Check"), so sources and objects go to $FFMPEG_WORK (default: ~/vt-ffmpeg-audio in
# the MSYS2 home) and only the finished binaries are copied to target/ffmpeg-audio/bin.
set -euo pipefail

# Same release as the bundled full build (ffmpeg 9.0.1), so ebur128 behaves identically.
VERSION="n9.0.1"
TEST_ENCODERS=0
for arg in "$@"; do
    case "$arg" in
        --with-test-encoders) TEST_ENCODERS=1 ;;
        n*) VERSION="$arg" ;;
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="${FFMPEG_WORK:-$HOME/vt-ffmpeg-audio}"
case "$WORK" in *" "*) echo "FFMPEG_WORK must not contain spaces: $WORK" >&2; exit 2 ;; esac
SRC="$WORK/src-$VERSION"
# Runtime-only and test builds get separate outputs: only the runtime one (no external
# libraries, plain LGPL FFmpeg) is meant for packaging; the test one links libmp3lame/libvorbis/
# libopus just so `cargo test` can create its fixtures.
SUFFIX=""
[ "$TEST_ENCODERS" = 1 ] && SUFFIX="-test"
OUT="$WORK/out$SUFFIX"
# The test build goes straight to tools/test-backend (outside target/, so `cargo clean` keeps
# it); build.ps1 points `cargo test` at it. The runtime build is a release candidate in target/.
if [ "$TEST_ENCODERS" = 1 ]; then DEST="$ROOT/tools/test-backend"; else DEST="$ROOT/target/ffmpeg-audio/bin"; fi
mkdir -p "$WORK" "$OUT" "$DEST"

if [ ! -d "$SRC" ]; then
    git clone --depth 1 --branch "$VERSION" https://git.ffmpeg.org/ffmpeg.git "$SRC"
fi

join() { local IFS=,; echo "$*"; }

# Containers the app accepts (assessment::AUDIO_EXTENSIONS) and what ffprobe reports for them.
DEMUXERS=(wav w64 flac mp3 aac ogg mov matroska aiff ape dsf iff wv tta tak asf caf ac3 eac3
          mpc mpc8 truehd mlp dts amr shorten)
# Codecs those containers carry (assessment::encoding lists the classification).
DECODERS=(flac alac ape wavpack tta tak shorten mlp truehd
          mp1 mp1float mp2 mp2float mp3 mp3float aac aac_fixed aac_latm vorbis opus
          ac3 ac3_fixed eac3 dca wmav1 wmav2 wmapro wmalossless
          amrnb amrwb atrac3 atrac3p mpc7 mpc8
          dsd_lsbf dsd_msbf dsd_lsbf_planar dsd_msbf_planar
          pcm_s8 pcm_u8 pcm_s16le pcm_s16be pcm_s24le pcm_s24be pcm_s32le pcm_s32be
          pcm_f32le pcm_f32be pcm_f64le pcm_f64be pcm_alaw pcm_mulaw pcm_s8_planar
          pcm_s16le_planar pcm_s24le_planar pcm_s32le_planar)
PARSERS=(aac aac_latm ac3 flac mpegaudio opus vorbis mlp dca)
# backend.rs: `-af ebur128=peak=true:framelog=verbose`, sample-format/rate conversion that
# FFmpeg inserts automatically, and the trim used for `-ss/-t` regions.
# (abuffer/abuffersink, the graph endpoints, are always built in and have no switch.)
FILTERS=(aformat aresample anull atrim ebur128)
# Output: `-f f32le -acodec pcm_f32le pipe:1`.
ENCODERS=(pcm_f32le)
# The `-f f32le` output format is the muxer component named `pcm_f32le`.
MUXERS=(pcm_f32le)
PROTOCOLS=(file pipe)
EXTRA=()

if [ "$TEST_ENCODERS" = 1 ]; then
    # tests/pipeline.rs and tests/advanced.rs: flac, mp3, m4a, ogg, opus, mka and wav fixtures.
    ENCODERS+=(flac aac libmp3lame libvorbis libopus pcm_s16le pcm_s24le pcm_s32le)
    MUXERS+=(flac mp3 ipod mp4 ogg opus matroska matroska_audio wav)
    EXTRA+=(--enable-libmp3lame --enable-libvorbis --enable-libopus)
    # MSYS2's static libmp3lame.a calls into libmpg123 (its decoder interface); FFmpeg's lame
    # check does not use pkg-config, so name it (and mpg123's Windows dependency) explicitly.
    EXTRA+=(--extra-libs="$(pkg-config --static --libs libmpg123)")
fi

cd "$SRC"
./configure \
    --prefix="$OUT" \
    --arch=x86_64 --target-os=mingw32 \
    --pkg-config-flags=--static --extra-ldflags=-static \
    --enable-static --disable-shared \
    --disable-autodetect --disable-everything \
    --disable-network --disable-doc --disable-debug --disable-ffplay \
    --disable-avdevice --disable-swscale \
    --enable-ffmpeg --enable-ffprobe \
    --enable-avcodec --enable-avformat --enable-avfilter --enable-swresample \
    --enable-demuxer="$(join "${DEMUXERS[@]}")" \
    --enable-decoder="$(join "${DECODERS[@]}")" \
    --enable-parser="$(join "${PARSERS[@]}")" \
    --enable-filter="$(join "${FILTERS[@]}")" \
    --enable-encoder="$(join "${ENCODERS[@]}")" \
    --enable-muxer="$(join "${MUXERS[@]}")" \
    --enable-protocol="$(join "${PROTOCOLS[@]}")" \
    "${EXTRA[@]}"
# configure silently ignores component names it does not know. Names are component names
# (`shorten` demuxer, `atrac3p` decoder), not the format/codec names `ffmpeg -formats` prints
# (`shn`, `atrac3plus`). Check every requested one really got enabled before building.
missing=()
check() {
    local kind="$1"; shift
    local name
    for name in "$@"; do
        grep -q "^#define CONFIG_${name^^}_${kind} 1$" config_components.h || missing+=("$kind:$name")
    done
}
check DEMUXER "${DEMUXERS[@]}"
check DECODER "${DECODERS[@]}"
check PARSER "${PARSERS[@]}"
check FILTER "${FILTERS[@]}"
check ENCODER "${ENCODERS[@]}"
check MUXER "${MUXERS[@]}"
check PROTOCOL "${PROTOCOLS[@]}"
if [ ${#missing[@]} -gt 0 ]; then
    echo "ERROR: components not enabled (unknown name in FFmpeg $VERSION?): ${missing[*]}" >&2
    exit 1
fi

make -j"$(nproc)"
make install

cp "$OUT/bin/ffmpeg.exe" "$OUT/bin/ffprobe.exe" "$DEST/"
cp "$SRC/COPYING.LGPLv2.1" "$DEST/LICENSE-FFmpeg.txt"
ls -l "$DEST/ffmpeg.exe" "$DEST/ffprobe.exe"
cat <<EOF

Built into $DEST (with LICENSE-FFmpeg.txt = LGPL-2.1, FFmpeg's licence for this
configuration: nothing GPL or nonfree is enabled).

Package only the runtime build (target/ffmpeg-audio/bin). The test build
(tools/test-backend) also links libmp3lame (LGPL), libvorbis and libopus (BSD)
statically and is only for cargo test. To install a new runtime build:
  1. Run the tests with the test build (build.ps1 does this automatically):
       VT_AUDIO_BACKEND_DIR="\$PWD/tools/test-backend" cargo test --locked
  2. Compare LUFS / LRA / true peak / per-channel stats on a few real files between the
     current tools/ build and the new one (same FFmpeg release => identical results).
  3. Copy ffmpeg.exe, ffprobe.exe and LICENSE-FFmpeg.txt into tools/, update the tools\\
     entries of the root checksums.json, and update THIRD_PARTY_NOTICES.md if the FFmpeg
     version or configuration changed. package.ps1 writes the package's own checksums.json.
EOF
