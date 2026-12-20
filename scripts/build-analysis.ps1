param([string]$CompilerBin = '', [string]$WindowsBuild = '')

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$src = Join-Path $repo 'sources/openrsp-3.15.2-49-src/src'
$inc = Join-Path $repo 'sources/openrsp-3.15.2-49-src/include'
if (-not $WindowsBuild) { $WindowsBuild = Join-Path $repo 'build/windows/x64' }
$WindowsBuild = (Resolve-Path -LiteralPath $WindowsBuild).Path
$bench = Join-Path $repo 'analysis/bench'
$sdr = Join-Path $repo 'analysis/sdr'
$bin = Join-Path $sdr 'bin'
New-Item -ItemType Directory -Force -Path $bin | Out-Null
$cxx = if ($CompilerBin) { Join-Path $CompilerBin 'g++.exe' } else { 'g++' }
$cc = if ($CompilerBin) { Join-Path $CompilerBin 'gcc.exe' } else { 'gcc' }

& $cxx -O2 -std=c++20 -static "-I$inc" "$bench/bench_stream.cpp" -o "$bench/bench_stream.exe"
if ($LASTEXITCODE -ne 0) { throw 'bench_stream build failed.' }
& $cxx -O3 -std=c++20 -static "-I$src" "-I$inc" "$bench/dsp_profile.cpp" -o "$bench/dsp_profile.exe" `
    "-L$WindowsBuild" -lsdrplay_core -lsdrplay_platform
if ($LASTEXITCODE -ne 0) { throw 'dsp_profile build failed.' }
& $cxx -O2 -std=c++20 -static "-I$inc" "$sdr/native_capture.cpp" -o "$bin/native_capture.exe"
if ($LASTEXITCODE -ne 0) { throw 'native_capture build failed.' }

$rsp = Join-Path $sdr 'src/rsp_tcp'
& $cc -O2 -std=gnu11 -static '-DSERVER_NAME="rsp_tcp"' '-DSERVER_VERSION="1.3-fixed"' `
    "-I$inc" "-I$rsp/getopt" "$rsp/rsp_tcp.c" "$rsp/getopt/getopt.c" `
    (Join-Path $WindowsBuild 'sdrplay_api.lib') -lws2_32 -lwinpthread -o "$bin/rsp_tcp.exe"
if ($LASTEXITCODE -ne 0) { throw 'rsp_tcp build failed.' }
Copy-Item -LiteralPath (Join-Path $WindowsBuild 'sdrplay_api.dll') -Destination $bin -Force
