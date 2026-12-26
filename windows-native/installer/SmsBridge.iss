; Windows SMS Bridge - native Windows client installer (Inno Setup 6.x).
;
; Per-user setup: no UAC, no machine-wide state. The build script passes the
; Cargo.toml version as /DAppVersion=<x.y.z> and the output directory as
; /DOutputDir=<path>. Fresh installs go to
;   %LOCALAPPDATA%\Programs\Windows SMS Bridge
; while an existing pre-Inno (NSIS) install is upgraded in place and its old
; uninstall registration/files are migrated away. User data in
; %APPDATA%\Windows SMS Bridge is never in {app} and is never touched here.
;
; Install/upgrade is graceful only: /WAITPID waits for the old app process,
; otherwise a private WM_APP message is posted to the always-present hidden
; anchor window. Timeout aborts before files are changed; install never kills.
; Uninstall (after confirmation) terminates every process whose image lives
; under {app}, waits for it to be signaled, and only then lets Inno delete.

#ifndef AppVersion
  #error "AppVersion must be passed by scripts/build-native.ps1 (/DAppVersion=x.y.z)"
#endif
; Release artifact identity comes from windows-native/release-identity.json.
; build-native.ps1 reads it and passes these three values to ISCC; build.rs
; embeds the same fields for the Rust updater's strict asset-name validation.
; Nothing here defines a second copy of the product token/platform/arch.
#ifndef ArtifactProduct
  #error "ArtifactProduct must come from release-identity.json via build-native.ps1"
#endif
#ifndef ArtifactPlatform
  #error "ArtifactPlatform must come from release-identity.json via build-native.ps1"
#endif
#ifndef ArtifactArchitecture
  #error "ArtifactArchitecture must come from release-identity.json via build-native.ps1"
#endif
; Fixed naming rule: <product>-v<version>-<platform>-<architecture>. The `v`
; is filename-only; AppVersion, PE metadata and manifest `version` stay numeric.
#define ArtifactBaseName ArtifactProduct + "-v" + AppVersion + "-" + ArtifactPlatform + "-" + ArtifactArchitecture

; ---- project identity / contracts -----------------------------------------
#define AppId "{{5DC08276-46E0-449D-954E-ACB627720523}"
#define AppName "Windows SMS Bridge"
#define AppExeName "Windows SMS Bridge.exe"
#define AppPublisher "tiny-andr"
#define AppUrl "https://github.com/tiny-andr/android-agent-sms-bridge"
#ifndef ReleaseFilesDir
  #define ReleaseFilesDir "..\target\release"
