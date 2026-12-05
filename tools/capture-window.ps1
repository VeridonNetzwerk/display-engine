# SPDX-License-Identifier: GPL-3.0-or-later
# Macht einen Screenshot des Fensters eines laufenden Prozesses (für docs/screenshots).
# Aufruf: powershell -File tools/capture-window.ps1 -ProcessName display-engine -Out bild.png
param(
    [Parameter(Mandatory)] [string] $ProcessName,
    [Parameter(Mandatory)] [string] $Out,
    # Optional: Fenstertitel, falls der Prozess mehrere Fenster hat
    [string] $Title = ""
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int s);
}
"@
[W]::SetProcessDPIAware() | Out-Null
$deadline = (Get-Date).AddSeconds(10)
do {
    Start-Sleep -Milliseconds 200
    $p = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
} while (-not $p -and (Get-Date) -lt $deadline)
if (-not $p) { Write-Error "Kein Fenster von $ProcessName gefunden"; exit 1 }
$hwnd = $p.MainWindowHandle
if ($Title -ne "") { $hwnd = [W]::FindWindow([NullString]::Value, $Title) }
[W]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 800
$r = New-Object W+RECT
# DWMWA_EXTENDED_FRAME_BOUNDS = 9: Fensterrahmen ohne unsichtbaren Schatten
[W]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16) | Out-Null
$w = $r.R - $r.L; $h = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
"Gespeichert: $Out ($w x $h)"
