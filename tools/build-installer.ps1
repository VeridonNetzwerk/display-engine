# SPDX-License-Identifier: GPL-3.0-or-later
# Build the installer: dist\DisplayEngine-<Version>-Setup.exe
#
#   1. Release build of the app (display-engine.exe), the command-line tool (de.exe) and the
#      deinstaller (de-setup without package = uninstall.exe)
#   2. Collect these files, LICENSE.txt and the official PawnIO setup in target\setup-payload.
#      The PawnIO setup is downloaded once from GitHub (namazso/PawnIO.Setup) and only used if
#      size, SHA-256 and signature match.
#   3. Build de-setup once more with DE_SETUP_PAYLOAD = installer with embedded package
#
# Invocation:  .\tools\build-installer.ps1 [-Out dist] [-Offline]
param(
    [string]$Out = "dist",
    [switch]$Offline
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }
$rel = Join-Path $target "release"
$cargoArgs = @("build", "--release")
if ($Offline) { $cargoArgs += "--offline" }

# PawnIO driver, official setup (GPL-2.0-or-later). New version: change all three values.
$pawnioVersion = "2.2.0"
$pawnioSize = 3410960
$pawnioSha256 = "1f519a22e47187f70a1379a48ca604981c4fcf694f4e65b734aaa74a9fba3032"
$pawnioUrl = "https://github.com/namazso/PawnIO.Setup/releases/download/$pawnioVersion/PawnIO_setup.exe"

function Get-PawnIO {
    $dir = Join-Path $target "pawnio-$pawnioVersion"
    $file = Join-Path $dir "PawnIO_setup.exe"
    if (-not (Test-Path $file)) {
        if ($Offline) { throw "PawnIO-Setup fehlt in $dir (ohne -Offline einmal laden lassen)." }
        New-Item -ItemType Directory -Force $dir | Out-Null
        Invoke-WebRequest -Uri $pawnioUrl -OutFile "$file.part" -UseBasicParsing
        Move-Item "$file.part" $file -Force
    }
    $len = (Get-Item $file).Length
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLower()
    if ($len -ne $pawnioSize -or $hash -ne $pawnioSha256) {
        Remove-Item $file -Force
        throw "PawnIO-Setup passt nicht (Größe $len, SHA-256 $hash). Gelöscht."
    }
    $sig = Get-AuthenticodeSignature $file
    if ($sig.Status -ne "Valid") { throw "PawnIO-Setup: Signatur ungültig ($($sig.Status))." }
    Write-Host "     PawnIO $pawnioVersion geprüft, signiert von $($sig.SignerCertificate.Subject)"
    return $file
}

function Invoke-Cargo([string[]]$extra) {
    & cargo @cargoArgs @extra
    if ($LASTEXITCODE -ne 0) { throw "cargo $($extra -join ' ') ist fehlgeschlagen." }
}

Write-Host "1/3  Programm und Deinstaller bauen (Version $version) ..."
Remove-Item Env:DE_SETUP_PAYLOAD -ErrorAction SilentlyContinue
Remove-Item Env:DE_AS_INVOKER -ErrorAction SilentlyContinue
Invoke-Cargo @("-p", "de-ui", "-p", "display-engine", "-p", "de-setup")

Write-Host "2/3  Paket zusammenstellen ..."
$stage = Join-Path $target "setup-payload"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item (Join-Path $rel "display-engine.exe") $stage
Copy-Item (Join-Path $rel "de.exe") $stage
Copy-Item (Join-Path $rel "display-engine-setup.exe") (Join-Path $stage "uninstall.exe")
Copy-Item (Join-Path $root "LICENSE") (Join-Path $stage "LICENSE.txt")
Copy-Item (Join-Path $root "crates\de-sensors\pawnio\COPYING") (Join-Path $stage "PawnIO-Module-LICENSE.txt")
Copy-Item (Get-PawnIO) (Join-Path $stage "PawnIO_setup.exe")

Write-Host "3/3  Installer bauen ..."
$env:DE_SETUP_PAYLOAD = $stage
try {
    Invoke-Cargo @("-p", "de-setup")
} finally {
    Remove-Item Env:DE_SETUP_PAYLOAD -ErrorAction SilentlyContinue
}

New-Item -ItemType Directory -Force $Out | Out-Null
$dest = Join-Path $Out "DisplayEngine-$version-Setup.exe"
Copy-Item (Join-Path $rel "display-engine-setup.exe") $dest -Force
$mb = [math]::Round((Get-Item $dest).Length / 1MB, 1)
Write-Host "Fertig: $dest ($mb MB)"
