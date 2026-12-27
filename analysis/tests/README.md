# Offline tests

The tests use the current source tree and require no receiver or running service.

For MSVC, follow the [x64 and Win32 CMake instructions](../../docs/development.md#msvc-from-command-prompt). Enable `SDRPLAY_OFFLINE_TESTS`, build the default targets and run CTest for the same configuration. The eight checks cover overload diagnostics, firmware diagnostics, notch filtering, experimental formats, stream ordering, packet unpacking across available SIMD variants, a mock diagnostic pipe and a client linked through the new API import library. The hardware tools are excluded.

For MinGW, from the repository root:

```powershell
pwsh -NoProfile -File scripts/test-offline.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
```

Omit CompilerBin when g++ is already in PATH. The script creates the executable files under build/tests/ and fails on a build or test error.

- test_fwdiag: probe, INFO/STATUS/STATS, feature gating, unlock/lock, old firmware response.
- test_notch: disabled bit-exact path, absolute and baseband notches, near-Nyquist response, built-in list and configuration.
- test_overload_diag covers clipping, RMS thresholds, hysteresis, gain limits and reset.
- test_experimental_formats checks packet formats and rate bounds.

Pass `-ServiceBuild build/windows/x64` after building the service to include test_overload_stream and test_diag_ipc. Match the compiler to the service architecture. The stream fixture exercises samples before DC removal, AGC settling, repeated estimates and missing input packets. The IPC fixture checks both negotiated snapshot sizes and lease isolation.

The separate hardware programs require a receiver. They are excluded from the offline run because they can take ownership of the slot and change its settings.

## Diag/Control IPC v2

Build the Windows x64 service first (see [development](../../docs/development.md)). The offline IPC test uses a mock diagnostic host and a separate real named pipe.

```powershell
$source = "$PWD/sources/openrsp-3.15.2-49-src"
$compiler = 'C:\toolchains\mingw64\bin\g++.exe'
New-Item -ItemType Directory -Force build/tests | Out-Null
& $compiler -std=c++20 -O2 -Wall -Wextra -Wpedantic "-I$source/src" "-isystem$source/include" `
    analysis/tests/test_diag_ipc.cpp -o build/tests/test_diag_ipc.exe `
    build/windows/x64/libsdrplay_core.a build/windows/x64/libsdrplay_platform.a -ladvapi32
if ($LASTEXITCODE -ne 0) { throw 'Diag IPC build failed' }
& build/tests/test_diag_ipc.exe
```

This checks negotiation, snapshots, configuration validation, log scope, lease handling, experimental profiles, events and audit records.

The separate `test_diag_hardware.cpp` links against the Windows API and protocol header. It requires the installed enhanced service and an idle physical RSP1. It exercises hardware access including EEPROM scratch writes with restoration when supported. Review the test and use a dedicated device before running it.

```powershell
& $compiler -std=c++20 -O2 -Wall -Wextra -Wpedantic "-I$source/include" `
    analysis/tests/test_diag_hardware.cpp -o build/tests/test_diag_hardware.exe
```
