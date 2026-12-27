# Development and builds

## MSVC from Command Prompt

Use Visual Studio 2022 or Build Tools 2022 with **Desktop development with C++**, the v143 x86/x64 tools, a Windows SDK and CMake on PATH. Tested with MSVC 19.44, SDK 10.0.26100.0 and CMake 4.5.2. The Visual Studio generator selects the compiler even when Octave's GCC is on PATH. Check the first configure log for `The CXX compiler identification is MSVC`. If CMake cannot find the generator, run `where cmake` and `cmake --help` to check which executable is running. Use a fresh build directory per architecture, separate from MinGW caches.

Run from the repository root in `cmd.exe` (or from `project` in the corresponding-source archive). These commands build the C++ service, API DLL and import library, WinUSB helper, RSP information tool and offline tests. They do not install or start a service, access the receiver or rebuild firmware.

**x64**

```bat
cmake -S sources/openrsp-3.15.2-49-src -B build/native/x64 -G "Visual Studio 17 2022" -A x64 -DSDRPLAY_OFFLINE_TESTS=ON
cmake --build build/native/x64 --config Release --parallel 4
ctest --test-dir build/native/x64 -C Release --output-on-failure --no-tests=error
```

**x86** (Visual Studio calls it `Win32`)

```bat
cmake -S sources/openrsp-3.15.2-49-src -B build/native/x86 -G "Visual Studio 17 2022" -A Win32 -DSDRPLAY_OFFLINE_TESTS=ON
cmake --build build/native/x86 --config Release --parallel 4
ctest --test-dir build/native/x86 -C Release --output-on-failure --no-tests=error
```

After the first configure you can open `sdrplay_open_api.sln` in Visual Studio or run MSBuild directly from a VS 2022 Developer Command Prompt. These incremental commands reuse the generated projects:

```bat
msbuild build/native/x64/sdrplay_open_api.sln /m:4 /p:Configuration=Release /p:Platform=x64
msbuild build/native/x86/sdrplay_open_api.sln /m:4 /p:Configuration=Release /p:Platform=Win32
```

For Debug, replace `Release` with `Debug` in the build and test commands. After changing C++ files rerun only the build and test lines. To build just the client and service use `cmake --build build/native/x64 --config Release --target sdrplay_api sdrplay_apiService`. Build the full set before running CTest. The x86 and x64 IPC tests use the same test pipe, so run the architecture suites one at a time.

Find `sdrplay_api.dll`, `sdrplay_api.lib`, `sdrplay_apiService.exe` and `openrsp_winusb.exe` under `build/native/<arch>/<config>/`. The client and service use the static MSVC runtime. CMake downloads and verifies libusb 1.0.30. During configuration CMake may print `Looking for pthread_create in pthread - not found` while probing for thread support. With MSVC, `Found Threads: TRUE` and a successful configure are sufficient. For an offline configure, append `"-DSDRPLAY_WINDOWS_LIBUSB_SRC=C:/deps/libusb-1.0.30"` to each configure command, pointing to the extracted release containing `msvc/config.h` and `libusb/core.c`.

