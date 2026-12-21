# Diag/Control IPC v2 and experimental profiles

The enhanced Windows service implements OpenRSP Diag Protocol 1.0 through the local named pipe `\\.\pipe\OpenRSP.Control.v1`. Standard device selection, streaming and updates still use the SDRplay-compatible API 3.15. The wire definitions are in [diag_ipc_v2.h](../sources/openrsp-3.15.2-49-src/include/diag_ipc_v2.h).

## Contract and capabilities

- The fixed 32-byte little-endian header carries version, request ID, opcode, status and payload size. Clients negotiate capabilities with Hello/Welcome.
- Read operations expose service and device snapshots, slot generations, stream and transport counters, firmware diagnostics, configuration, logs and audit records.
- Configuration operations include logging level, notch configuration dry-run/apply, reload and defaults. The log-file path can also be configured.
- The service supports event subscriptions and diagnostic leases associated with connection, slot and generation. Lease expiry or disconnect releases associated state.
- Hardware operations include firmware diagnostic logs, self-test, unlock/lock, register reads/writes, batch access, tuner SPI, EEPROM and ROM-loader reboot. Availability depends on firmware features and slot state.

The Rust panel distinguishes Enhanced mode (successful handshake) and Compatibility mode (legacy API and Windows service queries). Wire layout tests cover C/Rust size and offset compatibility.

## Access model

The current development service rejects remote named-pipe clients and permits authenticated local users to connect and obtain policy level L3 without elevation. Hardware access still follows feature, lease and unlock checks. This access policy is intended for a trusted development workstation. Configuration requests can direct the service to open a log file under its own account; local authorization for privileged file operations needs review before multi-user production deployment.

## Experimental RSP1 profile

Set the profile before streaming using GetExperimental/SetExperimental. The capability bits `extended_experimental` and `extended_fs_over12` advertise support. The profile includes:

| Parameter | Experimental capability |
|---|---|
| Bandwidth | 14 MHz |
| Sample rate | Above 10 to 12.1 MS/s; up to 15.95 MS/s in bulk zero-IF |
| Packet formats | 252, 336, 384, 504 complex/real variants |
| DSP/bridge options | I/Q swap and decimator bypass |
| Tuner options | IF/VCO low-power modes |

The standard profile remains the default. The ceiling is an implementation limit; sustained rate, packet loss and useful RF bandwidth must be established by hardware tests. On one RSP1, an earlier 12 MS/s / 14 MHz bandwidth test recorded 481 blocks and 969,696 samples with 504 samples per packet. The higher ceiling and all format combinations have yet to receive equivalent coverage.

See [the service panel](../tools/service-panel/README.md), [offline tests](../analysis/tests/README.md) and [validation](validation.md).
