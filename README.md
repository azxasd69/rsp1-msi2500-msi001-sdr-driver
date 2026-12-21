<p align="center">
  <img src="tools/service-panel/crates/panel-app/assets/icon.png" width="100" alt="RSP Service Panel icon">
</p>

<h1 align="center">RSP1 SDR Driver</h1>
<p align="center"><strong>Open-source Windows driver, firmware and control panel for MSi2500 + MSi001 SDR receivers</strong></p>

<p align="center">
  <a href="https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.1"><img src="https://img.shields.io/badge/preview-v0.2.1-2563eb" alt="v0.2.1 preview"></a>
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
  <a href="#documentation">Documentation</a>
</p>

RSP1 SDR Driver is an independent fork of [OpenRSP](https://openrsp.dev/) for receivers based on the Mirics MSi2500 USB bridge and MSi001 tuner. It provides an SDRplay API 3.15-compatible Windows service, 8051 firmware, optimized I/Q processing and a desktop application for monitoring and diagnosing the receiver while SDR software is running.

## Download

**v0.2.1 — development preview**

| Operating system | Setup installer | Manual package |
| --- | --- | --- |
| Windows 10/11, 64-bit (Intel/AMD) | [Download x64 EXE](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.1/rsp1-msi2500-msi001-sdr-driver-v0.2.1-windows-x64-setup.exe) | [x64 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.1/rsp1-msi2500-msi001-sdr-driver-v0.2.1-windows-x64.zip) |
| Windows 10, 32-bit | [Download x86 EXE](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.1/rsp1-msi2500-msi001-sdr-driver-v0.2.1-windows-x86-setup.exe) | [x86 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.1/rsp1-msi2500-msi001-sdr-driver-v0.2.1-windows-x86.zip) |

[Release notes and all files](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.1) · [SHA-256 checksums](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.1/SHA256SUMS.txt) · [Corresponding source](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.1/rsp1-msi2500-msi001-sdr-driver-v0.2.1-corresponding-source.zip)

Both packages include the service, API libraries, firmware and native RSP Service Panel. The x64 package also includes the 32-bit client API for x86 SDR applications.

> **Release status:** v0.2.1 introduces the complete Monitoring page redesign and retains the driver, firmware and IPC security changes from v0.2.0. Hardware and installation validation of the new stack is still in progress. [v0.1.1](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.1.1) is the earlier release with documented Windows 10 x64/x86 VM installation, bulk reception and rollback results.

## RSP Service Panel

A native Windows management application with Russian and English interfaces and adjustable scaling. The panel connects to the service independently of the SDR client.

**Live monitoring remains available when the receiver is already in use by another application, including SDR++.** The read-only diagnostic channel provides statistics without acquiring the device or interrupting reception.

| View | What you can do |
| --- | --- |
| Service | Inspect service status, API version, configuration paths and diagnostic protocol; start, stop or restart with appropriate permissions |
| Device | Enumerate and select available receivers, inspect RF settings and control a test stream |
| Monitoring | Observe an active receiver, sample-rate settings, USB throughput, stream continuity, CPU/RAM, DSP timing, firmware diagnostics and events |
| Logs | Filter and search diagnostic messages, follow new entries and export CSV |
| Configuration | Review and edit the notch filter and logging configuration using administrative controls |
| Hardware | Run authorized firmware diagnostics, register and EEPROM operations with an exclusive diagnostic lease |

### Monitoring in v0.2.1

The redesigned page has five sections with direct navigation.

| Section | Live information |
| --- | --- |
| Overview | Receiver status, RF frequency, configured sample rate, throughput, history charts and system resources |
| Receiver & slots | Receiver identity, slot ownership, lease state, tuning, gain and signal-processing settings |
| Stream, USB & DSP | Published blocks, sample gaps, transfer counters, USB modes, DSP timing and notch activity |
| Firmware | Firmware version, capabilities and diagnostic counters when available |
| Events | Localized events with severity and component information |

Raw firmware queries that are deferred while a stream is active and unavailable DSP measurements are identified explicitly. Snapshot export to JSON/CSV is supported. See the [panel guide](tools/service-panel/README.md) and [design review](docs/panel-review.md).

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

1. Download the matching EXE and checksum file from [v0.2.1](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.1). Compare the download's SHA-256 with the published value.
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

## Contributing and license

Hardware reports, reproducible USB-streaming measurements, firmware diagnostics and tested fixes are welcome. Include the receiver model, OS, firmware configuration, requested and measured sample rates, and USB mode. See [CONTRIBUTING.md](CONTRIBUTING.md).

This independent OpenRSP-derived project is distributed under [GPL-3.0 or later](LICENSE). Upstream notices and third-party attributions are listed in [NOTICE.md](NOTICE.md).
