#requires -Version 7.0
<#
.SYNOPSIS
    Security / reliability gates for `windows-native --test-mode`.

.DESCRIPTION
    Runs the real test-control binary (built with `--features test-control`) and
    the release binary (built WITHOUT any feature) through the gates required by
    docs/testing.md:

      * background execution: hidden window, foreground window never changes,
        no visible window for the test process, no focus/input/cursor calls in
        the test-control sources
      * stderr redaction: token, query sentinel SECRET-SMS-2731 / 836291 and
        request JSON never reach stderr; only fixed lifecycle lines allowed
      * concurrency / repetition: 4 parallel actions per batch (the protocol
        limit), idempotent repeats keep state and advance action_seq
      * cleanup: normal shutdown exits 0, releases the port, removes nothing
        outside its temp dir; a force-killed process leaves its temp dir in
        %TEMP% and never touches %APPDATA%\Windows SMS Bridge
      * release gate: a binary built without `test-control` contains no
        `/test/v1` protocol strings and exits 64 for `--test-mode`

    The foreground-window sub-gate is reported as SKIP (never PASS) when no
    interactive desktop / harness window can be used.

.EXAMPLE
    cargo build --manifest-path windows-native/Cargo.toml --features test-control
    cargo build --release --manifest-path windows-native/Cargo.toml
    pwsh -NoProfile -File windows-native\scripts\test-control-gates.ps1 `
        -Exe windows-native\target\debug\windows-native.exe `
        -ReleaseExe windows-native\target\release\windows-native.exe
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$ReleaseExe
)

$ErrorActionPreference = 'Stop'
$script:Failures = [System.Collections.Generic.List[string]]::new()
$script:Skipped = [System.Collections.Generic.List[string]]::new()

function Write-Pass([string]$name) { Write-Host "PASS  $name" -ForegroundColor Green }
function Write-Fail([string]$name, [string]$detail) {
    Write-Host "FAIL  $name : $detail" -ForegroundColor Red
    $script:Failures.Add("${name}: $detail")
}
function Write-Skip([string]$name, [string]$reason) {
    Write-Host "SKIP  $name : $reason" -ForegroundColor Yellow
    $script:Skipped.Add("${name}: $reason")
}

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class SmsBridgeGateNative {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder sb, int max);
    static string ClassOf(IntPtr h) {
        var sb = new System.Text.StringBuilder(256);
        GetClassName(h, sb, 256);
        return sb.ToString();
    }
    static string TitleOf(IntPtr h) {
        var sb = new System.Text.StringBuilder(256);
        GetWindowText(h, sb, 256);
        return sb.ToString();
    }
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    public static string VisibleAppWindowsForPid(uint target) {
        var names = new System.Collections.Generic.List<string>();
        EnumWindows((h, l) => {
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if (pid != target || !IsWindowVisible(h)) return true;
            // winit creates a hidden message-helper window ("Winit Thread Event
            // Target"); on Windows IsWindowVisible can still report it true.
            // It is not an application window and has no title.
            string cls = ClassOf(h);
            if (cls == "Winit Thread Event Target") return true;
            names.Add(cls + ":" + TitleOf(h));
            return true;
        }, IntPtr.Zero);
        return string.Join(", ", names);
    }
    public static int CountVisibleForPid(uint target) {
        string names = VisibleAppWindowsForPid(target);
        if (string.IsNullOrEmpty(names)) return 0;
        return names.Split(',').Length;
    }
    public static void ForceForeground(IntPtr hwnd) {
        IntPtr fg = GetForegroundWindow();
        uint pid;
        uint fgThread = GetWindowThreadProcessId(fg, out pid);
        uint cur = GetCurrentThreadId();
        bool attached = AttachThreadInput(cur, fgThread, true);
        try {
            ShowWindow(hwnd, 9);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
        } finally {
            if (attached) AttachThreadInput(cur, fgThread, false);
        }
    }
}
"@

function Get-FreePort {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $port = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
    $listener.Stop()
    return $port
}

function Test-PortFree([int]$port) {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, $port)
    try {
        $listener.Start()
        return $true
    } catch {
        return $false
    } finally {
        try { $listener.Stop() } catch { }
    }
}

