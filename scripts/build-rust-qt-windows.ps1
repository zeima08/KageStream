# Construit le paquet Windows de la version Rust + Qt :
# KageStream.exe + runtime Qt officiel (Qt 6.13.0 MSVC 2022 x64).
[CmdletBinding()]
param(
    [string]$Version = $env:KAGESTREAM_VERSION,
    [string]$QtRoot = $env:KAGESTREAM_QT_ROOT,
    [string]$DistDir = $env:KAGESTREAM_DIST_DIR,
    [switch]$SkipQt,
    [switch]$SkipSmokeTest
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if ([string]::IsNullOrWhiteSpace($Version)) {
    $line = Select-String -Path (Join-Path $Root "Cargo.toml") -Pattern '^version = "([^"]+)"' |
        Select-Object -First 1
    if (-not $line) {
        throw "Version introuvable dans Cargo.toml."
    }
    $Version = $line.Matches[0].Groups[1].Value
}
$Version = $Version -replace '^v', ''

if ([string]::IsNullOrWhiteSpace($QtRoot)) {
    $QtRoot = Join-Path $Root ".tools\Qt\6.13.0\win64_msvc2022_64"
}
if ([string]::IsNullOrWhiteSpace($DistDir)) {
    $DistDir = Join-Path $Root "dist\rust-qt"
}

if (-not $SkipQt) {
    & (Join-Path $PSScriptRoot "get-qt-windows.ps1") -QtRoot $QtRoot
}
if (-not (Test-Path (Join-Path $QtRoot "bin\qml.exe"))) {
    throw "bin\qml.exe introuvable dans $QtRoot. Lance get-qt-windows.ps1 ou renseigne KAGESTREAM_QT_ROOT."
}

Write-Host "== Build Rust release =="
cargo build --release
if ($LASTEXITCODE -ne 0) {
    throw "cargo build --release a échoué."
}

$targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
if (-not [System.IO.Path]::IsPathRooted($targetRoot)) {
    $targetRoot = Join-Path $Root $targetRoot
}
$binary = Join-Path $targetRoot "release\kagestream-rs.exe"
if (-not (Test-Path $binary)) {
    throw "Binaire introuvable : $binary"
}

$packageName = "KageStream-Rust-Qt-$Version-Windows-x86_64"
$stage = Join-Path $DistDir $packageName
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path (Join-Path $stage "qt\bin") | Out-Null

$exe = Join-Path $stage "KageStream.exe"
Copy-Item -Force $binary $exe
Copy-Item -Force (Join-Path $QtRoot "bin\qml.exe") (Join-Path $stage "qt\bin\qml.exe")
Get-ChildItem -File -Path (Join-Path $QtRoot "bin") -Filter "*.dll" |
    Where-Object { $_.Name -notmatch 'd\.dll$' } |
    Copy-Item -Destination (Join-Path $stage "qt\bin")
Copy-Item -Recurse -Path (Join-Path $QtRoot "plugins") -Destination (Join-Path $stage "qt")
Copy-Item -Recurse -Path (Join-Path $QtRoot "qml") -Destination (Join-Path $stage "qt")

# Les archives Qt Windows contiennent les plugins de debug (*d.dll) : inutiles
# dans un paquet de production.
Get-ChildItem -File -Path (Join-Path $stage "qt") -Recurse -Filter "*d.dll" |
    Remove-Item -Force

$runtimeDlls = @(
    "concrt140.dll",
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll",
    "msvcp140_codecvt_ids.dll",
    "vccorlib140.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll"
)
foreach ($dll in $runtimeDlls) {
    $source = Join-Path $env:WINDIR "System32\$dll"
    if (Test-Path $source) {
        Copy-Item -Force $source (Join-Path $stage $dll)
    }
}
foreach ($required in @("vcruntime140.dll", "msvcp140.dll")) {
    if (-not (Test-Path (Join-Path $stage $required))) {
        throw "Runtime Visual C++ introuvable : $required"
    }
}

if (-not $SkipSmokeTest) {
    $tempDir = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [System.IO.Path]::GetTempPath() }
    $selfTestOut = Join-Path $tempDir "kagestream-rust-qt-win-selftest.out"
    $selfTestErr = Join-Path $tempDir "kagestream-rust-qt-win-selftest.err"
    Remove-Item -Force $selfTestOut, $selfTestErr -ErrorAction SilentlyContinue

    Write-Host "== Auto-test : KageStream.exe --self-test =="
    $selfTest = Start-Process -FilePath $exe `
        -ArgumentList @("--self-test") `
        -PassThru -Wait -NoNewWindow `
        -RedirectStandardOutput $selfTestOut `
        -RedirectStandardError $selfTestErr
    if (Test-Path $selfTestOut) { Get-Content $selfTestOut | ForEach-Object { Write-Host $_ } }
    if (Test-Path $selfTestErr) { Get-Content $selfTestErr | ForEach-Object { Write-Host $_ } }
    if ($selfTest.ExitCode -ne 0) {
        throw "L'auto-test Windows a échoué (code $($selfTest.ExitCode))."
    }

    Write-Host "== Lancement QML =="
    $smokeOut = Join-Path $tempDir "kagestream-rust-qt-win-smoke.out"
    $smokeErr = Join-Path $tempDir "kagestream-rust-qt-win-smoke.err"
    Remove-Item -Force $smokeOut, $smokeErr -ErrorAction SilentlyContinue
    Remove-Item Env:QT_QPA_PLATFORM -ErrorAction SilentlyContinue
    $gui = Start-Process -FilePath $exe -PassThru `
        -RedirectStandardOutput $smokeOut `
        -RedirectStandardError $smokeErr
    Start-Sleep -Seconds 12
    if ($gui.HasExited) {
        if (Test-Path $smokeOut) { Get-Content $smokeOut | ForEach-Object { Write-Host $_ } }
        if (Test-Path $smokeErr) { Get-Content $smokeErr | ForEach-Object { Write-Host $_ } }
        throw "KageStream.exe s'est arrêté avant 12 s (code $($gui.ExitCode))."
    }
    & taskkill /PID $gui.Id /T /F | Out-Null
    if ((Test-Path $smokeErr) -and (Select-String -Path $smokeErr -Pattern "TypeError|ReferenceError|Le runtime QML a quitté" -Quiet)) {
        Get-Content $smokeErr | ForEach-Object { Write-Host $_ }
        throw "Le runtime QML a signalé une erreur."
    }
}

$zip = Join-Path $DistDir "$packageName.zip"
Remove-Item -Force $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip -CompressionLevel Optimal
Write-Host "Paquet Windows : $zip"
Get-Item $zip | Format-List Name, Length
