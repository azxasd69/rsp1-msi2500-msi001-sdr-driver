param(
    [ValidateSet('x64', 'x86', 'all')]
    [string]$Architecture = 'all',
    [string]$CompilerBinX64 = '',
    [string]$CompilerBinX86 = '',
    [string]$LibusbSource = '',
    [ValidateSet(0, 1, 2)]
    [int]$Diag = 1,
    [int]$Jobs = 4
)

# Build the firmware and both Windows API/Service binaries from the public source tree.
# No files are installed in the operating system.
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$source = Join-Path $repo 'sources/openrsp-3.15.2-49-src'
$firmware = Join-Path $repo "build/firmware/diag$Diag"
$originalPath = $env:PATH

if ($LibusbSource) {
    $LibusbSource = (Resolve-Path -LiteralPath $LibusbSource).Path
}
if ($CompilerBinX64) { $CompilerBinX64 = (Resolve-Path -LiteralPath $CompilerBinX64).Path }
if ($CompilerBinX86) { $CompilerBinX86 = (Resolve-Path -LiteralPath $CompilerBinX86).Path }

$architectures = if ($Architecture -eq 'all') { @('x64', 'x86') } else { @($Architecture) }
try {
    # Firmware uses SDCC and a host objcopy (which may come from either MinGW installation).
    $firmwareTools = if ($CompilerBinX64) { $CompilerBinX64 } else { $CompilerBinX86 }
    if ($firmwareTools) { $env:PATH = "$firmwareTools;$originalPath" }
    & (Join-Path $PSScriptRoot 'build-firmware.ps1') -Variant all -Diag $Diag -OutDir $firmware
    if ($LASTEXITCODE -ne 0) { throw 'Firmware build failed.' }

    foreach ($arch in $architectures) {
        $compilerBin = if ($arch -eq 'x64') { $CompilerBinX64 } else { $CompilerBinX86 }
        $env:PATH = if ($compilerBin) { "$compilerBin;$originalPath" } else { $originalPath }
        $toolchain = if ($arch -eq 'x64') { 'mingw-w64-x86_64.cmake' } else { 'mingw-w64-i686.cmake' }
        $build = Join-Path $repo "build/windows/$arch"
        $options = @(
            '-S', $source, '-B', $build, '-G', 'Ninja',
            "-DCMAKE_TOOLCHAIN_FILE=$(Join-Path $source "cmake/toolchains/$toolchain")",
            '-DCMAKE_BUILD_TYPE=Release', '-DSDRPLAY_BUILD_TESTS=OFF',
            '-DSDRPLAY_OWN_FIRMWARE=OFF', "-DSDRPLAY_OWN_FIRMWARE_DIR=$firmware"
        )
        if ($LibusbSource) { $options += "-DSDRPLAY_WINDOWS_LIBUSB_SRC=$LibusbSource" }
        & cmake @options
        if ($LASTEXITCODE -ne 0) { throw "CMake configuration failed for $arch." }
        & cmake --build $build --target sdrplay_api sdrplay_apiService openrsp_winusb --parallel $Jobs
        if ($LASTEXITCODE -ne 0) { throw "Windows build failed for $arch." }
        foreach ($file in 'sdrplay_api.dll', 'sdrplay_apiService.exe') {
            $artifact = Join-Path $build $file
            Get-FileHash -LiteralPath $artifact -Algorithm SHA256
        }
    }
} finally {
    $env:PATH = $originalPath
}
