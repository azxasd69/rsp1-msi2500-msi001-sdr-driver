# Build and validation report

## v0.2.5 Windows Bulk streaming

The x64 and x86 builds passed PE, 24-export API, static runtime and firmware manifest checks. Both architectures passed the offline driver tests, including the mock Bulk lifecycle test. It checks queue depth, fallback, complete reads, partial startup, bounded STALL recovery, unplug and shutdown. Firmware images are unchanged. The installers and rollback were not run on this host. Physical USB testing used the x64 service in console mode and its matching DLL.

**Final x64 hardware test.** On one RSP1 at 658 MHz and 8 MS/s, the packaged service and client delivered 1,441,624,128 samples in 180 seconds with zero missing samples, gaps, overlaps or resets. The 99.9th percentile callback interval was 8.02 ms (v0.2.4 baseline 22.18 ms). The longest interval was 42.84 ms. A concurrent 152-second transport observation confirmed 64 outstanding reads with no dropped bytes, overflows or STALLs. This was a standalone API test on an Intel EHCI controller. It does not establish DVB decoding performance or long-term lossless operation.

### RSP1 at 658 MHz

One receiver, Windows x64, Intel EHCI via a hub, Bulk alt 3, 8 MS/s, 8 MHz bandwidth, zero IF, AGC off, gain reduction 38 dB, LNA state 0. A standalone client measured callback entry times and checked firstSampleNum modulo 2^32 after one second of warm-up. No DVB decoder ran. The 99.9th percentile reports time between callbacks, including scheduling delays. A late callback alone does not demonstrate missing samples.

| Build and read queue | Measured seconds | Missing samples | Gaps | Callback p99.9, ms |
| --- | ---: | ---: | ---: | ---: |
| v0.2.4, ordinary reads | 120.01 | 5,290,676 | 2,718 | 22.18 |
| Development RAW_IO, 8 reads | 125.01 | 688 | 4 | 9.11 |
| Development RAW_IO, 16 reads | 180.01 | 115,444 | 8 | 19.77 |
| Development RAW_IO, 32 reads | 180.01 | 748 | 5 | 19.40 |
| v0.2.5, 64 reads, 24 MiB ring | 180.00 | 0 | 0 | 8.02 |

These runs used 196,608 bytes per read. The first 64-read run stopped delivering data after about 7.7 seconds. The client detected two seconds without progress and rejected the run. The transport counted four STALL completions and 124 cancellations. A second 180-second run on a different port on the same controller recovered from one STALL and 63 cancellations. It recorded six gaps (138,452 missing samples), one reset and a callback p99.9 of 8.45 ms. The initial snapshot also showed one dropped transfer. Both trials used the original 12 MiB host packet ring. The final build expands it to 24 MiB on Windows. The burst test submits a full queue plus one more completion before reading the ring. The shorter 49,152-byte reads tested in development increased loss and were dropped. Intermediate builds that changed presence checks also stalled and those changes were dropped. Queue depth alone does not establish reliability. Load and host scheduling varied between runs. A repeated STALL can stop the stream. Other receiver models and DVB decoding remain unverified.

## v0.2.4 Windows release

The x64 and x86 service and client builds passed the PE architecture, export, static runtime and firmware checks. Each architecture passed six offline C++ suites and 57 Rust tests. Both release panels reported API 3.15 and detected one receiver through the installed service. The new service was built offline. The installer and rollback were not run on the development host.

An isolated process redirected its registry reads to a temporary test key. The x64 and x86 clients each loaded the project DLL under a versioned API path with spaces. The checks covered REG_SZ and REG_EXPAND_SZ, an invalid first candidate, fallback to the service layout and Windows loader error 126 for a missing dependency. They did not exercise the reporter's proprietary DLL or his elevated session.

On x86 and x64, a deliberately incompatible MinGW archive reproduced the timed-wait linker error in the actual service link. Selecting the compiler's own static winpthreads archive resolved it. A toolchain with only an import library still needs the matching static runtime for the packaged build.

## v0.2.3 Windows release

Both PE architectures passed the export and firmware checks. The x64 and x86 tests each ran all 54 Rust workspace tests and six C++ suites. Those suites cover the firmware diagnostic parser, notch bank, experimental packet formats, overload classification, raw stream processing and a mock service on a separate named pipe. Both native panel executables completed `--selftest` against the previously installed service and enumerated one RSP1. Each hardware test program was compiled for both architectures.

The maintainer confirmed operation with a physical receiver. The specific model, sample rates, duration and USB modes of that check were not recorded.

The custom API path tests cover a non-system drive with spaces and reject relative, remote and malformed paths. The original reporter's installation and the RSP1B lease failure remain to be checked on those systems. The service update, physical overload response and installer rollback were not exercised on the development host.

## Earlier validation


Validation date: 20 December 2026. A separate source-only working tree was created without the original installation snapshot, compiled binaries or raw RF/USB captures. The Windows builds used a separately extracted libusb 1.0.30 release archive with matching SHA-256, GCC 16.2.0, CMake 4.5.2, Ninja 1.13.2 and SDCC 4.6.0.

