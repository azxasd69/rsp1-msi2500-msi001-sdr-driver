# Contributing

The project focuses on reproducible changes to the OpenRSP RSP1 firmware and driver stack. Contributions that improve USB stability, firmware diagnostics, DSP correctness, build portability or documentation are welcome.

## Reporting issues

When reporting a streaming or receiver issue, include the receiver model and USB VID/PID, operating system, build and firmware configuration, sample rate, RF/IF settings, ISO/bulk mode and a short anonymized benchmark result. Describe the expected and observed behavior, including whether the same behavior is reproducible with a previous build. Keep raw RF recordings, full system traces and private identifiers out of reports unless specifically required and safe to share.

## Submitting changes

1. Use a focused branch and retain the original licensing notices.
2. Read [the development guide](docs/development.md) and [AGENTS.md](AGENTS.md).
3. Build the affected targets, run offline tests and document any hardware test coverage. Keep the public API/IPC compatible unless an intentional breaking change is discussed.
4. Update English documentation for behavior, configuration or build changes. Include reproducible benchmark data when claiming a performance improvement.

Contributions to existing OpenRSP-derived code follow its [GPL-3.0 or later license](LICENSE); see [third-party notices](NOTICE.md) for the other included components.
