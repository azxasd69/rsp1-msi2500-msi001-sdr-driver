# RSP1 SDR Driver — MSi2500 + MSi001

[![OpenRSP 3.15.2-49](https://img.shields.io/badge/based%20on-OpenRSP%203.15.2--49-2563eb)](https://openrsp.dev/)
[![Windows x64 and x86](https://img.shields.io/badge/Windows-x64%20%7C%20x86-0078d4)](docs/validation.md)
[![C++20](https://img.shields.io/badge/C%2B%2B-20-00599c)](docs/development.md)
[![License GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-2ea44f)](LICENSE)

**An open-source driver, firmware and diagnostics stack for RSP1 SDR receivers built around the Mirics MSi2500 and MSi001 chipsets.**

Built on [OpenRSP 3.15.2-49](https://openrsp.dev/), this independent fork improves the RSP1 streaming pipeline, adds firmware-level USB diagnostics, and provides a configurable digital filter for internal RF spurs.

[Download](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/latest) · [Quick start](#quick-start) · [Hardware support](#hardware-support) · [Benchmarks](#measured-results) · [Documentation](#documentation) · [Contributing](CONTRIBUTING.md)

## Latest development update

The current source branch includes a service diagnostics/control channel and a standalone Rust management panel, with updated experimental RSP1 profiles. These features are under active development. The v0.2.1 development release includes native x64 and x86 installers with the fully redesigned Monitoring page, including receiver slots, stream and USB/DSP telemetry, firmware diagnostics and events. Its experimental hardware modes require further validation; v0.1.1 remains the earlier tested installer release.

## Why use it?

- **Observable USB streaming** — ISO and bulk modes, firmware counters, transfer status and sample-gap telemetry help locate stream discontinuities.
- **Efficient DSP** — C++20 with runtime scalar, SSE2 and AVX2 implementations for both x64 and x86 Windows.
- **Recoverable firmware operations** — bounded timeouts, EP0 recovery, validated requests and protected EEPROM writes in the 8051 firmware.
- **Configurable spur suppression** — the default-enabled zero-IF notch bank contains 231 frequency entries, with an editable configuration and an off switch.
- **Service management and diagnostics** — a local control protocol with live telemetry, log and configuration management, exclusive hardware leases and firmware diagnostics.
- **RSP Service Panel** — a bilingual (English/Russian) Windows desktop application with device, service, monitoring, log, configuration and hardware views. See [the panel guide](tools/service-panel/README.md).
- **Experimental RSP1 settings** — explicit profile selection enables additional sample rates, bandwidths and packet formats, with a temporary 12.084 MS/s ceiling after the hardware rate-transition review.
- **Reproducible experiments** — source builds, offline tests, streaming benchmarks and native I/Q spectrum analysis tools are included.

## Hardware support

| Component | Support / validation |
|---|---|
| Receiver | RSP1-compatible hardware, MSi2500 + MSi001 (`1DF7:2500`) |
| Software interface | SDRplay-compatible API 3.15, 24 DLL exports |
| Operating system | Windows x64 and x86 builds verified from source |
| Sample rates | 2, 6, 8 and 10 MS/s previously tested in DSP and receiver experiments. An experimental 12 MS/s / 14 MHz bandwidth stream was demonstrated on one RSP1; sustained operation above 10 MS/s is still under validation. |
| Other RSP models and platforms | Upstream implementations included; extended hardware testing pending |

## How it works

```mermaid
flowchart LR
    R[MSi001 / MSi2500] --> F[8051 firmware]
    F --> U[USB service]
    U --> D[DSP + spur filters]
    D --> A[API 3.15]
    A --> S[SDR application]
    F -. diagnostics .-> U
```

The service owns the receiver and processes I/Q before delivering samples to the client library. Firmware and service-side counters track transport behavior. Existing SDR applications use the compatible API interface. See [architecture](docs/architecture.md) and [firmware](docs/firmware.md) for implementation details.

## Quick start

Download a Windows x64 or x86 Setup executable from the [releases page](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/latest). Close SDR applications, unplug the receiver and run setup as administrator. The wizard installs the service, API libraries and firmware, offers optional WinUSB binding, and registers a Windows Apps entry for rollback. ZIP packages remain available for manual installation. See [installation and rollback](packaging/windows/INSTALL.md).

Install PowerShell 7, CMake, Ninja, MinGW-w64 with POSIX threads, SDCC and binutils. Use matching x64 and i686 MinGW-w64 toolchains for both architectures.

Build from the repository root:

```powershell
pwsh -NoProfile -File scripts/build-windows.ps1 -Architecture x64 -CompilerBinX64 'C:\toolchains\mingw64\bin'
```

Omit `-CompilerBinX64` if the architecture-specific tools are already in `PATH`. Use `-Architecture all` together with `-CompilerBinX86` to build both. CMake downloads and verifies libusb 1.0.30 by default; `-LibusbSource` selects an extracted copy for an offline build.

Outputs are in `build/windows/<architecture>/` and `build/firmware/diag1/`. The command builds from source and does not install or restart the Windows service.

Run offline checks:

```powershell
pwsh -NoProfile -File scripts/test-offline.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
pwsh -NoProfile -File scripts/build-analysis.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
python -m pip install -r requirements.txt
python scripts/verify-build.py
```

For detailed prerequisites, firmware configurations and source builds, see the [development guide](docs/development.md). The release ZIP includes runtime setup and rollback commands and an optional WinUSB binding helper; see the [installation guide](packaging/windows/INSTALL.md).

## Measured results

| Test | Result |
|---|---|
| Offline `FwDiag` and `NotchBank` checks | Passed |
| SIMD comparison, 2/6/8/10 MS/s | 0 mismatches in each 2000-block run |
| DIAG=1 and DIAG=2 firmware sets | All six images rebuilt and SHA-256 verified |
| Previous 15-second stream test, 10 MS/s | ISO: 384,600 lost samples; bulk: 1,278 |

These are observations from specific configurations and one physical RSP1-compatible receiver. Periodic ISO gaps and smaller bulk gaps are still under investigation. The notch bank consumes CPU and attenuates nearby wanted signals; results vary across hardware and tuning conditions. The [stability report](docs/stability.md), [DSP measurements](docs/dsp.md) and [build validation](docs/validation.md) distinguish source-level checks from recorded hardware experiments.

## Documentation

| Topic | Guide |
|---|---|
| Components and data flow | [Architecture](docs/architecture.md) |
| Diagnostics protocol, experimental settings and access policy | [Diag/Control IPC](docs/diag-control.md) |
| Windows desktop panel | [RSP Service Panel](tools/service-panel/README.md), [design and code review](docs/panel-review.md) |
| Security and hardware review | [IPC security](docs/ipc-security-review.md), [experimental hardware](docs/experimental-hardware-review.md) |
| Firmware build, diagnostics and registers | [Firmware](docs/firmware.md) |
| USB streaming and stability | [Stability](docs/stability.md) |
| Optimizations and spur suppression | [DSP](docs/dsp.md) |
| Build and test instructions | [Development](docs/development.md) |
| Verified build results and limits | [Validation](docs/validation.md) |
| Windows installer design and VM test results | [Windows installer](docs/windows-installer.md) |
| Remaining work | [Roadmap](docs/ROADMAP.md) |

The source components, original upstream notices and third-party attributions are listed in [NOTICE.md](NOTICE.md). The OpenRSP-derived code is distributed under [GPL-3.0 or later](LICENSE).

## Contributing

Receiver logs, reproducible USB-streaming measurements, firmware diagnostics and tested fixes are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [roadmap](docs/ROADMAP.md) before proposing a change. Please include the hardware model, operating system, firmware configuration, sample rate and USB mode with hardware reports.
