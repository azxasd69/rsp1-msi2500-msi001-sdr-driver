# Offline tests

The tests use the current source tree and require no receiver or running service. From the repository root:

```powershell
pwsh -NoProfile -File scripts/test-offline.ps1 -CompilerBin 'C:\toolchains\mingw64\bin'
```

Omit CompilerBin when g++ is already in PATH. The script creates the executable files under build/tests/ and fails on a build or test error.

- test_fwdiag: probe, INFO/STATUS/STATS, feature gating, unlock/lock, old firmware response.
- test_notch: disabled bit-exact path, absolute and baseband notches, near-Nyquist response, built-in list and configuration.

Both tests passed during clean-repository validation on 20 December 2026.
