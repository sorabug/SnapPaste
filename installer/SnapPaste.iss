; SnapPaste Windows Installer Script (Inno Setup 6)
; Supports both Windows x64 and Windows ARM64 via /DAppArch, /DInnoArch, /DAppExePath

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#ifndef AppArch
  #define AppArch "x64"
#endif

#ifndef InnoArch
  #define InnoArch "x64compatible"
#endif

#ifndef AppExePath
  #define AppExePath "..\target\release\SnapPaste.exe"
#endif

#define AppName "SnapPaste"
#define AppPublisher "SnapPaste"
#define AppExeName "SnapPaste.exe"

[Setup]
AppId={{8F6A5E9B-4C2B-4E1C-9D38-7A2F5B4E19C0}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Per-user install by default (no UAC admin prompt required); user can still choose All Users
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed={#InnoArch}
ArchitecturesInstallIn64BitMode={#InnoArch}
OutputDir=..\dist
OutputBaseFilename=SnapPaste-v{#AppVersion}-{#AppArch}-Setup
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
AppMutex=Local\SnapPasteSingleInstance

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式 / Create a desktop shortcut"; GroupDescription: "附加选项 / Additional tasks:"; Flags: unchecked
Name: "autostart"; Description: "登录 Windows 时自动启动 / Launch SnapPaste at login"; GroupDescription: "附加选项 / Additional tasks:"; Flags: unchecked

[Files]
Source: "{#AppExePath}"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SnapPaste"; ValueData: """{app}\{#AppExeName}"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExeName}"; Description: "立即启动 SnapPaste / Launch SnapPaste now"; Flags: nowait postinstall skipifsilent
