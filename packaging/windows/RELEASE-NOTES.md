# RSP1 SDR Driver v0.2.4 — Windows release

## What's new in v0.2.4

- **[Custom API installations](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues/3).** RSP Service Panel checks `Install_Dir` in both registry views before inferring a location from the service. It preserves version folders like `APIs\v3.15` and uses the DLL matching the panel's architecture. Refresh retries the search and displays the file that loaded.
- **DLL error 126.** If the API file exists, the panel now flags a possible missing dependency. It also distinguishes a bad image or architecture mismatch and tries other eligible candidates. Elevated sessions check permissions on additional installation paths.
- **Windows service builds.** CMake resolves the MinGW target compiler's static winpthreads archive and checks a timed wait during configuration. Build verification rejects dynamic MinGW runtime dependencies. [Toolchain troubleshooting](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.4/docs/development.md#mingw-static-thread-runtime)

## Choose a Windows package

| Operating system | Setup including the control panel | ZIP including the control panel |
| --- | --- | --- |
| Windows 10/11 x64 | [x64 installer](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.4/rsp1-msi2500-msi001-sdr-driver-v0.2.4-windows-x64-setup.exe) | [x64 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.4/rsp1-msi2500-msi001-sdr-driver-v0.2.4-windows-x64.zip) |
| Windows 10 x86 | [x86 installer](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.4/rsp1-msi2500-msi001-sdr-driver-v0.2.4-windows-x86-setup.exe) | [x86 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.4/rsp1-msi2500-msi001-sdr-driver-v0.2.4-windows-x86.zip) |

**Testing issue #3 with an existing API installation?** Extract the ZIP for your Windows architecture and launch `payload\Panel\rsp-service-panel.exe` as a standard user. Check the API DLL path and API version on **Service**. This lets you test discovery without installing or restarting a service. Please [report your result in #3](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues/3).

For a full upgrade, check [SHA256SUMS.txt](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.4/SHA256SUMS.txt) and follow [installation and rollback](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.4/packaging/windows/INSTALL.md). Both installers are unsigned. The x64 package includes both x64 and x86 API client DLLs.

## Verification

Each architecture passed 57 Rust tests and six offline C++ suites. Both panels found an RSP1 via the existing service. Isolated registry tests loaded project DLLs from a versioned directory on x64 and x86. The vendor installation in #3 still needs confirmation. Firmware uses the same DIAG=1 build settings as v0.2.3.

## Changes in v0.2.3

- **Custom API installations ([#3](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues/3)).** The standard-user panel reads the vendor's `Install_Dir` from both Windows registry views and looks for the DLL matching its own architecture. Elevated sessions retain restricted DLL discovery.
- **Hardware access.** Commands now check the slot generation and this panel's active lease. A lease change clears stale unlock and confirmation state. The service log distinguishes USB open failures from hardware preparation failures. The panel explains why RSP1B cannot apply an experimental RSP1/RSP1A profile.
- **Monitoring.** The receiver page now shows live RMS, peaks, clipping counters and gain limits alongside the existing tester report. Read-only monitoring works during reception. Older clients receive the original snapshot layout.
- **Validation.** Windows x64 and x86 builds, firmware manifests, API exports, six offline C++ suites and 54 Rust tests per architecture passed. Both panel self-tests detected an RSP1 with the previously installed service. The maintainer also confirmed operation with a physical receiver. The RSP1B USB preparation error still needs a follow-up from the tester. Installer upgrade and rollback were not retested for this release.

Use the panel on **Monitoring** to copy a tester report after about 30 seconds. For a failed diagnostic lease, include the model, panel architecture, failing operation and the relevant service log line after removing identifying details.

## Changes in v0.2.2

- New bilingual **Copy tester report** action on Monitoring. It copies installed service version/build, receiver revision, sample rate, decimation, USB mode and counter deltas from a roughly 30-second observed window.
- The report uses an explicit allowlist. It omits serial numbers, process/lease IDs, local paths, raw logs and receiver RF frequency. Unavailable data and insufficient history are marked `unknown`; stream/configuration changes, resets and observation gaps invalidate the comparison.

## Changes in v0.2.1

- Reworked the complete Monitoring page with section navigation, aligned receiver and slot details, grouped stream, USB and DSP counters, contextual firmware diagnostics and a localized event list.
- Missing data and firmware queries deferred during streaming are shown explicitly. Monitoring retains read-only observation and the existing diagnostic lease controls.
- Both native panel builds passed all 41 workspace tests per architecture and Clippy. The updated full-page visual pass was interrupted; the service, API and firmware binaries are carried over from v0.2.0.

## Included from v0.2.0

- Bilingual panel with a redesigned live monitoring dashboard, responsive navigation and controls, USB throughput and stream-history tracking. Monitoring works with another application receiving from the device, without taking ownership.
- Hardened local Diag/Control IPC: read-only L0 for ordinary users, administrator-only mutation controls, connection-owned diagnostic leases, protected service file paths and bounded request/queue handling.
- Safer setup backup storage, native management panel for each architecture, corresponding Rust dependency sources and notices.
- Corrected packet-format selection and ADC error propagation. The experimental rate ceiling is temporarily 12.083904 MS/s after a physical rate-transition regression above that range.

## Earlier validation and limits (v0.2.1)

The source builds for both architectures passed, as did the firmware manifests, 24 DLL export checks, offline C++ diagnostic tests and Rust workspace tests. The panel was also observed while an RSP1 receiver was streaming via the previously installed service. The new binaries have not replaced that service. The 15.95 MS/s experiment exposed an incorrect subsequent sampling rate, so full new-stack hardware and setup/rollback validation remains open. See the [hardware review](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.1/docs/experimental-hardware-review.md) and [security review](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.1/docs/ipc-security-review.md).

Verify SHA-256 checksums before installation. Existing custom OpenRSP data directories may require administrator migration to protected ACLs. See [installation and rollback](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.3/packaging/windows/INSTALL.md).
