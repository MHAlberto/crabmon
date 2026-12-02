#ifndef AppVersion
  #error Supply /DAppVersion through xtask
#endif
#ifndef StageDir
  #error Supply /DStageDir through xtask
#endif

[Setup]
AppId={{5F8C3BCD-9D6B-49BA-90D8-374BFA430DB2}
AppName=CrabMon
AppVersion={#AppVersion}
AppPublisher=CrabMon project
DefaultDirName={localappdata}\Programs\CrabMon
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\CrabMon.exe
PrivilegesRequired=lowest
MinVersion=10.0
SetupArchitecture=x64
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
ChangesAssociations=yes
CloseApplications=no
RestartApplications=no
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
VersionInfoVersion={#AppVersion}
VersionInfoDescription=CrabMon Setup
VersionInfoCompany=CrabMon project
VersionInfoCopyright=Copyright CrabMon contributors
VersionInfoProductName=CrabMon
SetupIconFile=crabmon.ico
OutputBaseFilename=CrabMon-Setup-{#AppVersion}-win-x64
#ifdef CrabMonAuthenticode
SignTool=crabmon
SignedUninstaller=yes
#endif

[Languages]
Name: english; MessagesFile: compiler:Default.isl
Name: spanish; MessagesFile: compiler:Languages\Spanish.isl

[CustomMessages]
english.AddOpenWith=Offer CrabMon in Open with for .gb, .gbc and .gba
spanish.AddOpenWith=Ofrecer CrabMon en Abrir con para .gb, .gbc y .gba

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
Name: fileassoc; Description: "{cm:AddOpenWith}"; Flags: unchecked

[Files]
Source: "{#StageDir}\CrabMon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\CrabMonUpdater.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace skipifsourcedoesntexist
Source: "{#StageDir}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\CrabMon"; Filename: "{app}\CrabMon.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\CrabMon"; Filename: "{app}\CrabMon.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\CrabMon.ROM"; ValueType: string; ValueData: "Cartridge ROM for CrabMon"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\CrabMon.ROM\DefaultIcon"; ValueType: string; ValueData: """{app}\CrabMon.exe"",0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\CrabMon.ROM\shell\open\command"; ValueType: string; ValueData: """{app}\CrabMon.exe"" --open ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.gb\OpenWithProgids"; ValueType: string; ValueName: "CrabMon.ROM"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.gbc\OpenWithProgids"; ValueType: string; ValueName: "CrabMon.ROM"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.gba\OpenWithProgids"; ValueType: string; ValueName: "CrabMon.ROM"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
