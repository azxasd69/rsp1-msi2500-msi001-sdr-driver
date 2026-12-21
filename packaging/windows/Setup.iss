[Setup]
AppId=RSP1SDRDriver
AppName=RSP1 SDR Driver ({#Arch})
AppVersion={#Version}
AppPublisher=RSP1 SDR Driver project
AppPublisherURL=https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver
DefaultDirName={autopf}\RSP1 SDR Driver Setup
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
UsePreviousAppDir=no
UsePreviousTasks=no
PrivilegesRequired=admin
SetupArchitecture={#Arch}
ArchitecturesAllowed={#Arch}os
#if Arch == "x64"
ArchitecturesInstallIn64BitMode=x64os
#endif
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename={#OutputName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
UninstallLogging=yes
AppMutex=RSP1SDRDriverSetup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "winusb"; Description: "Install WinUSB on a machine without an existing binding (creates a local trusted catalog certificate)"; Flags: unchecked

[Files]
Source: "{#Package}\*"; DestDir: "{app}\package"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\RSP1 SDR Driver\RSP Service Panel"; Filename: "{autopf}\SDRplay\Panel\rsp-service-panel.exe"; WorkingDir: "{autopf}\SDRplay\Panel"

[UninstallDelete]
Type: files; Name: "{app}\setup-state.json"
Type: files; Name: "{app}\setup.log"
Type: files; Name: "{app}\package\driver\openrsp_winusb.cat"

[Code]
var
  RestartNeeded: Boolean;

function InitializeSetup(): Boolean;
begin
  Result := not FileExists(ExpandConstant('{autopf}\RSP1 SDR Driver Setup\setup-state.json'));
  if not Result then
    SuppressibleMsgBox('Restore the previous setup through Windows Apps before installing again.', mbError, MB_OK, IDOK);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if CompareText(ExpandConstant('{app}'), ExpandConstant('{autopf}\RSP1 SDR Driver Setup')) <> 0 then
    Result := 'Setup must use the dedicated Program Files directory to keep the rollback receipt and payload together.';
end;

procedure InitializeWizard();
begin
  WizardForm.WelcomeLabel2.Caption :=
    'Install the API service, compatible client libraries, firmware and RSP Service Panel for RSP1 receivers.' + #13#10#13#10 +
    'Close SDR applications and the Service Panel, and unplug the receiver before continuing. Setup saves the previous runtime for rollback.';
end;

function RunSetupAction(Action, Extra: String): Integer;
var
  Params: String;
begin
  Params := '-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "' +
    ExpandConstant('{app}\package\Setup.ps1') + '" -Action ' + Action + ' ' + Extra;
  if not Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    Params, ExpandConstant('{app}\package'), SW_HIDE, ewWaitUntilTerminated, Result) then
    Result := -1;
  Log('Runtime setup action ' + Action + ' returned ' + IntToStr(Result));
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Extra: String;
  Code: Integer;
begin
  if CurStep <> ssPostInstall then exit;
  Extra := '';
  if WizardIsTaskSelected('winusb') then Extra := '-WinUsb';
  Code := RunSetupAction('Install', Extra);
  if Code = 3 then RestartNeeded := True
  else if Code <> 0 then begin
    if FileExists(ExpandConstant('{app}\setup-state.json')) then
      SuppressibleMsgBox('Runtime installed. WinUSB setup needs attention. Review setup.log in the setup folder.', mbInformation, MB_OK, IDOK)
    else
      RaiseException('Runtime installation failed. Review setup.log in the setup folder before retrying.');
  end;
end;

function NeedRestart(): Boolean;
begin
  Result := RestartNeeded;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
begin
  if CurUninstallStep <> usUninstall then exit;
  Code := RunSetupAction('Restore', '');
  if Code = 3 then RestartNeeded := True
  else if Code = 11 then
    SuppressibleMsgBox('The previous runtime was restored. The WinUSB binding was modified after setup and was preserved.', mbInformation, MB_OK, IDOK)
  else if Code <> 0 then begin
    SuppressibleMsgBox('Restore did not complete. Review setup.log and retry. Setup files and rollback information were preserved.', mbError, MB_OK, IDOK);
    Abort;
  end;
end;

function UninstallNeedRestart(): Boolean;
begin
  Result := RestartNeeded;
end;
