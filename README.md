<p align="center">
  <img src="tools/service-panel/crates/panel-app/assets/icon.png" width="100" alt="RSP Service Panel icon">
</p>

<h1 align="center">RSP1 SDR Driver</h1>
<p align="center"><strong>Open-source Windows driver, firmware and control panel for MSi2500 + MSi001 SDR receivers</strong></p>

<p align="center">
  <a href="https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.3"><img src="https://img.shields.io/badge/preview-v0.2.3-2563eb" alt="v0.2.3 preview"></a>
  <a href="docs/validation.md"><img src="https://img.shields.io/badge/Windows-x64%20%7C%20x86-0078d4" alt="Windows x64 and x86"></a>
  <a href="https://openrsp.dev/"><img src="https://img.shields.io/badge/OpenRSP-3.15.2--49-2563eb" alt="Based on OpenRSP 3.15.2-49"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-2ea44f" alt="GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="#download">Download</a> ·
  <a href="#rsp-service-panel">Control panel</a> ·
  <a href="#installation">Installation</a> ·
  <a href="#validation">Validation</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/discussions">Community</a>
</p>

RSP1 SDR Driver is an independent fork of [OpenRSP](https://openrsp.dev/) for receivers based on the Mirics MSi2500 USB bridge and MSi001 tuner. It provides an SDRplay API 3.15-compatible Windows service, 8051 firmware, optimized I/Q processing and a desktop application for monitoring and diagnosing the receiver while SDR software is running.

## Download

**v0.2.3 — development preview**

| Operating system | Setup installer | Manual package |
| --- | --- | --- |
| Windows 10/11, 64-bit (Intel/AMD) | [Download x64 EXE](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.3/rsp1-msi2500-msi001-sdr-driver-v0.2.3-windows-x64-setup.exe) | [x64 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.3/rsp1-msi2500-msi001-sdr-driver-v0.2.3-windows-x64.zip) |
| Windows 10, 32-bit | [Download x86 EXE](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.3/rsp1-msi2500-msi001-sdr-driver-v0.2.3-windows-x86-setup.exe) | [x86 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.3/rsp1-msi2500-msi001-sdr-driver-v0.2.3-windows-x86.zip) |

[Release notes and all files](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.3) · [SHA-256 checksums](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.3/SHA256SUMS.txt) · [Corresponding source](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.3/rsp1-msi2500-msi001-sdr-driver-v0.2.3-corresponding-source.zip)

Both packages include the service, API libraries, firmware and native RSP Service Panel. The x64 package also includes the 32-bit client API for x86 SDR applications.

> **Release status:** v0.2.3 fixes API discovery for custom installations and adds overload monitoring alongside the tester report. The service and panel have been tested offline. Physical receiver validation of this service and installer rollback testing are pending. [v0.1.1](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.1.1) is the earlier release with documented Windows 10 x64/x86 VM installation, bulk reception and rollback results.

## RSP Service Panel

A native Rust desktop application for Windows x64 and x86 with a dark theme, Russian and English interfaces and adjustable 80–150% scaling. The panel runs as a separate user process, performs service queries in the background and remembers its window size, language, scaling and auto-refresh preference.

**Live monitoring remains available when the receiver is already in use by another application, including SDR++.** With the enhanced service, read-only diagnostics can observe the current stream without selecting the receiver, acquiring a hardware lease or interrupting reception.

### 1. Service

- Inspect the Windows service state, process ID, executable path, installed API DLL and API version.
- Read the debug override, file-log and notch configuration paths, and the tail of the service's file log.
- See the negotiated diagnostics protocol, service build, capabilities and authorization level. A service PID mismatch is reported when detected.
- Start, stop, restart or resume the service when Windows grants the necessary permissions. Stop and restart actions require confirmation.

### 2. Device

- Discover receivers, inspect their identity and select or release an available device through the standard SDRplay API 3.15.
- Read and set RF center frequency, sample rate, bandwidth, IF, gain reduction, LNA state, AGC, oscillator mode, decimation, DC/IQ correction, frequency correction (ppm) and supported ADS-B settings.
- Start, update and stop a test acquisition, with live callback counts for received blocks and samples and API events such as gain changes and overload notifications.
- When another application owns the receiver, the enhanced service's slot table can report its identity, owner PID and streaming state even if the standard API reports no free devices.

### 3. Monitoring

The fully redesigned v0.2.1 page has direct navigation between five sections, compact tables, explanatory tooltips and expandable diagnostic details.

| Section | Live information |
| --- | --- |
| Overview | Reception state; hardware RF center and configured sample rate; USB throughput calculated from successive snapshots; delivered blocks/s; cumulative missing samples and losses in the latest interval; host CPU load and physical RAM usage |
| Receiver & slots | Present and occupied slots, serial numbers, hardware and slot generation, owner PID, lease state, RF bandwidth, IF, gain reduction, LNA, AGC, DC/IQ correction and frequency correction |
| Stream, USB & DSP | Received, delivered, dropped and discarded blocks; sequence discontinuities and missing samples; read errors; bulk/ISO mode and alternate setting; submitted, completed and retired USB transfers; bytes queued/dropped, overflows, realignments, detailed ISO packet statistics and USB completion codes; available DSP timings and notch activity |
| Firmware | Firmware identity and advertised features, cached SPI timeouts, EP0 stalls, EEPROM errors, EP1 underruns, reset/suspend/resume counters; detailed register state, firmware counters and firmware log when stopped and supported |
| Events | Recent localized service events with severity and component/topic information |

The four live charts track received blocks/s, delivered blocks/s, sequence gaps and ISO packet errors over the last 120 snapshots at approximately one-second intervals. History resets when the monitored stream changes or counters restart.

The configured sample rate describes the service setting. USB throughput is computed from queued-byte counters. These measurements help investigate transport and DSP behavior during reception. DSP timing is shown when profiling has collected data. Direct firmware queries are deferred during reception to avoid interfering with the active stream.

**Parallel monitoring workflow**

1. Start receiving in SDR++ or another SDRplay API 3.15-compatible application.
2. Open RSP Service Panel and check that Service reports **Enhanced** mode.
3. Open Monitoring, select the occupied receiver slot and enable auto-refresh.
4. Watch the stream trends and sample-gap counters while reception continues. Export a snapshot for later comparison if needed.

**Custom API location.** In a standard user session the panel checks both views of `HKLM\SOFTWARE\SDRplay\Service\API` for `Install_Dir` after the service directory. The x64 build uses `x64` and the x86 build uses `x86`. For an elevated panel, install the API next to the registered service under `API` or in its standard Program Files location.

**Overload and signal level** shows RMS and peak levels in dBFS, clipping counts and gain settings for a live stream. The service measures complete raw blocks before DC correction. Repeated clipping takes priority over a high level. The front-end warning requires both gain reduction limits and a sustained high level. It is an estimate based on digital samples. A legacy service can still supply the other monitoring sections.

For community feedback, choose **Copy tester report** after roughly 30 seconds of continuous Enhanced monitoring with auto-refresh enabled. The clipboard report (stable English keys in either UI language) includes installed service version/build, receiver hardware revision, configured sample rate, USB mode and measured counter deltas. It omits serial numbers, process/lease IDs, raw logs, RF frequency and local paths. The actual interval is printed; missing data or an insufficient or interrupted window is marked `unknown`, not zero. A reset, slot/service/rate change, stopped stream or monitoring gap resets the comparison. Review the report before sharing, and add your Windows and SDR application versions manually.

A snapshot can be exported to JSON or CSV. Diagnostic lease controls are available in a separate expandable block for authorized users when the slot is idle.

### 4. Logs

- Follow incoming service messages, pause the display, search text and filter by severity, component or receiver slot.
- Export the filtered entries to CSV, including localized severity and component names.
- Inspect the file log in Service and the enhanced in-memory diagnostic log when the corresponding capability is available.

### 5. Configuration

- Inspect the active firmware set, firmware locations, log level and notch filter configuration.
- Enable or disable the notch bank, adjust the bandwidth and edit absolute RF frequencies and offset entries.
- Validate a draft without saving, apply changes through the service, reload the configuration file or restore built-in defaults with confirmation.

### 6. Hardware

The hardware page exposes low-level diagnostics subject to service capabilities, administrator privileges and device ownership.

For register access, select an idle slot, click **Acquire lease** and wait for the refreshed slot list. A stream in another application can stay active for **Monitoring**. It owns the receiver and prevents an exclusive lease. For an experimental profile, select the receiver through the API and stop streaming before applying changes. The service accepts profile writes only for RSP1 and RSP1A. On RSP1B (hwVer 6), the selected receiver's profile can be read.

| Tool | Purpose |
| --- | --- |
| Diagnostic lease | Acquire a time-limited, connection-owned lease on an idle slot; read its actual lifetime and release it early |
| FwDiag | Read or clear the firmware diagnostic log, run a self-test, and lock/unlock write access where supported |
| Register access | Read/write registers, batch operations and tuner SPI |
| EEPROM and bootloader | Read/write EEPROM and request ROM-loader reboot; writes and reboot require explicit confirmation |
| Experimental profile | Read and apply 14 MHz bandwidth, rates above 10 MS/s, packet formats, I/Q swap, decimator bypass, IF/VCO low-power settings on supported hardware with the stream stopped |
| Audit | Inspect recent service audit records and export them to JSON |

Experimental profiles are under hardware validation. The v0.2.1 service accepts extended sample-rate requests up to 12.083904 MS/s; [the hardware review](docs/experimental-hardware-review.md) explains the temporary ceiling.

### Access and compatibility

| Mode / level | Available operations |
| --- | --- |
| Enhanced, L0 | Read-only service, slot, stream and diagnostic snapshots, logs and events; regular authenticated local users can monitor an active receiver |
| Enhanced, L1 | Configuration changes, such as notch and logging settings; elevated administrator authorization required |
| Standard API, L2 | Device selection, tuning and test acquisition through the compatible client DLL; the receiver must be available |
| Enhanced, L3 | Privileged hardware diagnostics, leases and experimental profiles; elevated administrator authorization and operation-specific firmware, lease and slot conditions apply |
| Compatibility | Windows service and registry information, file logs and standard API device controls when the enhanced diagnostics channel is unavailable |

The panel uses capability negotiation to determine which diagnostic functions the installed service and firmware offer. Privileged actions are checked by the service, and direct hardware leases require an idle slot. They expire or release associated state on disconnect.

### Launch and export

Open **RSP1 SDR Driver → RSP Service Panel** in the Windows Start menu after installation. The manual package installs the application at `%ProgramFiles%\SDRplay\Panel\rsp-service-panel.exe`.

- User settings — `%APPDATA%\OpenRSP\Panel\settings.json`
- Diagnostic exports — `%APPDATA%\OpenRSP\Panel\exports`
- Interface language and scaling — controls at the bottom of the navigation sidebar

The panel source, API and IPC adapters, reusable UI components and domain tests are included in [tools/service-panel](tools/service-panel). See the [panel guide](tools/service-panel/README.md), [design review](docs/panel-review.md), [diagnostics protocol](docs/diag-control.md) and [security review](docs/ipc-security-review.md).

## Driver and firmware

- **USB transport** — ISO and bulk streaming with transfer status, sample-gap detection and firmware counters.
- **DSP** — portable C++20 with runtime scalar, SSE2 and AVX2 dispatch on x86 and x64. Includes packet unpacking, DC/IQ correction, AGC and decimation.
- **Spur suppression** — configurable zero-IF notch bank with 231 built-in RF entries and a default bandwidth of 100 Hz. The filter can be disabled or customized.
- **8051 firmware** — diagnostic vendor requests, bounded timeouts, EP0 recovery and protected EEPROM writes.
- **Local Diag/Control IPC** — read-only monitoring, administrator-controlled configuration, connection-owned hardware leases and protected service data paths.
- **Experimental RSP1 profiles** — additional bandwidth and sampling configurations, packet formats and low-power modes. The current development ceiling is 12.083904 MS/s pending resolution of the measured clock-transition regression.

### Compatibility

| Component | Support and validation |
| --- | --- |
| Target receiver | RSP1-compatible MSi2500 + MSi001 hardware, USB VID:PID `1DF7:2500` |
| SDR applications | SDRplay API 3.15-compatible clients; 24 expected DLL exports |
| USB driver | Windows WinUSB via libusb 1.0.30 |
| Windows | Native x64 and x86 builds verified; previous setup VM tests used Windows 10 |
| Other RSP models | Upstream implementations and firmware variants included; hardware validation by this fork is pending |
| Other platforms | Extended testing pending |

## Installation

1. Download the matching EXE and checksum file from [v0.2.3](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.3). Compare the download's SHA-256 with the published value.
2. Close SDR applications and the panel, then unplug the receiver. Restore any earlier installation made with this project's Setup wizard before upgrading.
3. Run Setup as administrator. Keep the optional WinUSB task unchecked if the receiver already has a usable binding.
4. Reconnect the receiver. Open **RSP1 SDR Driver → RSP Service Panel** from the Start menu and check the service status.
5. Start your SDR application at a low sample rate and inspect the live Monitoring page.

Setup provides backup and rollback of the runtime files and registry values. Uninstall through Windows Settings → Apps to restore the previous runtime in accordance with the installation guide. The setup and runtime executables are unsigned; the optional WinUSB binding creates a local trusted catalog certificate. See [installation, integrity checks and rollback](packaging/windows/INSTALL.md) before changing an existing installation.

## Architecture

```mermaid
flowchart LR
    RF["MSi001 tuner"] --> ADC["MSi2500 + 8051 firmware"]
    ADC -->|USB I/Q| S["OpenRSP Windows service"]
    S --> DSP["DSP + notch filter"]
    DSP --> API["SDRplay API 3.15"]
    API --> APP["SDR application"]
    ADC -. firmware telemetry .-> S
    S <-->|Diag/Control IPC| PANEL["RSP Service Panel"]
```

The service owns the USB receiver and publishes processed I/Q via the client API. The panel uses a separate local diagnostics and control channel. Privileged actions are subject to service authorization. See [architecture](docs/architecture.md) and [IPC protocol](docs/diag-control.md).

## Validation

### Release checks

| Test | Result |
| --- | --- |
| Windows service, API and WinUSB helper | x64 and x86 builds passed; 24 DLL exports verified |
| v0.2.3 | 54 Rust tests and six offline C++ suites passed per architecture. Both panels detected an RSP1 via the existing service. |
| v0.2.2 Rust panel | 31 domain tests passed; workspace type-check passed for Windows x64/x86; physical receiver and installer runtime validation remain open |
| v0.2.1 Rust panel | 41 workspace tests passed per architecture; formatting and Clippy passed |
| v0.2.1 packages | Native installer and ZIP for both architectures; all six release files verified against GitHub SHA-256 digests |
| Firmware | DIAG=1 and DIAG=2 images rebuilt; all six hashes verified |
| Offline FwDiag, NotchBank and Diag IPC | Passed in v0.2.0 |
| SIMD equivalence | Zero mismatches over 2,000 blocks per rate at 2, 6, 8 and 10 MS/s on both architectures |
| Setup and rollback | Windows 10 x64/x86 VM tests passed for v0.1.1 |

### Physical receiver measurements

The following measurements were recorded on one RSP1-compatible receiver with earlier installed service builds.

| Experiment | Observation |
| --- | --- |
| 6 MS/s bulk, SDR++ running, 30 s read-only monitoring | 178,686 additional blocks, 90 missing samples, no diagnostic read errors |
| 12 MS/s bulk, experimental 14 MHz profile, 8 s | 11.992 MS/s measured; 708 missing samples; no resets |
| 10 MS/s, 15 s ISO versus bulk | 384,600 versus 1,278 missing samples |
| 15.95 MS/s bulk, 60 s | Incorrect subsequent sampling rates observed after this experiment |

The updated service restricts rates above 12.083904 MS/s while the rate-transition defect is investigated. The revised service requires hardware retesting from a cold start. Periodic ISO gaps, remaining bulk losses and the final visual review of the redesigned panel are also open. The new IPC hardening has offline test coverage; legacy shared-memory IPC still requires security review for multi-user deployment.

Full results and test conditions are in [validation](docs/validation.md), [experimental hardware review](docs/experimental-hardware-review.md), [streaming stability](docs/stability.md), [DSP measurements](docs/dsp.md) and [IPC security review](docs/ipc-security-review.md).

## Build from source

The repository includes C++20 service and API sources, C/assembly firmware, a Rust GUI workspace, test harnesses and Windows packaging scripts.

### Driver and firmware

Install PowerShell 7, CMake, Ninja, MinGW-w64 with POSIX threads, SDCC and binutils. From the repository root, use the matching compiler paths for a dual-architecture build.

```powershell
pwsh -NoProfile -File scripts/build-windows.ps1 -Architecture all `
    -CompilerBinX64 'C:\toolchains\mingw64\bin' `
    -CompilerBinX86 'C:\toolchains\mingw32\bin'
```

### Control panel

Install the pinned Rust MSVC toolchain, Visual Studio Build Tools and Windows SDK.

```powershell
Set-Location tools/service-panel
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release --locked -p panel-app
```

Build outputs are stored under `build/`. The driver build does not install or restart the Windows service. See the [development guide](docs/development.md), [offline tests](analysis/tests/README.md) and [corresponding-source rebuild instructions](packaging/windows/SOURCE.md).

## Documentation

| Topic | Guide |
| --- | --- |
| Windows setup and rollback | [Installation guide](packaging/windows/INSTALL.md) · [Installer validation](docs/windows-installer.md) |
| Control panel | [User and developer guide](tools/service-panel/README.md) · [Panel review](docs/panel-review.md) |
| Architecture and IPC | [Architecture](docs/architecture.md) · [Diag/Control protocol](docs/diag-control.md) · [Security review](docs/ipc-security-review.md) |
| Signal processing and firmware | [DSP](docs/dsp.md) · [Firmware](docs/firmware.md) · [Stability](docs/stability.md) |
| Development and research | [Build and tests](docs/development.md) · [Hardware review](docs/experimental-hardware-review.md) · [Roadmap](docs/ROADMAP.md) |

## Community, testing and contributions

Have an RSP1-compatible receiver? Join the [Windows tester discussion](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/discussions/1) and share your experience with live monitoring while your SDR application is receiving.

- [Discussions](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/discussions) — questions, feedback, feature ideas and test results.
- [Issue tracker](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues) — reproducible bugs, with receiver model, OS, service/firmware version, requested and measured rates, USB mode and relevant diagnostics.
- [Contributing guide](CONTRIBUTING.md) — source changes, reproducible measurements and test requirements.

## License

This independent OpenRSP-derived project is distributed under [GPL-3.0 or later](LICENSE). Upstream notices and third-party attributions are listed in [NOTICE.md](NOTICE.md).
