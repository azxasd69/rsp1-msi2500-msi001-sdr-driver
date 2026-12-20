# RSP1 SDR Driver v0.1.1

Windows setup and virtual USB compatibility update for RSP1-compatible MSi2500/MSi001 SDR receivers.

## What's new

- Native Windows x64 and x86 graphical installers, including optional WinUSB binding and Windows Apps rollback.
- Improved restoration: clean installs remove their newly created empty registry keys and runtime directories during rollback.
- Fixed USB enumeration on virtual controllers reporting the same zero address for the root hub and receiver.
- Stream benchmarks now report failure when acquisition returns no samples or teardown fails.

## Downloads

- **Windows x64 setup EXE:** x64 service, x64/x86 API 3.15 libraries and the three DIAG=1 firmware images.
- **Windows x86 setup EXE:** x86 service and API library, with the same firmware set.
- **Windows ZIPs:** equivalent runtime payloads for manual installation and rollback.
- **Corresponding source:** tagged sources, build instructions and exact libusb 1.0.30 source archive.
- **SHA256SUMS.txt:** SHA-256 digests of the five release binaries and ZIP archives.

## Validation and known limits

Both setup executables passed installation, WinUSB device binding, real RSP1 bulk I/Q acquisition and clean-install rollback in SDR-free Windows 10 x64 and x86 Hyper-V guests. The x86 upgrade from v0.1.0 passed restoration of the previous service executable, stopped state, registry value and WinUSB package. A deliberately modified header was protected by rollback validation, and uninstall succeeded on retry once the header was restored.

Bulk acquisition at 2 MS/s received approximately 1.93–1.95 MS/s over the test USB bridges. ISO did not supply samples through USB/IP on x64 and initialization failed through USB over Network on x86; direct native host acquisition with the pre-existing stack still worked. x64 guest test signing was enabled for its third-party USB/IP client; x86 used normal signing settings. Direct physical installation of the release and cold ROM-loader firmware upload through the virtual USB path remain unverified. Setup and user-mode binaries are unsigned. The optional WinUSB binding uses a locally generated catalog certificate.

See the [installation guide](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.1.1/packaging/windows/INSTALL.md) and [Windows validation report](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.1.1/docs/windows-installer.md).
