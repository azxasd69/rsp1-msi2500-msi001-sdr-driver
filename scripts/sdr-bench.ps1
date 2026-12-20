param(
    [string]$BuildDir = 'build/firmware/diag1',
    [string]$InstalledDir = 'C:\Program Files\SDRplay\firmware\own',
    [ValidateSet('grid', 'lo-shift', 'all')]
    [string]$Mode = 'grid',
    [int[]]$Fs = @(1536000),
    [switch]$SkipStream,
    [double]$StreamRate = 10000000,
    [double]$StreamSeconds = 10,
    [string]$Label = 'sdr',
    [switch]$RebuildBench
)

# Run SDR checks for RSP1 firmware builds.
# Checks the build versus installed firmware, the service and RSP1, then:
#   - stream benchmark (scripts/bench-baseline.ps1) at StreamRate;
#   - spur grid (analysis/sdr/spur_grid_check.py) at Fs;
#   - with Mode=lo-shift|all, check LO-dependent products.
# Tests the installed service and firmware without changing them.

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$sdr = Join-Path $repo 'analysis\sdr'
$sdrBin = Join-Path $sdr 'bin'
$results = Join-Path $sdr 'results'
New-Item -ItemType Directory -Force -Path $results | Out-Null

$py = (Get-Command python -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (-not $py) { throw 'python not found in PATH.' }
if (-not (Test-Path (Join-Path $sdrBin 'rsp_tcp.exe'))) { throw "Not found: $sdrBin\rsp_tcp.exe" }
if (-not (Test-Path (Join-Path $sdr 'spur_grid_check.py'))) { throw 'Not found: analysis\sdr\spur_grid_check.py' }

if (-not [IO.Path]::IsPathRooted($BuildDir)) { $BuildDir = Join-Path $repo $BuildDir }
if (-not [IO.Path]::IsPathRooted($InstalledDir)) { $InstalledDir = Join-Path $repo $InstalledDir }

function Get-FwInfo([string]$dir) {
    if (-not (Test-Path -LiteralPath $dir)) { return $null }
    $f = Join-Path $dir 'fw_rsp1.bin'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    [pscustomobject]@{
        Path   = $f
        Size   = (Get-Item -LiteralPath $f).Length
        Sha256 = (Get-FileHash -LiteralPath $f -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}

$buildFw = Get-FwInfo $BuildDir
$instFw = Get-FwInfo $InstalledDir

if ($buildFw) {
    Write-Output ("Build:      {0} ({1} bytes, sha256 {2})" -f $buildFw.Path, $buildFw.Size, $buildFw.Sha256)
} else {
    Write-Output ("Build:      not found in {0}" -f $BuildDir)
}
if ($instFw) {
    Write-Output ("Installed: {0} ({1} bytes, sha256 {2})" -f $instFw.Path, $instFw.Size, $instFw.Sha256)
} else {
    Write-Output ("Installed: not found in {0}" -f $InstalledDir)
}
$match = ($buildFw -and $instFw -and $buildFw.Sha256 -eq $instFw.Sha256)
if ($buildFw -and $instFw) {
    Write-Output ("Build versus installed firmware: {0}" -f ($(if ($match) { 'MATCH' } else { 'DIFF' })))
    if (-not $match) {
        Write-Output 'WARNING: the test uses the installed firmware, which differs from the selected build.'
    }
}

$svc = Get-Service -Name SDRplayAPIService -ErrorAction SilentlyContinue
if (-not $svc -or $svc.Status -ne 'Running') {
    throw 'SDRplayAPIService is not running. Start the service before SDR checks.'
}

Write-Output '--- RSP1 enumeration check ---'
& $py (Join-Path $repo 'analysis\tools\enum_rsp.py')
if ($LASTEXITCODE -ne 0) { throw 'RSP1 not found through the SDRplay API (enum_rsp.py).' }

if (-not $SkipStream) {
    Write-Output ("--- Streaming baseline: {0} MHz, {1} s, iso ---" -f ($StreamRate / 1e6), $StreamSeconds)
    & pwsh -NoProfile -File (Join-Path $repo 'scripts\bench-baseline.ps1') `
        -Rates $StreamRate -Seconds $StreamSeconds -Label $Label -Mode iso
    if ($LASTEXITCODE -ne 0) { throw 'bench-baseline.ps1 failed.' }
}

$started = Get-Date
$outFiles = @()
function Invoke-PyScript([string]$script, [string[]]$arguments, [string]$title) {
    Write-Output ("--- {0} ---" -f $title)
    $lines = & $py $script @arguments 2>&1
    $code = $LASTEXITCODE
    $lines | ForEach-Object { Write-Output ("{0}" -f $_) }
    if ($code -ne 0) { throw ("{0} exited with code {1}" -f (Split-Path $script -Leaf), $code) }
    foreach ($line in $lines) {
        if ("$line" -match '^saved\s+(.+)$') { $script:outFiles += $Matches[1].Trim() }
    }
}

if ($Mode -in @('grid', 'all')) {
    foreach ($fsRate in $Fs) {
        Invoke-PyScript (Join-Path $sdr 'spur_grid_check.py') @("$fsRate") ("Spur grid check, fs={0} Hz" -f $fsRate)
    }
}
if ($Mode -in @('lo-shift', 'all')) {
    Invoke-PyScript (Join-Path $sdr 'spur_lo_shift.py') @() 'LO shift check'
}

$summary = [ordered]@{
    timestamp  = (Get-Date).ToString('o')
    mode       = $Mode
    fs         = $Fs
    build      = $buildFw
    installed  = $instFw
    match      = [bool]$match
    stream     = if ($SkipStream) { $null } else { @{ rate = $StreamRate; seconds = $StreamSeconds; label = $Label } }
    results    = @($outFiles | Select-Object -Unique)
    new_files  = @(Get-ChildItem -LiteralPath $results -File | Where-Object { $_.LastWriteTime -ge $started } | ForEach-Object { $_.FullName })
}
$sumPath = Join-Path $results ("sdr-bench-{0}.json" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
$summary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $sumPath -Encoding UTF8
Write-Output ("Summary: {0}" -f $sumPath)
