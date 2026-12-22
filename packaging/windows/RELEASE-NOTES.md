# RSP1 SDR Driver v0.2.2 — development preview

## Changes in v0.2.2

- New bilingual **Copy tester report** action on Monitoring. It copies installed service version/build, receiver revision, sample rate, decimation, USB mode and counter deltas from a roughly 30-second observed window.
- The report uses an explicit allowlist. It omits serial numbers, process/lease IDs, local paths, raw logs and receiver RF frequency. Unavailable data and insufficient history are marked `unknown`; stream/configuration changes, resets and observation gaps invalidate the comparison.
- The existing local CSV/JSON exports and Diag/Control IPC are unchanged. Service, API, WinUSB helper, and firmware sources are unchanged from v0.2.1; the corresponding unchanged binaries may be carried forward after verifying the previous published checksums and packaging checks.
- Five domain/state test cases were added. Linux domain tests (31) passed, and the complete Rust workspace type-checked for Windows x64/x86 GNU targets. Physical receiver validation and Windows installation/rollback validation of the new stack remain open.

This remains a **prerelease**. Enable auto-refresh, observe a running stream for about 30 seconds, then copy and review the report before sharing. Add Windows and SDR application versions manually in [tester Discussion #1](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/discussions/1). Verify package SHA-256 checksums before installation.

## Previous release context

Native Windows x64 and x86 installers and ZIPs include the SDRplay-compatible API 3.15 service, firmware and RSP Service Panel.

## Changes in v0.2.1

- Reworked the complete Monitoring page with section navigation, aligned receiver and slot details, grouped stream, USB and DSP counters, contextual firmware diagnostics and a localized event list.
- Missing data and firmware queries deferred during streaming are shown explicitly. Monitoring retains read-only observation and the existing diagnostic lease controls.
- Both native panel builds passed all 41 workspace tests per architecture and Clippy. The updated full-page visual pass was interrupted; the service, API and firmware binaries are carried over from v0.2.0.

## Included from v0.2.0

- Bilingual panel with a redesigned live monitoring dashboard, responsive navigation and controls, USB throughput and stream-history tracking. Monitoring works with another application receiving from the device, without taking ownership.
- Hardened local Diag/Control IPC: read-only L0 for ordinary users, administrator-only mutation controls, connection-owned diagnostic leases, protected service file paths and bounded request/queue handling.
- Safer setup backup storage, native management panel for each architecture, corresponding Rust dependency sources and notices.
- Corrected packet-format selection and ADC error propagation. The experimental rate ceiling is temporarily 12.083904 MS/s after a physical rate-transition regression above that range.

## Validation and limits

The source builds for both architectures passed, as did the firmware manifests, 24 DLL export checks, offline C++ diagnostic tests and Rust workspace tests. The panel was also observed while an RSP1 receiver was streaming via the previously installed service. The new binaries have not replaced that service. The 15.95 MS/s experiment exposed an incorrect subsequent sampling rate, so full new-stack hardware and setup/rollback validation remains open. See the [hardware review](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.1/docs/experimental-hardware-review.md) and [security review](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.1/docs/ipc-security-review.md).

The release is a prerelease. Verify SHA-256 checksums before installation. Existing custom OpenRSP data directories may require administrator migration to protected ACLs. See [installation and rollback](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.1/packaging/windows/INSTALL.md).
