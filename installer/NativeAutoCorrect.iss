; Native Auto Correct per-user installer
#define MyAppName "Native Auto Correct"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Native Auto Correct"
#define MyAppExeName "native-auto-correct.exe"

[Setup]
AppId={{8D8A5D7E-72C8-4A92-9E4D-7C8D2E8B41A6}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\Native Auto Correct
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
SetupIconFile=..\assets\NAC-icon.ico
UninstallDisplayIcon={app}\NAC-icon.ico
OutputDir=..\installer-output
OutputBaseFilename=Native-Auto-Correct-Setup-{#MyAppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
CloseApplicationsFilter={#MyAppExeName}
RestartApplications=no
Uninstallable=yes
; Keep the user's settings, dictionaries, personal words, and logs in AppData.

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\dist\native-auto-correct.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\NAC-icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\dictionary.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\words.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\contractions.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\slang.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\typing_typos.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\DICTIONARY-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\NAC-icon.ico"; WorkingDir: "{app}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\NAC-icon.ico"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch Native Auto Correct"; Flags: postinstall nowait skipifsilent
