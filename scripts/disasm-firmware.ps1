param(
    [Parameter(Mandatory = $true)]
    [string]$Bin,
    [string]$Out = '',
    [switch]$NoForce
)

# Disassemble 8051 firmware with analysis/tools/disasm51 (Python, Apache-2.0).
# Requires Python 3.11+.

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Bin = (Resolve-Path $Bin).Path
if (-not $Out) {
    $Out = Join-Path $repo ('analysis\firmware\' + [IO.Path]::GetFileNameWithoutExtension($Bin) + '.asm')
}
$outDir = Split-Path -Parent ([IO.Path]::GetFullPath($Out))
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$toolSrc = Join-Path $repo 'analysis\tools\disasm51\src'
$env:PYTHONPATH = $toolSrc

$pyArgs = @('-c', "import sys; sys.argv[0]='disasm51'; from disasm51.main import main; main()")
if (-not $NoForce) { $pyArgs += '--force' }
$pyArgs += $Bin

& python @pyArgs > $Out 2>$null
if ($LASTEXITCODE -ne 0) { throw 'disasm51 failed' }
"Disassembly saved: $Out ({0} lines)" -f (Get-Content $Out | Measure-Object -Line).Lines
