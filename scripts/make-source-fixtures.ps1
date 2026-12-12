<#
  Regenerates fixtures/source-detection/*.flac|mp3 (deterministic noise, fixed seeds).
  Needs a FULL ffmpeg (lavfi, libmp3lame; libsoxr optional). The bundled audio-only backend
  cannot do this. Usage:  scripts\make-source-fixtures.ps1 [-Ffmpeg path\to\ffmpeg.exe]
  Expected detector results live in fixtures/source-detection/manifest.json.
#>
param([string]$Ffmpeg = "")
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Ffmpeg) {
    foreach ($c in @($env:FFMPEG_FULL, "$root\tools\backup-full-9.0.1-gyan\ffmpeg.exe")) {
        if ($c -and (Test-Path $c)) { $Ffmpeg = $c; break }
    }
}
if (-not $Ffmpeg) { $Ffmpeg = (Get-Command ffmpeg -ErrorAction Stop).Source }
$out = "$root\fixtures\source-detection"
New-Item -ItemType Directory -Force $out | Out-Null
$work = Join-Path ([IO.Path]::GetTempPath()) ("vt-fixtures-" + [guid]::NewGuid())
New-Item -ItemType Directory $work | Out-Null

function Run { & $Ffmpeg -v error -y -nostdin @args; if ($LASTEXITCODE) { throw "ffmpeg failed: $args" } }
# Quiet stereo pink noise (two independent channels) so FLAC stays small.
function PinkStereo($rate, $seconds, $seed, $file, $codec) {
    Run -filter_complex "anoisesrc=d=${seconds}:c=pink:r=${rate}:a=0.03:seed=${seed}[a];anoisesrc=d=${seconds}:c=pink:r=${rate}:a=0.03:seed=$($seed+1)[b];[a][b]amerge=inputs=2" "-c:a" $codec $file
}
$flac24 = @("-c:a", "flac", "-compression_level", "8", "-sample_fmt", "s32", "-bits_per_raw_sample", "24")
$flac16 = @("-c:a", "flac", "-compression_level", "8", "-sample_fmt", "s16")

# --- sources -------------------------------------------------------------------------------
PinkStereo 44100 8 1 "$work\pink44.wav" pcm_s16le
Run -f lavfi -i "anoisesrc=d=6:c=white:r=96000:a=0.03:seed=5" "-c:a" pcm_s32le "$work\white96.wav"
Run -f lavfi -i "anoisesrc=d=6:c=pink:r=96000:a=0.03:seed=7" "-c:a" pcm_s16le "$work\pink96_16.wav"
Run -f lavfi -i "anoisesrc=d=8:c=pink:r=44100:a=0.03:seed=8" "-c:a" pcm_s32le "$work\pink44_24.wav"

# --- genuine --------------------------------------------------------------------------------
Run -i "$work\pink44.wav" @flac16 "$out\genuine_16_44.flac"
Run -i "$work\white96.wav" -ac 1 @flac24 "$out\genuine_24_96.flac"
Run -i "$work\pink44_24.wav" -ac 1 @flac24 "$out\genuine_24_44.flac"

# --- lossy -> lossless ------------------------------------------------------------------------
Run -i "$work\pink44.wav" "-c:a" libmp3lame "-b:a" 128k "$work\m128.mp3"
Run -i "$work\m128.mp3" @flac16 "$out\lossy_mp3_128_to_flac16.flac"
Run -i "$work\pink44.wav" "-c:a" libmp3lame "-b:a" 320k "$work\m320.mp3"
Run -i "$work\m320.mp3" @flac16 "$out\lossy_mp3_320_to_flac16.flac"
# Genuine audio that only carries a lossy-encoder tag (encoder trace check).
Run -i "$work\pink44.wav" @flac16 -metadata "encoded_by=LAME3.100 -V0" "$out\tag_lame_in_flac.flac"

# --- upsample ---------------------------------------------------------------------------------
Run -i "$work\pink44.wav" -ac 1 -ar 96000 @flac24 "$out\upsample_swr_44_to_96.flac"
& $Ffmpeg -v error -y -nostdin -i "$work\pink44.wav" -ac 1 -af "aresample=96000:resampler=soxr:precision=28" @flac24 "$out\upsample_soxr_44_to_96.flac" 2>$null
if ($LASTEXITCODE) { Write-Warning "libsoxr not available; upsample_soxr_44_to_96.flac skipped" }

# --- padded bit depth ---------------------------------------------------------------------
Run -i "$work\pink96_16.wav" @flac24 "$out\padded_16_to_24.flac"
Run -i "$work\pink96_16.wav" -af "volume=0.5" @flac24 "$out\padded_16_gain_to_24.flac"

# --- lossy files: bitrate vs spectrum -----------------------------------------------------
Copy-Item "$work\m320.mp3" "$out\mp3_320_single.mp3"
Run -i "$work\m128.mp3" "-c:a" libmp3lame "-b:a" 320k "$out\mp3_320_from_128.mp3"

Remove-Item -Recurse -Force $work
Get-ChildItem $out | Select-Object Name, @{n = "KB"; e = { [int]($_.Length / 1KB) } }
