param([string]$CompilerBin = '')

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$src = Join-Path $repo 'sources/openrsp-3.15.2-49-src/src'
$inc = Join-Path $repo 'sources/openrsp-3.15.2-49-src/include'
$out = Join-Path $repo 'build/tests'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$compiler = if ($CompilerBin) { Join-Path $CompilerBin 'g++.exe' } else { 'g++' }

foreach ($test in @(
    @{Name = 'test_fwdiag'; Impl = 'core/device/common/FwDiag.cpp'},
    @{Name = 'test_notch'; Impl = 'core/dsp/NotchBank.cpp'}
)) {
    $exe = Join-Path $out ($test.Name + '.exe')
    & $compiler -std=c++20 -O2 -Wall -Wextra -Wpedantic -static "-I$src" "-I$inc" `
        (Join-Path $repo "analysis/tests/$($test.Name).cpp") (Join-Path $src $test.Impl) -o $exe
    if ($LASTEXITCODE -ne 0) { throw "Build failed: $($test.Name)" }
    Push-Location $out
    try { & $exe; if ($LASTEXITCODE -ne 0) { throw "Test failed: $($test.Name)" } }
    finally { Pop-Location }
}
