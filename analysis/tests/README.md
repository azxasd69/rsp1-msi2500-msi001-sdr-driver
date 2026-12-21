# Offline tests

The tests use the current source tree and require no receiver or running service. From the repository root:

```powershell
pwsh -NoProfile -File scripts/test-offline.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
```

Omit CompilerBin when g++ is already in PATH. The script creates the executable files under build/tests/ and fails on a build or test error.

- test_fwdiag: probe, INFO/STATUS/STATS, feature gating, unlock/lock, old firmware response.
- test_notch: disabled bit-exact path, absolute and baseband notches, near-Nyquist response, built-in list and configuration.

Both tests passed during clean-repository validation on 20 December 2026.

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
