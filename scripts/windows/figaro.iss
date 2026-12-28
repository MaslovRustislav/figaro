[Setup]
AppId=Figaro.Windows
AppName=Figaro
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\Figaro
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=Figaro-{#Version}-windows-x64-setup
SetupIconFile={#BuildDir}\figaro.ico
UninstallDisplayIcon={app}\figaro.ico

[Files]
Source: "{#BuildDir}\figaro.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BuildDir}\Figaro Desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BuildDir}\figaro-hear.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BuildDir}\hearing\*"; DestDir: "{app}\hearing"; Flags: ignoreversion
Source: "{#BuildDir}\figaro.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Figaro"; Filename: "{app}\Figaro Desktop.exe"; WorkingDir: "{app}"; IconFilename: "{app}\figaro.ico"
Name: "{userdesktop}\Figaro"; Filename: "{app}\Figaro Desktop.exe"; WorkingDir: "{app}"; IconFilename: "{app}\figaro.ico"
