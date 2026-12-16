<#
.SYNOPSIS
    Measure the native Windows SMS Bridge probe using the plan's memory metric.
.DESCRIPTION
    Starts the executable, waits for it to be idle, then samples the process tree's
    WorkingSetPrivate (the same field as Windows Task Manager's Memory column).
    The M0 pass line is 30 MiB after 60 seconds of idle.
#>
[CmdletBinding()]
param(
    [string]$ExePath = (Join-Path $PSScriptRoot '..\target\release\windows-native.exe'),
    [int]$IdleSeconds = 60,
    [int]$SampleSeconds = 10,
    [double]$ThresholdMB = 30,
    [switch]$Json
)

$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $ExePath).Path
$log = [System.IO.Path]::GetTempFileName()
$p = $null

function Get-ProcessTreeIds([int]$rootPid) {
    $all = Get-CimInstance Win32_Process
    $ids = @($rootPid)
    $frontier = @($rootPid)
    while ($frontier.Count -gt 0) {
        $children = @($all | Where-Object { $frontier -contains $_.ParentProcessId })
        $next = @()
        foreach ($child in $children) {
            if ($ids -notcontains [int]$child.ProcessId) {
                $ids += [int]$child.ProcessId
                $next += [int]$child.ProcessId
            }
        }
        $frontier = $next
    }
    return $ids
}

try {
    $p = Start-Process -FilePath $exe -PassThru -RedirectStandardOutput $log
    Start-Sleep -Seconds $IdleSeconds

    $samples = @()
    for ($i = 0; $i -lt $SampleSeconds; $i++) {
        $ids = Get-ProcessTreeIds $p.Id
        $perf = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
            Where-Object { $ids -contains [int]$_.IDProcess })
        $wsPrivate = ($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum
        $ws = ($perf | Measure-Object -Property WorkingSet -Sum).Sum
        $private = ($perf | Measure-Object -Property PrivateBytes -Sum).Sum
        $samples += [pscustomobject]@{
            WSPrivateMB = [math]::Round($wsPrivate / 1MB, 2)
            WSMB        = [math]::Round($ws / 1MB, 2)
            PrivateMB   = [math]::Round($private / 1MB, 2)
            ProcessCount = $ids.Count
        }
        Start-Sleep -Seconds 1
    }

    $p.Refresh()
    $procCount = $samples[-1].ProcessCount
    $firstLine = Get-Content -LiteralPath $log -TotalCount 1 -ErrorAction SilentlyContinue
    # The final build prints nothing on startup, so the log can be empty.
    $rawLog = ''
    $logText = Get-Content -LiteralPath $log -Raw -ErrorAction SilentlyContinue
    if ($null -ne $logText) { $rawLog = [string]$logText }
    $match = [regex]::Match($rawLog, 'PROBE first_frame_ms=(\d+)')
    $firstFrameMs = if ($match.Success) { [int]$match.Groups[1].Value } else { $null }
    $ws = $samples | Measure-Object -Property WSPrivateMB -Minimum -Maximum -Average
    $last = $samples[-1]
    $ok = $last.WSPrivateMB -le $ThresholdMB

    $result = [pscustomobject]@{
        Exe              = $exe
        Pid              = $p.Id
        IdleSeconds      = $IdleSeconds
        SampleSeconds    = $SampleSeconds
        ProcessCount     = $procCount
        FirstFrameMs     = $firstFrameMs
        WSPrivateLastMB  = $last.WSPrivateMB
        WSPrivateMinMB   = $ws.Minimum
        WSPrivateMaxMB   = $ws.Maximum
        WSPrivateAvgMB   = [math]::Round($ws.Average, 2)
        WSMB             = $last.WSMB
        PrivateMB        = $last.PrivateMB
        ThresholdMB      = $ThresholdMB
        Pass             = $ok
        FirstLine        = $firstLine
    }

    if ($Json) {
        $result | ConvertTo-Json -Depth 3
    } else {
        Write-Output ("exe: {0}" -f $result.Exe)
        Write-Output ("pid={0} processes={1} first_frame_ms={2}" -f $result.Pid, $result.ProcessCount, $result.FirstFrameMs)
        Write-Output ("after idle {0}s over {1}s: WSPrivate last={2:N2} min={3:N2} max={4:N2} avg={5:N2} MiB | WS={6:N2} MiB | Private={7:N2} MiB" -f $result.IdleSeconds, $result.SampleSeconds, $result.WSPrivateLastMB, $result.WSPrivateMinMB, $result.WSPrivateMaxMB, $result.WSPrivateAvgMB, $result.WSMB, $result.PrivateMB)
        Write-Output ("threshold {0} MiB -> {1}" -f $result.ThresholdMB, $(if ($result.Pass) { 'PASS' } else { 'FAIL' }))
    }
    if (-not $ok) { exit 1 }
} finally {
    if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    Remove-Item -LiteralPath $log -Force -ErrorAction SilentlyContinue
}
