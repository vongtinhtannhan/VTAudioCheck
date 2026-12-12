param([string]$Source,[string]$OutputDirectory,[string]$Label='benchmark',[string]$ExecutablePath)
$ErrorActionPreference = 'Stop'
$projectDirectory = Split-Path -Parent $PSScriptRoot
$benchmarkDirectory = Join-Path $projectDirectory 'test-output\bench-results'
New-Item -ItemType Directory -Force -Path $benchmarkDirectory | Out-Null
$env:VT_AUDIO_DATA_DIR = Join-Path $benchmarkDirectory ($Label + '-profile')
# Release builds only look next to the executable (and PATH); point them at the project's tools.
if (-not $env:VT_AUDIO_BACKEND_DIR) { $env:VT_AUDIO_BACKEND_DIR = Join-Path $projectDirectory 'tools' }
$cliExecutable = if ($ExecutablePath) {$ExecutablePath} else {Join-Path $projectDirectory 'target\release\vt-audio-check-cli.exe'}
$errorLog = Join-Path $benchmarkDirectory ($Label + '.log')
$outputLog = Join-Path $benchmarkDirectory ($Label + '.stdout')
$arguments = @('analyze',('"' + $Source + '"'),'--out',('"' + $OutputDirectory + '"'),'--force')
$timer = [Diagnostics.Stopwatch]::StartNew()
$benchmarkProcess = Start-Process -FilePath $cliExecutable -ArgumentList $arguments -WorkingDirectory $projectDirectory -WindowStyle Hidden -PassThru -RedirectStandardError $errorLog -RedirectStandardOutput $outputLog
$sampledPeakBytes = 0L
do {
    try {
        $benchmarkProcess.Refresh()
        $decoderBytes = (Get-Process -Name ffmpeg,ffprobe -ErrorAction SilentlyContinue | Where-Object { $_.Path -like ($projectDirectory + '\tools\*') } | Measure-Object -Property WorkingSet64 -Sum).Sum
        $sampleBytes = $benchmarkProcess.PeakWorkingSet64 + $decoderBytes
        if ($sampleBytes -gt $sampledPeakBytes) {$sampledPeakBytes = [long]$sampleBytes}
    } catch { }
    Start-Sleep -Milliseconds 200
    $benchmarkProcess.Refresh()
} while (-not $benchmarkProcess.HasExited)
$benchmarkProcess.WaitForExit()
$timer.Stop()
$result = [PSCustomObject]@{
    label=$Label;source=$Source;elapsed_seconds=$timer.Elapsed.TotalSeconds;exit_code=$benchmarkProcess.ExitCode
    sampled_cli_and_child_peak_mb=[Math]::Round($sampledPeakBytes / 1MB,2)
    binary_sha256=(Get-FileHash -LiteralPath $cliExecutable -Algorithm SHA256).Hash
    cpu=[Environment]::GetEnvironmentVariable('PROCESSOR_IDENTIFIER')
    logical_processors=[Environment]::ProcessorCount
    report_count=@(Get-ChildItem -LiteralPath $OutputDirectory -Filter '*.json' -File -ErrorAction SilentlyContinue).Count
}
$result | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $benchmarkDirectory ($Label + '.json')) -Encoding utf8
$result | Format-List
Get-Content -LiteralPath $errorLog -Tail 8
