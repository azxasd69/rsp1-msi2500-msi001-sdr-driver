# RSP1 SDR Driver v0.2.3 — Windows release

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
