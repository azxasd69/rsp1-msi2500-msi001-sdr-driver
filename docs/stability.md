# USB streaming stability

## Method

The hardware benchmark records the effective sample rate, estimated lost samples, gap and reset events, throughput by second, service and client CPU, and unexpected stream termination. It uses the SDRplay-compatible API callback. The preserved JSONL summaries are in [analysis/bench/results](../analysis/bench/results/).

## Observations on the RSP1 test receiver

Earlier five-minute tests at 10 MS/s, with ISO alt1 on an Intel xHCI controller, showed 0.149% and 0.093% total loss when reset jumps were included. Gap pairs occurred approximately every 10.35 seconds. USB traces identified delayed or absent transfer completions and empty ISO packets arriving at the service. The exact underlying hardware/host cause has not been established.

Bulk alt3 avoided the observed periodic ISO pattern. Two later five-minute bulk tests with diagnostic firmware and libusb 1.0.30 recorded 0.0804% and 0.1665% lost samples. The service's sample-counter gap metrics matched the downstream callback gaps; the measured transport and output-ring drop counters were zero. Some discontinuities therefore arise before DSP and callback delivery. These tests do not establish lossless operation.

The latest saved short series used RF 100 MHz, zero IF, manual gain and approximately 15 seconds per run:

| Sample rate (MS/s) | Mode | Lost samples | Gaps | Resets |
|---:|---|---:|---:|---:|
| 2 | ISO | 186,180 | 6 | 26 |
| 6 | ISO | 0 | 0 | 0 |
| 8 | ISO | 303,796 | 6 | 0 |
| 10 | ISO | 384,600 | 6 | 0 |
| 10 | Bulk | 1,278 | 1 | 0 |

The five completed runs did not report device removal, early stop or a full measured second below 95% of the nominal stream rate. CPU data for the service was unavailable in this series. A separate failed Init with an invalid sample-rate argument is retained in the data for transparency and excluded from the comparison. The complete files do not record a cryptographic identifier of the service binary.

Bulk is a useful alternative for this test receiver, particularly at high sample rates. Future measurements should use comparable conditions and longer runs. See the [development guide](development.md) to reproduce the tests.
