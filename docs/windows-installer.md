# Windows setup and validation

## Design and test plan

The v0.1.1 release adds native x64 and x86 Inno Setup executables. The wizard installs the same manifest-verified payload as the ZIP release and invokes `Install.ps1` through `Setup.ps1`. This keeps runtime installation, backup and rollback in one implementation. The setup files and receipt are stored in the dedicated Program Files directory. Windows Apps registers the included uninstaller.

The installation procedure verifies package hashes and Windows architecture, records the previous service state, backs up affected files and API registration values, and starts the installed service. The optional WinUSB task is an explicit choice. Setup preserves detected SDRplay and OpenRSP packages and certificates. Uninstall restores the runtime, refuses to overwrite a file changed after installation, and removes only a matching WinUSB package and certificates created by that setup. Empty runtime directories and API registry keys created by the installation are removed on rollback.

Acceptance checks cover both Windows architectures, package integrity, installation on an SDR-free baseline, API registration, service startup, PnP binding, real receiver acquisition, complete clean-install rollback, and restoration of a previous runtime. USB forwarding and native USB acquisition are measured separately. No development-machine runtime files are replaced during VM tests.

## Test environments

Tested on 20 December 2026 using isolated Hyper-V differencing disks cloned from existing Windows 10 systems. Both guest baselines had no SDRplay service, runtime directory, or API registry registration. The x64 guest was Windows 10 Enterprise Evaluation 22H2, build 19045, with test signing enabled for its USB/IP client. The x86 guest was Windows 10 Pro 22H2, build 19045, with test signing disabled. Tests were performed sequentially with one physical RSP1-compatible receiver (`1DF7:2500`).

The x64 test forwarded the device using usbipd-win and usbip-win2. The x86 test used the signed FabulaTech USB over Network client and server because the available USB/IP client supports x64 only. These transport programs are test infrastructure and are not dependencies of the distributed driver. The temporary server was removed after testing and the host receiver was returned to normal operation.

## Results

| Check | Windows x64 | Windows x86 |
|---|---|---|
| Native setup EXE, including optional WinUSB | Passed | Passed |
| API service running after setup | Passed | Passed |
| WinUSB package staged and receiver PnP status OK | Passed | Passed |
| API 3.15 selection and bulk I/Q acquisition | x64 and x86 clients passed | x86 client passed |
| ISO I/Q acquisition through the USB forwarding bridge | Initialized, zero samples | API initialization failed with code 14 |
| Clean-install uninstall | Service, runtime and both registry views removed | Service, runtime and API registry removed |
| Setup-created WinUSB package and certificates removed | Passed | Passed |
| Upgrade and rollback over v0.1.0 | Not repeated | Passed |
| Rollback refuses a changed payload file and allows retry | Not repeated | Passed |

The x86 upgrade test started with a stopped v0.1.0 service, a distinct API registry value and an existing OpenRSP WinUSB package. Setup installed and started v0.1.1 while preserving the original WinUSB certificates. After intentionally modifying an installed API header, uninstall returned an error, retained the setup receipt and left the service running. Restoring the header allowed uninstall to succeed. The prior service executable hash, stopped state and registry value were recovered; the existing WinUSB package and certificates remained present.

### Receiver acquisition

The following six-second runs used the actual physical RSP1 at 100 MHz and 2 MS/s. Gaps are measured by the client's sample counter. Virtual transport performance is specific to these bridges and test configurations.

| Guest and client | Transport | Mode | Samples received | Effective rate (MS/s) | Reported lost samples |
|---|---|---|---:|---:|---:|
| Windows x64, x64 API | USB/IP | Bulk | 11,612,160 | 1.931 | 462,537 |
| Windows x64, x86 API | USB/IP | Bulk | 11,660,544 | 1.939 | 397,080 |
| Windows x86, x86 API | USB over Network | Bulk | 11,705,904 | 1.951 | 370,350 |

Both forwarding bridges had ISO limitations. After returning the receiver to the development computer, the pre-existing native host stack enumerated the RSP1 and received 12,043,584 samples in ISO and 12,000,240 samples in bulk over separate six-second runs; the benchmark reported zero lost samples in each (eight reset events in ISO). This confirms that the physical receiver remained operational. This separate native check used the host's existing installation. The v0.1.1 binaries were exercised inside the guests.

The VM receiver was forwarded with its firmware already running. All three release images and their manifest were rebuilt and checked offline. Cold ROM-loader re-enumeration through the forwarding bridges and direct physical installation of v0.1.1 on Windows 11 remain open. The local WinUSB catalog certificate is not a Microsoft WHQL signature; the x86 normal-signing guest accepted the binding and acquired data. The x64 guest used test signing for third-party USB/IP transport and does not establish Secure Boot compatibility.

## Fixed issues

- On the USB/IP controller, libusb reported address zero for both the virtual root hub and receiver. The previous bus/address matching selected the hub, producing `libusb_open() -12`. Windows now uses the port chain for an address-zero identity and checks the requested VID/PID before opening. Receiver enumeration and bulk acquisition then succeeded.
- The ZIP guide now explains how to verify the archive and use a process-only PowerShell execution policy. The graphical setup invokes native PowerShell with a process-scoped policy.
- Rollback now records registry key and directory existence, so an SDR-free baseline is restored without empty runtime directories or API keys. Existing nonempty or previously present keys and directories are preserved.
- The stream benchmark now returns failure on a zero-sample run, device removal/failure or API teardown error, including when API initialization succeeds but no I/Q callbacks arrive.
