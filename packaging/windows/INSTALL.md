# Windows installation — v0.2.2

This independent distribution provides the SDRplay-compatible API 3.15, Windows service, OpenRSP-derived MSi2500 8051 firmware with RSP1 enhancements and the RSP Service Panel. Setup uses the same PowerShell runtime installation and rollback as the ZIP package. See the [VM validation report](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.1.1/docs/windows-installer.md) for previous-release configurations and limits.

## 1. Choose the correct archive

| Package | Operating system | Included applications' API architectures |
|---|---|---|
| `*-windows-x64-setup.exe` or `*-windows-x64.zip` | 64-bit Windows 10/11 (Intel/AMD) | x64 and x86 |
| `*-windows-x86-setup.exe` or `*-windows-x86.zip` | 32-bit Windows 10 | x86 |

The x64 package uses an x64 service and panel and includes both client DLLs. The x86 package uses an x86 service and panel. Windows 11 itself is 64-bit. Support for Windows on ARM is outside this release's test scope. Hardware validation in this project has focused on RSP1-compatible receivers based on MSi2500/MSi001 (`USB\\VID_1DF7&PID_2500`).

## 2. Install using the setup wizard

1. Download the matching setup EXE and `SHA256SUMS.txt` from the [latest release](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/latest). Compare the executable's SHA-256 using `Get-FileHash` before running it.
2. Close SDR applications and RSP Service Panel, disconnect the receiver and run the executable as administrator.
3. Keep the optional WinUSB task unchecked if the receiver already has a working SDRplay or OpenRSP binding. Select it on a machine that needs WinUSB, after reviewing the local catalog certificate change in section 5.
4. Finish setup and reconnect the receiver. The Start menu entry **RSP1 SDR Driver → RSP Service Panel** opens the included management application. Confirm the service and test the device as described in section 6.

The setup entry appears in Windows Settings → Apps. To restore the saved runtime, disconnect the receiver, close SDR applications and RSP Service Panel, and uninstall **RSP1 SDR Driver**. Setup removes an optional WinUSB package and its certificates only if it created them and they still match the recorded identity. The setup files and log are under `%ProgramFiles%\RSP1 SDR Driver Setup` during installation. A successful rollback retains the runtime backup in `%ProgramData%\RSP1SDRDriver-v2\backups`. If you installed an earlier setup EXE, restore it using its Windows Apps entry before running a new setup.

For unattended runtime-only installation, use `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`. Explicitly append `/TASKS=winusb` for a clean machine that needs the optional binding. Setup and the runtime binaries are unsigned; the release checksum and source are available for inspection.

## 3. Manual ZIP installation — verify and extract

Download the archive and `SHA256SUMS.txt` from the [v0.2.2 release](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.2). In Windows PowerShell, compare the result with the corresponding line in the release's checksum file:

```powershell
Get-FileHash .\rsp1-msi2500-msi001-sdr-driver-v0.2.2-windows-x64.zip -Algorithm SHA256
```

After verifying the checksum, use `Unblock-File` on that ZIP if Windows marked it as a downloaded file. Extract it to a writable local folder. Open native Windows PowerShell in that folder and set a process-only script policy before verification:

```powershell
Set-ExecutionPolicy -Scope Process -ExecutionPolicy RemoteSigned
.\Verify-Package.ps1
```

The package contains unsigned user-mode executables, source-matched firmware, and the optional upstream WinUSB INF and catalog helper. A checksum verifies file integrity against the published release. Review the source and build instructions if your environment requires a separately approved executable-signing policy.

## 4. Install or update the runtime manually

Close SDR applications and RSP Service Panel, and disconnect the receiver. Open a native Windows PowerShell window using **Run as administrator**. On a 64-bit system use 64-bit PowerShell. Change to the extracted folder.

```powershell
.\Install.ps1 -Action Install
```

