$ErrorActionPreference = 'Stop'
Import-Module -Name (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1')

# Verify the extracted package without touching Windows services or drivers.
$root = [IO.Path]::GetFullPath($PSScriptRoot)
$manifest = Join-Path $root 'SHA256SUMS.txt'
$seen = @{}
foreach ($line in Get-Content -LiteralPath $manifest) {
    if ($line -notmatch '^([0-9a-f]{64})  ([A-Za-z0-9_.\-/]+)$') { throw "Invalid manifest line: $line" }
    $digest = $Matches[1]
    $relative = $Matches[2]
    if ($seen.ContainsKey($relative)) { throw "Duplicate manifest entry: $relative" }
    $path = [IO.Path]::GetFullPath((Join-Path $root $relative))
    if (-not $path.StartsWith($root + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Unsafe package path: $relative"
    }
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing package file: $relative" }
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $digest) { throw "Checksum mismatch: $relative" }
    $seen[$relative] = $true
    Write-Output "OK  $relative"
}
if (-not $seen.ContainsKey('PACKAGE.json') -or -not $seen.ContainsKey('payload/sdrplay_apiService.exe') -or
    -not $seen.ContainsKey('payload/Panel/rsp-service-panel.exe') -or -not $seen.ContainsKey('payload/Panel/LICENSES/DEPENDENCIES.txt')) {
    throw 'Incomplete package manifest.'
}
$payload = Join-Path $root 'payload'
foreach ($file in Get-ChildItem -LiteralPath $payload -Recurse -File) {
    $relative = $file.FullName.Substring($root.Length + 1).Replace('\', '/')
    if (-not $seen.ContainsKey($relative)) { throw "Unlisted payload file: $relative" }
}
Write-Output "Verified $($seen.Count) package files."
