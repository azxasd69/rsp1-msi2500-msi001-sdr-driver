# Development and builds

## Toolchain

The validated Windows configuration uses PowerShell 7, CMake 4.5.2, Ninja 1.13.2, GCC/MinGW-w64 16.2.0 with POSIX threads for x86 and x64, SDCC 4.6.0 and GNU binutils. Python 3.11 or later is used for analysis tools; install the optional dependencies with `pip install -r requirements.txt`.

From the repository root:

```powershell
pwsh -NoProfile -File scripts/build-windows.ps1 -Architecture all -CompilerBinX64 'C:\toolchains\mingw64\bin' -CompilerBinX86 'C:\toolchains\mingw32\bin' -Jobs 8
```

`-CompilerBinX64` and `-CompilerBinX86` are optional when the prefixed toolchain executables are already available on PATH. The script uses the SDCC installation found in PATH or Scoop. For an offline build, download libusb 1.0.30 from its official release, verify SHA-256 `fea36f34f9156400209595e300840767ab1a385ede1dc7ee893015aea9c6dbaf`, extract it, and add `-LibusbSource 'path/to/libusb-1.0.30'`.

The script generates firmware under `build/firmware/diag1` and configures CMake to use that generated directory. Windows DLLs and services are written to `build/windows/x64` and `build/windows/x86`. The default service and DSP targets are baseline builds, with architecture-specific SIMD files and runtime dispatch. No proprietary API headers or existing firmware images are needed to compile.

## Firmware-only build

```powershell
pwsh -NoProfile -File scripts/build-firmware.ps1 -Variant all -Diag 1 -OutDir build/firmware/diag1
pwsh -NoProfile -File scripts/build-firmware.ps1 -Variant all -Diag 2 -OutDir build/firmware/diag2
```

See [firmware configuration and protocol](firmware.md). Separate output directories avoid mixing manifests and object files from different configurations.

## Offline validation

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
