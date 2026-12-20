param(
    [ValidateSet('all', 'common', 'rsp1', 'rspduo')]
    [string]$Variant = 'all',
    [string]$OutDir = (Join-Path $PSScriptRoot '..\build\firmware\sdcc-4.6'),
    [ValidateSet(0, 1, 2)]
    [int]$Diag = 2,
    [ValidateSet(0, 1)]
    [int]$EepromWrite = 1,
    [ValidateSet(0, 1)]
    [int]$Profile = 0,
    [ValidateSet(0, 1)]
    [int]$AsmFast = 1,
    [string]$Sdcc = '',
    [string]$Objcopy = ''
)

# Build MSi2500 firmware (RSP1/OpenRSP) from firmware/src.
# Matches firmware/src/Makefile: SDCC --model-small --opt-code-size --std-sdcc11,
# sdas8051 for .asm, linker with --code-size 0x1800, objcopy ihex -> binary.
# Requires SDCC and binutils (objcopy). SDCC 4.6 is validated; original images used 4.2.

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$src = Join-Path $repo 'sources\openrsp-3.15.2-49-src\firmware\src'

$scoopBin = Join-Path $env:USERPROFILE 'scoop\apps\sdcc\current\bin'
if (-not $Sdcc) {
    $cands = @((Join-Path $scoopBin 'sdcc.exe'))
    if ($env:SCOOP) { $cands += (Join-Path $env:SCOOP 'apps\sdcc\current\bin\sdcc.exe') }
    $cands += @(Get-Command sdcc -ErrorAction SilentlyContinue | ForEach-Object { $_.Source })
    foreach ($cand in $cands) {
        if ($cand -and (Test-Path -LiteralPath $cand)) { $Sdcc = $cand; break }
    }
    if (-not $Sdcc) { throw 'sdcc not found. Install SDCC (4.6 is validated).' }
}
$sdccDir = Split-Path $Sdcc -Parent
# SDCC must find its internal tools in its bin directory or PATH, including when launched using Scoop.
foreach ($p in @($sdccDir, $scoopBin)) {
    if ((Test-Path -LiteralPath $p) -and ($env:PATH -notlike "*$p*")) { $env:PATH = "$p;$env:PATH" }
}
$sdas = $null
$sdasCandidates = @(
    (Join-Path $sdccDir 'sdas8051.exe'),
    (Join-Path $env:USERPROFILE 'scoop\apps\sdcc\current\bin\sdas8051.exe')
)
if ($env:SCOOP) { $sdasCandidates += (Join-Path $env:SCOOP 'apps\sdcc\current\bin\sdas8051.exe') }
foreach ($cand in $sdasCandidates) {
    if ($cand -and (Test-Path -LiteralPath $cand)) { $sdas = $cand; break }
}
if (-not $sdas) {
    $c = Get-Command sdas8051 -ErrorAction SilentlyContinue
    if ($c) { $sdas = $c.Source }
}
if (-not $sdas) { throw 'sdas8051 not found near sdcc.' }
if (-not $Objcopy) {
    $c = Get-Command objcopy -ErrorAction SilentlyContinue
    if (-not $c) { throw 'objcopy not found in PATH. Install MinGW-w64 binutils or supply -Objcopy.' }
    $Objcopy = $c.Source
}

$OutDir = [System.IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$cflags = @(
    '-mmcs51', '--model-small', '--opt-code-size', '--std-sdcc11',
    "-I$(Join-Path $src 'include')"
)
$ldflags = @(
    '-mmcs51', '--model-small',
    '--code-loc', '0x0000', '--code-size', '0x1800',
    '--xram-loc', '0x1800', '--xram-size', '0x0100', '--iram-size', '0x80'
)
$cFiles = @('main.c', 'bridge.c', 'spi.c', 'boot_record.c', 'desc.c', 'usb_isr.c', 'ep0.c', 'std_req.c', 'vendor.c', 'stream.c', 'diag.c')
$asmFiles = @('isr_int0.asm', 'delay.asm')

$variants = if ($Variant -eq 'all') { @('common', 'rsp1', 'rspduo') } else { @($Variant) }

foreach ($v in $variants) {
    $vup = $v.ToUpperInvariant()
    $obj = Join-Path $OutDir "obj_$v"
    New-Item -ItemType Directory -Force -Path $obj | Out-Null
    $objs = @()

    $defs = @(
        "-DFW_VARIANT_$vup",
        "-DFW_DIAG=$Diag",
        "-DFW_EEPROM_WRITE=$EepromWrite",
        "-DFW_DIAG_PROFILE=$Profile",
        "-DFW_ASM_FAST=$AsmFast"
    )
    foreach ($f in $cFiles) {
        $srcFile = Join-Path $src $f
        $rel = Join-Path $obj ([IO.Path]::GetFileNameWithoutExtension($f) + '.rel')
        & $Sdcc @cflags @defs -c $srcFile -o $rel
        if ($LASTEXITCODE -ne 0) { throw "sdcc: compilation failed $f" }
        $objs += $rel
    }
    foreach ($f in $asmFiles) {
        $srcFile = Join-Path $src $f
        $rel = Join-Path $obj ([IO.Path]::GetFileNameWithoutExtension($f) + '.rel')
        & $sdas -plosgff -o $rel $srcFile
        if ($LASTEXITCODE -ne 0) { throw "sdas8051: assembly failed $f" }
        $objs += $rel
    }

    $ihx = Join-Path $obj 'fw.ihx'
    & $Sdcc @ldflags @objs -o $ihx
    if ($LASTEXITCODE -ne 0) { throw 'sdcc: linking failed' }

    $bin = Join-Path $obj 'fw.bin'
    & $Objcopy -I ihex -O binary --gap-fill 0x00 $ihx $bin
    if ($LASTEXITCODE -ne 0) { throw 'objcopy: ihex to binary conversion failed' }

    Copy-Item $bin (Join-Path $OutDir "fw_$v.bin") -Force
    Copy-Item (Join-Path $obj 'fw.map') (Join-Path $OutDir "fw_$v.map") -Force
    Copy-Item (Join-Path $obj 'fw.mem') (Join-Path $OutDir "fw_$v.mem") -Force

    $h = (Get-FileHash (Join-Path $OutDir "fw_$v.bin") -Algorithm SHA256).Hash.ToLowerInvariant()
    'fw_{0}.bin: {1} bytes, sha256 {2}' -f $v, (Get-Item (Join-Path $OutDir "fw_$v.bin")).Length, $h
}

if ($Variant -eq 'all') {
    $lines = foreach ($v in $variants) {
        $p = Join-Path $OutDir "fw_$v.bin"
        $h = (Get-FileHash $p -Algorithm SHA256).Hash.ToLowerInvariant()
        "{0}  fw_{1}.bin" -f $h, $v
    }
    $manifestPath = Join-Path $OutDir 'manifest.sha256'
    [IO.File]::WriteAllText($manifestPath, (($lines -join "`n") + "`n"), [Text.UTF8Encoding]::new($false))
    "manifest: $manifestPath"
}
