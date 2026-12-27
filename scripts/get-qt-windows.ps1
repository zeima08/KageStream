# Télécharge et extrait le runtime Qt 6.13.0 Windows (MSVC 2022 x64) utilisé
# pour construire le paquet Rust + Qt. Les archives sont vérifiées avec les
# sommes SHA-1 publiées par download.qt.io.
[CmdletBinding()]
param(
    [string]$QtRoot = "",
    [string]$ArchiveDir = ""
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$Root = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($QtRoot)) {
    $QtRoot = Join-Path $Root ".tools\Qt\6.13.0\win64_msvc2022_64"
}
if ([string]::IsNullOrWhiteSpace($ArchiveDir)) {
    $ArchiveDir = Join-Path $Root ".tools\qt-archives-windows"
}

$QtBuild = "6.13.0-0-202612141029"
$BuildTag = "Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64"
$Base = "https://download.qt.io/online/qtsdkrepository/windows_x86/desktop/qt6_6130/qt6_6130_msvc2022_64/qt.qt6.6130.win64_msvc2022_64"
$Addons = "https://download.qt.io/online/qtsdkrepository/windows_x86/desktop/qt6_6130/qt6_6130_msvc2022_64/qt.qt6.6130.addons.qtmultimedia.win64_msvc2022_64"

$Modules = @(
    @{ Base = $Base; Name = "${QtBuild}qtbase-${BuildTag}.7z" },
    @{ Base = $Base; Name = "${QtBuild}qtdeclarative-${BuildTag}.7z" },
    @{ Base = $Base; Name = "${QtBuild}qtsvg-${BuildTag}.7z" },
    @{ Base = $Addons; Name = "${QtBuild}qtmultimedia-${BuildTag}.7z" }
)

function Get-Sha1([string]$Path) {
    return (Get-FileHash -Algorithm SHA1 -Path $Path).Hash.ToLowerInvariant()
}

New-Item -ItemType Directory -Force -Path $QtRoot, $ArchiveDir | Out-Null

$SevenZip = $null
foreach ($candidate in @(
    (Join-Path $env:ProgramFiles "7-Zip\7z.exe"),
    (Join-Path ${env:ProgramFiles(x86)} "7-Zip\7z.exe")
)) {
    if ($candidate -and (Test-Path $candidate)) {
        $SevenZip = $candidate
        break
    }
}
if (-not $SevenZip) {
    $command = Get-Command "7z.exe" -ErrorAction SilentlyContinue
    if ($command) {
        $SevenZip = $command.Source
    }
}
if (-not $SevenZip) {
    throw "7-Zip est introuvable. Installe 7-Zip pour extraire les archives Qt Windows."
}

foreach ($module in $Modules) {
    $url = "$($module.Base)/$($module.Name)"
    $archive = Join-Path $ArchiveDir $module.Name
    if (-not (Test-Path $archive) -or (Get-Item $archive).Length -eq 0) {
        Write-Host "Téléchargement de $($module.Name)…"
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile "$archive.part"
        Move-Item -Force -Path "$archive.part" -Destination $archive
    }

    $shaFile = "$archive.sha1"
    Invoke-WebRequest -UseBasicParsing -Uri "$url.sha1" -OutFile $shaFile
    $expected = ((Get-Content -Raw -Path $shaFile).Trim() -split '\s+')[0].ToLowerInvariant()
    $actual = Get-Sha1 $archive
    if (-not $expected -or $actual -ne $expected) {
        Remove-Item -Force $archive
        throw "Somme SHA-1 incorrecte pour $($module.Name)."
    }
    Write-Host "SHA-1 OK : $($module.Name)"
}

foreach ($module in $Modules) {
    $archive = Join-Path $ArchiveDir $module.Name
    & $SevenZip x -y "-o$QtRoot" $archive | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "Extraction impossible pour $($module.Name)."
    }
    Write-Host "Extrait : $($module.Name)"
}

if (-not (Test-Path (Join-Path $QtRoot "bin\qml.exe"))) {
    throw "Qt Windows extrait mais bin\qml.exe est introuvable dans $QtRoot."
}
Write-Host "Runtime Qt Windows prêt : $QtRoot"
