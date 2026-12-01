; Orbit Windows installer (Inno Setup 6).
;   scripts\package.ps1 -Apps orbit
; Needs a release build of both binaries first:
;   cargo build --release -p orbit -p orbit-cli
; Installs per user by default (no admin prompt); the first page offers
; "Install for all users" for machine-wide installs. Upgrades in place:
; running copies are closed and restarted after the update.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\..\target\release\orbit-app.exe"
#endif
#define SourceDir ExtractFileDir(SourceExe)
#ifndef Notices
  #error Third-party notices missing: build the installer with scripts\package.ps1, which generates them.
#endif
#define AppName "Orbit"
#define AppExe "Orbit.exe"

[Setup]
; Never change AppId: it is how upgrades find the existing install.
AppId={{EECC38E8-684D-4F32-8403-1F719AF77A65}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Marshall Jarvis (giftedloser)
AppPublisherURL=https://github.com/giftedloser/orbit
AppSupportURL=https://github.com/giftedloser/orbit/issues
AppUpdatesURL=https://github.com/giftedloser/orbit
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} installer
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableReadyPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
WizardStyle=modern
WizardSizePercent=100
SetupIconFile=..\assets\icon\orbit.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir=..\..\..\dist
OutputBaseFilename=Orbit-{#AppVersion}-windows-x64-setup
Compression=lzma2/ultra64
SolidCompression=yes
ChangesEnvironment=yes
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
english.TaskContext=Add "Open in Orbit" to the folder right-click menu
english.TaskPath=Add orbit to PATH (run "orbit ." from any shell)
english.TaskDesktop=Create a desktop shortcut
english.TaskUrl=Open ssh:// and telnet:// links with Orbit
english.GroupIntegration=Integration:
english.LaunchNow=Launch Orbit

[Tasks]
Name: "contextmenu"; Description: "{cm:TaskContext}"; GroupDescription: "{cm:GroupIntegration}"
Name: "addtopath"; Description: "{cm:TaskPath}"; GroupDescription: "{cm:GroupIntegration}"; Flags: unchecked
Name: "urlhandler"; Description: "{cm:TaskUrl}"; GroupDescription: "{cm:GroupIntegration}"; Flags: unchecked
Name: "desktopicon"; Description: "{cm:TaskDesktop}"; GroupDescription: "{cm:GroupIntegration}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
; The `orbit` command gets a folder of its own: its name differs from the
; app's only in case.
Source: "{#SourceDir}\orbit.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "{#Notices}"; DestDir: "{app}"; DestName: "THIRD-PARTY-NOTICES.txt"; Flags: ignoreversion
Source: "..\..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "dev.loserlabs.Orbit"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; Explorer: right-click a folder, or the empty space inside one.
Root: HKA; Subkey: "Software\Classes\Directory\shell\Orbit"; ValueType: string; ValueName: ""; ValueData: "Open in Orbit"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Directory\shell\Orbit"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#AppExe}"",0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\Orbit\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%V"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\Orbit"; ValueType: string; ValueName: ""; ValueData: "Open in Orbit"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\Orbit"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#AppExe}"",0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\Orbit\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%V"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Drive\shell\Orbit"; ValueType: string; ValueName: ""; ValueData: "Open in Orbit"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Drive\shell\Orbit"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#AppExe}"",0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Drive\shell\Orbit\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%V"""; Tasks: contextmenu
; ssh:// and telnet:// links (opt-in: replaces any existing handler). Uninstall
; removes them only while they still open Orbit (see ForgetUrlHandler).
Root: HKA; Subkey: "Software\Classes\ssh"; ValueType: string; ValueName: ""; ValueData: "URL:ssh"; Tasks: urlhandler
Root: HKA; Subkey: "Software\Classes\ssh"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: urlhandler
Root: HKA; Subkey: "Software\Classes\ssh\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"",0"; Tasks: urlhandler
Root: HKA; Subkey: "Software\Classes\ssh\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: urlhandler
Root: HKA; Subkey: "Software\Classes\telnet"; ValueType: string; ValueName: ""; ValueData: "URL:telnet"; Tasks: urlhandler
Root: HKA; Subkey: "Software\Classes\telnet"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: urlhandler
Root: HKA; Subkey: "Software\Classes\telnet\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"",0"; Tasks: urlhandler
Root: HKA; Subkey: "Software\Classes\telnet\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: urlhandler
; App Paths: lets Win+R and Start find "orbit".
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExe}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe}"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchNow}"; Flags: nowait postinstall skipifsilent

[Code]
// PATH handling: add {app}\bin on install when the task is ticked, and always
// remove it again on uninstall.
function EnvKey(): string;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
end;

function EnvRoot(): Integer;
begin
  if IsAdminInstallMode then
    Result := HKEY_LOCAL_MACHINE
  else
    Result := HKEY_CURRENT_USER;
end;

function PathHas(Paths, Dir: string): Boolean;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';') > 0;
end;

procedure AddToPath(Dir: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(EnvRoot(), EnvKey(), 'Path', Paths) then
    Paths := '';
  if PathHas(Paths, Dir) then
    exit;
  if (Paths <> '') and (Copy(Paths, Length(Paths), 1) <> ';') then
    Paths := Paths + ';';
  RegWriteExpandStringValue(EnvRoot(), EnvKey(), 'Path', Paths + Dir);
end;

procedure RemoveFromPath(Dir: string);
var
  Paths: string;
  P: Integer;
begin
  if not RegQueryStringValue(EnvRoot(), EnvKey(), 'Path', Paths) then
    exit;
  Paths := ';' + Paths + ';';
  P := Pos(';' + Uppercase(Dir) + ';', Uppercase(Paths));
  if P = 0 then
    exit;
  Delete(Paths, P, Length(Dir) + 1);
  Paths := Copy(Paths, 2, Length(Paths) - 2);
  RegWriteExpandStringValue(EnvRoot(), EnvKey(), 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    AddToPath(ExpandConstant('{app}\bin'));
end;

// Remove a link handler only if it still opens Orbit: another app may have
// taken it over since.
procedure ForgetUrlHandler(Scheme: string);
var
  Cmd: string;
begin
  if RegQueryStringValue(EnvRoot(), 'Software\Classes\' + Scheme + '\shell\open\command', '', Cmd)
    and (Pos(Uppercase(ExpandConstant('{app}\{#AppExe}')), Uppercase(Cmd)) > 0) then
    RegDeleteKeyIncludingSubkeys(EnvRoot(), 'Software\Classes\' + Scheme);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    ForgetUrlHandler('ssh');
    ForgetUrlHandler('telnet');
  end;
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(ExpandConstant('{app}\bin'));
end;
