#define AppName "mjod"
#define AppPublisher "mjod"
#define AppExeName "mjod.exe"
#define AppVersion "0.1.0"

[Setup]
AppId={{A8B9C2D1-4E5F-4A6B-8C7D-9E0F1A2B3C4D}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
UninstallDisplayName={#AppName}
OutputDir=dist
OutputBaseFilename=mjod-{#AppVersion}-setup
SetupIconFile=
Compression=lzma
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Files]
Source: "target\release\mjod.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\mjod CLI"; Filename: "{app}\{#AppExeName}"
Name: "{commonprograms}\mjod CLI"; Filename: "{app}\{#AppExeName}"

[Registry]
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: "string"; ValueName: "Path"; ValueData: "{olddata};{app}"; Flags: preservestringtype