#endif
#define SetupIcon "..\assets\icon.ico"
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif
; HKCU\...\Run value written only by the unchecked-by-default autostart task
; and removed again by the uninstaller together with StartupApproved state.
; The command is the app's own "--autostart" boot marker.
#define AutostartValueName "Windows SMS Bridge"
; Keep these three in lockstep with src/platform_win.rs (unit-tested).
#define AppWindowClass "WindowsSmsBridge.InstallerAnchor"
#define AppLivenessMutex "Local\WindowsSmsBridge.Native.SingleInstance"
#define AppExitMessage "$8040"

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}
AppUpdatesURL={#AppUrl}
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} Setup
VersionInfoProductName={#AppName}
; Per-user install: current user's writable Programs folder, no elevation.
; {code:GetDefaultDir} resolves to exactly the following for fresh installs,
; or to the detected legacy NSIS directory when upgrading that install in place.
DefaultDirName={code:GetDefaultDir}
PrivilegesRequired=lowest
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableWelcomePage=no
AllowUNCPath=no
OutputDir={#OutputDir}
; Derived only from the identity file tokens + numeric version. The product
; token keeps the legacy `Windows-SMSBridge-Client-Setup-` prefix, so installed
; pre-Inno NSIS updaters still recognise prefix + .exe; the canonical filename
; adds the mandatory `v` and explicit platform/architecture tokens.
OutputBaseFilename={#ArtifactBaseName}
SetupIconFile={#SetupIcon}
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; [Code] owns the graceful Setup exit handshake and the forced uninstall clean.
CloseApplications=no
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"

[CustomMessages]
english.AutostartTask=Start {#AppName} when Windows starts
chinesesimplified.AutostartTask=开机时自动启动 {#AppName}
japanese.AutostartTask=Windows の起動時に {#AppName} を自動起動する
english.WaitForExitFailed=The running application did not exit in time. Nothing was installed; exit it and run Setup again.
english.AppMustExit=The application did not exit in time. Nothing was installed; exit it (including from the notification area), then run Setup again.
chinesesimplified.WaitForExitFailed=程序没有及时退出，安装已取消，文件未被改动。请正常关闭程序后重新运行安装。
chinesesimplified.AppMustExit=程序没有及时退出，安装已取消，文件未被改动。请先从通知区域退出程序，然后重新运行安装。
japanese.WaitForExitFailed=実行中のアプリが時間内に終了しなかったため、インストールを中止しました。ファイルは変更されていません。アプリを終了してから、もう一度セットアップを実行してください。
japanese.AppMustExit=アプリが時間内に終了しなかったため、インストールを中止しました。ファイルは変更されていません。通知領域を含めてアプリを終了してから、もう一度セットアップを実行してください。
english.UninstallKillFailed=A program running from the installation folder could not be stopped, so uninstall was cancelled. No files were removed.
chinesesimplified.UninstallKillFailed=无法结束正在从安装目录运行的程序，卸载已取消，尚未删除任何文件。
japanese.UninstallKillFailed=インストールフォルダーから実行中のプログラムを終了できなかったため、アンインストールを中止しました。ファイルは削除されていません。

[Tasks]
; Desktop shortcut is checked by default; user may untick it.
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
; Start with Windows is opt-in only (unchecked by default).
Name: "autostart"; Description: "{cm:AutostartTask}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; Only the release executable. It is renamed to the installed product entry.
; The Rust build already embeds icon/tray resources and strips debug symbols.
Source: "{#ReleaseFilesDir}\windows-native.exe"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion

[InstallDelete]
; The retired NSIS uninstaller was named uninstall.exe in the app's own folder.
; Inno writes unins000.exe instead; remove the old one during in-place upgrade.
Type: files; Name: "{app}\uninstall.exe"

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
; Current-user Run only, removed together with the uninstaller. No HKLM.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AutostartValueName}"; ValueData: """{app}\{#AppExeName}"" ""--autostart"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
; Finish-page launch: checked by default, skipped by silent installs.
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent
; Silent self-upgrade relaunch: only when the caller explicitly passed /RELAUNCH=1.
Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Flags: nowait; Check: RelaunchRequested

[Code]
const
  LegacyUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Windows SMS Bridge';
  LegacyVendorKey = 'Software\Windows SMS Bridge';
  LegacyProductKey = 'Software\Windows SMS Bridge\Windows SMS Bridge';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  StartupApprovedRunKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';

type
  { PROCESSENTRY32W as laid out in Inno's 32-bit engine. szExeFile is kept so
    SizeOf matches; cleanup identifies processes by full image path. }
  TProcessEntry32W = record
    dwSize: DWORD;
    cntUsage: DWORD;
    th32ProcessID: DWORD;
    th32DefaultHeapID: DWORD;
    th32ModuleID: DWORD;
    cntThreads: DWORD;
    th32ParentProcessID: DWORD;
    pcPriClassBase: Longint;
    dwFlags: DWORD;
    szExeFile: array[0..259] of Char;
  end;

const
  WM_INSTALLER_GRACEFUL_EXIT = {#AppExitMessage};
  PROCESS_SYNCHRONIZE = $00100000;
  PROCESS_TERMINATE = $0001;
  PROCESS_QUERY_LIMITED_INFORMATION = $1000;
  TH32CS_SNAPPROCESS = $00000002;
  INVALID_HANDLE_VALUE = $FFFFFFFF;
  MAX_EXE_PATH = 1024;
  WAIT_SIGNALED = 0;
  ERROR_INVALID_PARAMETER = 87;
  SELF_UPDATE_WAIT_MS = 120000;
  INTERACTIVE_EXIT_WAIT_MS = 30000;
  KILL_WAIT_MS = 10000;

var
  LegacyChecked: Boolean;
  LegacyDetected: Boolean;
  LegacyInstallDir: String;

{ ---- Legacy NSIS updater command-line shim ------------------------------- }

function HasCommandLineParam(const Wanted: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), Wanted) = 0 then
      Result := True;
end;

{ Installed pre-Inno NSIS builds run a downloaded update as: setup.exe /S,
  then start the old executable path once that command returns. Inno Setup
  has no /S alias, so without this shim the new installer would open an
  interactive wizard instead of migrating silently. When /S is present (and
  the caller did not already use Inno's own silent switch), hand the same
  arguments to a fresh instance of this setup as /S /SILENT /NORESTART, wait
  for that child, and close this bootstrap process without installing from
  it. The build helper's own /SILENT /NORESTART /WAITPID /RELAUNCH=1 call
  never enters this branch.

  The original setup stub cannot be executed directly from inside itself
  (CreateProcess is denied), so cmd.exe is used only to start it again.
  The parent's log switch is dropped: both instances cannot write one log.
  If the launcher itself cannot be created we fall through to the normal
  wizard rather than exiting with nothing installed. }
function InitializeSetup(): Boolean;
var
  I, ResultCode: Integer;
  Arg, ChildArgs, CommandLine: String;
begin
  Result := True;
  if not HasCommandLineParam('/S') then
    Exit;
  if HasCommandLineParam('/SILENT') or HasCommandLineParam('/VERYSILENT') then
    Exit;
  ChildArgs := '';
  for I := 1 to ParamCount do
  begin
    Arg := ParamStr(I);
    if CompareText(Arg, '/S') = 0 then
      Continue;
    if Pos('/LOG=', UpperCase(Arg)) = 1 then
      Continue;
    if Pos(' ', Arg) > 0 then
      Arg := '"' + Arg + '"';
    ChildArgs := ChildArgs + ' ' + Arg;
  end;
  ChildArgs := Trim(ChildArgs) + ' /SILENT /NORESTART';
  CommandLine := '/D /C ""' + ExpandConstant('{srcexe}') + '" ' + ChildArgs + '"';
  Log('Legacy /S: relaunching setup with ' + ChildArgs);
  if Exec(ExpandConstant('{sys}\cmd.exe'), CommandLine, ExpandConstant('{tmp}'), SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    Log('Legacy /S: launcher finished with code ' + IntToStr(ResultCode));
    Result := False;
  end
  else
    Log('Legacy /S: launcher could not be created; continuing with the wizard');
end;

function WinOpenProcess(DesiredAccess: DWORD; InheritHandle: BOOL; ProcessId: DWORD): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WinTerminateProcess(Process: THandle; ExitCode: DWORD): BOOL;
  external 'TerminateProcess@kernel32.dll stdcall';
function WinGetCurrentProcessId: DWORD;
  external 'GetCurrentProcessId@kernel32.dll stdcall';
function WinCreateToolhelp32Snapshot(Flags, ProcessId: DWORD): DWORD;
  external 'CreateToolhelp32Snapshot@kernel32.dll stdcall';
function WinProcess32First(Snapshot: DWORD; var Entry: TProcessEntry32W): BOOL;
  external 'Process32FirstW@kernel32.dll stdcall';
function WinProcess32Next(Snapshot: DWORD; var Entry: TProcessEntry32W): BOOL;
  external 'Process32NextW@kernel32.dll stdcall';
function WinQueryFullProcessImageName(Process: THandle; Flags: DWORD; ExeName: String; var Size: DWORD): BOOL;
  external 'QueryFullProcessImageNameW@kernel32.dll stdcall';
function WinWaitForSingleObject(Handle: THandle; Milliseconds: DWORD): DWORD;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function WinCloseHandle(Handle: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';
function WinPostMessage(Window: HWND; Msg: UINT; WParam: Longint; LParam: Longint): BOOL;
  external 'PostMessageW@user32.dll stdcall';
function WinThreadProcessId(Window: HWND; var ProcessId: DWORD): DWORD;
  external 'GetWindowThreadProcessId@user32.dll stdcall';
function WinGetLastError: DWORD;
  external 'GetLastError@kernel32.dll stdcall';

{ ---- legacy NSIS installation detection / migration --------------------- }

function UnquotePath(Value: String): String;
begin
  Result := Trim(Value);
  if (Length(Result) >= 2) and (Result[1] = '"') and (Result[Length(Result)] = '"') then
    Result := Trim(Copy(Result, 2, Length(Result) - 2));
end;

function NormalizeDir(Value: String): String;
begin
  Result := UnquotePath(Value);
  while (Length(Result) > 3) and ((Result[Length(Result)] = '\') or (Result[Length(Result)] = '/')) do
    Delete(Result, Length(Result), 1);
end;

{ The retired NSIS installer registered HKCU\...\Uninstall\Windows SMS Bridge
  (64-bit view) with quoted InstallLocation and UninstallString. Only a path
  that still contains both its old exe and old uninstall.exe is treated as a
  live legacy installation. Anything else is ignored rather than guessed. }
function DetectLegacyInstall: Boolean;
var
  Location, Uninstall, LocationDir, UninstallDir: String;
begin
  Result := False;
  Location := '';
  Uninstall := '';
  RegQueryStringValue(HKCU64, LegacyUninstallKey, 'InstallLocation', Location);
  RegQueryStringValue(HKCU64, LegacyUninstallKey, 'UninstallString', Uninstall);
  if Trim(Uninstall) = '' then
    Exit;
  UninstallDir := NormalizeDir(ExtractFileDir(UnquotePath(Uninstall)));
  LocationDir := NormalizeDir(Location);
  if LocationDir <> '' then
  begin
    if CompareText(UninstallDir, LocationDir) <> 0 then
      Exit;
  end
  else
    LocationDir := UninstallDir;
  if (LocationDir = '') or (not DirExists(LocationDir)) then
    Exit;
  if not FileExists(AddBackslash(LocationDir) + '{#AppExeName}') then
    Exit;
  if not FileExists(AddBackslash(LocationDir) + 'uninstall.exe') then
    Exit;
  LegacyInstallDir := LocationDir;
  Result := True;
end;

procedure EnsureLegacyChecked;
begin
  if not LegacyChecked then
  begin
    LegacyChecked := True;
    LegacyDetected := DetectLegacyInstall;
  end;
end;

{ Inno evaluates this code constant for the wizard and for silent/default
  directory selection. Fresh installs get the standard per-user Programs
  directory; a detected legacy NSIS install keeps its own folder so the old
  updater's follow-up launch still finds the replaced exe. An explicit /DIR=
  from the caller still overrides this default as usual. }
function GetDefaultDir(Param: String): String;
begin
  EnsureLegacyChecked;
  if LegacyDetected then
  begin
    Result := LegacyInstallDir;
    Log('Legacy NSIS installation detected at ' + Result);
  end
  else
    Result := ExpandConstant('{localappdata}\Programs\{#AppName}');
end;

{ Runs after the new files, shortcuts and Inno registry entry are in place.
  Removes only the old NSIS-owned registrations and exact old files. User data
  under %APPDATA%\Windows SMS Bridge is never referenced here. }
procedure CleanupLegacyInstall;
var
  OldDir, NewDir, OldExe, OldUnins, NewExe, RunValue: String;
  SameDir: Boolean;
begin
  EnsureLegacyChecked;
  if not LegacyDetected then
    Exit;
  OldDir := NormalizeDir(LegacyInstallDir);
  NewDir := NormalizeDir(ExpandConstant('{app}'));
  SameDir := CompareText(OldDir, NewDir) = 0;
  Log('Migrating legacy NSIS installation: old=' + OldDir + ' new=' + NewDir + ' same=' + IntToStr(Ord(SameDir)));

  if not SameDir then
  begin
    OldExe := AddBackslash(OldDir) + '{#AppExeName}';
    OldUnins := AddBackslash(OldDir) + 'uninstall.exe';
    if FileExists(OldExe) then
    begin
      if not DeleteFile(OldExe) then
        Log('Legacy migration: could not remove old exe ' + OldExe);
    end;
    if FileExists(OldUnins) then
    begin
      if not DeleteFile(OldUnins) then
        Log('Legacy migration: could not remove old uninstaller ' + OldUnins);
    end;
    { Only removes the folder if it is now empty; never recursive. }
    RemoveDir(OldDir);

    { Preserve an existing opt-in autostart, but retarget it to the new exe. }
    if RegQueryStringValue(HKCU64, RunKey, '{#AutostartValueName}', RunValue) then
    begin
      if Pos(Lowercase(OldDir), Lowercase(RunValue)) > 0 then
      begin
        NewExe := AddBackslash(NewDir) + '{#AppExeName}';
        RegWriteStringValue(HKCU64, RunKey, '{#AutostartValueName}', '"' + NewExe + '" "--autostart"');
      end;
    end;
    { The old NSIS installer always created a desktop shortcut. If the user
      explicitly unticked the new desktop task during this move, remove the
      stale link; otherwise [Icons] already overwrote it with the new target. }
    if not WizardIsTaskSelected('desktopicon') then
      DeleteFile(ExpandConstant('{autodesktop}\{#AppName}.lnk'));
  end
  else
  begin
    { In-place upgrade: the new exe replaced the old one at the same path.
      Make sure the old NSIS uninstaller is gone too (also in [InstallDelete]). }
    OldUnins := AddBackslash(NewDir) + 'uninstall.exe';
    if FileExists(OldUnins) and (not DeleteFile(OldUnins)) then
      Log('Legacy migration: could not remove old uninstaller ' + OldUnins);
  end;

  { Exactly one uninstall entry must remain: Inno's own AppId entry. Removing
    the old Apps & Features entry is mandatory; fail loudly (letting Inno roll
    back) rather than report success with two entries. }
  if RegKeyExists(HKCU64, LegacyUninstallKey) then
  begin
    if not RegDeleteKeyIncludingSubkeys(HKCU64, LegacyUninstallKey) then
      RaiseException('Could not remove the legacy NSIS uninstall registration.');
  end;
  if RegKeyExists(HKCU64, LegacyProductKey) then
  begin
    if not RegDeleteKeyIncludingSubkeys(HKCU64, LegacyProductKey) then
      Log('Legacy migration: legacy product key was not removed');
  end;
  { Only removes the vendor key when empty; never touches other software. }
  RegDeleteKeyIfEmpty(HKCU64, LegacyVendorKey);
end;

{ ---- Setup: graceful exit only ------------------------------------------ }

function WaitForPidToExit(ProcessId: DWORD; TimeoutMs: DWORD): Boolean;
var
  ProcessHandle: THandle;
  WaitResult: DWORD;
  LastError: DWORD;
begin
  Result := False;
  if ProcessId = 0 then
  begin
    Result := True;
    Exit;
  end;
  ProcessHandle := WinOpenProcess(PROCESS_SYNCHRONIZE, False, ProcessId);
  if ProcessHandle = 0 then
  begin
    LastError := WinGetLastError;
    Result := LastError = ERROR_INVALID_PARAMETER;
    Exit;
  end;
  WaitResult := WinWaitForSingleObject(ProcessHandle, TimeoutMs);
  WinCloseHandle(ProcessHandle);
  Result := WaitResult = WAIT_SIGNALED;
end;

function AskAppToExit(TimeoutMs: DWORD): Boolean;
var
  Window: HWND;
  ProcessId: DWORD;
begin
  Window := FindWindowByClassName('{#AppWindowClass}');
  if Window = 0 then
  begin
    { No anchor. The lifetime mutex, held from before any window is created
      until the process exits, distinguishes "not running" from an old/mid-
      startup instance that cannot be asked to leave. Never guess or kill. }
    Result := not CheckForMutexes('{#AppLivenessMutex}');
    Exit;
  end;
  ProcessId := 0;
  WinThreadProcessId(Window, ProcessId);
  if ProcessId = 0 then
  begin
    Result := not CheckForMutexes('{#AppLivenessMutex}');
    Exit;
  end;
  if not WinPostMessage(Window, WM_INSTALLER_GRACEFUL_EXIT, 0, 0) then
  begin
    Result := False;
    Exit;
  end;
  Result := WaitForPidToExit(ProcessId, TimeoutMs);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  LauncherPid: DWORD;
begin
  Result := '';
  NeedsRestart := False;
  { Self-upgrade: installer started by the verified app with our own PID. It
    is now exiting through quit() -> flush -> close. Wait only, never kill. }
  LauncherPid := StrToIntDef(ExpandConstant('{param:WAITPID|}'), 0);
  if LauncherPid <> 0 then
  begin
    if not WaitForPidToExit(LauncherPid, SELF_UPDATE_WAIT_MS) then
    begin
      Result := CustomMessage('WaitForExitFailed');
      Exit;
    end;
  end;
  { Manual install/upgrade or reinstall: ask whichever instance remains. A
    legacy NSIS build ignores the private message and holds the same mutex; it
    times out here and the user is asked to exit normally before retrying. }
  if not AskAppToExit(INTERACTIVE_EXIT_WAIT_MS) then
    Result := CustomMessage('AppMustExit');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    CleanupLegacyInstall;
end;

{ ---- Uninstall: terminate installed images, then let Inno delete ---------- }

function IsInstalledImage(const ImagePath: String): Boolean;
var
  AppDir: String;
begin
  AppDir := AddBackslash(ExpandConstant('{app}'));
  Result := Pos(Lowercase(AppDir), Lowercase(ImagePath)) = 1;
end;

function TerminateInstalledProcesses: Boolean;
var
  Snapshot: DWORD;
  Entry: TProcessEntry32W;
  CurrentPid: DWORD;
  ProcessHandle: THandle;
  ImagePath: String;
  ImageSize: DWORD;
  EntryName: String;
  FileName: String;
  WaitResult: DWORD;
  LastError: DWORD;
  I: Integer;
begin
  Result := True;
  Snapshot := WinCreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
  if Snapshot = INVALID_HANDLE_VALUE then
  begin
    Log('Uninstall cleanup: CreateToolhelp32Snapshot failed.');
    Result := False;
    Exit;
  end;
  CurrentPid := WinGetCurrentProcessId;
  Entry.dwSize := SizeOf(Entry);
  if WinProcess32First(Snapshot, Entry) then
  begin
    repeat
      if (Entry.th32ProcessID <> 0) and (Entry.th32ProcessID <> CurrentPid) then
      begin
        EntryName := '';
        for I := 0 to 259 do
          if Entry.szExeFile[I] <> #0 then
            EntryName := EntryName + Entry.szExeFile[I];
        ProcessHandle := WinOpenProcess(PROCESS_TERMINATE or PROCESS_SYNCHRONIZE or PROCESS_QUERY_LIMITED_INFORMATION, False, Entry.th32ProcessID);
        if ProcessHandle <> 0 then
        begin
          ImagePath := '';
          ImageSize := MAX_EXE_PATH;
          SetLength(ImagePath, MAX_EXE_PATH);
          if WinQueryFullProcessImageName(ProcessHandle, 0, ImagePath, ImageSize) then
          begin
            SetLength(ImagePath, ImageSize);
            FileName := Lowercase(ExtractFileName(ImagePath));
            if (Copy(FileName, 1, 5) <> 'unins') and IsInstalledImage(ImagePath) then
            begin
              Log('Uninstall cleanup: terminating ' + ImagePath);
              WinTerminateProcess(ProcessHandle, 1);
              WaitResult := WinWaitForSingleObject(ProcessHandle, KILL_WAIT_MS);
              if WaitResult <> WAIT_SIGNALED then
              begin
                Log('Uninstall cleanup: process still alive after termination.');
                Result := False;
              end;
            end;
          end
          else if Lowercase(EntryName) = Lowercase('{#AppExeName}') then
          begin
            Log('Uninstall cleanup: cannot query image path of ' + EntryName);
            Result := False;
          end;
          WinCloseHandle(ProcessHandle);
        end
        else if Lowercase(EntryName) = Lowercase('{#AppExeName}') then
        begin
          LastError := WinGetLastError;
          if LastError <> ERROR_INVALID_PARAMETER then
          begin
            Log('Uninstall cleanup: cannot open ' + EntryName + ' for termination.');
            Result := False;
          end;
        end;
      end;
    until not WinProcess32Next(Snapshot, Entry);
  end;
  WinCloseHandle(Snapshot);
end;

{ No prompt and no early exit request: this runs before the user confirms.
  The forced stop happens after confirmation and before PerformUninstall. }
function InitializeUninstall(): Boolean;
begin
  Result := True;
end;

function RelaunchRequested: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

procedure CurUninstallStepChanged(UninstallStep: TUninstallStep);
begin
  if UninstallStep = usUninstall then
  begin
    if not TerminateInstalledProcesses then
      RaiseException(CustomMessage('UninstallKillFailed'));
    { Only this app's own autostart registrations: current user, same value
      name the installer task and the in-app switch use. User data is kept. }
    RegDeleteValue(HKCU, RunKey, '{#AutostartValueName}');
    RegDeleteValue(HKCU, StartupApprovedRunKey, '{#AutostartValueName}');
  end;
end;
