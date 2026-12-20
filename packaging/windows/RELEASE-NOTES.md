# RSP1 SDR Driver v0.1.0

First public Windows binary release of the independent OpenRSP-derived RSP1 driver and firmware for MSi2500/MSi001 receivers.

## Downloads

- **Windows x64:** x64 service, x64 and x86 API 3.15 client libraries, and the complete DIAG=1 firmware set.
- **Windows x86:** x86 service and API library, with the same firmware set.
- **Corresponding source:** tagged project sources and the exact libusb 1.0.30 source archive, with rebuild instructions.
- **SHA256SUMS.txt:** SHA-256 digests of the three ZIP archives. Each runtime ZIP also contains an internal manifest.

Both runtime ZIPs contain an English installation guide, package verifier, backup/restore installation script, optional OpenRSP WinUSB helper and INF, API headers, and license notices.

## Highlights

- C++20 with scalar, SSE2 and AVX2 runtime dispatch for x86 and x64.
- Diagnostic USB transport, sample-gap telemetry and improved 8051 firmware recovery.
- Default-enabled zero-IF spur notch bank with 231 frequency entries and a configurable off switch.

## Validation and known limits

Windows x64 and x86 service and DLL builds, the 24-export API ABI, firmware hashes, archive contents and offline tests are checked. The WinUSB helper is built from the upstream source and its command-line usage is checked. Receiver experiments on one RSP1-compatible unit are documented in the repository. This release's installer, registry restoration and WinUSB binding have not been tested end-to-end on an isolated fresh Windows installation. Periodic ISO gaps and smaller bulk gaps are still being investigated. The user-mode binaries are unsigned; the optional WinUSB helper is separate from runtime installation and uses a locally generated catalog certificate if invoked. The intended hardware test target is RSP1-compatible MSi2500/MSi001. Other firmware images are included for compatibility and verified offline.

See [INSTALL.md](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.1.0/packaging/windows/INSTALL.md) and [validation](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.1.0/docs/validation.md).
