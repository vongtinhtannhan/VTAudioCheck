<#
  Measures hf_hole_fraction on a corpus built by make-real-corpus.ps1. A threshold is chosen on
  the odd-numbered tracks and judged on the even-numbered ones.
  Gate for using it in a verdict: at least 15 judged originals, at most 2% of them flagged,
  and at least 60% of the MP3 320 copies caught.
  Usage:  scripts\score-corpus.ps1 -Corpus D:\corpus     (needs cargo build --release)
#>
param([Parameter(Mandatory)][string]$Corpus)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$cli = "$root\target\release\vt-audio-check-cli.exe"
if (-not (Test-Path $cli)) { throw "Build first: cargo build --release" }
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("vt-score-" + [guid]::NewGuid())
$env:VT_AUDIO_BACKEND_DIR = "$root\tools\test-backend"
$env:VT_AUDIO_DATA_DIR = "$tmp\profile"
$classes = @("original", "mp3_320", "mp3_256", "aac_256")

$rows = @()
try {
    foreach ($class in $classes) {
        $folder = Join-Path $Corpus $class
        if (-not (Test-Path -LiteralPath $folder)) { throw "Missing folder: $folder" }
        $lines = & $cli analyze $folder --out "$tmp\out" --force --jsonl --no-reports
        foreach ($line in $lines) {
            $record = $line | ConvertFrom-Json
            $name = [IO.Path]::GetFileNameWithoutExtension($record.file)
            $rows += [pscustomobject]@{
                class = $class
                number = [int]($name -replace '\D', '')
                value = $record.source_observations.hf_hole_fraction
            }
        }
    }
}
finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

"Distribution of hf_hole_fraction"
$classes | ForEach-Object {
    $class = $_
    $all = @($rows | Where-Object { $_.class -eq $class })
    $v = @($all | Where-Object { $null -ne $_.value } | ForEach-Object { [double]$_.value } | Sort-Object)
    $at = { param($q) if ($v.Count) { "{0:n4}" -f $v[[int][math]::Floor(($v.Count - 1) * $q)] } else { "-" } }
    [pscustomobject]@{
        class = $class; files = $all.Count; unmeasured = $all.Count - $v.Count
        min = & $at 0; median = & $at 0.5; p90 = & $at 0.9; max = & $at 1
    }
} | Format-Table -AutoSize

$tune = @($rows | Where-Object { $_.class -eq "original" -and $_.number % 2 -eq 1 -and $null -ne $_.value } |
        ForEach-Object { [double]$_.value } | Sort-Object -Descending)
if (-not $tune.Count) { "No measured originals to tune on."; return }
# The lowest threshold that flags at most 2% of the tuning originals.
$threshold = $tune[[int][math]::Floor($tune.Count * 0.02)]
"Suggested threshold: flag when hf_hole_fraction > {0:n4}" -f $threshold

function Share($class) {
    $set = @($rows | Where-Object { $_.class -eq $class -and $_.number % 2 -eq 0 })
    # An original without a value was never judged, so it must not count in its favour.
    # A lossy copy without a value stays in: the detector did not catch it.
    if ($class -eq "original") { $set = @($set | Where-Object { $null -ne $_.value }) }
    $hit = @($set | Where-Object { $null -ne $_.value -and [double]$_.value -gt $threshold })
    $share = 0.0
    if ($set.Count) { $share = $hit.Count / $set.Count }
    [pscustomobject]@{ class = $class; judged = $set.Count; flagged = $hit.Count; share = $share }
}
$result = @($classes | ForEach-Object { Share $_ })
$result | Format-Table class, judged, flagged, @{ n = "flagged %"; e = { "{0:n1}" -f (100 * $_.share) } } -AutoSize

$originals = $result[0]
$mp3 = $result[1]
$pass = $originals.judged -ge 15 -and $originals.share -le 0.02 -and $mp3.share -ge 0.6
"Gate: " + $(if ($pass) { "PASS" } else { "FAIL" })
