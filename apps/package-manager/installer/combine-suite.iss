; Inno Setup 6 Unified Installer Recipe for Combine Suite
; Build via: apps/package-manager/installer/build-installer.ps1 -Tool inno

#ifndef SuiteVersion
  #define SuiteVersion "0.7.1"
#endif
#ifndef StageDir
  #define StageDir "stage"
#endif
#ifndef OutputDir
  #define OutputDir "dist"
#endif

[Setup]
AppId={{8F2B34B7-9F1E-4A92-92A1-41D7E218C901}
AppName=Combine Suite
AppVersion={#SuiteVersion}
AppPublisher=Combine Audio
AppPublisherURL=https://github.com/nozinoz/combine-suite
DefaultDirName={localappdata}\Combine
DefaultGroupName=Combine Suite
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Combine-Suite-v{#SuiteVersion}-Setup
SetupIconFile=..\icons\icon.ico
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\bin\package-manager\combine-package-manager.exe

[Types]
Name: "full"; Description: "Full Combine Suite (All 9 Apps)"
Name: "dj"; Description: "DJ Performance & Library (DECKS + Crate + Link + Package Manager)"
Name: "foh"; Description: "FOH Soundbooth (Console + Link + Package Manager)"
Name: "custom"; Description: "Custom installation"; Flags: iscustom

[Components]
Name: "pkgmgr"; Description: "Combine Package Manager (Updater & Hub)"; Types: full dj foh custom; Flags: fixed
Name: "decks"; Description: "DECKS — 4/8-Deck Live Performance & Stems"; Types: full dj
Name: "crate"; Description: "Crate — 100k-Track Library, Forensics & Mashup"; Types: full dj
Name: "console"; Description: "Combine Console — FOH Workstation & Broadcast"; Types: full foh
Name: "link"; Description: "Combine Link — LAN Sync, Pro DJ Link & Mobile Bus"; Types: full dj foh
Name: "assist"; Description: "Combine Assist — Local MCP Set-Prep Co-Pilot"; Types: full
Name: "synth"; Description: "Combine:Forage — Beat Workstation, 16-Sound Groovebox & FX Rack"; Types: full
Name: "trellis"; Description: "Trellis — Controller Cue & BeatTick Studio"; Types: full
Name: "kit"; Description: "Combine Kit — DSP & Stage Link Test Bench"; Types: full

[Tasks]
Name: "startup"; Description: "Start Combine Package Manager silently in system tray with Windows"; GroupDescription: "Background Updates:"; Flags: checkedonce

[Files]
Source: "{#StageDir}\installed.json"; DestDir: "{localappdata}\Combine"; Components: pkgmgr; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#StageDir}\bin\package-manager\*"; DestDir: "{app}\bin\package-manager"; Components: pkgmgr; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageDir}\bin\decks\*"; DestDir: "{app}\bin\decks"; Components: decks; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\bin\crate\*"; DestDir: "{app}\bin\crate"; Components: crate; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\bin\console\*"; DestDir: "{app}\bin\console"; Components: console; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\bin\link\*"; DestDir: "{app}\bin\link"; Components: link; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\bin\assist\*"; DestDir: "{app}\bin\assist"; Components: assist; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\bin\synth\*"; DestDir: "{app}\bin\synth"; Components: synth; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\bin\trellis\*"; DestDir: "{app}\bin\trellis"; Components: trellis; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\bin\kit\*"; DestDir: "{app}\bin\kit"; Components: kit; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist

[Icons]
Name: "{group}\Combine Package Manager"; Filename: "{app}\bin\package-manager\combine-package-manager.exe"; Components: pkgmgr
Name: "{group}\Combine DECKS"; Filename: "{app}\bin\decks\decks.exe"; Components: decks
Name: "{group}\Combine Crate"; Filename: "{app}\bin\crate\crate.exe"; Components: crate
Name: "{group}\Combine Console"; Filename: "{app}\bin\console\console.exe"; Components: console
Name: "{group}\Combine Link"; Filename: "{app}\bin\link\combine-link.exe"; Components: link
Name: "{group}\Combine Assist"; Filename: "{app}\bin\assist\combine-assist.exe"; Components: assist
Name: "{group}\Combine:Forage"; Filename: "{app}\bin\synth\synth.exe"; Components: synth
Name: "{group}\Trellis"; Filename: "{app}\bin\trellis\trellis.exe"; Components: trellis
Name: "{group}\Combine Kit"; Filename: "{app}\bin\kit\combine-kit.exe"; Components: kit

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "CombinePackageManager"; ValueData: """{app}\bin\package-manager\combine-package-manager.exe"" --minimized"; Tasks: startup; Flags: uninsdeletevalue

[Run]
Filename: "{app}\bin\package-manager\combine-package-manager.exe"; Description: "Launch Combine Package Manager"; Flags: nowait postinstall skipifsilent
