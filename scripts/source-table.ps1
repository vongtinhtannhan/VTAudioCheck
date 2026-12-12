<#
  Prints the source-detector measurements for every fixture next to the manifest ranges, so
  thresholds can be tuned with numbers:  scripts\source-table.ps1 [-Folder other\folder]
  Needs a release CLI (cargo build --release).
#>
param([string]$Folder = "")
$root = Split-Path -Parent $PSScriptRoot
if (-not $Folder) { $Folder = "$root\fixtures\source-detection" }
$cli = "$root\target\release\vt-audio-check-cli.exe"
if (-not (Test-Path $cli)) { throw "Build first: cargo build --release" }
$env:VT_AUDIO_BACKEND_DIR = "$root\tools"
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("vt-source-" + [guid]::NewGuid())
$lines = & $cli analyze $Folder --out $tmp --force --jsonl --no-reports 2>$null
$manifestPath = Join-Path $Folder "manifest.json"
$manifest = if (Test-Path $manifestPath) { Get-Content $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json } else { $null }
$short = @{ signs_detected = "SIGNS"; no_signs_detected = "none"; insufficient_data = "insuf"; not_applicable = "n/a" }
$lines | ForEach-Object { $_ | ConvertFrom-Json } | ForEach-Object {
    $name = Split-Path $_.file -Leaf
    $o = $_.source_observations; $a = $_.source_assessment
    $range = ""
    if ($manifest -and $manifest.files.$name.observations.cliff_hz) { $range = ($manifest.files.$name.observations.cliff_hz -join "-") }
    [pscustomobject]@{
        file = $name; cliff_Hz = [int]$o.cliff_hz; manifest_cliff = $range; drop_dB = [int]$o.cliff_drop_db
        bw_Hz = [int]$o.bandwidth_hz; eff_bits = $o.effective_bits
        lossy = $short[$a.lossy_origin]; enc = $short[$a.encoder_trace]; recomp = $short[$a.recompression]
        up = $short[$a.upsampling]; pad = $short[$a.padded_bit_depth]
    }
} | Format-Table -AutoSize
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
