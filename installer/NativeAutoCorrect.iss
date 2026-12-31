; Native Auto Correct per-user installer
#define MyAppName "Native Auto Correct"
#define MyAppVersion "1.0.0"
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
; AppData is deliberately removed on uninstall. The optional preservation flow exports
; only user-owned vocabulary, learning data, exclusions, and diagnostic logs first.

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


[Code]
var
  KeepPersonalData: Boolean;

function InitializeUninstall: Boolean;
begin
  Result := True;
  KeepPersonalData := False;
  if not UninstallSilent then begin
    case MsgBox(
      'Do you want to save your personal dictionary, You Suck at Typing data, ' +
      'excluded apps and games, and diagnostic/performance logs before removing Native Auto Correct?' + #13#10 + #13#10 +
      'Yes: export that data to your Documents folder, then remove the app and its original data.' + #13#10 +
      'No: remove the app and all of its data.' + #13#10 +
      'Cancel: stop uninstalling.',
      mbConfirmation, MB_YESNOCANCEL
    ) of
      IDYES: KeepPersonalData := True;
      IDNO: KeepPersonalData := False;
      IDCANCEL: Result := False;
    end;
  end;
end;

function CopyIfPresent(const SourceFile, DestFile: String): Boolean;
begin
  Result := True;
  if FileExists(SourceFile) then begin
    ForceDirectories(ExtractFileDir(DestFile));
    Result := FileCopy(SourceFile, DestFile, False);
  end;
end;

function ExportLogFiles(const SourceDir, DestDir, Pattern: String): Boolean;
var
  FindRec: TFindRec;
  SourceFile, DestFile: String;
begin
  Result := True;
  if FindFirst(SourceDir + '\' + Pattern, FindRec) then begin
    try
      repeat
        if (FindRec.Attributes and FILE_ATTRIBUTE_DIRECTORY) = 0 then begin
          SourceFile := SourceDir + '\' + FindRec.Name;
          DestFile := DestDir + '\' + FindRec.Name;
          ForceDirectories(DestDir);
          if not FileCopy(SourceFile, DestFile, False) then
            Result := False;
        end;
      until not FindNext(FindRec);
    finally
      FindClose(FindRec);
    end;
  end;
end;

function SavePersonalData: Boolean;
var
  DataDir, ExportDir, RestoreDir, LogsDir: String;
begin
  DataDir := ExpandConstant('{userappdata}\Native Auto Correct');
  ExportDir := ExpandConstant('{userdocs}\Native Auto Correct Uninstall Backup');
  RestoreDir := ExportDir + '\Backup';
  LogsDir := ExportDir + '\Logs';
  Result := True;

  if not CopyIfPresent(DataDir + '\personal_words.txt', RestoreDir + '\personal_words.txt') then Result := False;
  if not CopyIfPresent(DataDir + '\personal.txt', RestoreDir + '\personal.txt') then Result := False;
  if not CopyIfPresent(DataDir + '\rejected.txt', RestoreDir + '\rejected.txt') then Result := False;
  if not CopyIfPresent(DataDir + '\stats.tsv', RestoreDir + '\stats.tsv') then Result := False;
  if not CopyIfPresent(DataDir + '\corrected_words.tsv', RestoreDir + '\corrected_words.tsv') then Result := False;
  if not CopyIfPresent(DataDir + '\excluded_apps.txt', RestoreDir + '\excluded_apps.txt') then Result := False;
  if not ExportLogFiles(DataDir, LogsDir, 'diagnostics-*.log') then Result := False;
  if not ExportLogFiles(DataDir, LogsDir, 'performance-*.log') then Result := False;

  if Result then begin
    ForceDirectories(ExportDir);
    SaveStringToFile(
      ExportDir + '\README.txt',
      'Native Auto Correct personal-data export' + #13#10 + #13#10 +
      'Your personal vocabulary, correction feedback and statistics, excluded apps and games, ' +
      'and diagnostic/performance logs were saved here.' + #13#10 + #13#10 +
      'To restore the supported personal data after reinstalling, copy the included Backup folder ' +
      'into %APPDATA%\Native Auto Correct, replacing the Backup folder if prompted, then use ' +
      'Tools > Restore in Native Auto Correct. To restore logs, copy the files from Logs into the ' +
      'same Native Auto Correct data folder.' + #13#10 + #13#10 +
      'Application settings were intentionally not preserved so a fresh install starts clean.',
      False
    );
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir, LegacyDir: String;
begin
  if CurUninstallStep = usPostUninstall then begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Native Auto Correct');
    DataDir := ExpandConstant('{userappdata}\Native Auto Correct');
    LegacyDir := ExpandConstant('{userappdata}\TypoFix');

    if KeepPersonalData then begin
      if SavePersonalData then begin
        DelTree(DataDir, True, True, True);
        DelTree(LegacyDir, True, True, True);
        MsgBox(
          'Your selected personal data was saved to:' + #13#10 +
          ExpandConstant('{userdocs}\Native Auto Correct Uninstall Backup') + #13#10 + #13#10 +
          'Application files, settings, and the original data folders have been removed.',
          mbInformation, MB_OK
        );
      end else begin
        MsgBox(
          'Native Auto Correct could not export all selected personal data. ' +
          'To avoid losing it, the original data folders were left in place:' + #13#10 +
          DataDir + #13#10 + LegacyDir,
          mbError, MB_OK
        );
      end;
    end else begin
      DelTree(DataDir, True, True, True);
      DelTree(LegacyDir, True, True, True);
    end;
  end;
end;
