# Test de fumée de dist/KageStream.exe sur un runner Windows.
#
# 1. --self-test : GTK, ressources embarquées, fenêtre construite puis fermée.
#    L'exécutable est « fenêtré » (sans console) : on lit donc son rapport dans
#    un fichier, et on borne l'attente — une boîte d'erreur PyInstaller
#    bloquerait sinon le job jusqu'au timeout.
# 2. Lancement normal : le processus doit rester vivant quelques secondes.
param(
    [string]$Exe = "dist/KageStream.exe",
    [int]$SelfTestTimeoutSeconds = 120,
    [int]$AliveSeconds = 15
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $Exe)) { throw "$Exe est introuvable" }
$Exe = (Resolve-Path $Exe).Path
$tempDir = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$report = Join-Path $tempDir "kagestream-selftest.txt"
Remove-Item $report -ErrorAction SilentlyContinue

Write-Host "== Auto-test : $Exe --self-test =="
$proc = Start-Process -FilePath $Exe `
    -ArgumentList @("--self-test", "--self-test-report", "`"$report`"") `
    -PassThru
$null = $proc.Handle   # sans cela, ExitCode peut rester vide après WaitForExit
if (-not $proc.WaitForExit($SelfTestTimeoutSeconds * 1000)) {
    $proc.Kill()
    throw "L'auto-test n'a pas rendu la main en $SelfTestTimeoutSeconds s (processus tué)"
}
$proc.WaitForExit()

if (Test-Path $report) {
    Get-Content $report | ForEach-Object { Write-Host $_ }
} else {
    Write-Host "Aucun rapport écrit (l'exécutable est mort avant d'atteindre main())."
}
if ($proc.ExitCode -ne 0) { throw "L'auto-test a échoué (code $($proc.ExitCode))" }
if (-not (Test-Path $report) -or -not (Select-String -Path $report -SimpleMatch "SELF-TEST OK" -Quiet)) {
    throw "Code 0 mais rapport sans « SELF-TEST OK »"
}

Write-Host "== Lancement normal : doit rester en vie $AliveSeconds s =="
$app = Start-Process -FilePath $Exe -PassThru
$null = $app.Handle
Start-Sleep -Seconds $AliveSeconds
if ($app.HasExited) {
    throw "KageStream.exe s'est arrêté seul (code $($app.ExitCode)) avant $AliveSeconds s"
}
Write-Host "KageStream.exe tourne toujours (PID $($app.Id))."
# /T : l'exe PyInstaller « onefile » a un processus fils ; Stop-Process seul
# le laissait orphelin sur le runner.
taskkill /PID $app.Id /T /F | Out-Null
Write-Host "Test de fumée OK."
