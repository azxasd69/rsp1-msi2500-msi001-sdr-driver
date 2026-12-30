# RSP1 SDR Driver v0.2.5 for Windows

**Final x64 hardware test.** On one RSP1 at 658 MHz and 8 MS/s, the packaged service and client delivered 1,441,624,128 samples in 180 seconds with zero missing samples, gaps, overlaps or resets. The 99.9th percentile callback interval was 8.02 ms (v0.2.4 baseline 22.18 ms). The longest interval was 42.84 ms. A concurrent 152-second transport observation confirmed 64 outstanding reads with no dropped bytes, overflows or STALLs. This was a standalone API test on an Intel EHCI controller. It does not establish DVB decoding performance or long-term lossless operation.

**Earlier hardware tests.** The first 64-read development run on an RSP1 via an Intel EHCI hub stopped delivering samples after about 7.7 seconds at 658 MHz and 8 MS/s. An earlier 32-read build lost 748 samples in 180 seconds. Keep [v0.2.4](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/tag/v0.2.4) available for rollback.

## USB streaming improvements

- Windows Bulk mode uses WinUSB RAW_IO when the endpoint supports the requested size and packet alignment. The default queue holds 64 reads of 196,608 bytes. The Windows packet ring holds 24 MiB, allowing a full 12 MiB queue to complete with room left for processing. Unsupported devices retain the original eight ordinary reads.
- The USB event thread requests above-normal priority. The service wakes the DSP reader when a Bulk transfer supplies data. Callback sizes and the API 3.15 ABI are unchanged.
- After a Bulk endpoint STALL the reader can clear the halt once after all pending reads retire. The sample counters still expose discontinuities. An RSP1 test recovered from an isolated STALL with lost samples. Repeated stalls can require restarting reception.

## Choose a Windows package

| Operating system | Setup including the control panel | ZIP including the control panel |
| --- | --- | --- |
| Windows 10/11 x64 | [x64 installer](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.5/rsp1-msi2500-msi001-sdr-driver-v0.2.5-windows-x64-setup.exe) | [x64 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.5/rsp1-msi2500-msi001-sdr-driver-v0.2.5-windows-x64.zip) |
| Windows 10 x86 | [x86 installer](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.5/rsp1-msi2500-msi001-sdr-driver-v0.2.5-windows-x86-setup.exe) | [x86 ZIP](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.5/rsp1-msi2500-msi001-sdr-driver-v0.2.5-windows-x86.zip) |

**Testing issue #3 with an existing API installation?** Extract the ZIP for your Windows architecture and launch `payload\Panel\rsp-service-panel.exe` as a standard user. Check the API DLL path and API version on **Service**. This lets you test discovery without installing or restarting a service. Please [report your result in #3](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/issues/3).

For a full upgrade, check [SHA256SUMS.txt](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/releases/download/v0.2.5/SHA256SUMS.txt) and follow [installation and rollback](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.5/packaging/windows/INSTALL.md). Both installers are unsigned. The x64 package includes both x64 and x86 API client DLLs.

## Verification

See [test results and limitations](https://github.com/azxasd69/rsp1-msi2500-msi001-sdr-driver/blob/v0.2.5/docs/validation.md). This release does not guarantee uninterrupted reception on every USB controller.
