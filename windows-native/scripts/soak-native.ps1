<#
.SYNOPSIS
    Long-running idle memory soak for the native Windows SMS Bridge client.
.DESCRIPTION
    Starts the executable, waits for the warm-up window to settle, then samples
    WorkingSetPrivate once a minute for the requested duration. PASS when the
    change from the first post-warm-up sample to the last is below -MaxGrowthPct.
#>
[CmdletBinding()]
param(
    [string]$ExePath = (Join-Path $PSScriptRoot '..\target\release\windows-native.exe'),
    [int]$Minutes = 120,
    [int]$WarmupSeconds = 60,
    [int]$SampleSeconds = 60,
    [double]$MaxGrowthPct = 5,
    [string]$CsvPath = (Join-Path $env:TEMP 'smsnative-soak.csv')
)

$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $ExePath).Path
$p = $null
$rows = @()

try {
    $p = Start-Process -FilePath $exe -PassThru
    Start-Sleep -Seconds $WarmupSeconds
    $deadline = (Get-Date).AddMinutes($Minutes)

    while ((Get-Date) -lt $deadline) {
        $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
            Where-Object { [int]$_.IDProcess -eq $p.Id }
        $row = [pscustomobject]@{
            time           = (Get-Date).ToString('o')
            wsPrivateMB    = [math]::Round(($perf.WorkingSetPrivate -as [double]) / 1MB, 2)
            wsMB           = [math]::Round(($perf.WorkingSet -as [double]) / 1MB, 2)
            privateMB      = [math]::Round(($perf.PrivateBytes -as [double]) / 1MB, 2)
        }
        $rows += $row
        Add-Content -LiteralPath $CsvPath -Value ("{0},{1},{2},{3}" -f $row.time,$row.wsPrivateMB,$row.wsMB,$row.privateMB)
        $left = ($deadline - (Get-Date)).TotalSeconds
        if ($left -le 0) { break }
        Start-Sleep -Seconds ([Math]::Min($SampleSeconds, [Math]::Max(1, [int]$left)))
    }

    $first = $rows[0].wsPrivateMB
    $last = $rows[-1].wsPrivateMB
    $min = ($rows | Measure-Object wsPrivateMB -Minimum).Minimum
    # The first sample right after startup can include one-time page-in; use the
    # settled minimum as the baseline for leak growth.
    $baseline = $min
    $growth = if ($baseline -gt 0) { ($last - $baseline) / $baseline * 100 } else { 0 }
    $max = ($rows | Measure-Object wsPrivateMB -Maximum).Maximum
    $ok = $growth -lt $MaxGrowthPct
    Write-Output ("soak: {0} samples over {1} min | first={2:N2} last={3:N2} min={4:N2} max={5:N2} MiB | growth-from-min={6:N2}% | {7}" -f $rows.Count,$Minutes,$first,$last,$min,$max,$growth,$(if($ok){'PASS'}else{'FAIL'}))
    Write-Output ("csv: {0}" -f $CsvPath)
    if (-not $ok) { exit 1 }
} finally {
    if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