## Verified builds

| Output | Architecture / variant | Result |
|---|---|---|
| `sdrplay_api.dll` | x64 | Built; PE machine 0x8664; 24 expected names and ordinals (1–24) |
| `sdrplay_apiService.exe` | x64 | Built |
| `sdrplay_api.dll` | x86 | Built; PE machine 0x014C; 24 expected names and ordinals (1–24) |
| `sdrplay_apiService.exe` | x86 | Built |
| `fw_common.bin`, `fw_rsp1.bin`, `fw_rspduo.bin` | DIAG=1 and DIAG=2 | All six images built; manifest checks match |
| `bench_stream`, `dsp_profile`, `native_capture`, `rsp_tcp` | x64 | All built from included source and generated API library |

The SDCC build emitted existing warnings about const objects in code memory and optimizer-controlled flow. It completed successfully. The new firmware binary hashes match the prior research builds byte for byte. PE hashes are build-specific because the linker may include timestamps.

## Offline validation

- `test_fwdiag` — passed.
- `test_notch` — passed, including disabled bit-exact behavior and the 231-line default configuration.
- `dsp_profile --mode check` at 2, 6, 8 and 10 MS/s — each processed 2000 blocks, zero mismatches, `bit_exact=true` on both x64 and x86.
- `dsp_profile --mode check --fs 10000000 --parunpack 1` — zero mismatches on both architectures.

The freshly built binaries were not installed into Windows or exercised with a receiver during this audit. Previous measurements on a working RSP1 are retained under [stability](stability.md) and [DSP](dsp.md), with selected small summaries in `analysis/bench/results`. Other models and platforms still require their own hardware validation.

## v0.1.0 release packaging

The upstream WinUSB helper was built for x64 and x86 and its usage command checked. The WinUSB INF matches the official OpenRSP 3.15.2-49 Windows archive. The runtime package verifier was run under Windows PowerShell against an extracted x64 preflight ZIP and correctly rejected a deliberately corrupted firmware file. The release packaging process verifies each archive's complete file list, byte contents and SHA-256 manifest. The runtime installation and rollback actions and optional WinUSB binding were not executed on the development computer.

## v0.1.1 Windows setup and receiver validation

Both Windows architectures were rebuilt after correcting libusb device identity on the address-zero virtual USB controller. The PE architecture, all 24 DLL export ordinals, all three DIAG=1 firmware hashes and the offline firmware-diagnostic and notch-bank tests passed. Native Inno Setup executables were built and tested on SDR-free Windows 10 x64 and x86 VM baselines. Both guest installations, WinUSB binding, real receiver bulk acquisition and clean-install rollback passed. The x86 upgrade and rollback over v0.1.0 preserved the original service executable, registry value, stopped state and WinUSB binding. A deliberate payload modification was rejected on uninstall and succeeded on retry after restoring the original file.

The detailed [Windows setup test report](windows-installer.md) records measured rates, virtual ISO limitations, the firmware cold-start scope and guest signature-enforcement conditions.

## 21 December 2026 development update

The diagnostic-control and service-panel update was integrated into a separate worktree based on v0.1.1. The source-only build retained the public firmware directory option used by the installer build scripts.

| Check | Result |
|---|---|
| Windows x64/x86 service, API DLL and WinUSB helper | All built from source |
| API exports and architecture | 24 expected export names and ordinals on both architectures |
| DIAG=1 and DIAG=2 firmware | All six images built; manifest and size verified |
| Offline FwDiag and NotchBank | Passed, including configuration save/validation |
| Diag IPC with mock host and real named pipe | All checks passed |
| Hardware diagnostic test | Compiled |
| Rust panel | Formatting, 41 workspace tests and Clippy with warnings denied passed |

The updated binaries were not installed and the hardware diagnostic test was not rerun in this publication check. The earlier local experiment on a single RSP1 demonstrated a 12 MS/s, 14 MHz bandwidth stream; the experimental 15.95 MS/s bulk ceiling still needs sustained hardware validation. No new installer or release assets were produced in this source update.

## v0.2.0 development release

- Windows x64/x86 service, API DLL and WinUSB helper rebuilt. `verify-build.py` confirms both architectures, 24 expected DLL exports and all six DIAG=1/DIAG=2 firmware hashes.
- FwDiag, NotchBank, experimental packet-format bounds and hardened Diag IPC offline tests passed. The Diag test uses a mock host, a real ordinary-user pipe connection and synthetic elevated test connections.
- The Rust panel passes formatting, Clippy and workspace tests. Native static-CRT x64 and x86 binaries are packaged with matching API libraries.
- See [panel review](panel-review.md), [IPC security review](ipc-security-review.md) and [hardware review](experimental-hardware-review.md). Tests on physical hardware used the previous installed service at the user's request. The persistent ADC rate-transition regression prevents claiming validation of the higher-rate modes; the new service restricts rates above 12.083904 MS/s pending retesting.
