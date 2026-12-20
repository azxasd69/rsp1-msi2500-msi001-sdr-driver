# DSP and internal spur suppression

The portable DSP core unpacks the radio packet formats, corrects DC and I/Q imbalance, handles AGC, low-IF conversion and user decimation, and publishes processed I/Q. Runtime dispatch selects scalar, SSE2 or AVX2 kernels on x86/x64. The x86 service also supports the SIMD dispatch; AVX-512 is an unimplemented path. The default multi-packet unpacking is single-threaded; `SDRPLAY_PAR_UNPACK=1` enables the optional parallel unpacking implementation.

## Notch bank

Measurements on the test RSP1 showed narrow internally generated lines, including products near multiples of 12/24 MHz and frequencies on a 38.4 kHz-related grid. The digital notch bank is active by default for zero IF. It includes 231 absolute RF entries and a default bandwidth of 100 Hz. A worker thread performs block processing; optimized x64 code can process I/Q together using SSE2. The application still receives I/Q via the existing callback API.

On Windows the service loads `C:\ProgramData\OpenRSP\notch.conf` when present, or a path selected by `SDRPLAY_NOTCH_CONFIG`. If no valid file is available, built-in defaults are used. A valid user file replaces the built-in configuration. Restart the service through the normal deployment procedure to apply changes.

Disable suppression:

```ini
enabled=0
```

Example custom configuration, containing two lines:

```ini
enabled=1
bandwidth_hz=100
rf_hz=288000000
offset_hz=-150000
```

The filter suppresses useful signals close to its selected notch frequencies. The list is based on one receiver and can require calibration for other hardware. The current implementation is restricted to zero IF.

## Measured effects

Previous measurements at 25.42 MHz and 10 MS/s showed approximately 6.5–17.8 dB suppression for several active lines after worker optimization. At 288.15 MHz and 10 MS/s with 26 active entries, one 30-second bulk run reported zero sample losses and roughly 78.09% CPU of one core for the whole service (67.21% for the worker). More extensive stability testing and computation reduction remain open.

Synthetic offline tests confirm the expected response, including a 100 Hz configured width, disabled bit-exact behavior, and 84.69 dB baseband tone suppression for the test case. Hardware rejection is limited by real signal properties and noise. The synthetic and RF measurements have different conditions and should not be directly equated.
