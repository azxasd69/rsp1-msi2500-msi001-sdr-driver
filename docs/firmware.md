# MSi2500 firmware

The firmware source is in `sources/openrsp-3.15.2-49-src/firmware/src/`. It is built with SDCC and uploaded to the MSi2500 during enumeration. The ROM region is limited to 6144 bytes; XDATA and IRAM are also constrained. Replacing a firmware set requires a matching SHA-256 manifest.

## Build configurations

| Configuration | common | rsp1 | rspduo |
|---|---:|---:|---:|
| DIAG=1 EEWRITE=1 PROFILE=0 ASMFAST=1 | 5409 B | 5285 B | 5391 B |
| DIAG=2 EEWRITE=1 PROFILE=0 ASMFAST=1 | 6120 B | 5996 B | 6102 B |

The default public build uses DIAG=1 (diagnostic information, status and counters). DIAG=2 adds the event log, self-test and batch requests. On the tested MSi2500, Timer0 is unavailable; the corresponding profile feature is disabled at runtime. The full DIAG=2 set has limited ROM headroom, especially `common`. The build script accepts `-Diag`, `-EepromWrite`, `-Profile` and `-AsmFast`; maintain separate output directories and retain manifests.

## USB vendor requests

Vendor OUT type `0x40`, IN type `0xC0`.

| Request | Purpose |
|---|---|
| `0x40` | CPU restart / reboot |
| `0x41` | Write a bridge register word |
| `0x42` | Read four bytes from the bridge XDATA window |
| `0x43`, `0x45` | Start / stop streaming |
| `0x44` | XDATA write or ROM-loader firmware download |
| `0x46`, `0x47` | EEPROM read / write |
| `0x48` | USB function address |
| `0x49–0x4B` | Model-specific front-end controls |
| `0x4C` | GET_INFO, 12 bytes |
| `0x4D` | GET_STATUS, 18 bytes |
| `0x4E` | GET_STATS, 24 bytes |
| `0x4F` | GET_LOG, 32 bytes / clear log (DIAG=2) |
| `0x50` | SELF_TEST, 2-byte result (DIAG=2) |
| `0x51` | BATCH, execute 1–7 prepared WREG words (DIAG=2) |
| `0x5B`, `0x5C` | Unlock / lock privileged requests |

Requests `0x40`, `0x44` and `0x47` are protected by the firmware unlock session (where applicable to the loaded firmware). The session is reset on USB bus reset. The unlock cookie defined in source is a safeguard against accidental writes, not authentication. Always use feature bits before requesting optional diagnostic commands. The ROM loader uses its original upload protocol; release bcdDevice values are unchanged and cannot identify the modified image on their own.

GET_INFO starts with magic `0xD1` and protocol `1`. The supported feature masks on the checked receiver were `0x0047` for DIAG=1 and `0x007F` for DIAG=2. GET_STATS includes counters for EP0 requests/errors, SPI and EEPROM errors, reset/suspend/resume and the EP1 TxCSR/underrun fields at offsets 22 and 23. Exact wire structures are in `diag.c`, `include/diag.h` and `src/core/device/common/FwDiag.h`.

The project adds bounded bridge/SPI waits, EP0 reset/recovery and validation, protected privileged operations, a background EEPROM worker, ordered packetizer start, suspend/resume handling and endpoint reset/underrun telemetry. Remaining work includes worst-case stack measurement, timing without Timer0, broader USB state-transition tests and hardware validation of non-RSP1 firmware variants.
