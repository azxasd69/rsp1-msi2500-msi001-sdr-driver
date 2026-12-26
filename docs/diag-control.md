# Diag/Control IPC v2 and experimental profiles

The enhanced Windows service implements OpenRSP Diag Protocol 1.1 through the local named pipe `\\.\pipe\OpenRSP.Control.v1`. Standard device selection, streaming and updates still use the SDRplay-compatible API 3.15. The wire definitions are in [diag_ipc_v2.h](../sources/openrsp-3.15.2-49-src/include/diag_ipc_v2.h).

## Snapshot compatibility

A client requests bit 24 (`DIAG_CAP_OVERLOAD_DIAG`) in Hello's `desired_features`. The service appends the 80-byte overload section to the 712-byte v1.0 device snapshot only on that connection. With the bit clear the service returns the original prefix and clears the section flag. The panel accepts exactly 712 or 792 bytes. It checks the section mask and valid flag before displaying levels. Standard API events and the SDRplay-compatible ABI keep their existing layouts.

## Contract and capabilities

- The fixed 32-byte little-endian header carries version, request ID, opcode, status and payload size. Clients negotiate capabilities with Hello/Welcome.
- Read operations expose service and device snapshots, slot generations, stream and transport counters, firmware diagnostics, configuration, logs and audit records.
- Configuration operations include logging level, notch configuration dry-run/apply, reload and defaults. The log-file path can also be configured.
- The service supports event subscriptions and diagnostic leases associated with connection, slot and generation. Lease expiry or disconnect releases associated state.
- Hardware operations include firmware diagnostic logs, self-test, unlock/lock, register reads/writes, batch access, tuner SPI, EEPROM and ROM-loader reboot. Availability depends on firmware features and slot state.

The Rust panel distinguishes Enhanced mode (successful handshake) and Compatibility mode (legacy API and Windows service queries). Wire layout tests cover C/Rust size and offset compatibility.

## Access model

Authenticated local clients receive L0 read-only access. Elevated administrators can obtain L3. Hardware operations also require a lease owned by the requesting connection and the current slot generation. Privileged file paths are limited to protected service data. See [the security review](ipc-security-review.md) for upgrade notes and residual legacy IPC exposure.

## USB transfer mode

The API client chooses the USB transport before initializing the stream. The default is Bulk (alternate setting 3). The panel reports the negotiated mode on Monitoring. The offline experimental packet format selector is independent of USB mode.

When the receiver is available, a developer with the Windows x64 API installed can run the short ISO benchmark from the repository root:

```powershell
pwsh -NoProfile -File scripts/bench-baseline.ps1 -Mode iso -Rates 6000000 -Seconds 30
```

The benchmark takes exclusive control for its run. To observe an existing stream, use Monitoring alone. When reporting transfer results, include the actual mode, sample rate and counter deltas. Compatibility with a given USB controller must be measured on that machine.

## Experimental RSP1 profile

Set the profile before streaming using GetExperimental/SetExperimental. The `extended_experimental` capability advertises profile support. The higher-rate capability `extended_fs_over12` is temporarily disabled following the [hardware review](experimental-hardware-review.md). The profile includes:

| Parameter | Experimental capability |
|---|---|
| Bandwidth | 14 MHz |
| Sample rate | Above 10 to 12.083904 MS/s; higher-rate laboratory path temporarily restricted |
| Packet formats | 252, 336, 384, 504 complex/real variants |
| DSP/bridge options | I/Q swap and decimator bypass |
| Tuner options | IF/VCO low-power modes |

The standard profile remains the default. One 12 MS/s / 14 MHz profile run produced 11.992 MS/s over eight seconds. A later test at 15.95 MS/s exposed a persistent rate-transition problem; the new service restricts rates above 12.083904 MS/s pending physical revalidation.

See [the service panel](../tools/service-panel/README.md), [offline tests](../analysis/tests/README.md) and [validation](validation.md).
