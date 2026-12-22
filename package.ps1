# -CertThumbprint signs the two executables and the installer with that certificate from the
# Windows certificate store. Without it the package is built unsigned.
param([switch]$SkipBuild,[string]$NsisCompiler,[string]$CertThumbprint,[string]$SignTool,[string]$TimestampServer = 'http://timestamp.digicert.com')
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
if ($CertThumbprint) {
    # Check everything signing needs before spending minutes on the build.
    $CertThumbprint = ($CertThumbprint -replace '\s','').ToUpper()
    $certificate = Get-ChildItem -Path 'Cert:\CurrentUser\My','Cert:\LocalMachine\My' | Where-Object { $_.Thumbprint -eq $CertThumbprint }
    if (-not $certificate) {throw "No certificate with thumbprint $CertThumbprint in the Windows certificate store"}
    if (-not $SignTool) {
        $SignTool = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $SignTool) {throw 'signtool.exe not found: install the Windows SDK or pass -SignTool'}
}
function Invoke-Signing([string[]]$Files) {
    if (-not $CertThumbprint) {return}
    $storeArguments = @()
    if ($certificate[0].PSParentPath -like '*LocalMachine*') {$storeArguments = @('/sm')}
    & $SignTool sign @storeArguments /sha1 $CertThumbprint /fd SHA256 /tr $TimestampServer /td SHA256 @Files
    if ($LASTEXITCODE -ne 0) {throw 'Signing failed'}
}
if (-not $SkipBuild) {
    & (Join-Path $PSScriptRoot 'build.ps1') -SkipChecks
}
$packageRoot = Join-Path $PSScriptRoot 'dist\portable'
$packageTools = Join-Path $packageRoot 'tools'
$packageLicenses = Join-Path $packageRoot 'licenses'
New-Item -ItemType Directory -Force -Path $packageRoot,$packageTools,$packageLicenses | Out-Null
[IO.File]::WriteAllText((Join-Path $packageRoot 'portable-mode'),'Use local data folder for portable operation.')
Copy-Item -LiteralPath 'target\x86_64-pc-windows-msvc\release\vt-audio-check.exe' -Destination (Join-Path $packageRoot 'VT Audio Check.exe') -Force
Copy-Item -LiteralPath 'target\x86_64-pc-windows-msvc\release\vt-audio-check-cli.exe' -Destination $packageRoot -Force
foreach ($documentName in @('HUONG_DAN.html','README.md','LICENSE','THIRD_PARTY_NOTICES.md')) {
    Copy-Item -LiteralPath $documentName -Destination $packageRoot -Force
}
# dist\portable is reused between builds and shipped whole: drop a document no longer included.
$staleDocument = Join-Path $packageRoot 'VERIFICATION.md'
if (Test-Path -LiteralPath $staleDocument) {Remove-Item -LiteralPath $staleDocument -Force}
foreach ($toolName in @('ffmpeg.exe','ffprobe.exe')) {
    Copy-Item -LiteralPath (Join-Path 'tools' $toolName) -Destination $packageTools -Force
}
if (Test-Path -LiteralPath 'tools\LICENSE-FFmpeg.txt') {Copy-Item -LiteralPath 'tools\LICENSE-FFmpeg.txt' -Destination $packageTools -Force}
# Signing changes the files, so it comes before the checksums are taken.
Invoke-Signing @((Join-Path $packageRoot 'VT Audio Check.exe'), (Join-Path $packageRoot 'vt-audio-check-cli.exe'))
$metadataText = cargo metadata --format-version 1 --locked --offline
if ($LASTEXITCODE -ne 0) {throw 'Dependency inventory failed'}
$metadataObject = $metadataText | ConvertFrom-Json
$inventory = foreach ($dependency in $metadataObject.packages) {
    $dependencyDirectory = Split-Path -Parent $dependency.manifest_path
    $licenseDestination = Join-Path $packageLicenses ($dependency.name + '-' + $dependency.version)
    $licenseFiles = Get-ChildItem -LiteralPath $dependencyDirectory -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE)' }
    if ($licenseFiles) {New-Item -ItemType Directory -Force -Path $licenseDestination | Out-Null}
    foreach ($licenseFile in $licenseFiles) {Copy-Item -LiteralPath $licenseFile.FullName -Destination $licenseDestination -Force}
    [PSCustomObject]@{name=$dependency.name;version=$dependency.version;license=$dependency.license;repository=$dependency.repository;license_files=@($licenseFiles.Name)}
}
$inventory | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $packageRoot 'dependency-inventory.json') -Encoding utf8
$uninstallLines = [Collections.Generic.List[string]]::new()
foreach ($licenseDirectory in Get-ChildItem -LiteralPath $packageLicenses -Directory) {
    foreach ($licenseFile in Get-ChildItem -LiteralPath $licenseDirectory.FullName -File) {
        $relativeLicense = ('licenses\' + $licenseDirectory.Name + '\' + $licenseFile.Name).Replace('$','$$')
        $uninstallLines.Add('Delete "$INSTDIR\' + $relativeLicense + '"')
    }
    $uninstallLines.Add('RMDir "$INSTDIR\licenses\' + $licenseDirectory.Name.Replace('$','$$') + '"')
}
$uninstallLines.Add('RMDir "$INSTDIR\licenses"')
[IO.File]::WriteAllLines((Join-Path $PSScriptRoot 'dist\uninstall-licenses.nsh'),$uninstallLines,[Text.UTF8Encoding]::new($false))
$checksums = foreach ($binaryPath in @('VT Audio Check.exe','vt-audio-check-cli.exe','tools\ffmpeg.exe','tools\ffprobe.exe')) {
    $absoluteBinary = Join-Path $packageRoot $binaryPath
    [PSCustomObject]@{path=$binaryPath;sha256=(Get-FileHash -LiteralPath $absoluteBinary -Algorithm SHA256).Hash}
}
$checksums | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $packageRoot 'checksums.json') -Encoding utf8
$archivePath = Join-Path $PSScriptRoot 'dist\VT-Audio-Check-0.6.0-Windows-x64.zip'
$temporaryArchive = Join-Path $PSScriptRoot ('dist\portable-build-' + [Guid]::NewGuid().ToString('N') + '.zip')
& 'C:\Program Files\7-Zip\7z.exe' a -tzip -mx=1 $temporaryArchive (Join-Path $packageRoot '*') '-xr!data'
if ($LASTEXITCODE -ne 0) {throw 'Portable archive failed'}
Move-Item -LiteralPath $temporaryArchive -Destination $archivePath -Force
if (-not $NsisCompiler) {$NsisCompiler = Join-Path $PSScriptRoot 'tools\build\tauri-nsis\nsis-3.13\makensis.exe'}
if (Test-Path -LiteralPath $NsisCompiler) {
    & $NsisCompiler /V2 /INPUTCHARSET UTF8 'installer.nsi'
    if ($LASTEXITCODE -ne 0) {throw 'Installer build failed'}
    Invoke-Signing @((Join-Path $PSScriptRoot 'dist\VT-Audio-Check-0.6.0-Setup.exe'))
} else {Write-Warning 'NSIS compiler absent: portable package prepared, installer not built'}
& 'C:\Program Files\7-Zip\7z.exe' a -tzip -mx=5 (Join-Path $PSScriptRoot 'dist\VT-Audio-Check-0.6.0-Source.zip') 'src' 'tests' 'examples' 'scripts' 'assets' 'build.rs' 'Cargo.toml' 'Cargo.lock' 'toolchain-version.txt' 'HUONG_DAN.html' 'README.md' 'LICENSE' 'THIRD_PARTY_NOTICES.md' 'build.ps1' 'package.ps1' 'installer.nsi' '.gitignore'
if ($LASTEXITCODE -ne 0) {throw 'Source archive failed'}
Get-FileHash -LiteralPath $archivePath -Algorithm SHA256
