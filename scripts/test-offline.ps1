param([string]$CompilerBin = '', [string]$ServiceBuild = '')

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$src = Join-Path $repo 'sources/openrsp-3.15.2-49-src/src'
$inc = Join-Path $repo 'sources/openrsp-3.15.2-49-src/include'
$out = Join-Path $repo 'build/tests'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$compiler = if ($CompilerBin) { Join-Path $CompilerBin 'g++.exe' } else { 'g++' }

foreach ($test in @(
    @{Name = 'test_overload_diag'; Impl = 'core/dsp/agc/OverloadDiagnostics.cpp'},
    @{Name = 'test_fwdiag'; Impl = 'core/device/common/FwDiag.cpp'},
    @{Name = 'test_notch'; Impl = @('core/dsp/NotchBank.cpp')},
    @{Name = 'test_experimental_formats'; Impl = @('core/device/rsp1b/Rsp1bCalc.cpp', 'core/device/rsp1b/Rsp1bTables.cpp')}
)) {
    $exe = Join-Path $out ($test.Name + '.exe')
    $impl = @($test.Impl | ForEach-Object { Join-Path $src $_ })
    & $compiler -std=c++20 -O2 -Wall -Wextra -Wpedantic -static "-I$src" "-I$inc" `
        (Join-Path $repo "analysis/tests/$($test.Name).cpp") @impl -o $exe
    if ($LASTEXITCODE -ne 0) { throw "Build failed: $($test.Name)" }
    Push-Location $out
    try { & $exe; if ($LASTEXITCODE -ne 0) { throw "Test failed: $($test.Name)" } }
    finally { Pop-Location }
}

# Optional real named-pipe test against a mock host, linked with the matching service libraries.
if ($ServiceBuild) {
    $lib = (Resolve-Path -LiteralPath $ServiceBuild).Path
    $streamTest = Join-Path $out 'test_overload_stream.exe'
    & $compiler -std=c++20 -O2 -Wall -Wextra -Wpedantic -static "-I$src" "-isystem$inc" `
        (Join-Path $repo 'analysis/tests/test_overload_stream.cpp') `
        (Join-Path $lib 'libsdrplay_core.a') (Join-Path $lib 'libsdrplay_platform.a') -ladvapi32 -o $streamTest
    if ($LASTEXITCODE -ne 0) { throw 'Build failed: test_overload_stream' }
    & $streamTest
    if ($LASTEXITCODE -ne 0) { throw "Stream test failed: $LASTEXITCODE" }
    $policyTest = Join-Path $out 'test_bulk_policy.exe'
    & $compiler -std=c++20 -O2 -Wall -Wextra -Wpedantic -static "-I$src" "-isystem$inc" `
        (Join-Path $repo 'analysis/tests/test_bulk_policy.cpp') `
        (Join-Path $lib 'libsdrplay_core.a') (Join-Path $lib 'libsdrplay_platform.a') -ladvapi32 -o $policyTest
    if ($LASTEXITCODE -ne 0) { throw 'Build failed: test_bulk_policy' }
    & $policyTest
    if ($LASTEXITCODE -ne 0) { throw "Bulk policy test failed: $LASTEXITCODE" }
    $exe = Join-Path $out 'test_diag_ipc.exe'
    & $compiler -std=c++20 -O2 -Wall -Wextra -Wpedantic "-I$src" "-isystem$inc" `
        (Join-Path $repo 'analysis/tests/test_diag_ipc.cpp') `
        (Join-Path $lib 'libsdrplay_core.a') (Join-Path $lib 'libsdrplay_platform.a') -ladvapi32 -o $exe
    if ($LASTEXITCODE -ne 0) { throw 'Build failed: test_diag_ipc' }
    & $exe
    if ($LASTEXITCODE -ne 0) { throw 'Test failed: test_diag_ipc' }
}
