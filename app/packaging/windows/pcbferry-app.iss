; pcbferry-app's Windows installer (Inno Setup 6), built by ../package.sh:
;   ISCC /DAppVersion=X.Y.Z /DSourceDir=<the packaged folder> /DIconFile=<pcbferry.ico> pcbferry-app.iss
; Installs for the current user (no administrator needed) into
; %LOCALAPPDATA%\Programs\pcbferry, with a Start menu entry and an uninstaller.

#ifndef AppVersion
  #error AppVersion is not defined
#endif
#ifndef SourceDir
  #error SourceDir is not defined
#endif

[Setup]
AppId={{5E4160AA-090B-4BD1-8F2F-A8A1C58F0710}
AppName=pcbferry
AppVersion={#AppVersion}
AppVerName=pcbferry {#AppVersion}
AppPublisher=pcbferry
AppPublisherURL=https://github.com/MrCloudy2/pcbferry
AppSupportURL=https://github.com/MrCloudy2/pcbferry/issues
AppUpdatesURL=https://github.com/MrCloudy2/pcbferry/releases
DefaultDirName={autopf}\pcbferry
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=pcbferry-app-windows-x86_64-setup
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\pcbferry-app.exe
UninstallDisplayName=pcbferry
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[InstallDelete]
; An update replaces the engine whole
Type: filesandordirs; Name: "{app}\engine"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\pcbferry"; Filename: "{app}\pcbferry-app.exe"
Name: "{autodesktop}\pcbferry"; Filename: "{app}\pcbferry-app.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\pcbferry-app.exe"; Description: "{cm:LaunchProgram,pcbferry}"; Flags: nowait postinstall skipifsilent
