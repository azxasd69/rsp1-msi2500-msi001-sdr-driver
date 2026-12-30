<p align="center">
  <img src="tools/service-panel/crates/panel-app/assets/icon.png" width="100" alt="RSP Service Panel icon">
</p>

<h1 align="center">RSP1 SDR Driver</h1>
<p align="center"><strong>Open-source Windows driver, firmware and control panel for MSi2500 + MSi001 SDR receivers</strong></p>

<p align="center">
  <a href="https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.6"><img src="https://img.shields.io/badge/release-v0.2.6-2563eb" alt="v0.2.6 release"></a>
  <a href="docs/validation.md"><img src="https://img.shields.io/badge/Windows-x64%20%7C%20x86-0078d4" alt="Windows x64 and x86"></a>
  <a href="https://openrsp.dev/"><img src="https://img.shields.io/badge/OpenRSP-3.15.2--49-2563eb" alt="Based on OpenRSP 3.15.2-49"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-2ea44f" alt="GPL-3.0-or-later"></a>
</p>

[Control panel](#control-panel) · [Windows service](#windows-service) · [Firmware](#firmware) · [Community](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/discussions)

RSP1 SDR Driver is an independent fork of [OpenRSP](https://openrsp.dev/) for Windows. The primary target is an RSP1-compatible receiver with an MSi2500 USB bridge and MSi001 tuner (USB VID:PID `1DF7:2500`). The service streams I/Q to SDRplay API 3.15 clients. The panel can monitor reception while another application owns the receiver.

**Windows release v0.2.6** adds a standard 12 MS/s setting on RSP1 with Bulk and zero IF. Use 8 MHz bandwidth and disable AGC for the tested configuration. The bridge uses 8-bit I/Q at 12 MS/s. The analog bandwidth stays at 8 MHz. One of two 12 MS/s tests had gaps, and one 10 MS/s session stopped early. See [measurements and limitations](docs/validation.md).

| Operating system | Setup installer | Manual package |
| --- | --- | --- |
| Windows 10/11, 64-bit (Intel/AMD) | [Download x64 EXE](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x64-setup.exe) | [x64 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x64.zip) |
| Windows 10, 32-bit | [Download x86 EXE](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x86-setup.exe) | [x86 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x86.zip) |

[Release notes and all files](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.6) · [SHA-256 checksums](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/SHA256SUMS.txt) · [Corresponding source](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-corresponding-source.zip)

Both packages include the service, API libraries, firmware and native RSP Service Panel. The x64 package also includes the 32-bit client API for x86 SDR applications.

**Checking [issue #3](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues/3)?** Extract the matching ZIP and run `payload\Panel\rsp-service-panel.exe` as a standard user. Check the DLL path and version on **Service**. You can keep your current driver and service installed.

## Control panel

### Install and start receiving

1. Compare the installer's SHA-256 with `SHA256SUMS.txt`. Close SDR applications and the panel, then unplug the receiver. If you used this project's Setup wizard before, uninstall that version first to restore the previous runtime.
2. Run Setup as administrator. Leave the optional WinUSB task unchecked if the receiver already has a working USB driver. The installer and runtime executables are unsigned. Review [installation, certificate changes and rollback](packaging/windows/INSTALL.md) before changing an existing installation.
3. Reconnect the receiver. Open **RSP1 SDR Driver → RSP Service Panel** from the Start menu. Check the service status and API version on **Service**.
4. Start receiving in SDR++ or another compatible application. Go to **Monitoring**, select the occupied slot and enable auto-refresh. In **Enhanced** mode you can follow the live stream without acquiring the receiver.

If **Device** shows no free receivers during reception, check **Monitoring → Receiver & slots** for the owner and stream state. To start a separate test on **Device**, release the receiver in the SDR application first.

### What each page is for

| Page | What you can do |
| --- | --- |
| **Service** | Check the service process, API library and version, diagnostic capabilities and access level. Inspect the file log or restart the service with the required Windows rights. |
| **Device** | Select an available receiver, tune it, adjust gain, AGC, bandwidth, IF, sampling and decimation. Start a test stream, check callbacks and API events, then stop and release it. |
| **Monitoring** | Follow missing samples, USB transfers, DSP timings, overload indicators and firmware counters. Export a snapshot to JSON or CSV. |
| **Logs** | Pause the display, filter by severity, component or slot, search messages and export the filtered view to CSV. |
| **Configuration** | Inspect firmware and log paths. Edit notch frequencies and bandwidth, validate a draft, apply it or restore defaults. |
| **Hardware** | Reserve an idle slot for register and firmware diagnostics, inspect the audit trail and manage supported experimental profiles. |

### How to read a live stream

- **Rate and losses.** The configured sample rate is the requested setting. The panel calculates USB throughput from successive byte counters. Compare it with missing samples over the same interval. Four charts show received and delivered blocks per second, sequence gaps and ISO packet errors over the last 120 snapshots.
- **Overload and signal level.** The service measures complete raw blocks before DC correction. Check the RMS and peak levels in dBFS, clipping counts and gain settings. Clipping takes priority over a high level. A front-end warning indicates sustained high input at the maximum gain reduction allowed for the current model, RF band and input port.
- **Firmware.** While the stream runs, the panel uses cached status and counters. It defers direct firmware queries until reception stops.
- **Sharing results.** After roughly 30 seconds of continuous auto-refresh, choose **Copy tester report**. The report includes the actual interval, hardware revision, service build, sample rate, USB mode and counter changes. It omits serial numbers, process and lease IDs, local paths, raw logs and RF frequency. Review the report and add your Windows and SDR application versions in the [tester discussion](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/discussions/1).

### Troubleshooting

**Custom SDRplay API installation since v0.2.4.** The panel now reads `Install_Dir` at `HKLM\SOFTWARE\SDRplay\Service\API` before guessing a DLL path from the service. It checks both registry views and appends `x64\sdrplay_api.dll` or `x86\sdrplay_api.dll` according to the panel architecture. A versioned install directory such as `F:\Radio Tools\SDRplay\APIs\v3.15` is already the API root. The Service page shows the file that loaded successfully. See [DLL troubleshooting](docs/development.md#custom-api-installations) for error 126 and elevated sessions.

**Hardware commands unavailable?** Wait for the receiver to become idle. Run the panel as administrator, refresh the slots, select the receiver and choose **Acquire lease**. A lease belongs to the connection that acquired it. If acquisition fails, the service log distinguishes a failure to open the USB device from a failure to prepare the hardware.

**Compatibility mode?** Windows service information, file logs and standard API controls remain available. Check the service build and diagnostic channel on **Service** to find out why Enhanced mode is unavailable.

The Rust panel supports English and Russian and 80–150% scaling. Settings are in `%APPDATA%\OpenRSP\Panel\settings.json` and exports in `%APPDATA%\OpenRSP\Panel\exports`.

[Panel guide](tools/service-panel/README.md) · [UI review](docs/panel-review.md) · [Report a bug](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues) · [Contributing](CONTRIBUTING.md)

<details>
<summary>Build and test the Rust panel</summary>

Install the pinned Rust MSVC toolchain, Visual Studio Build Tools and Windows SDK.

```powershell
Set-Location tools/service-panel
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release --locked -p panel-app
```

</details>

## Windows service

The service receives USB packets through libusb and WinUSB. It unpacks the samples, corrects DC and I/Q imbalance, applies AGC and low-IF conversion, and decimates the stream before delivering I/Q through `sdrplay_api.dll`. It selects scalar, SSE2 or AVX2 processing at runtime. The zero-IF notch bank includes 231 built-in RF entries and a default bandwidth of 100 Hz. [Signal processing and measurements](docs/dsp.md)

```mermaid
flowchart LR
    RX["MSi001 tuner"] --> ADC["MSi2500 bridge"]
    ADC -->|USB samples| S["Windows service"]
    S -->|Processed I/Q| DLL["sdrplay_api.dll"]
    DLL --> APP["SDR application"]
    S <-->|Diag/Control| PANEL["RSP Service Panel"]
```

### New service API

The [SDRplay API 3.15 client DLL](sources/openrsp-3.15.2-49-src/cmake/sdrplay_api.def) retains all 24 exports used by existing SDR clients. The panel and other local tools use a separate **Diag/Control IPC v2** channel. The [wire protocol](sources/openrsp-3.15.2-49-src/include/diag_ipc_v2.h) is version **1.1** on the local named pipe `\\.\pipe\OpenRSP.Control.v1`. The table lists all 32 requests. Add the common `DIAG_OP_` prefix to find each constant in the C header.

**L0** provides read access for authenticated local users. **L1** settings and **L3** hardware controls require an elevated administrator. A **lease** reserves a free receiver for one connection and slot generation. The default lease lasts 60 seconds and the maximum is five minutes. An **unlock** grants a further 30 seconds for protected operations.

| Request | Access | What the service does |
| --- | --- | --- |
| `HELLO` | L0 | Negotiate the protocol version and features. The welcome reply includes the service build, capabilities and access level. |
| `GET_SERVICE_SNAPSHOT`, `GET_SLOTS` | L0 | Check uptime and process ID. List receivers, slot generations, owners and active streams. |
| `GET_DEVICE_SNAPSHOT` | L0 | Read tuning, gain, overload, stream, USB and DSP measurements for one slot, plus available firmware diagnostics. |
| `GET_LOG_RING`, `GET_AUDIT_TAIL` | L0 | Read recent service messages or the audit trail of hardware and configuration requests. |
| `SUBSCRIBE`, `UNSUBSCRIBE` | L0 | Start or stop delivery of selected events, such as slot ownership or service state changes. |
| `GET_CONFIG_SNAPSHOT`, `GET_NOTCH_CONFIG` | L0 | Read active settings, notch bandwidth and lists of RF frequencies and offsets. |
| `GET_POLICY_INFO` | L0 | Check the access level, service capabilities, default lease duration and unlock timeout. |
| `SET_LOG_LEVEL`, `CLEAR_LOG_RING`, `SET_LOG_FILE_PATH` | L1 | Change log verbosity, clear the in-memory service log or set a log file under the protected service directory. |
| `RELOAD_NOTCH_CONFIG`, `APPLY_CONFIG` | L1 | Reload the notch file, check a draft in a dry run, apply changes or restore defaults. |
| `ACQUIRE_EXCLUSIVE_LEASE`, `RELEASE_EXCLUSIVE_LEASE` | L3 | Reserve an idle receiver for this connection and obtain a time limit, or release it early. |
| `FWDIAG_LOG_GET`, `FWDIAG_LOG_CLEAR`, `FWDIAG_SELFTEST` | L3 + lease | Read or clear the firmware log, or run the firmware self-test when supported. |
| `FWDIAG_UNLOCK`, `FWDIAG_LOCK` | L3 + lease | Open or close a time-limited session for protected operations on the leased receiver. |
| `GET_EXPERIMENTAL`, `SET_EXPERIMENTAL` | L3 + API selection | Read the selected receiver’s experimental profile. Write changes on RSP1 or RSP1A with streaming stopped. |
| `RDREG`, `WREG`, `SPI_TUNER` | L3 + lease | Read or write a bridge register, or send a tuner SPI transaction. |
| `BATCH_WREG` | L3 + lease + unlock | Run one to seven prepared register writes in a single request on supported firmware. |
| `EEPROM_READ` | L3 + lease | Read a bounded EEPROM range. |
| `EEPROM_WRITE`, `REBOOT_TO_LOADER` | L3 + lease + unlock + confirmation | Write a bounded EEPROM range or restart the bridge in its ROM loader. |

**Read-only monitoring.** Send `HELLO`, then `GET_SLOTS`. Use the slot ID and generation from the reply in `GET_DEVICE_SNAPSHOT`. Refresh the slot list on a generation mismatch. This sequence works while a different application is receiving. A client that needs exclusive access must wait for an idle slot and request its own lease.

**What changed in v0.2.3?** `GET_DEVICE_SNAPSHOT` gained an optional overload section. A client requests it by setting `DIAG_CAP_MASK(DIAG_CAP_OVERLOAD_DIAG)` in `desired_features` during `HELLO`. The service keeps the 712-byte layout for existing clients and appends 80 bytes for clients that opt in. The panel accepts both 712 and 792 bytes. It checks the section mask and `DIAG_OVERLOAD_FLAG_VALID` before displaying levels.

**Events.** Subscribe to the topics you need. The header defines seven event codes (`0x8001`–`0x8007`) for service, slot, receiver and firmware state, policy changes, alerts and new log entries.

[Protocol and profiles](docs/diag-control.md) · [Request handlers](sources/openrsp-3.15.2-49-src/src/service/diag/DiagService.cpp) · [Rust client](tools/service-panel/crates/panel-backend/src/diag_ipc/client.rs) · [IPC security review](docs/ipc-security-review.md)

### USB transport and experimental profiles

The SDR application chooses bulk or isochronous (ISO) transfers before initializing the stream. Bulk is the default. The panel displays the active mode and alternate setting. See [USB mode selection](docs/diag-control.md#usb-transfer-mode) for the ISO benchmark.

To change an experimental profile, select the receiver through the regular API and stop the stream. The service accepts profile writes on **RSP1 and RSP1A**. For **RSP1B** (`hwVer=6`), the panel can read the profile of a selected receiver. Options include 14 MHz bandwidth, additional packet formats, I/Q swap, decimator bypass and low-power modes. The service caps the rate at **12.083904 MS/s** after a higher-rate test left subsequent streams at the wrong sample rate.

### What has been tested

**v0.2.6 Windows Bulk streaming** tries 24 reads of 504 KiB on RSP1. This gives the controller more time to service each read and increases delivery latency. The previous 192 KiB policy remains available as an automatic fallback during setup. See [validation](docs/validation.md).

The maintainer confirmed operation with a physical receiver for v0.2.3. On both x64 and x86, all 54 Rust tests and six offline C++ suites passed. Both panel builds detected an RSP1 through the installed service. The [RSP1B lease error](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/discussions/1) still needs confirmation on the affected receiver.

| Earlier RSP1 measurements | Result |
| --- | --- |
| 6 MS/s bulk, SDR++ running, 30 s read-only monitoring | 178,686 additional blocks, 90 missing samples, no diagnostic read errors |
| 10 MS/s, 15 s ISO versus bulk | 384,600 versus 1,278 missing samples |
| 12 MS/s bulk, experimental 14 MHz profile, 8 s | 11.992 MS/s measured; 708 missing samples; no resets |

[Validation by version](docs/validation.md) · [USB stability](docs/stability.md) · [Experimental profiles](docs/experimental-hardware-review.md) · [Installer tests](docs/windows-installer.md)

<details>
<summary>Build the Windows service and client DLLs</summary>

**Visual Studio 2022 / MSVC** — From Command Prompt at the repository root, with the C++ desktop tools, Windows SDK and CMake installed:

```bat
cmake -S sources/openrsp-3.15.2-49-src -B build/native/x64 -G "Visual Studio 17 2022" -A x64 -DSDRPLAY_OFFLINE_TESTS=ON
cmake --build build/native/x64 --config Release --parallel 4
ctest --test-dir build/native/x64 -C Release --output-on-failure --no-tests=error
```

For x86 use `-A Win32` and `build/native/x86`. The [MSVC instructions for both architectures](docs/development.md#msvc-from-command-prompt) cover incremental builds, offline libusb and output files. This builds the Windows binaries independently of the 8051 firmware.

**MinGW-w64 with firmware** — Install PowerShell 7, CMake, Ninja, MinGW-w64 with POSIX threads, SDCC and binutils. From the repository root, use the matching compiler paths for a dual-architecture build.

```powershell
pwsh -NoProfile -File scripts/build-windows.ps1 -Architecture all `
    -CompilerBinX64 'C:\toolchains\mingw64\bin' `
    -CompilerBinX86 'C:\toolchains\mingw32\bin'
```

Build outputs go to `build/`. This command also builds the release firmware and leaves the installed service running. See [development](docs/development.md), [offline tests](analysis/tests/README.md) and [corresponding source](packaging/windows/SOURCE.md).

</details>

## Firmware

The MSi2500 runs an 8051 program that handles USB control requests, programs the bridge and tuner, and sends samples to the host. The [service loader](sources/openrsp-3.15.2-49-src/src/service/Firmware.cpp) selects the image for the detected hardware, checks its size and verifies its SHA-256 against `manifest.sha256` before uploading it to RAM. EEPROM writes use a separate request.

### Changes to the OpenRSP firmware

These changes describe the fork relative to upstream OpenRSP. Versions v0.2.2 through v0.2.6 use the same 8051 source and build settings. The Windows service computes the new overload measurements.

| Area | What changed | Effect |
| --- | --- | --- |
| [SPI and EEPROM](sources/openrsp-3.15.2-49-src/firmware/src/spi.c) | Added time limits to hardware waits and counted failures. | The host can distinguish a tuner timeout from an EEPROM failure using the diagnostic counters. |
| [USB control endpoint EP0](sources/openrsp-3.15.2-49-src/firmware/src/ep0.c) | Check request fields and clear pending transfer state after a stall, an interrupted setup or a USB reset. | The next request can start cleanly after an interrupted EEPROM operation. |
| [EEPROM access](sources/openrsp-3.15.2-49-src/firmware/src/ep0.c) | Moved byte transfers from the USB interrupt handler to the main loop. | The controller can handle USB events between bytes. |
| [Sample endpoint EP1](sources/openrsp-3.15.2-49-src/firmware/src/stream.c) | Disarm the stream before changing the interface, clear stale FIFO state and start the packetizer before enabling the sample interrupt. | A new transfer mode starts with a clean endpoint. The host can inspect underrun and reset counters. |
| [Suspend and resume](sources/openrsp-3.15.2-49-src/firmware/src/usb_isr.c) | Save the stream state at suspend and rearm reception on resume only if it was active. | An idle receiver stays idle across the same power transition. |
| [Protected commands](sources/openrsp-3.15.2-49-src/firmware/src/vendor.c) | Require an explicit unlock for CPU restart, XDATA writes and EEPROM writes. A USB reset clears the session. | The guard helps prevent accidental writes. The service authorizes the caller. |

### Diagnostics in the release and extended builds

The Windows requests in the service table travel over the named pipe. The codes below are USB vendor requests between the service and the bridge. For example, the service uses `GET_STATS` to populate firmware counters in `GET_DEVICE_SNAPSHOT`. Reading the snapshot during reception uses the cached values.

**The v0.2.6 installers ship `DIAG=1`.** Read `GET_INFO` and check the feature bits before using an optional command. Look for signature `0xD1` and protocol version `1`. The USB version descriptor is shared across builds.

| Build | USB request | Result |
| --- | --- | --- |
| Both | `0x4C` GET_INFO | Protocol version and supported features, 12 bytes |
| Both | `0x4D` GET_STATUS | Current bridge and USB status, 18 bytes |
| Both | `0x4E` GET_STATS | EP0 stalls, SPI timeouts, EEPROM errors, resets, suspend and resume events, and EP1 ISO underruns, 24 bytes |
| `DIAG=2` | `0x4F` GET_LOG | Read the 32-byte event log or clear it |
| `DIAG=2` | `0x50` SELF_TEST | Return separate masks for tests that passed and tests that ran |
| `DIAG=2` | `0x51` BATCH | Execute one to seven prepared bridge register writes |
| Both | `0x5B`, `0x5C` | Open or close the guard for protected firmware requests. A USB reset also closes it. |

### Build and verify the images

The packaged build uses `DIAG=1`, EEPROM write support, profiling off and the fast assembly path. The standalone script defaults to `DIAG=2`. To reproduce the release settings, run the following command at the repository root.

```powershell
pwsh -NoProfile -File scripts/build-firmware.ps1 -Variant all -Diag 1 -EepromWrite 1 -Profile 0 -AsmFast 1 -OutDir build/firmware/diag1
```

| SDCC 4.6 build | `fw_common.bin` | `fw_rsp1.bin` | `fw_rspduo.bin` |
| --- | ---: | ---: | ---: |
| `DIAG=1` (release) | 5,409 B | 5,285 B | 5,391 B |
| `DIAG=2` (extended diagnostics) | 6,120 B | 5,996 B | 6,102 B |

Each image must fit in **6,144 bytes**. The largest extended image leaves only **24 bytes** free. Keep each set of three images with its own `manifest.sha256`. Timer0 profiling is disabled at runtime on the tested bridge because the timer was unavailable. Hardware checks in this fork have focused on RSP1.

[Firmware protocol](docs/firmware.md) · [8051 source](sources/openrsp-3.15.2-49-src/firmware/src) · [USB definitions](sources/openrsp-3.15.2-49-src/firmware/src/include/diag.h) · [Service decoder](sources/openrsp-3.15.2-49-src/src/core/device/common/FwDiag.h)

---

This independent fork of OpenRSP 3.15.2-49 is distributed under [GPL-3.0 or later](LICENSE). See [attribution](NOTICE.md) and the [roadmap](docs/ROADMAP.md).
