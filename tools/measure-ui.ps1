# SPDX-License-Identifier: GPL-3.0-or-later
# Measures RAM (private bytes) and CPU of display-engine.exe: first with the window open, then after
# closing it (notification area only). Invocation:
#   powershell -File tools/measure-ui.ps1 -Exe <path> [-Seconds 30] [-Args "--virtual-only"]
param(
    [Parameter(Mandatory)] [string] $Exe,
    [int] $Seconds = 30,
    [string] $Args = "--virtual-only"
)

$cores = [Environment]::ProcessorCount

function Measure-Phase($p, [int] $secs) {
    $p.Refresh()
    $cpu0 = $p.TotalProcessorTime
    $t0 = Get-Date
    $samples = @()
    for ($i = 0; $i -lt $secs; $i++) {
        Start-Sleep -Seconds 1
        $p.Refresh()
        $samples += $p.PrivateMemorySize64 / 1MB
    }
    $p.Refresh()
    $cpu = ($p.TotalProcessorTime - $cpu0).TotalSeconds
    $wall = ((Get-Date) - $t0).TotalSeconds
    [pscustomobject]@{
        ram_mb_avg  = [math]::Round(($samples | Measure-Object -Average).Average, 1)
        ram_mb_max  = [math]::Round(($samples | Measure-Object -Maximum).Maximum, 1)
        cpu_percent = [math]::Round(100 * $cpu / ($wall * $cores), 3)
    }
}

$p = Start-Process -FilePath $Exe -ArgumentList $Args -PassThru
Start-Sleep -Seconds 8
$open = Measure-Phase $p $Seconds
[void] $p.CloseMainWindow()
Start-Sleep -Seconds 12
$tray = Measure-Phase $p $Seconds
$alive = -not $p.HasExited
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
[pscustomobject]@{
    window_open = $open
    tray_only   = $tray
    still_running_after_close = $alive
} | ConvertTo-Json
