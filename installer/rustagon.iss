[Setup]
AppId={{7E2C1B7A-5B0E-4B7E-9C57-8C0B5B0F3A21}
AppName=Rustagon
AppVersion=0.7.0
ChangesEnvironment=yes
DefaultDirName={sd}\rustagon
DisableDirPage=no
DefaultGroupName=Rustagon
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Rustagon-Setup
SetupIconFile=..\app\icons\icon.ico
UninstallDisplayIcon={app}\rustagon.exe
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: desktopicon; Description: "Crear icono en el escritorio"

[Dirs]
; MySQL, PostgreSQL y la app escriben aquí sin ser administrador.
Name: "{app}"; Permissions: users-modify

[InstallDelete]
; Ubicación anterior de Composer
Type: files; Name: "{app}\bin\composer\composer.phar"
Type: files; Name: "{app}\bin\composer\composer.bat"

[Files]
Source: "..\stage\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion
Source: "..\target\release\rustagon.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Rustagon"; Filename: "{app}\rustagon.exe"
Name: "{autodesktop}\Rustagon"; Filename: "{app}\rustagon.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\redist\vc_redist.x64.exe"; Parameters: "/install /quiet /norestart"; StatusMsg: "Instalando Visual C++..."
; Windows preguntará a Rustagon (127.0.0.1) por todo lo que termine en .test
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -Command ""Get-DnsClientNrptRule | Where-Object {{ $_.Namespace -contains '.test' } | Remove-DnsClientNrptRule -Force; Add-DnsClientNrptRule -Namespace '.test' -NameServers '127.0.0.1'; Clear-DnsClientCache"""; Flags: runhidden; StatusMsg: "Activando dominios .test..."
; PostgreSQL se niega a correr como administrador: se abre con el usuario normal.
Filename: "{app}\rustagon.exe"; Description: "Abrir Rustagon"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM rustagon.exe"; Flags: runhidden; RunOnceId: "app"
Filename: "{app}\rustagon.exe"; Parameters: "--stop"; Flags: runhidden; RunOnceId: "services"

Filename: "{app}\rustagon.exe"; Parameters: "--unpath"; Flags: runhidden; RunOnceId: "path"
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -Command ""Get-DnsClientNrptRule | Where-Object {{ $_.Namespace -contains '.test' } | Remove-DnsClientNrptRule -Force"""; Flags: runhidden; RunOnceId: "nrpt"

[UninstallDelete]
Type: files; Name: "{app}\terminal.cmd"
; Solo los enlaces; no borra el contenido al que apuntan.
Type: dirifempty; Name: "{app}\current\php"
Type: dirifempty; Name: "{app}\current\node"
Type: dirifempty; Name: "{app}\current\composer"
Type: dirifempty; Name: "{app}\current\mysql"
Type: dirifempty; Name: "{app}\current\pgsql"

[Code]
// Al actualizar, cerrar la app y los servicios para que no haya archivos en uso.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  // versions.json solo existe en versiones que ya entienden --stop
  if FileExists(ExpandConstant('{app}\versions.json')) then
  begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM rustagon.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Exec(ExpandConstant('{app}\rustagon.exe'), '--stop', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;