function Invoke-TestHttp {
    param(
        [int]$Port,
        [string]$Method,
        [string]$Path,
        [AllowNull()][AllowEmptyString()][string]$Token,
        [AllowNull()][string]$Body = $null,
        [string]$ContentType = 'application/json',
        [double]$TimeoutSec = 10
    )
    $headers = @{}
    if ($null -ne $Token) { $headers['X-SMSBridge-Test-Token'] = $Token }
    $params = @{
        Uri                = "http://127.0.0.1:$Port/test/v1$Path"
        Method             = $Method
        Headers            = $headers
        SkipHttpErrorCheck = $true
        TimeoutSec         = $TimeoutSec
    }
    if ($null -ne $Body) {
        $params['Body'] = $Body
        $params['ContentType'] = $ContentType
    }
    try {
        $resp = Invoke-WebRequest @params
        $json = $null
        try { $json = $resp.Content | ConvertFrom-Json -Depth 20 } catch { }
        return [pscustomobject]@{ Status = [int]$resp.StatusCode; Json = $json; Raw = [string]$resp.Content }
    } catch {
        return [pscustomobject]@{ Status = 0; Json = $null; Raw = $_.Exception.Message }
    }
}

function New-TestInstance {
    param(
        [string]$ExePath,
        [int]$Port = 0,
        [string]$DataDir = '',
        [string]$Token = '',
        [string]$Arguments = '--test-mode'
    )
    if ($Port -eq 0) { $Port = Get-FreePort }
    if (-not $Token) {
        $Token = [System.Convert]::ToHexString(
            [System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
        ).ToLowerInvariant()
    }
    $ownsDir = -not $DataDir
    if (-not $DataDir) {
        $DataDir = Join-Path ([System.IO.Path]::GetTempPath()) ('smsbridge-gate-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
    }
    $base = Join-Path ([System.IO.Path]::GetTempPath()) ('smsbridge-gate-' + [guid]::NewGuid().ToString('N'))
    $stderr = "$base.err.log"
    $stdout = "$base.out.log"
    $saved = @{
        T = $env:SMSBRIDGE_TEST_TOKEN
        P = $env:SMSBRIDGE_TEST_PORT
        D = $env:SMSBRIDGE_TEST_DATA_DIR
    }
    try {
        $env:SMSBRIDGE_TEST_TOKEN = $Token
        $env:SMSBRIDGE_TEST_PORT = "$Port"
        $env:SMSBRIDGE_TEST_DATA_DIR = $DataDir
        $proc = Start-Process -FilePath $ExePath -ArgumentList $Arguments -PassThru `
            -RedirectStandardError $stderr -RedirectStandardOutput $stdout -WindowStyle Hidden
    } finally {
        foreach ($pair in @(@('T', 'SMSBRIDGE_TEST_TOKEN'), @('P', 'SMSBRIDGE_TEST_PORT'), @('D', 'SMSBRIDGE_TEST_DATA_DIR'))) {
            if ($null -eq $saved[$pair[0]]) {
                Remove-Item "Env:$($pair[1])" -ErrorAction SilentlyContinue
            } else {
                Set-Item "Env:$($pair[1])" $saved[$pair[0]]
            }
        }
    }
    return [pscustomobject]@{
        Proc     = $proc
        Port     = $Port
        Token    = $Token
        DataDir  = $DataDir
        OwnsDir  = $ownsDir
        Stderr   = $stderr
        Stdout   = $stdout
        Exe      = $ExePath
    }
}

function Wait-TestReady($inst, [double]$TimeoutSec = 25) {
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $deadline) {
        if ($inst.Proc.HasExited) {
            $err = Get-Content -LiteralPath $inst.Stderr -Raw -ErrorAction SilentlyContinue
            throw "process exited early with code $($inst.Proc.ExitCode); stderr=$err"
        }
        $r = Invoke-TestHttp -Port $inst.Port -Method 'GET' -Path '/state' -Token $inst.Token
        if ($r.Status -eq 200) { return $r.Json }
        Start-Sleep -Milliseconds 100
    }
    throw "test-mode did not become ready within $TimeoutSec s"
}

function Send-TestAction($inst, [string]$Action, $ActionArgs = @{}) {
    $payload = @{ action = $Action; args = $ActionArgs } | ConvertTo-Json -Compress -Depth 10
    return Invoke-TestHttp -Port $inst.Port -Method 'POST' -Path '/actions' -Token $inst.Token -Body $payload
}

function Close-TestInstance($inst, [double]$TimeoutSec = 10) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $r = Invoke-TestHttp -Port $inst.Port -Method 'POST' -Path '/shutdown' -Token $inst.Token -Body '{}'
    $exited = $inst.Proc.WaitForExit([int]($TimeoutSec * 1000))
    $sw.Stop()
    return [pscustomobject]@{
        Response  = $r
        Exited    = $exited
        Code      = $(if ($exited) { $inst.Proc.ExitCode } else { $null })
        ElapsedMs = $sw.ElapsedMilliseconds
    }
}

function Remove-TestInstance($inst, [switch]$RemoveDir) {
    if ($null -eq $inst) { return }
    if (-not $inst.Proc.HasExited) {
        try { Invoke-TestHttp -Port $inst.Port -Method 'POST' -Path '/shutdown' -Token $inst.Token -Body '{}' -TimeoutSec 1 | Out-Null } catch { }
        if (-not $inst.Proc.WaitForExit(3000)) {
            try { $inst.Proc.Kill() } catch { }
            try { $inst.Proc.WaitForExit(3000) | Out-Null } catch { }
        }
    }
    Remove-Item -LiteralPath $inst.Stderr -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $inst.Stdout -ErrorAction SilentlyContinue
    if ($RemoveDir -and $inst.OwnsDir) {
        Remove-Item -LiteralPath $inst.DataDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Get-DirFingerprint([string]$dir) {
    if (-not (Test-Path -LiteralPath $dir)) { return 'ABSENT' }
    $items = Get-ChildItem -LiteralPath $dir -Recurse -File -ErrorAction SilentlyContinue |
        Sort-Object FullName |
        ForEach-Object { "$($_.FullName)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" }
    return ($items -join "`n")
}

function Get-StderrText($inst) {
    if (-not (Test-Path -LiteralPath $inst.Stderr)) { return '' }
    return (Get-Content -LiteralPath $inst.Stderr -Raw -ErrorAction SilentlyContinue)
}

if (-not (Test-Path -LiteralPath $Exe)) {
    Write-Host "FAIL  exe not found: $Exe" -ForegroundColor Red
    exit 2
}
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$ReleasePath = if (Test-Path -LiteralPath $ReleaseExe) { (Resolve-Path -LiteralPath $ReleaseExe).Path } else { $null }
if ($null -eq $ReleasePath) {
    Write-Fail 'release_exe_exists' "release binary not found: $ReleaseExe (run cargo build --release first)"
}

$prodDir = Join-Path $env:APPDATA 'Windows SMS Bridge'
$prodBefore = Get-DirFingerprint $prodDir

# ------------------------------------------------------------------ gate 1: source statics
try {
    $srcRoot = Split-Path -Parent $PSScriptRoot
    $files = @()
    $files += Get-ChildItem -LiteralPath (Join-Path $srcRoot 'src\test_control') -Filter '*.rs' -File
    $uiTc = Join-Path $srcRoot 'src\ui\test_control.rs'
    if (Test-Path -LiteralPath $uiTc) { $files += Get-Item -LiteralPath $uiTc }
    $forbidden = @('SetForegroundWindow', 'SetCursorPos', 'SendInput', 'SetFocus', 'ViewportCommand::Focus', 'show_main_window', 'FocusMainWindow')
    $hits = @()
    foreach ($f in $files) {
        $text = Get-Content -LiteralPath $f.FullName -Raw
        foreach ($needle in $forbidden) {
            if ($text.Contains($needle)) { $hits += "$($f.Name):$needle" }
        }
    }
    if ($hits.Count -gt 0) {
        Write-Fail 'test_control_sources_no_focus_or_input' ("forbidden calls: " + ($hits -join ', '))
    } else {
        Write-Pass 'test_control_sources_no_focus_or_input'
    }
} catch {
    Write-Fail 'test_control_sources_no_focus_or_input' $_.Exception.Message
}

# ------------------------------------------------------------------ gate 2: focus / hidden window
$harness = $null
$origForeground = [SmsBridgeGateNative]::GetForegroundWindow()
try {
    $tmp = [System.IO.Path]::GetTempPath()
    $id = [guid]::NewGuid().ToString('N')
    $childScript = Join-Path $tmp "smsbridge-gate-harness-$id.ps1"
    $hwndFile = Join-Path $tmp "smsbridge-gate-harness-$id.hwnd"
    $readyFile = Join-Path $tmp "smsbridge-gate-harness-$id.ready"
    $stopFile = Join-Path $tmp "smsbridge-gate-harness-$id.stop"
    $childText = @'
param([string]$HwndFile, [string]$ReadyFile, [string]$StopFile, [int]$Seconds = 60)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class HarnessNative {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    public static void ForceForeground(IntPtr hwnd) {
        IntPtr fg = GetForegroundWindow();
        uint pid;
        uint fgThread = GetWindowThreadProcessId(fg, out pid);
        uint cur = GetCurrentThreadId();
        bool attached = AttachThreadInput(cur, fgThread, true);
        try {
            ShowWindow(hwnd, 9);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
        } finally {
            if (attached) AttachThreadInput(cur, fgThread, false);
        }
    }
}
"@
$form = New-Object System.Windows.Forms.Form
$form.Text = 'SMSBridge Test Focus Harness'
$form.Width = 360
$form.Height = 140
$form.StartPosition = 'CenterScreen'
$form.TopMost = $true
$form.Show()
$form.Activate()
[System.IO.File]::WriteAllText($HwndFile, $form.Handle.ToInt64().ToString())
$deadline = (Get-Date).AddSeconds(3)
while ((Get-Date) -lt $deadline -and [HarnessNative]::GetForegroundWindow() -ne $form.Handle) {
    [HarnessNative]::ForceForeground($form.Handle)
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 100
}
$ok = ([HarnessNative]::GetForegroundWindow() -eq $form.Handle)
$form.TopMost = $false
[System.Windows.Forms.Application]::DoEvents()
[System.IO.File]::WriteAllText($ReadyFile, $(if ($ok) { 'ready' } else { 'failed' }))
$deadline = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $deadline -and -not (Test-Path -LiteralPath $StopFile)) {
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 30
}
$form.Close()
$form.Dispose()
'@
    Set-Content -LiteralPath $childScript -Value $childText -Encoding utf8
    $pwshExe = (Get-Process -Id $PID).Path
    $harness = Start-Process -FilePath $pwshExe -ArgumentList @('-NoProfile', '-STA', '-File', $childScript, $hwndFile, $readyFile, $stopFile, '90') -PassThru -WindowStyle Hidden
    $deadline = (Get-Date).AddSeconds(15)
    while (-not (Test-Path -LiteralPath $readyFile) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100 }
    if (-not (Test-Path -LiteralPath $readyFile)) {
        Write-Skip 'focus_foreground_window_unchanged' 'could not create/activate the harness window (no interactive desktop?)'
    } else {
        $harnessHwnd = [IntPtr][int64](Get-Content -LiteralPath $hwndFile -Raw).Trim()
        $readyText = (Get-Content -LiteralPath $readyFile -Raw).Trim()
        $fg = [SmsBridgeGateNative]::GetForegroundWindow()
        if ($fg -ne $harnessHwnd) {
            [SmsBridgeGateNative]::ForceForeground($harnessHwnd)
            Start-Sleep -Milliseconds 300
            $fg = [SmsBridgeGateNative]::GetForegroundWindow()
        }
        if ($readyText -ne 'ready' -or $fg -ne $harnessHwnd) {
            Write-Skip 'focus_foreground_window_unchanged' ("harness hwnd $harnessHwnd could not become foreground (ready=$readyText current=$fg); desktop is not interactive")
        } else {
            $inst = $null
            try {
                $state = $null
                $inst = New-TestInstance -ExePath $Exe
                $state = Wait-TestReady $inst
                $problems = [System.Collections.Generic.List[string]]::new()
                # eframe shows the root window right after its first frame; the
                # test loop immediately hides it again. Allow that single frame
                # to settle, then require zero visible windows and an unchanged
                # foreground handle for the rest of the run.
                $hideDeadline = (Get-Date).AddSeconds(3)
                do {
                    $visible = [SmsBridgeGateNative]::CountVisibleForPid([uint32]$inst.Proc.Id)
                    if ($visible -eq 0) { break }
                    Start-Sleep -Milliseconds 25
                } while ((Get-Date) -lt $hideDeadline)
                if ($visible -ne 0) {
                    $names = [SmsBridgeGateNative]::VisibleAppWindowsForPid([uint32]$inst.Proc.Id)
                    $problems.Add("test process still has $visible visible top-level window(s) after settling: $names")
                }
                $fgAfterStart = [SmsBridgeGateNative]::GetForegroundWindow()
                if ($fgAfterStart -ne $harnessHwnd) { $problems.Add("foreground changed on startup: $fgAfterStart != $harnessHwnd") }
                $steps = @(
                    @{ Action = 'app.ping'; Args = @{} },
                    @{ Action = 'nav.open'; Args = @{ page = 'settings' } },
                    @{ Action = 'view.query'; Args = @{ text = 'SECRET-SMS-2731' } },
                    @{ Action = 'settings.set'; Args = @{ key = 'theme'; value = 'light' } },
                    @{ Action = 'settings.set'; Args = @{ key = 'uiScale'; value = 1.25 } },
                    @{ Action = 'nav.open'; Args = @{ page = 'devices' } },
                    @{ Action = 'nav.open'; Args = @{ page = 'add_phone' } },
                    @{ Action = 'nav.open'; Args = @{ page = 'main' } }
                )
                foreach ($step in $steps) {
                    $r = Send-TestAction $inst $step.Action $step.Args
                    if ($r.Status -ne 200) { $problems.Add("action $($step.Action) returned $($r.Status)") }
                    $fgNow = [SmsBridgeGateNative]::GetForegroundWindow()
                    if ($fgNow -ne $harnessHwnd) { $problems.Add("foreground changed after $($step.Action): $fgNow != $harnessHwnd") }
                    $visibleNow = [SmsBridgeGateNative]::CountVisibleForPid([uint32]$inst.Proc.Id)
                    if ($visibleNow -ne 0) {
                        $namesNow = [SmsBridgeGateNative]::VisibleAppWindowsForPid([uint32]$inst.Proc.Id)
                        $problems.Add("test process became visible after $($step.Action): $namesNow")
                    }
                }
                $close = Close-TestInstance $inst
                if (-not $close.Exited -or $close.Code -ne 0) { $problems.Add("shutdown failed: exited=$($close.Exited) code=$($close.Code)") }
                $fgAfterExit = [SmsBridgeGateNative]::GetForegroundWindow()
                if ($fgAfterExit -ne $harnessHwnd) { $problems.Add("foreground changed after exit: $fgAfterExit != $harnessHwnd") }
                if ($problems.Count -gt 0) {
                    Write-Fail 'focus_hidden_window_no_focus_steal' ($problems -join '; ')
                } else {
                    Write-Pass 'focus_hidden_window_no_focus_steal'
                }
            } catch {
                Write-Fail 'focus_hidden_window_no_focus_steal' $_.Exception.Message
            } finally {
                if ($inst) { Remove-TestInstance $inst -RemoveDir }
            }
        }
        Set-Content -LiteralPath $stopFile -Value 'stop' -Encoding ascii
    }
    if ($harness) {
        if (-not $harness.WaitForExit(5000)) { try { $harness.Kill() } catch { } }
    }
    if ($origForeground -ne [IntPtr]::Zero) {
        try { [void][SmsBridgeGateNative]::SetForegroundWindow($origForeground) } catch { }
    }
    Remove-Item -LiteralPath $childScript, $hwndFile, $readyFile, $stopFile -ErrorAction SilentlyContinue
} catch {
    Write-Skip 'focus_foreground_window_unchanged' ("harness setup failed: " + $_.Exception.Message)
    if ($harness -and -not $harness.HasExited) { try { $harness.Kill() } catch { } }
}

# ------------------------------------------------------------------ gate 3: stderr redaction
try {
    $inst = New-TestInstance -ExePath $Exe
    try {
        $null = Wait-TestReady $inst
        $r1 = Send-TestAction $inst 'view.query' @{ text = 'SECRET-SMS-2731 836291' }
        $r1b = Send-TestAction $inst 'view.query' @{ text = 'cleared-value' }
        $r2 = Send-TestAction $inst 'nav.open' @{ page = 'settings' }
        $r3 = Send-TestAction $inst 'settings.set' @{ key = 'theme'; value = 'paper' }
        $r4 = Send-TestAction $inst 'app.ping'
        $st = Invoke-TestHttp -Port $inst.Port -Method 'GET' -Path '/state' -Token $inst.Token
        $problems = [System.Collections.Generic.List[string]]::new()
        foreach ($pair in @(@('view.query', $r1), @('view.query', $r1b), @('nav.open', $r2), @('settings.set', $r3), @('app.ping', $r4))) {
            if ($pair[1].Status -ne 200) { $problems.Add("action $($pair[0]) returned $($pair[1].Status): $($pair[1].Raw)") }
        }
        if ($st.Status -ne 200) { $problems.Add("state returned $($st.Status)") }
        $close = Close-TestInstance $inst
        if (-not $close.Exited -or $close.Code -ne 0) { throw "shutdown failed: exited=$($close.Exited) code=$($close.Code)" }
        $text = [string](Get-StderrText $inst)
        foreach ($secret in @($inst.Token, $inst.Token.ToUpperInvariant(), 'SECRET-SMS-2731', 'SECRET', '836291', 'view.query', 'settings.set', 'X-SMSBridge-Test-Token', 'SECRET-SMS')) {
            if ($text.Contains($secret)) { $problems.Add("stderr contains '$secret'") }
        }
        if ($st.Raw.Contains($inst.Token)) { $problems.Add('state response contains the token') }
        if ($st.Raw.Contains('SECRET-SMS-2731')) { $problems.Add('state response still contained the previous query after it was replaced') }
        if ($st.Json.ui.query -ne 'cleared-value') { $problems.Add("state query was not updated: $($st.Json.ui.query)") }
        $lines = @($text -split "`r?`n" | Where-Object { $_.Trim() -ne '' })
        foreach ($line in $lines) {
            if ($line -notmatch '^smsbridge: test_control_(listening port=\d+|stopped)$') {
                $problems.Add("unexpected stderr line: $line")
            }
        }
        if ($lines.Count -lt 2) { $problems.Add("expected at least listening+stopped lifecycle lines, got $($lines.Count)") }
        if ($problems.Count -gt 0) {
            Write-Fail 'stderr_redaction_and_fixed_logs' ($problems -join '; ')
        } else {
            Write-Pass 'stderr_redaction_and_fixed_logs'
        }
    } finally {
        Remove-TestInstance $inst -RemoveDir
    }
} catch {
    Write-Fail 'stderr_redaction_and_fixed_logs' $_.Exception.Message
}

# ------------------------------------------------------------------ gate 4: concurrency / repetition
try {
    $inst = New-TestInstance -ExePath $Exe
    $client = [System.Net.Http.HttpClient]::new()
    $client.Timeout = [TimeSpan]::FromSeconds(20)
    try {
        $null = Wait-TestReady $inst
        $seqs = [System.Collections.Generic.List[long]]::new()
        $allOk = $true
        $detail = ''
        $batches = @(
            @(1..4 | ForEach-Object { @{ action = 'app.ping'; args = @{} } }),
            @(1..4 | ForEach-Object { @{ action = 'view.query'; args = @{ text = 'SECRET-SMS-2731' } } }),
            @(1..4 | ForEach-Object { @{ action = 'settings.set'; args = @{ key = 'theme'; value = 'light' } } })
        )
        foreach ($batch in $batches) {
            $tasks = @()
            foreach ($item in $batch) {
                $req = [System.Net.Http.HttpRequestMessage]::new(
                    [System.Net.Http.HttpMethod]::Post,
                    "http://127.0.0.1:$($inst.Port)/test/v1/actions"
                )
                $req.Headers.TryAddWithoutValidation('X-SMSBridge-Test-Token', $inst.Token) | Out-Null
                $json = $item | ConvertTo-Json -Compress -Depth 5
                $req.Content = [System.Net.Http.StringContent]::new(
                    $json, [System.Text.Encoding]::UTF8, 'application/json'
                )
                $tasks += $client.SendAsync($req)
            }
            [void][System.Threading.Tasks.Task]::WaitAll([System.Threading.Tasks.Task[]]$tasks)
            foreach ($task in $tasks) {
                $resp = $task.Result
                $content = $resp.Content.ReadAsStringAsync().Result
                if ([int]$resp.StatusCode -ne 200) {
                    $allOk = $false
                    $detail += "status $([int]$resp.StatusCode) $content; "
                    continue
                }
                $obj = $content | ConvertFrom-Json -Depth 10
                if (-not $obj.ok) { $allOk = $false; $detail += "ok=false; " }
                $seqs.Add([long]$obj.action_seq)
            }
        }
        $sorted = @($seqs | Sort-Object)
        $expected = @(1..12)
        if ($sorted.Count -ne 12 -or (($sorted -join ',') -ne ($expected -join ','))) {
            $allOk = $false
            $detail += "action_seq not contiguous 1..12: $($sorted -join ',')"
        }
        $st = Invoke-TestHttp -Port $inst.Port -Method 'GET' -Path '/state' -Token $inst.Token
        if ($st.Status -ne 200 -or $st.Json.action_seq -ne 12) {
            $allOk = $false
            $detail += "state action_seq expected 12 got $($st.Json.action_seq); "
        }
        if ($st.Json.ui.query -ne 'SECRET-SMS-2731') { $allOk = $false; $detail += "query=$($st.Json.ui.query); " }
        if ($st.Json.ui.theme -ne 'light') { $allOk = $false; $detail += "theme=$($st.Json.ui.theme); " }
        # Repeated idempotent action: same state, seq keeps increasing.
        $r1 = Send-TestAction $inst 'view.query' @{ text = 'same-value' }
        $r2 = Send-TestAction $inst 'view.query' @{ text = 'same-value' }
        if ($r1.Status -ne 200 -or $r2.Status -ne 200) {
            $allOk = $false; $detail += "repeat status $($r1.Status)/$($r2.Status); "
        } else {
            if ($r2.Json.action_seq -ne $r1.Json.action_seq + 1) { $allOk = $false; $detail += "repeat seq $($r1.Json.action_seq) -> $($r2.Json.action_seq); " }
            if ($r1.Json.result.query -ne 'same-value' -or $r2.Json.result.query -ne 'same-value') { $allOk = $false; $detail += 'repeat result mismatch; ' }
        }
        $st2 = Invoke-TestHttp -Port $inst.Port -Method 'GET' -Path '/state' -Token $inst.Token
        if ($st2.Json.action_seq -ne 14 -or $st2.Json.ui.query -ne 'same-value') {
            $allOk = $false; $detail += "final seq=$($st2.Json.action_seq) query=$($st2.Json.ui.query); "
        }
        $close = Close-TestInstance $inst
        if (-not $close.Exited -or $close.Code -ne 0) { $allOk = $false; $detail += "shutdown code=$($close.Code); " }
        $errText = [string](Get-StderrText $inst)
        if ($errText.Contains('SECRET-SMS-2731')) { $allOk = $false; $detail += 'stderr leaked query sentinel; ' }
        if ($allOk) { Write-Pass 'concurrency_and_idempotent_repeats' }
        else { Write-Fail 'concurrency_and_idempotent_repeats' $detail.Trim() }
    } finally {
        $client.Dispose()
        Remove-TestInstance $inst -RemoveDir
    }
} catch {
    Write-Fail 'concurrency_and_idempotent_repeats' $_.Exception.Message
}

# ------------------------------------------------------------------ gate 5: cleanup
try {
    $problems = [System.Collections.Generic.List[string]]::new()
    $instA = New-TestInstance -ExePath $Exe
    $null = Wait-TestReady $instA
    $themeResp = Send-TestAction $instA 'settings.set' @{ key = 'theme'; value = 'light' }
    if ($themeResp.Status -ne 200) { $problems.Add("settings.set before shutdown returned $($themeResp.Status)") }
    $exitInfo = Close-TestInstance $instA
    if (-not $exitInfo.Exited) { $problems.Add('normal shutdown did not exit within 10s') }
    if ($exitInfo.Code -ne 0) { $problems.Add("normal shutdown exit code $($exitInfo.Code)") }
    if ($exitInfo.Response.Status -ne 200 -or -not $exitInfo.Response.Json.shutting_down) { $problems.Add("shutdown response $($exitInfo.Response.Status)") }
    $deadline = (Get-Date).AddSeconds(2)
    while (-not (Test-PortFree $instA.Port) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 50 }
    if (-not (Test-PortFree $instA.Port)) { $problems.Add("port $($instA.Port) still bound after exit") }
    $gone = $null -eq (Get-Process -Id $instA.Proc.Id -ErrorAction SilentlyContinue)
    if (-not $gone) { $problems.Add("process $($instA.Proc.Id) still exists after exit") }
    $cfgPath = Join-Path $instA.DataDir 'config.json'
    if (-not (Test-Path -LiteralPath $cfgPath)) {
        $problems.Add('config.json was not written into the test data dir')
    } else {
        $cfgText = Get-Content -LiteralPath $cfgPath -Raw -ErrorAction SilentlyContinue
        if ($cfgText -notmatch '"theme":\s*"light"') { $problems.Add('config.json did not persist the theme change') }
    }
    if (-not (Test-Path -LiteralPath (Join-Path $instA.DataDir 'messages.json'))) {
        $problems.Add('messages.json was not flushed into the test data dir on quit')
    }
    $dirA = $instA.DataDir
    Remove-TestInstance $instA -RemoveDir
    if (Test-Path -LiteralPath $dirA) { $problems.Add('normal-exit temp dir could not be removed') }

    # Force-kill: the temp dir stays in %TEMP%, production dir untouched.
    $instB = New-TestInstance -ExePath $Exe
    $null = Wait-TestReady $instB
    Stop-Process -Id $instB.Proc.Id -Force
    $instB.Proc.WaitForExit(5000) | Out-Null
    $dirB = $instB.DataDir
    $tempRoot = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
    if (-not (Test-Path -LiteralPath $dirB)) { $problems.Add('force-killed temp dir unexpectedly disappeared') }
    if (-not ([System.IO.Path]::GetFullPath($dirB).StartsWith($tempRoot, [System.StringComparison]::OrdinalIgnoreCase))) {
        $problems.Add("temp dir is not under %TEMP%: $dirB")
    }
    Remove-TestInstance $instB -RemoveDir
    if (Test-Path -LiteralPath $dirB) { $problems.Add('force-kill temp dir cleanup failed') }

    # No leftover process launched from this test binary.
    $leftovers = @(Get-CimInstance Win32_Process -Filter "Name = 'windows-native.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $Exe) })
    if ($leftovers.Count -gt 0) { $problems.Add("leftover test processes: $($leftovers.ProcessId -join ',')") }

    $prodAfter = Get-DirFingerprint $prodDir
    if ($prodAfter -ne $prodBefore) { $problems.Add('production data dir %APPDATA%\Windows SMS Bridge changed during test-mode gates') }

    if ($problems.Count -gt 0) { Write-Fail 'cleanup_exit_port_temp_and_no_prod_side_effects' ($problems -join '; ') }
    else { Write-Pass 'cleanup_exit_port_temp_and_no_prod_side_effects' }
} catch {
    Write-Fail 'cleanup_exit_port_temp_and_no_prod_side_effects' $_.Exception.Message
}

# ------------------------------------------------------------------ gate 6: release binary
if ($null -ne $ReleasePath) {
    try {
        $problems = [System.Collections.Generic.List[string]]::new()
        $bytes = [System.IO.File]::ReadAllBytes($ReleasePath)
        $ascii = [System.Text.Encoding]::ASCII.GetString($bytes)
        foreach ($marker in @('/test/v1', 'smsbridge-test/1', 'X-SMSBridge-Test-Token', 'test_control_listening', 'test_control_bind_failed')) {
            if ($ascii.Contains($marker)) { $problems.Add("release binary contains '$marker'") }
        }
        # --test-mode must exit 64 without creating a window or touching data.
        $port = Get-FreePort
        $dir = Join-Path ([System.IO.Path]::GetTempPath()) ('smsbridge-release-gate-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        $base = Join-Path ([System.IO.Path]::GetTempPath()) ('smsbridge-release-gate-' + [guid]::NewGuid().ToString('N'))
        $errFile = "$base.err.log"
        $outFile = "$base.out.log"
        $token = [System.Convert]::ToHexString([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
        $saved = @{
            T = $env:SMSBRIDGE_TEST_TOKEN
            P = $env:SMSBRIDGE_TEST_PORT
            D = $env:SMSBRIDGE_TEST_DATA_DIR
        }
        try {
            $env:SMSBRIDGE_TEST_TOKEN = $token
            $env:SMSBRIDGE_TEST_PORT = "$port"
            $env:SMSBRIDGE_TEST_DATA_DIR = $dir
            $proc = Start-Process -FilePath $ReleasePath -ArgumentList '--test-mode' -PassThru `
                -RedirectStandardError $errFile -RedirectStandardOutput $outFile -WindowStyle Hidden
        } finally {
            foreach ($pair in @(@('T', 'SMSBRIDGE_TEST_TOKEN'), @('P', 'SMSBRIDGE_TEST_PORT'), @('D', 'SMSBRIDGE_TEST_DATA_DIR'))) {
                if ($null -eq $saved[$pair[0]]) {
                    Remove-Item "Env:$($pair[1])" -ErrorAction SilentlyContinue
                } else {
                    Set-Item "Env:$($pair[1])" $saved[$pair[0]]
                }
            }
        }
        $exited = $proc.WaitForExit(15000)
        if (-not $exited) {
            $problems.Add('release exe did not exit for --test-mode within 15s')
            try { $proc.Kill() } catch { }
        } else {
            if ($proc.ExitCode -ne 64) { $problems.Add("release --test-mode exit code $($proc.ExitCode), expected 64") }
        }
        $errText = if (Test-Path -LiteralPath $errFile) { Get-Content -LiteralPath $errFile -Raw } else { '' }
        if ($null -eq $errText -or -not $errText.Contains('test_control_unavailable')) {
            $problems.Add("release --test-mode stderr did not contain test_control_unavailable: $errText")
        }
        if ($errText -and $errText.Contains($token)) { $problems.Add('release --test-mode stderr leaked the token') }
        $filesInDir = @(Get-ChildItem -LiteralPath $dir -Force -ErrorAction SilentlyContinue)
        if ($filesInDir.Count -gt 0) { $problems.Add("release --test-mode wrote into the test data dir: $($filesInDir.Name -join ',')") }
        $deadline = (Get-Date).AddSeconds(1)
        while (-not (Test-PortFree $port) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 50 }
        if (-not (Test-PortFree $port)) { $problems.Add("release --test-mode bound port $port") }
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $errFile, $outFile -ErrorAction SilentlyContinue
        if ($problems.Count -gt 0) { Write-Fail 'release_binary_has_no_test_control' ($problems -join '; ') }
        else { Write-Pass 'release_binary_has_no_test_control' }
    } catch {
        Write-Fail 'release_binary_has_no_test_control' $_.Exception.Message
    }
}

# ------------------------------------------------------------------ summary
Write-Host ''
Write-Host ("Gates: {0} failed, {1} skipped" -f $script:Failures.Count, $script:Skipped.Count)
if ($script:Failures.Count -gt 0) {
    foreach ($f in $script:Failures) { Write-Host "  FAIL $f" }
    exit 1
}
exit 0
