#ifndef AppVersion
  #define AppVersion "0.0.2"
#endif
#ifndef ArchLabel
  #define ArchLabel "x64"
#endif
#ifndef TargetTriple
  #define TargetTriple "x86_64-pc-windows-msvc"
#endif

[Setup]
AppId={{8A4E2F10-4B1C-4E91-9A2E-7C6B9D1A5F01}
AppName=Sparrow Browser
AppVersion={#AppVersion}
AppPublisher=Sparrow Browser Contributors
AppPublisherURL=https://github.com/llcwebit/Sparrow-Browser
DefaultDirName={autopf}\Sparrow Browser
DefaultGroupName=Sparrow Browser
OutputDir=..\dist
OutputBaseFilename=SparrowBrowser-Setup-{#ArchLabel}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
CloseApplications=yes
#if ArchLabel == "x64"
ArchitecturesInstallIn64BitMode=x64compatible
#endif

[Languages]
Name: "ukrainian"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\{#TargetTriple}\release\sparrow-browser.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\locales\*.json"; DestDir: "{app}\locales"; Flags: ignoreversion

[Icons]
Name: "{group}\Sparrow Browser"; Filename: "{app}\sparrow-browser.exe"
Name: "{autodesktop}\Sparrow Browser"; Filename: "{app}\sparrow-browser.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\SparrowHTML"; ValueType: string; ValueName: ""; ValueData: "Sparrow Browser HTML Document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\SparrowHTML\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\sparrow-browser.exe"" ""%1"""
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Sparrow Browser"; ValueData: "Software\Clients\StartMenuInternet\SparrowBrowser\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\SparrowBrowser\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "SparrowHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\SparrowBrowser\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "SparrowHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\SparrowBrowser\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "SparrowHTML"

[Code]
function IsWebView2Installed(): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version)
    or RegQueryStringValue(HKCU, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  if (CurStep = ssPostInstall) and (not IsWebView2Installed()) then
  begin
    if FileExists(ExpandConstant('{app}\MicrosoftEdgeWebView2Setup.exe')) then
      Exec(ExpandConstant('{app}\MicrosoftEdgeWebView2Setup.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;

[Run]
Filename: "{app}\sparrow-browser.exe"; Description: "{cm:LaunchProgram,Sparrow Browser}"; Flags: nowait postinstall skipifsilent
