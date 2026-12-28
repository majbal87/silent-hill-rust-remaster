; The Windows installer, made of the packed folder (tools/pack-installer-windows.sh gives App, Name, Version, Out, OutName,
; Day, Time).
; For this player alone and never an administrator: the app goes into the player's own programs folder, with a Start menu
; entry. Settings > Apps starts the app's own question (keep the saves or remove everything: "--uninstall",
; app/src/uninstall.rs); the app then starts this installer's own remover for its files (uninstaller.txt,
; app/src/uninstall_program.rs). The player's saves, settings and prepared game are never touched from here.

[Setup]
; (The app's identity in Windows, the same for every version: a new one goes over the old.)
AppId=SilentHillRustRemaster
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
VersionInfoVersion={#Version}
VersionInfoDescription={#Name}
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
UsePreviousAppDir=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile={#SourcePath}\AppIcon.ico
UninstallDisplayIcon={app}\{#Name}.exe
UninstallDisplayName={#Name}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; (Every file carries the commit's day, not the hour it was packed: two builds of one commit make the same setup file.)
TimeStampsInUTC=yes
TouchDate={#Day}
TouchTime={#Time}
OutputDir={#Out}
OutputBaseFilename={#OutName}
; (A running game is asked to close before its files are replaced.)
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: desktop; Description: "Put a shortcut on the desktop"; Flags: unchecked

[InstallDelete]
; (What an earlier version carried and this one does not. Only in a folder that is this game's already: the player may
; have chosen one that holds other things, with an "inside" or "licences" of their own.)
Type: filesandordirs; Name: "{app}\inside"; Check: GameIsHere
Type: filesandordirs; Name: "{app}\licences"; Check: GameIsHere
Type: files; Name: "{app}\programs.pack"; Check: GameIsHere

[Files]
Source: "{#App}\*"; Excludes: "\programs.pack"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion touch
#if FileExists(App + "\programs.pack")
Source: "{#App}\programs.pack"; DestDir: "{app}"; Flags: nocompression ignoreversion touch
#endif

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Name}.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Name}.exe"; WorkingDir: "{app}"; Tasks: desktop

[Run]
Filename: "{app}\{#Name}.exe"; Description: "Start the game"; Flags: postinstall nowait skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\uninstaller.txt"

[Code]
{ The folder chosen holds this game: its program, and the list of its files that names it (tools/pack-app-windows.sh). }
function GameIsHere: Boolean;
var
  Files: TArrayOfString;
  I: Integer;
begin
  Result := False;
  if FileExists(ExpandConstant('{app}\{#Name}.exe')) and LoadStringsFromFile(ExpandConstant('{app}\app-files.txt'), Files) then
    for I := 0 to GetArrayLength(Files) - 1 do
      if CompareText(Trim(Files[I]), '{#Name}.exe') = 0 then
        Result := True;
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Key: String;
begin
  if Step = ssPostInstall then begin
    { The app's own Uninstall is told which program takes its files away, and what to tell it. }
    if not SaveStringToFile(ExpandConstant('{app}\uninstaller.txt'),
      ExtractFileName(ExpandConstant('{uninstallexe}')) + #13#10 + '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' + #13#10, False) then
      RaiseException('uninstaller.txt could not be written');
    { Settings > Apps asks the app's own question first. }
    Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#SetupSetting("AppId")}_is1';
    RegWriteStringValue(HKCU, Key, 'UninstallString', ExpandConstant('"{app}\{#Name}.exe" --uninstall'));
  end;
end;