This places the runtime files into `%ProgramFiles%\SDRplay`, creates or preserves the `SDRplayAPIService` service at its usual path, and registers the API compatibility values for the client architectures. It backs up overwritten payload files (including the panel) and the affected registry values under `%ProgramData%\RSP1SDRDriver-v2\backups\` and prints the specific backup directory. Save that path for rollback. The new backup directory uses protected SYSTEM/Administrators permissions and rejects reparse points, untrusted owners and additional access rules. Earlier-release backup directories are preserved at their original locations. Existing installations at custom service or API paths are rejected so their configuration can be managed separately. The service must not be disabled during an update. Open `%ProgramFiles%\SDRplay\Panel\rsp-service-panel.exe` to launch the panel after the manual installation.

Set the process-only `RemoteSigned` policy in the elevated console as in section 3. If an organizational policy prevents execution, consult your Windows administrator. The default action without parameters is `Verify`; it does not install anything. Runtime installation leaves the USB binding, code-signing trust settings and driver-signature enforcement unchanged.

## 5. WinUSB device binding

Plug in the receiver. If an appropriate WinUSB driver package is already installed (for example the original compatible SDRplay binding or upstream OpenRSP binding), keep it. The API service uses Windows' inbox `winusb.sys` through libusb. The optional helper and INF are included for machines on which an appropriate binding is absent.

From elevated PowerShell:

```powershell
.\driver\openrsp_winusb.exe status
```

If the receiver does not have a compatible WinUSB binding, the upstream OpenRSP helper can create and install a catalog for the supplied INF:

```powershell
.\driver\openrsp_winusb.exe auto .\driver
```

The helper skips installation if it detects SDRplay's package. Otherwise it creates a code-signing certificate on the local PC, adds it to the machine's Root and TrustedPublisher stores, signs the INF catalog, deletes the private key, and installs the package via Windows' driver store. This is a separate, optional trust-store change. Review the [upstream OpenRSP download and installation notes](https://openrsp.dev/downloads) and [WinUSB architecture](https://learn.microsoft.com/windows-hardware/drivers/usbcon/winusb-architecture). Exit code 3 requests a restart; exit code 4 means a detected existing package was kept. The helper is included with its original source and INF. Neither signature enforcement nor Secure Boot should be disabled.

## 6. Confirm operation

```powershell
Get-Service SDRplayAPIService
Get-PnpDevice -PresentOnly | Where-Object InstanceId -Like 'USB\VID_1DF7&*'
```

The service should report `Running`. Device Manager should show the receiver with a working WinUSB binding. Open RSP Service Panel to inspect the service and connected devices. Launch an SDRplay API 3.15-compatible application, choose the RSP1 device and start a low-rate acquisition. The client DLL architecture must match the application. The hardened service may decline logging or configuration writes if an earlier `%ProgramData%\OpenRSP` directory has unsafe permissions or ownership. Preserve existing configuration and have a Windows administrator repair ownership and permissions before enabling writes. For an optional read-only API enumeration check, install the matching Python architecture and run (for x64 swap `API\x64` to `API\x86` when using a 32-bit interpreter):

```powershell
python .\tools\enum_rsp.py --dll "$env:ProgramFiles\SDRplay\API\x64\sdrplay_api.dll"
```

The default image set is the DIAG=1 build of firmware for common, RSP1 and RSPduo, stored under `firmware\own` with a SHA-256 manifest. The service may load the image when the receiver re-enumerates. If switching from another stack, reconnect the receiver after completely powering it off. Only RSP1 hardware has been validated by this fork; other included firmware variants have been rebuilt and verified offline. There are known periodic ISO stream gaps on the tested hardware; bulk avoids the observed periodic gap pattern but is not guaranteed lossless.

## 7. Restore the previous manual ZIP installation

Close SDR applications and RSP Service Panel, and disconnect the receiver. Use the same extracted package and the exact `BackupDirectory` printed at installation:

```powershell
.\Install.ps1 -Action Restore -BackupDirectory 'C:\ProgramData\RSP1SDRDriver-v2\backups\<your-backup-directory>'
```

Restore checks backup hashes and refuses to replace payload files modified since installation. It restores overwritten files and saved API registry values, removes newly created files and empty directories and registry keys, and preserves the original service running/stopped state. If the release created the service, Restore removes that registration. Keep the backup until you have verified the previous stack. Do not copy a backup from a different PC or release.

If you explicitly installed the optional OpenRSP WinUSB binding manually in section 5, the upstream helper can remove its driver packages and certificate with `.\driver\openrsp_winusb.exe uninstall`. This command also affects earlier OpenRSP packages with the same provider identity; use it only if you intend to remove those packages. Keep an existing vendor binding or an existing upstream OpenRSP binding when it is needed by your previous setup. Runtime restoration and USB binding removal are separate actions.

## Source and notices

See `LICENSE`, `LICENSES/LGPL-2.1.txt`, `NOTICE.md` and `SOURCE.md` in the archive. The panel's dependency notices are installed under `Panel\LICENSES`. The same release provides the complete corresponding modified source, the exact libusb release source archive, Cargo crate source archives for both panel targets and rebuild instructions. Windows' inbox kernel driver is supplied by the operating system.
# Data directory on upgrade

v0.2.2 uses protected service data under `C:\ProgramData\OpenRSP`. The updated service refuses existing user-writable directories, files with untrusted owners and unsafe path types. Preserve previous custom notch configuration and logs before upgrading. An administrator may move the existing OpenRSP directory aside, allow the service to create a protected replacement, and restore the notch configuration after verifying trusted ownership and ACLs. See [the security review](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.2/docs/ipc-security-review.md).
