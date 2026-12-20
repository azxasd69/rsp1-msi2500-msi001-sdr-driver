param(
    [double[]]$Rates = @(2000000, 6000000, 8000000, 10000000),
    [double]$Seconds = 30,
    [string]$Dll = 'C:\Program Files\SDRplay\API\x64\sdrplay_api.dll',
    [string]$Label = 'baseline',
    [ValidateSet('iso', 'bulk')][string]$Mode = 'iso',
    [double]$Rf = 100000000,
    [int]$DebugLevel = 0,
    [switch]$Rebuild
)

# Baseline benchmark: sample rates, service and client CPU,
# packet loss (firstSampleNum gaps) and stability over one-second intervals.
# Builds analysis/bench/bench_stream.cpp (x64, MinGW g++) and runs it for -Rates.
# Writes baseline-<Label>-<timestamp>.jsonl under analysis/bench/results and prints a table.

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$benchDir = Join-Path $repo 'analysis\bench'
$src = Join-Path $benchDir 'bench_stream.cpp'
$exe = Join-Path $benchDir 'bench_stream.exe'
$resDir = Join-Path $benchDir 'results'
$inc = Join-Path $repo 'sources\openrsp-3.15.2-49-src\include'
New-Item -ItemType Directory -Force -Path $resDir | Out-Null

if (-not (Get-Command g++ -ErrorAction SilentlyContinue)) { throw 'g++ not found in PATH.' }

$needBuild = $Rebuild -or -not (Test-Path $exe)
if (-not $needBuild) {
    $needBuild = (Get-Item $src).LastWriteTimeUtc -gt (Get-Item $exe).LastWriteTimeUtc
}
if ($needBuild) {
    & g++ -O2 -std=c++20 -I $inc $src -o $exe
    if ($LASTEXITCODE -ne 0) { throw 'bench_stream.cpp: build failed' }
    "Benchmark built: $exe"
}
if (-not (Test-Path $Dll)) { throw "DLL not found: $Dll" }

$ts = Get-Date -Format 'yyyyMMdd-HHmmss'
$jsonl = Join-Path $resDir ("baseline-{0}-{1}.jsonl" -f $Label, $ts)
$events = Join-Path $resDir ("events-{0}-{1}.jsonl" -f $Label, $ts)
$series = Join-Path $resDir ("series-{0}-{1}.jsonl" -f $Label, $ts)

foreach ($r in $Rates) {
    Write-Output ("--- fs = {0} MHz, {1} s, mode {2} ---" -f ($r / 1e6), $Seconds, $Mode)
    & $exe --fs $r --seconds $Seconds --dll $Dll --mode $Mode --rf $Rf --label $Label --out $jsonl --events $events --series $series --debug $DebugLevel
    if ($LASTEXITCODE -ne 0) {
        Write-Output ("ERROR: {0} MHz run exited with code {1}" -f ($r / 1e6), $LASTEXITCODE)
    }
}

if (-not (Test-Path $jsonl)) { throw 'Result file was not created.' }
$rows = Get-Content $jsonl | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json }

$table = $rows | ForEach-Object {
    if ($_.error) {
        [pscustomobject]@{
            'fs, MHz'        = [math]::Round($_.fs_hz / 1e6, 1)
            'Error'         = $_.error
        }
    } else {
        [pscustomobject]@{
            'fs, MHz'          = [math]::Round($_.fs_hz / 1e6, 1)
            's'                = [math]::Round($_.wall_s, 1)
            'effective MHz'        = [math]::Round($_.effective_rate_hz / 1e6, 3)
            'lost samples'     = $_.lost_samples
            'gaps'            = $_.gap_events
            'max gap'         = $_.max_gap
            'service CPU %'       = [math]::Round($_.service_cpu_pct, 1)
            'service CPU max %'  = [math]::Round($_.service_cpu_pct_sec_max, 1)
            'client CPU %'     = [math]::Round($_.client_cpu_pct, 1)
            '1s min/max MHz'  = "{0}/{1}" -f [math]::Round($_.sec_min_samples / 1e6, 2), [math]::Round($_.sec_max_samples / 1e6, 2)
            'seconds <95%'         = $_.seconds_below_95pct
            'overload'         = $_.overload_events
            'resets'           = $_.resets
        }
    }
}

$table | Format-Table -AutoSize | Out-String -Width 240 | Write-Output
Write-Output ("Results: {0}" -f $jsonl)
if (Test-Path $events) { Write-Output ("Events:   {0}" -f $events) }
if (Test-Path $series) { Write-Output ("Series:     {0}" -f $series) }
