; 闪墨 (Scribolt) Windows Inno Setup 6 安装脚本
; 支持简体中文 / English 双语、免管理员/全局安装、右键菜单、Windows 默认应用与 65+ 文件类型关联

#define MyAppName "闪墨 (Scribolt)"
#define MyAppShortName "Scribolt"
#define MyAppVersion "0.1.4"
#define MyAppPublisher "Scribolt"
#define MyAppExeName "scribolt.exe"
#define MyAppProgId "Scribolt.Document"
#define MyAppAssocDesc "闪墨 (Scribolt) 文档"

[Setup]
AppId={{B47E6B7D-8E5D-4C6B-9B31-51E2E8D64A90}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL=https://github.com/liu1185616638/scribolt
AppSupportURL=https://github.com/liu1185616638/scribolt/issues
AppUpdatesURL=https://github.com/liu1185616638/scribolt/releases
DefaultDirName={autopf}\{#MyAppShortName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Scribolt-Setup-{#MyAppVersion}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
ChangesEnvironment=yes
CloseApplications=force
RestartApplications=no
ShowLanguageDialog=auto
UsePreviousAppDir=yes
UsePreviousGroup=yes
UsePreviousTasks=yes
UsePreviousLanguage=yes
UsePreviousPrivileges=yes
DisableDirPage=auto
DisableProgramGroupPage=auto

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Default.isl,Languages\ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
chinesesimplified.TaskDesktop=创建桌面快捷方式
chinesesimplified.TaskContextMenu=添加到资源管理器右键菜单（“用闪墨 (Scribolt) 打开”）
chinesesimplified.TaskFileAssoc=在 Windows「打开方式 / 默认应用」中注册闪墨（仅注册，不修改系统默认打开方式）
chinesesimplified.TaskAddToPath=添加到 PATH 环境变量（可在命令行运行 scribolt）
chinesesimplified.ContextMenuLabel=用闪墨 (Scribolt) 打开
chinesesimplified.LaunchAfterInstall=立即启动 闪墨 (Scribolt)
chinesesimplified.GroupAdditional=附加功能：
chinesesimplified.UpgradePromptTitle=确认关闭并更新 闪墨 (Scribolt)
chinesesimplified.UpgradePromptBody=检测到您已安装 闪墨 (Scribolt)，将沿用之前的安装路径与选项配置，自动关闭旧版本并完成升级。
chinesesimplified.UpgradeButton=关闭并更新(&U)

english.TaskDesktop=Create a desktop shortcut
english.TaskContextMenu=Add "Open with Scribolt" to Explorer context menu
english.TaskFileAssoc=Register Scribolt in Windows "Open With / Default Apps" (register only, keeps current defaults)
english.TaskAddToPath=Add to PATH (run `scribolt` from terminal)
english.ContextMenuLabel=Open with Scribolt
english.LaunchAfterInstall=Launch Scribolt
english.GroupAdditional=Additional integration:
english.UpgradePromptTitle=Close & Update Scribolt
english.UpgradePromptBody=An existing Scribolt installation was detected. This update will reuse your previous settings, close Scribolt if running, and upgrade automatically.
english.UpgradeButton=Close & Update(&U)

[Tasks]
Name: "desktopicon"; Description: "{cm:TaskDesktop}"; GroupDescription: "{cm:GroupAdditional}"
Name: "contextmenu"; Description: "{cm:TaskContextMenu}"; GroupDescription: "{cm:GroupAdditional}"
Name: "fileassoc"; Description: "{cm:TaskFileAssoc}"; GroupDescription: "{cm:GroupAdditional}"
Name: "addtopath"; Description: "{cm:TaskAddToPath}"; GroupDescription: "{cm:GroupAdditional}"

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"
Name: "{group}\卸载 {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchAfterInstall}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#MyAppExeName}"; Flags: nowait skipifnotsilent; Check: ShouldRelaunchAfterSilentUpdate

[Registry]
; 1. App Paths: 允许 Win+R 直接输入 scribolt 启动
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#MyAppExeName}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#MyAppExeName}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; 2. 资源管理器所有文件右键菜单：“用闪墨 (Scribolt) 打开”
Root: HKA; Subkey: "Software\Classes\*\shell\OpenWithScribolt"; ValueType: string; ValueName: ""; ValueData: "{cm:ContextMenuLabel}"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\*\shell\OpenWithScribolt"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\*\shell\OpenWithScribolt\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

; 3. ProgID 与 Applications 注册（打开方式列表 & 默认应用）
Root: HKA; Subkey: "Software\Classes\{#MyAppProgId}"; ValueType: string; ValueName: ""; ValueData: "{#MyAppAssocDesc}"; Tasks: fileassoc; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#MyAppProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: fileassoc
Root: HKA; Subkey: "Software\Classes\{#MyAppProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: fileassoc

Root: HKA; Subkey: "Software\Classes\Applications\{#MyAppExeName}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#MyAppName}"; Tasks: fileassoc; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#MyAppExeName}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: fileassoc
Root: HKA; Subkey: "Software\Classes\Applications\{#MyAppExeName}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: fileassoc

; 4. Windows 10/11 系统“默认应用”注册（RegisteredApplications + Capabilities）
Root: HKA; Subkey: "Software\Scribolt\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#MyAppName}"; Tasks: fileassoc; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Scribolt\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "闪墨 · AI 原生文本编辑器 — 极速编辑，让每一行文字拥有智能。"; Tasks: fileassoc
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Scribolt"; ValueData: "Software\Scribolt\Capabilities"; Tasks: fileassoc; Flags: uninsdeletevalue

; 5. 仅在 Applications\SupportedTypes 与 Capabilities\FileAssociations 中注册支持的格式
;    （不写入扩展名的默认 ProgID 或 OpenWithProgids，绝不篡改系统当前默认打开方式）
#define RegExt(str Ext) \
  "Root: HKA; Subkey: ""Software\Scribolt\Capabilities\FileAssociations""; ValueType: string; ValueName: """ + Ext + """; ValueData: """ + MyAppProgId + """; Tasks: fileassoc; Flags: uninsdeletevalue" + NewLine + \
  "Root: HKA; Subkey: ""Software\Classes\Applications\" + MyAppExeName + "\SupportedTypes""; ValueType: string; ValueName: """ + Ext + """; ValueData: """"; Tasks: fileassoc; Flags: uninsdeletevalue"

; 文本、文档与配置
#emit RegExt(".txt")
#emit RegExt(".md")
#emit RegExt(".markdown")
#emit RegExt(".log")
#emit RegExt(".json")
#emit RegExt(".jsonc")
#emit RegExt(".jsonl")
#emit RegExt(".yaml")
#emit RegExt(".yml")
#emit RegExt(".toml")
#emit RegExt(".ini")
#emit RegExt(".cfg")
#emit RegExt(".conf")
#emit RegExt(".env")
#emit RegExt(".xml")
#emit RegExt(".csv")
#emit RegExt(".tsv")
#emit RegExt(".diff")
#emit RegExt(".patch")

; 编程语言与脚本
#emit RegExt(".rs")
#emit RegExt(".py")
#emit RegExt(".js")
#emit RegExt(".jsx")
#emit RegExt(".mjs")
#emit RegExt(".cjs")
#emit RegExt(".ts")
#emit RegExt(".tsx")
#emit RegExt(".html")
#emit RegExt(".htm")
#emit RegExt(".css")
#emit RegExt(".scss")
#emit RegExt(".less")
#emit RegExt(".vue")
#emit RegExt(".svelte")
#emit RegExt(".c")
#emit RegExt(".h")
#emit RegExt(".cpp")
#emit RegExt(".cc")
#emit RegExt(".hpp")
#emit RegExt(".cs")
#emit RegExt(".java")
#emit RegExt(".kt")
#emit RegExt(".go")
#emit RegExt(".rb")
#emit RegExt(".php")
#emit RegExt(".swift")
#emit RegExt(".zig")
#emit RegExt(".lua")
#emit RegExt(".sql")
#emit RegExt(".sh")
#emit RegExt(".bash")
#emit RegExt(".zsh")
#emit RegExt(".ps1")
#emit RegExt(".bat")
#emit RegExt(".cmd")
#emit RegExt(".graphql")
#emit RegExt(".proto")

; Office、PDF 与图片预览
#emit RegExt(".xlsx")
#emit RegExt(".xls")
#emit RegExt(".xlsm")
#emit RegExt(".xlsb")
#emit RegExt(".ods")
#emit RegExt(".docx")
#emit RegExt(".doc")
#emit RegExt(".odt")
#emit RegExt(".rtf")
#emit RegExt(".pptx")
#emit RegExt(".pdf")
#emit RegExt(".png")
#emit RegExt(".jpg")
#emit RegExt(".jpeg")
#emit RegExt(".webp")
#emit RegExt(".gif")
#emit RegExt(".bmp")
#emit RegExt(".ico")
#emit RegExt(".tiff")

[Code]
const
  MyUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{B47E6B7D-8E5D-4C6B-9B31-51E2E8D64A90}_is1';

function IsUpgrade(): Boolean;
begin
  Result :=
    RegKeyExists(HKEY_CURRENT_USER, MyUninstallKey) or
    RegKeyExists(HKEY_LOCAL_MACHINE, MyUninstallKey);
end;

function ShouldRelaunchAfterSilentUpdate(): Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := False;
  // On upgrade, reuse previous install dir, start menu group, and tasks automatically
  // without nagging the user to re-pick desktop shortcut / context menu / PATH checkboxes.
  if IsUpgrade() then
  begin
    if (PageID = wpSelectDir) or (PageID = wpSelectProgramGroup) or (PageID = wpSelectTasks) then
      Result := True;
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if IsUpgrade() and (CurPageID = wpReady) then
  begin
    WizardForm.PageNameLabel.Caption := ExpandConstant('{cm:UpgradePromptTitle}');
    WizardForm.ReadyLabel.Caption := ExpandConstant('{cm:UpgradePromptBody}');
    WizardForm.NextButton.Caption := ExpandConstant('{cm:UpgradeButton}');
  end;
end;

function EnvRootKey: Integer;
begin
  if IsAdminInstallMode then
    Result := HKEY_LOCAL_MACHINE
  else
    Result := HKEY_CURRENT_USER;
end;

function EnvSubKey: string;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
end;

procedure AddDirToPath(Dir: string);
var
  OldPath, UpperOld, UpperDir: string;
begin
  if not RegQueryStringValue(EnvRootKey, EnvSubKey, 'Path', OldPath) then
    OldPath := '';
  UpperOld := ';' + Uppercase(OldPath) + ';';
  UpperDir := ';' + Uppercase(Dir) + ';';
  if Pos(UpperDir, UpperOld) = 0 then
  begin
    if (Length(OldPath) > 0) and (OldPath[Length(OldPath)] <> ';') then
      OldPath := OldPath + ';';
    OldPath := OldPath + Dir;
    RegWriteExpandStringValue(EnvRootKey, EnvSubKey, 'Path', OldPath);
  end;
end;

procedure RemoveDirFromPath(Dir: string);
var
  OldPath, NewPath, Part: string;
  P: Integer;
begin
  if not RegQueryStringValue(EnvRootKey, EnvSubKey, 'Path', OldPath) then
    Exit;
  NewPath := '';
  while Length(OldPath) > 0 do
  begin
    P := Pos(';', OldPath);
    if P = 0 then
    begin
      Part := OldPath;
      OldPath := '';
    end
    else
    begin
      Part := Copy(OldPath, 1, P - 1);
      Delete(OldPath, 1, P);
    end;
    if (Length(Part) > 0) and (CompareText(Part, Dir) <> 0) then
    begin
      if Length(NewPath) > 0 then
        NewPath := NewPath + ';';
      NewPath := NewPath + Part;
    end;
  end;
  RegWriteExpandStringValue(EnvRootKey, EnvSubKey, 'Path', NewPath);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    AddDirToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveDirFromPath(ExpandConstant('{app}'));
end;
