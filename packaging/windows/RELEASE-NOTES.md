# RSP1 SDR Driver v0.2.6 for Windows

## RSP1 at 12 MS/s

Applications can request exactly 12,000,000 samples/s in Bulk mode with zero IF through the existing API 3.15. No experimental flag is required. Select 8 MHz bandwidth and disable AGC to reproduce the tested setup. Applications with a fixed rate list may need a client update. The bridge sends 504 complex samples per packet with 8-bit I and Q. The analog filter remains limited to 8 MHz. Other rates above 10 MS/s still require the experimental profile. RSP1A and ISO rate limits are unchanged.

## Hardware checks and limitations

On one Windows x64 RSP1, the first 12 MS/s run lost 564 samples in two gaps over 90 seconds. A second 60-second run delivered 720,054,720 samples without gaps, overlaps or resets. During a separate 10 MS/s startup the service watchdog released the receiver. Check continuity in your application and restart reception if callbacks stop. Physical tests did not cover x86 or a DVB decoder.

## USB streaming

- The RSP1 service tries 24 outstanding 504 KiB RAW_IO reads. If WinUSB rejects the policy, it retries with 192 KiB and retains the ordinary Bulk fallback. The packet ring remains 24 MiB.
- Longer reads can reduce discontinuities on EHCI controllers at the cost of greater callback latency. At 8 MS/s, one full block spans about 21.17 ms instead of 8.06 ms.
- After a Bulk halt, the service drains outstanding requests, resets the pipe and re-arms RSP1 reception. The recovery path was tested with a simulated receiver. Physical recovery from a repeated bus fault remains unverified. Check the sample counters after any interruption.
- API exports, IPC layouts and firmware are unchanged. [Previous release](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.5).

## Choose a Windows package

| Operating system | Setup including the control panel | ZIP including the control panel |
| --- | --- | --- |
| Windows 10/11 x64 | [x64 installer](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x64-setup.exe) | [x64 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x64.zip) |
| Windows 10 x86 | [x86 installer](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x86-setup.exe) | [x86 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/rsp1-msi2500-msi001-sdr-driver-v0.2.6-windows-x86.zip) |

**Testing issue #3 with an existing API installation?** Extract the ZIP for your Windows architecture and launch `payload\Panel\rsp-service-panel.exe` as a standard user. Check the API DLL path and API version on **Service**. This lets you test discovery without installing or restarting a service. Please [report your result in #3](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues/3).

For a full upgrade, check [SHA256SUMS.txt](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.6/SHA256SUMS.txt) and follow [installation and rollback](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.6/packaging/windows/INSTALL.md). Both installers are unsigned. The x64 package includes both x64 and x86 API client DLLs.

## Verification

See [test results and limitations](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.6/docs/validation.md). This release does not guarantee uninterrupted reception on every USB controller.
