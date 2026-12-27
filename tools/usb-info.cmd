@echo off
rem Display Engine: collects USB information about small displays. Read only, sends nothing.
rem Just double-click. The report lands on your desktop.
set "SELF=%~f0"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$s = Get-Content -Raw -LiteralPath $env:SELF; Invoke-Expression $s.Substring($s.IndexOf('#PS' + '#'))"
pause
exit /b
#PS#
Write-Host 'Collecting USB information, this takes about a minute ...'
$out = Join-Path ([Environment]::GetFolderPath('Desktop')) 'DisplayEngine-USB-Info.txt'
$keys = 'DEVPKEY_Device_BusReportedDeviceDesc', 'DEVPKEY_Device_Manufacturer',
        'DEVPKEY_Device_Service', 'DEVPKEY_Device_HardwareIds', 'DEVPKEY_Device_CompatibleIds'
$report = @("Display Engine USB report, $(Get-Date -Format yyyy-MM-dd)")
$report += "Windows $([Environment]::OSVersion.Version)"
$soft = Get-Process | Where-Object Name -match 'L-?Connect|iCUE|NZXT|TRCC|TURZX' | Select-Object -ExpandProperty Name -Unique
$report += "Vendor software running: $(if ($soft) { $soft -join ', ' } else { 'none' })"

# Serial numbers (last part of the instance id) are left out on purpose.
$report += Get-PnpDevice -PresentOnly | Where-Object InstanceId -match '^(USB|HID)\\VID_' | ForEach-Object {
    $p = @{}
    Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName $keys -ErrorAction SilentlyContinue |
        ForEach-Object { $p[$_.KeyName] = $_.Data -join ' | ' }
    @(
        ''
        "== $($_.InstanceId -replace '\\[^\\]*$')"
        "name:       $($_.FriendlyName)"
        "class:      $($_.Class)"
        "status:     $($_.Status)"
        "reported:   $($p[$keys[0]])"
        "maker:      $($p[$keys[1]])"
        "driver:     $($p[$keys[2]])"
        "hardware:   $($p[$keys[3]])"
        "compatible: $($p[$keys[4]])"
    ) -join "`r`n"
}
# Screens wired as a normal monitor (HDMI/DisplayPort) show up here instead.
$report += @('', '== Monitors')
$report += Get-PnpDevice -PresentOnly -Class Monitor -ErrorAction SilentlyContinue |
    ForEach-Object { "$($_.FriendlyName)  $($_.InstanceId -replace '\\[^\\]*$')" }
$report | Set-Content -LiteralPath $out -Encoding UTF8
Write-Host ''
Write-Host "Done: $out"
Write-Host 'Please send that file back, together with the exact model name of your display.'
if (-not $env:DE_NO_EXPLORER) { explorer.exe "/select,`"$out`"" }
