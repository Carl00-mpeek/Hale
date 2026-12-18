; Hale kurulum dosyası (Inno Setup 6.3+). tools\setup.ps1 derler.
; Yönetici izni istemez: kullanıcının klasörüne kurulur, çünkü hale.ini
; Hale.exe'nin yanına yazılır.

#ifndef Version
  #error Sürüm verilmedi: tools\setup.ps1 ile derle
#endif

[Setup]
AppId={{6C1E0B52-7A0D-4B7E-9C53-2F8B1D4E7A90}
AppName=Hale
AppVersion={#Version}
AppVerName=Hale {#Version}
AppPublisher=Carl00-mpeek
AppPublisherURL=https://github.com/Carl00-mpeek/Hale
AppSupportURL=https://github.com/Carl00-mpeek/Hale/issues
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Hale
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
CloseApplications=no
ShowLanguageDialog=auto
WizardStyle=modern
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\Hale.exe
OutputDir={#Out}
OutputBaseFilename=Hale-Setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
en.StillOpen=Hale is still running. Right-click its tray icon, choose Çıkış (Exit) and try again.
tr.StillOpen=Hale hâlâ açık. Tepsideki simgesine sağ tıkla, Çıkış'ı seç ve yeniden dene.
en.DropSettings=Delete your Hale settings (LED layout and port) too?
tr.DropSettings=Hale ayarların (LED dizilimi ve port) da silinsin mi?

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Out}\Hale.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Hale"; Filename: "{app}\Hale.exe"
Name: "{autodesktop}\Hale"; Filename: "{app}\Hale.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Hale.exe"; Description: "{cm:LaunchProgram,Hale}"; Flags: nowait postinstall skipifsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

// Açık Hale'yi kapatır; kapandıysa (ya da açık değilse) True döner.
function CloseHale: Boolean;
var
  Wnd: HWND;
  I: Integer;
begin
  Wnd := FindWindowByClassName('HaleWindow');
  if Wnd <> 0 then
    PostMessage(Wnd, $0010, 1, 0);
  for I := 1 to 50 do
  begin
    if not CheckForMutexes('Hale.Single') then
      Break;
    Sleep(100);
  end;
  Result := not CheckForMutexes('Hale.Single');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not CloseHale then
    Result := CustomMessage('StillOpen');
end;

function InitializeUninstall: Boolean;
begin
  Result := CloseHale;
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillOpen'), mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Cmd: String;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  // Başlangıçta açılma kaydı yalnızca bu kuruluma aitse silinir.
  if RegQueryStringValue(HKCU, RunKey, 'Hale', Cmd) then
    if Pos(Lowercase(ExpandConstant('{app}\Hale.exe')), Lowercase(Cmd)) > 0 then
      RegDeleteValue(HKCU, RunKey, 'Hale');
  if FileExists(ExpandConstant('{app}\hale.ini')) then
    if SuppressibleMsgBox(CustomMessage('DropSettings'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DeleteFile(ExpandConstant('{app}\hale.ini'));
end;
