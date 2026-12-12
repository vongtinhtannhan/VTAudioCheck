<#
  Builds a calibration corpus from real lossless music: every track as it is, plus copies that
  went through MP3 320, MP3 256 and AAC 256 and back to FLAC. The source files are only read.
  Keep both folders outside the repository.
  Usage:  scripts\make-real-corpus.ps1 -Source D:\Music\lossless -Out D:\corpus
#>
param(
    [Parameter(Mandatory)][string]$Source,
    [Parameter(Mandatory)][string]$Out
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$ffmpeg = "$root\tools\test-backend\ffmpeg.exe"
$ffprobe = "$root\tools\test-backend\ffprobe.exe"
$Source = (Resolve-Path -LiteralPath $Source).Path.TrimEnd('\')
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out).TrimEnd('\')
foreach ($forbidden in @($root, $Source)) {
    if ("$Out\".StartsWith("$forbidden\", [StringComparison]::OrdinalIgnoreCase)) {
        throw "-Out must not be inside $forbidden"
    }
}
$classes = @("original", "mp3_320", "mp3_256", "aac_256")
foreach ($c in $classes) { New-Item -ItemType Directory -Force (Join-Path $Out $c) | Out-Null }
$work = Join-Path ([IO.Path]::GetTempPath()) ("vt-corpus-" + [guid]::NewGuid())
New-Item -ItemType Directory $work | Out-Null

function Run { & $ffmpeg -v error -y -nostdin @args; if ($LASTEXITCODE) { throw "ffmpeg failed: $args" } }

$files = Get-ChildItem -LiteralPath $Source -Recurse -File |
    Where-Object { @(".flac", ".wav", ".aif", ".aiff", ".wv", ".ape") -contains $_.Extension.ToLower() } |
    Sort-Object FullName
$made = 0
try {
    foreach ($file in $files) {
        $rate = & $ffprobe -v error -select_streams a:0 -show_entries stream=sample_rate -of csv=p=0 $file.FullName
        # MP3 stops at 48 kHz, and resampling would add its own trace.
        if (@("44100", "48000") -notcontains "$rate".Trim()) {
            Write-Host "skip ($rate Hz): $($file.Name)"
            continue
        }
        $made++
        $id = "t{0:d4}" -f $made
        Run -i $file.FullName -map 0:a:0 "-c:a" flac "$Out\original\$id.flac"
        foreach ($lossy in @(
                @{ name = "mp3_320"; codec = "libmp3lame"; rate = "320k"; ext = "mp3" },
                @{ name = "mp3_256"; codec = "libmp3lame"; rate = "256k"; ext = "mp3" },
                @{ name = "aac_256"; codec = "aac"; rate = "256k"; ext = "m4a" })) {
            $middle = "$work\$($lossy.name).$($lossy.ext)"
            Run -i "$Out\original\$id.flac" "-c:a" $lossy.codec "-b:a" $lossy.rate $middle
            Run -i $middle "-c:a" flac -sample_fmt s16 "$Out\$($lossy.name)\$id.flac"
        }
        Write-Host "$id  $($file.Name)"
    }
}
finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
Write-Host "$made tracks written to $Out"
if ($made -lt 30) { Write-Warning "The decision gate needs at least 30 tracks (15 to tune, 15 to judge)." }
