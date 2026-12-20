# Build and validation report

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
