# Experimental hardware review

Tests ran on one physical RSP1-compatible receiver with the previously installed x64 service. The installed binaries were preserved. The harness selects the receiver only when available, applies the profile, measures callbacks after a one-second warmup, stops reception, resets the profile to zero and releases the device.

A read-only 30-second test while SDR++ was receiving at 6 MS/s in bulk alt 3 found blocks increasing from 661,171 to 839,857, 90 additional missing samples and no read errors. A first independent 8-second run at 12 MS/s with the 14 MHz profile returned 11.992242 MS/s, 708 missing samples and no resets.

## Rate transition regression

| Requested MS/s | Profile | Mode | Duration | Measured MS/s | Missing samples |
|---:|---|---|---:|---:|---:|
| 12 | 0x3 | Bulk | 8 s | 11.992242 | 708 |
| 15.95 | 0x3 | Bulk | 60 s | 16.136343 | 52,380 |
| 10 | Default | Bulk | 8 s | 16.105432 | 10,434 |
| 12 | 0x3 | Bulk | 15 s | 16.133960 | 8,940 |
| 13 | 0x3 | Bulk | 8 s | 16.148987 | 22,050 |
| 2 | Default, recovery | Bulk | 5 s | 4.036974 | 0 |

The requested 15.95 MS/s run received 968,284,800 samples and completed without resets. A separate 10-second simultaneous read-only observation confirmed that blocks and published counts increased, with no read errors. After normal teardown and profile reset, later requests did not produce the requested rate. Forced packet formats 252/336/384/504, I/Q swap, decimator bypass, IF low-power modes and VCO low-power mode initialized and received data in subsequent runs, but the rate discrepancy prevents counting them as successful performance validation. The tests rejected ISO 12.1 MS/s and default-profile 11 MS/s at Init as expected.

## Corrections and limits

- Propagate ADC programming errors instead of discarding the status from `programSampleRate`.
- Select matching USB alternate settings and coding bits for forced packet formats; reject incompatible real/complex IF modes and enforce packet-rate bounds on Init and Update.
- Temporarily stop advertising the capability for rates above 12.083904 MS/s and reject requests above that ceiling. The 15.95 MS/s calculation remains for laboratory investigation.
- The persistence of the wrong rate on physical hardware is unresolved. The test stopped and released the receiver; a USB power cycle is needed to attempt to restore the previous clock state. No system service or firmware was replaced.

The revised binaries have source-level boundary tests. A full profile-sequence test and return-to-standard sampling test from a cold device start with the revised service remain necessary before promoting this development release. See [offline tests](../analysis/tests/README.md).
