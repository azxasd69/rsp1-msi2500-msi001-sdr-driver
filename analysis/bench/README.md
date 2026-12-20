# Streaming and DSP benchmarks

Build the analysis tools using `scripts/build-analysis.ps1` after an x64 driver build. The benchmark can also compile `bench_stream.cpp` automatically when running `scripts/bench-baseline.ps1` with MinGW-w64 in PATH.

With a running compatible service and an available receiver:

```powershell
pwsh -NoProfile -File scripts/bench-baseline.ps1 -Rates 10000000 -Seconds 30 -Mode bulk
```

The result contains effective sample rate, estimated lost samples, gaps, resets, CPU measurements, device removal and stream termination flags. Optional event/series files contain detailed timing. The offline DSP profiler can check sample equivalence without USB or an installed service.

[Selected benchmark summaries](results/README.md) are retained for the historical observations in the [stability](../../docs/stability.md) and [DSP](../../docs/dsp.md) reports. Generated executables and large event captures are excluded.
