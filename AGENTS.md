# Project development instructions

- Preserve the SDRplay-compatible API 3.15 and C ABI export set unless a change explicitly requires an ABI revision. Keep process-shared IPC layouts compatible across x64 and x86.
- Use C++20 without compiler extensions for the driver and C for the SDCC 8051 firmware. Preserve scalar reference DSP implementations when modifying SIMD dispatch.
- Build to the ignored `build/` directory. Run `scripts/test-offline.ps1` and the applicable build checks. Treat generated firmware manifests as part of the corresponding firmware set.
- Hardware streaming tests require an available receiver and installed service. Do not modify the Windows driver/service/firmware installation as part of a source-only build or offline test.
- Keep original source notices, licensing and provenance. Do not add machine-specific paths, vendor installers, raw IQ captures, build products or personal information to the public repository.
- Update the relevant English documentation and report actual test coverage, including cases that remain unverified.
