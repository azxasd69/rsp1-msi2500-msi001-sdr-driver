# Windows installation — v0.1.0

This distribution provides the SDRplay-compatible API 3.15, Windows service, and OpenRSP-derived MSi2500 8051 firmware with the RSP1 enhancements. It is an independent distribution. The release was compiled and inspected on Windows; the installer, rollback and driver binding have not been exercised on an isolated fresh Windows installation. Recorded receiver tests used an earlier installed stack built from the same driver sources.

## 1. Choose the correct archive

| Archive | Operating system | Included applications' API architectures |
|---|---|---|
| `*-windows-x64.zip` | 64-bit Windows 10/11 (Intel/AMD) | x64 and x86 |
| `*-windows-x86.zip` | 32-bit Windows 10 | x86 |

The x64 package uses an x64 service and includes both client DLLs. The x86 package uses an x86 service. Windows 11 itself is 64-bit. Support for Windows on ARM is outside this release's test scope. Hardware validation in this project has focused on RSP1-compatible receivers based on MSi2500/MSi001 (`USB\\VID_1DF7&PID_2500`).

## 2. Verify and extract

Download the archive and `SHA256SUMS.txt` from the [v0.1.0 release](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.1.0). In Windows PowerShell, compare the result with the corresponding line in the release's checksum file:

```powershell
Get-FileHash .\rsp1-msi2500-msi001-sdr-driver-v0.1.0-windows-x64.zip -Algorithm SHA256
```

Extract the ZIP to a writable local folder. Open PowerShell in that extracted folder and verify all included files:

```powershell
powershell.exe -NoProfile -File .\Verify-Package.ps1
```

The package contains unsigned user-mode executables, source-matched firmware, and the optional upstream WinUSB INF and catalog helper. A checksum verifies file integrity against the published release. Review the source and build instructions if your environment requires a separately approved executable-signing policy.

## 3. Install or update the runtime

Close SDR applications and disconnect the receiver. Open a native Windows PowerShell window using **Run as administrator**. On a 64-bit system use 64-bit PowerShell. Change to the extracted folder.

```powershell
.\Install.ps1 -Action Install
```

This places the runtime files into `%ProgramFiles%\SDRplay`, creates or preserves the `SDRplayAPIService` service at its usual path, and registers the API compatibility values for the client architectures. It backs up overwritten payload files and the affected registry values under `%ProgramData%\RSP1SDRDriver\backups\` and prints the specific backup directory. Save that path for rollback. Existing installations at custom service or API paths are rejected so their configuration can be managed separately. The service must not be disabled during an update.

If the script is blocked by the local PowerShell execution policy, consult your Windows administrator. The default action without parameters is `Verify`; it does not install anything. The installer does not change the USB device binding, code-signing trust settings, or Windows driver-signature enforcement.

## 4. WinUSB device binding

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

## 5. Confirm operation

```powershell
Get-Service SDRplayAPIService
Get-PnpDevice -PresentOnly | Where-Object InstanceId -Like 'USB\VID_1DF7&*'
```

The service should report `Running`. Device Manager should show the receiver with a working WinUSB binding. Launch an SDRplay API 3.15-compatible application, choose the RSP1 device and start a low-rate acquisition. The client DLL architecture must match the application. For an optional read-only API enumeration check, install the matching Python architecture and run (for x64 swap `API\x64` to `API\x86` when using a 32-bit interpreter):

```powershell
python .\tools\enum_rsp.py --dll "$env:ProgramFiles\SDRplay\API\x64\sdrplay_api.dll"
```

The default image set is the DIAG=1 build of firmware for common, RSP1 and RSPduo, stored under `firmware\own` with a SHA-256 manifest. The service may load the image when the receiver re-enumerates. If switching from another stack, reconnect the receiver after completely powering it off. Only RSP1 hardware has been validated by this fork; other included firmware variants have been rebuilt and verified offline. There are known periodic ISO stream gaps on the tested hardware; bulk avoids the observed periodic gap pattern but is not guaranteed lossless.

## 6. Restore the previous installation

Close SDR applications and disconnect the receiver. Use the same extracted package and the exact `BackupDirectory` printed at installation:

```powershell
.\Install.ps1 -Action Restore -BackupDirectory 'C:\ProgramData\RSP1SDRDriver\backups\<your-backup-directory>'
```

Restore checks backup hashes and refuses to replace payload files modified since installation. It restores overwritten files and the saved API registry values, removes files that the release newly placed, and preserves the original service running/stopped state. If the release created the service, Restore removes that registration. Keep the backup until you have verified the previous stack. Do not copy a backup from a different PC or release.

If you explicitly installed the optional OpenRSP WinUSB binding in step 4, the upstream helper can remove its driver packages and certificate with `.\driver\openrsp_winusb.exe uninstall`. This command also affects earlier OpenRSP packages with the same provider identity; use it only if you intend to remove those packages. Keep an existing vendor binding or an existing upstream OpenRSP binding when it is needed by your previous setup. Runtime restoration and USB binding removal are separate actions.

## Source and notices

See `LICENSE`, `LICENSES/LGPL-2.1.txt`, `NOTICE.md` and `SOURCE.md` in the archive. The same release provides the complete corresponding modified source, the exact libusb release source archive and rebuild instructions. Windows' inbox kernel driver is supplied by the operating system.