The service needs a matching firmware set at runtime. The host-only MSVC build skips SDCC, GNU make, PowerShell and MinGW. To prepare firmware separately see [firmware-only build](#firmware-only-build). The [Rust panel](#service-panel-and-control-channel-tests) has its own build. For the installer layout use the release procedure below.

## MinGW-w64 and firmware for Windows packaging

The validated MinGW configuration uses PowerShell 7, CMake 4.5.2, Ninja 1.13.2, GCC/MinGW-w64 16.2.0 with POSIX threads for x86 and x64, SDCC 4.6.0 and GNU binutils. Python 3.11 or later is used for analysis tools; install the optional dependencies with `pip install -r requirements.txt`.

From the repository root:

```powershell
pwsh -NoProfile -File scripts/build-windows.ps1 -Architecture all -CompilerBinX64 'C:\toolchains\mingw64\bin' -CompilerBinX86 'C:\toolchains\mingw32\bin' -Jobs 8
```

`-CompilerBinX64` and `-CompilerBinX86` are optional when the prefixed toolchain executables are already available on PATH. The script uses the SDCC installation found in PATH or Scoop. For an offline build, download libusb 1.0.30 from its official release, verify SHA-256 `fea36f34f9156400209595e300840767ab1a385ede1dc7ee893015aea9c6dbaf`, extract it, and add `-LibusbSource 'path/to/libusb-1.0.30'`.

The script generates firmware under `build/firmware/diag1` and configures CMake to use that generated directory. Windows DLLs and services are written to `build/windows/x64` and `build/windows/x86`. The default service and DSP targets are baseline builds, with architecture-specific SIMD files and runtime dispatch. No proprietary API headers or existing firmware images are needed to compile.

### Panel-only and incremental builds from Command Prompt

To rebuild just the panel, use the Rust MSVC toolchain and Windows prerequisites listed under [Service panel and control-channel tests](#service-panel-and-control-channel-tests). From the repository root in `cmd.exe`:

```bat
cd tools\service-panel
cargo build --locked --release -p panel-app --target x86_64-pc-windows-msvc
```

For x86, use the `i686-pc-windows-msvc` target. The panel loads the API at runtime, so building the panel alone skips firmware and CMake.

The full Windows script invokes the firmware builder once per run before the architecture loop. For C++ changes after a successful configuration, reuse the existing build directory from the repository root:

```bat
cmake --build build\windows\x64 --target sdrplay_api sdrplay_apiService
```

Use the same compiler directory on PATH as during configuration. Repeat with `x86` and its own compiler if needed. A new build directory requires a fresh configuration. The file `sources\openrsp-3.15.2-49-src\firmware\src\main.c` is a regular tracked file. In the corresponding-source ZIP, run commands from `project`. If SDCC reports a missing input, verify the extracted path and the checkout with `git ls-files -s -- sources/openrsp-3.15.2-49-src/firmware/src/main.c` in a Git clone.

### Custom API installations

The Windows API installer writes `Install_Dir` under `HKLM\SOFTWARE\SDRplay\Service\API`. Both `REG_SZ` and `REG_EXPAND_SZ` are supported. The panel checks the registry view matching the process first, then the other view. The x86 process always appends `x86\sdrplay_api.dll`, even when the path came from the 64-bit view. It also checks the registered service layout and Program Files. If a candidate fails to load or lacks a required export, the panel tries the remaining candidates and reports the working path. If all fail, inspect the individual error messages.

For v0.2.3 or to test a specific DLL, start a new **non-elevated** PowerShell session in the panel directory. Replace the example with the absolute path to the matching installed DLL.

```powershell
$env:SDRPLAY_API_DLL = 'F:\Radio Tools\SDRplay\APIs\v3.15\x64\sdrplay_api.dll'
.\rsp-service-panel.exe --selftest
```

This override selects a single file until you remove it or close this shell. An elevated panel ignores the override and files next to the executable. It accepts custom registry locations outside the registered service layout only when the file and installation directories pass the ownership and access checks. Run the ordinary panel first if a custom location was excluded.

- **Missing file:** compare the reported paths with both registry views. Correct the installation and refresh the device list.
- **Error 126 with a file present:** inspect its dependencies with `dumpbin /dependents` or `objdump -p`. The loader searches the DLL directory and System32 for dependencies.
- **Error 193:** check that the DLL is a valid PE for the panel architecture. The x86 panel needs the 32-bit API on 64-bit Windows too.

### MinGW static thread runtime

An error in `testCCompiler.c` occurs during CMake's initial compiler check, before the project can select an archive. With `-static`, `-lpthread` needs a compatible static library. The import library `libpthread.dll.a` is for dynamic linking. A GCC bundled with an application such as Octave can lack the static runtime. Use a standalone MinGW-w64 POSIX distribution and confirm the compiler's library paths in Command Prompt:

```bat
where gcc
where g++
gcc -print-file-name=libpthread.a
g++ -print-file-name=libwinpthread.a
```

A bare archive name in the output means the compiler did not find that file. Keep the import and static libraries under their original names.


The service uses `std::condition_variable::wait_for`. On MinGW GCC with the POSIX thread model, this can reference `pthread_cond_timedwait64`. CMake's generic thread check can succeed even when a later static link would select an incompatible archive. MinGW builds resolve `libwinpthread.a` through the selected compiler, link it after the platform objects and test a static timed wait at configure time. The probe only links the program, so it also works for cross-compilation.

If configuration fails, run these commands with the same compiler selected in CMake. In PowerShell, quote the entire `-print-file-name` argument.

```powershell
g++ -v
g++ -dumpmachine
g++ '-print-file-name=libwinpthread.a'
g++ '-print-file-name=libpthread.a'
```

Compare the returned paths with the compiler and archive reported by CMake. Select one matching MinGW-w64 POSIX toolchain per architecture, including its headers, GCC libraries, binutils and winpthreads. Configure a fresh build directory after a toolchain change. For a native Visual C++ build use the [MSVC commands](#msvc-from-command-prompt) in a separate directory. They bypass the MinGW toolchain and its static pthread requirement.

## Firmware-only build

```powershell
pwsh -NoProfile -File scripts/build-firmware.ps1 -Variant all -Diag 1 -OutDir build/firmware/diag1
pwsh -NoProfile -File scripts/build-firmware.ps1 -Variant all -Diag 2 -OutDir build/firmware/diag2
```

See [firmware configuration and protocol](firmware.md). Separate output directories avoid mixing manifests and object files from different configurations.

## Offline validation

For MSVC use the CTest commands above. For MinGW builds with firmware use the following commands.

```powershell
pwsh -NoProfile -File scripts/test-offline.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
pwsh -NoProfile -File scripts/build-analysis.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
python scripts/verify-build.py
```

`build-analysis.ps1` builds the stream benchmark, DSP profiler, native capture and RSP TCP server against the newly built x64 API library. It copies the local API DLL alongside the local TCP server; those binaries are ignored by Git. The profiler can test SIMD output without a receiver:

```powershell
analysis/bench/dsp_profile.exe --mode check --fs 10000000
analysis/bench/dsp_profile.exe --mode check --fs 10000000 --parunpack 1
```

## Runtime deployment and hardware tests

A Windows runtime installation needs the compatible WinUSB device interface, service registration, matching client API library and firmware set. The [release installation guide](../packaging/windows/INSTALL.md) describes the packaged runtime setup, backup/restore and optional upstream WinUSB helper. The upstream [OpenRSP project](https://openrsp.dev/) also provides installation resources. Match client DLL architecture to the client application and verify device enumeration before measuring streaming.

With an available receiver and installed service, run:

```powershell
python analysis/tools/enum_rsp.py --dll 'C:\Program Files\SDRplay\API\x64\sdrplay_api.dll'
pwsh -NoProfile -File scripts/bench-baseline.ps1 -Rates 10000000 -Seconds 30 -Mode bulk
pwsh -NoProfile -File scripts/sdr-bench.ps1 -BuildDir build/firmware/diag1 -SkipStream
```

The scripts exercise the installed service. They do not automatically replace it. For direct USB tools, supply `LIBUSB_DLL` pointing at a libusb DLL that matches Python's architecture, and release the receiver from other software first. `SDRPLAY_API_DLL` can override the native capture API path. The Python SDR tools require `numpy`; `RSP_TCP_EXE` and `RSP_TCP_CWD` can select an alternative TCP server.

## Other platforms

The upstream source tree includes Linux, macOS and Android platform layers. The current enhanced tree has been freshly built and tested on Windows. The original upstream Linux build instructions are retained in [the upstream README](../sources/openrsp-3.15.2-49-src/README); other platforms require their own verification.

## Windows release packaging

With both Windows builds, DIAG=1 firmware and the original libusb source archive available, install Python `pefile` and Inno Setup 7. Check out the release tag with a clean worktree, then run:

```powershell
python scripts/package-release.py --version v0.1.1 --iscc 'C:\tools\Inno Setup 7\ISCC.exe'
```

The script generates both runtime ZIPs, both native-architecture setup executables, the corresponding source ZIP and `SHA256SUMS.txt` under `build/release-v0.1.1/assets/`. The [installer design and test report](windows-installer.md) explains the setup and rollback paths.

## Service panel and control-channel tests

The optional desktop panel is a separate Rust workspace. Install the pinned toolchain from its `rust-toolchain.toml`, Visual Studio Build Tools with MSVC and the Windows SDK, then run from the repository root:

```powershell
Set-Location tools/service-panel
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release --locked -p panel-app
```

The executable is written to `build/rust/service-panel/release/rsp-service-panel.exe`. Launch it to connect to the installed service. Its `--selftest` queries the installed runtime and is separate from the offline Cargo tests. See [the panel README](../tools/service-panel/README.md).

After building the Windows x64 service, follow [the test instructions](../analysis/tests/README.md) to compile and run the local named-pipe test. The hardware integration test is intended for a dedicated receiver and may perform register operations, a firmware self-test and EEPROM writes.
