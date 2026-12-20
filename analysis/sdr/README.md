# SDR analysis tools

Run the tested x64 analysis build from the repository root:

```powershell
pwsh -NoProfile -File scripts/build-analysis.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
python -m pip install -r requirements.txt
```

The script creates a local TCP server, native capture tool and its API DLL under `analysis/sdr/bin/`. The source and third-party notices are included; generated binaries are excluded from Git.

With a free receiver and an installed compatible service:

```powershell
pwsh -NoProfile -File scripts/sdr-bench.ps1 -BuildDir build/firmware/diag1 -SkipStream
python analysis/sdr/native_baseline.py --help
```

`spur_grid_check.py` measures a frequency grid; `spur_lo_shift.py` compares LO shifts; `native_baseline.py` and `mirror_iq_check.py` capture native 16-bit I/Q through the API. `spur_catalog.py` builds a catalog; `notch_proto.py` and `p1_notch_validation.py` analyze user-supplied catalog and capture files offline. Use `--help` for the required input paths. Raw IQ and generated arrays remain under the ignored `results/` directory.

Set `SDRPLAY_API_DLL` for native API capture if the DLL is installed in a different location. The TCP-based tools use `RSP_TCP_EXE` and `RSP_TCP_CWD` if set. The small [baseline JSON files](baseline/) document earlier spectrum observations; see the [DSP report](../../docs/dsp.md).
