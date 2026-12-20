param(
    [ValidateSet('Install', 'Restore', 'Verify')]
    [string]$Action = 'Verify',
    [string]$BackupDirectory = '',
    [switch]$PassThru
)

$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'Verify-Package.ps1')
if ($Action -eq 'Verify') { return }

$package = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'PACKAGE.json') | ConvertFrom-Json
$nativeArch = if ([Environment]::Is64BitOperatingSystem) { 'x64' } else { 'x86' }
if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') { throw 'Windows on ARM is not supported by this package.' }
if ($nativeArch -ne $package.architecture) { throw "Use the $nativeArch package for this Windows installation." }
if ([Environment]::Is64BitOperatingSystem -and -not [Environment]::Is64BitProcess) { throw 'Use native 64-bit PowerShell.' }
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run this command in an elevated PowerShell window.' }

$target = Join-Path $env:ProgramFiles 'SDRplay'
$serviceName = 'SDRplayAPIService'
$serviceExe = Join-Path $target 'sdrplay_apiService.exe'
$payload = Join-Path $PSScriptRoot 'payload'
$backupRoot = Join-Path $env:ProgramData 'RSP1SDRDriver\backups'
$registryPath = 'SOFTWARE\SDRplay\Service\API'
$registryPaths = @('SOFTWARE\SDRplay', 'SOFTWARE\SDRplay\Service', $registryPath)
$registryValues = @{ Install_Dir = (Join-Path $target 'API'); Version = '3.15'; Release_Type = 'Stable'; SubVersion = '1' }
$views = if ([Environment]::Is64BitOperatingSystem) { @('Registry32', 'Registry64') } else { @('Registry32') }
$payloadFiles = @(Get-ChildItem -LiteralPath $payload -Recurse -File | ForEach-Object {
    $_.FullName.Substring($payload.Length + 1).Replace('\', '/')
})

function LocalFile([string]$root, [string]$relative) {
    if ($relative -notin $payloadFiles) { throw "Unknown payload path: $relative" }
    $path = [IO.Path]::GetFullPath((Join-Path $root $relative))
    if (-not $path.StartsWith(([IO.Path]::GetFullPath($root) + '\'), [StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe file path.' }
    return $path
}

function CheckedService {
    $info = Get-CimInstance Win32_Service -Filter "Name='$serviceName'"
    if ($info) {
        $actual = [Environment]::ExpandEnvironmentVariables($info.PathName.Trim('"'))
        if ($actual -ne $serviceExe) { throw "Existing service uses another path: $actual. Restore or remove that installation using its own procedure first." }
    }
    return $info
}

function Stop-DriverService {
    $info = CheckedService
    if ($info -and $info.State -ne 'Stopped') {
        Stop-Service -Name $serviceName -ErrorAction Stop
        (Get-Service -Name $serviceName).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(30))
    }
}

function Start-DriverService {
    Start-Service -Name $serviceName -ErrorAction Stop
    (Get-Service -Name $serviceName).WaitForStatus('Running', [TimeSpan]::FromSeconds(30))
}

function Get-RegistryBackup {
    foreach ($view in $views) {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $view)
        try {
            $key = $base.OpenSubKey($registryPath)
            try {
                foreach ($name in $registryValues.Keys) {
                    $exists = $key -and $key.GetValueNames() -contains $name
                    $kind = $null; $value = $null
                    if ($exists) {
                        $kind = $key.GetValueKind($name).ToString()
                        if ($kind -notin @('String', 'ExpandString')) { throw "Unexpected registry value type for $name in $view." }
                        $value = $key.GetValue($name, $null, 'DoNotExpandEnvironmentNames')
                        if ($name -eq 'Install_Dir' -and [Environment]::ExpandEnvironmentVariables($value).TrimEnd('\') -ne $registryValues[$name]) {
                            throw 'An existing API registration points to a different directory.'
                        }
                    }
                    [pscustomobject]@{ View=$view; Name=$name; Existed=[bool]$exists; Kind=$kind; Value=$value }
                }
            } finally { if ($key) { $key.Dispose() } }
        } finally { $base.Dispose() }
    }
}

function Get-RegistryKeyBackup {
    foreach ($view in $views) {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $view)
        try {
            foreach ($path in $registryPaths) {
                $key = $base.OpenSubKey($path)
                [pscustomobject]@{ View=$view; Path=$path; Existed=[bool]$key }
                if ($key) { $key.Dispose() }
            }
        } finally { $base.Dispose() }
    }
}

function Remove-CreatedRegistryKeys($state) {
    foreach ($view in $views) {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $view)
        try {
            for ($i = $registryPaths.Count - 1; $i -ge 0; $i--) {
                $path = $registryPaths[$i]
                $entry = @($state.RegistryKeys | Where-Object { $_.View -eq $view -and $_.Path -eq $path })
                if ($entry.Count -ne 1 -or $entry[0].Existed) { continue }
                $key = $base.OpenSubKey($path)
                if (-not $key) { continue }
                try { $empty = $key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0 }
                finally { $key.Dispose() }
                if ($empty) { $base.DeleteSubKey($path, $false) }
            }
        } finally { $base.Dispose() }
    }
}

function Get-PayloadDirectories {
    $paths = @($target)
    foreach ($relative in $payloadFiles) {
        $path = Split-Path -Parent (LocalFile $target $relative)
        while ($path -ne $target) {
            $paths += $path
            $path = Split-Path -Parent $path
        }
    }
    $paths | Sort-Object -Unique
}

function Remove-CreatedDirectories($state) {
    $knownPaths = @(Get-PayloadDirectories)
    foreach ($entry in @($state.Directories | Sort-Object { $_.Path.Length } -Descending)) {
        if ($entry.Existed -or $entry.Path -notin $knownPaths) { continue }
        if ((Test-Path -LiteralPath $entry.Path -PathType Container) -and
            -not (Get-ChildItem -LiteralPath $entry.Path -Force | Select-Object -First 1)) {
            Remove-Item -LiteralPath $entry.Path
        }
    }
}

function Set-ApiRegistration($backup, [bool]$restore) {
    foreach ($view in $views) {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $view)
        try {
            $key = $base.CreateSubKey($registryPath)
            try {
                foreach ($name in $registryValues.Keys) {
                    if (-not $restore) { $key.SetValue($name, $registryValues[$name], 'String'); continue }
                    $old = @($backup | Where-Object { $_.View -eq $view -and $_.Name -eq $name })
                    if ($old.Count -ne 1) { throw 'Invalid registry backup.' }
                    if ($old[0].Existed) { $key.SetValue($name, $old[0].Value, $old[0].Kind) }
                    else { $key.DeleteValue($name, $false) }
                }
            } finally { $key.Dispose() }
        } finally { $base.Dispose() }
    }
}

function Restore-Installation($state, [string]$directory, [bool]$automaticRollback) {
    if ($state.Target -ne $target -or $state.Architecture -ne $package.architecture -or $state.Version -ne $package.version) {
        throw 'Backup does not match this package and installation directory.'
    }
    $files = @($state.Files)
    if ($files.Count -ne $payloadFiles.Count -or @($files | Select-Object -ExpandProperty Relative -Unique).Count -ne $payloadFiles.Count) {
        throw 'Backup file list does not match the payload.'
    }
    foreach ($entry in $files) {
        $dest = LocalFile $target $entry.Relative
        if ($entry.Existed) {
            $saved = LocalFile (Join-Path $directory 'files') $entry.Relative
            if ((Get-FileHash -LiteralPath $saved).Hash -ne $entry.OldHash) { throw "Invalid backup: $($entry.Relative)" }
        }
        if (-not $automaticRollback -and (Test-Path -LiteralPath $dest -PathType Leaf)) {
            $hash = (Get-FileHash -LiteralPath $dest).Hash
            if ($hash -ne $entry.NewHash -and $hash -ne $entry.OldHash) { throw "File modified after installation: $dest. Preserve that file before restoring." }
        }
    }
    $existing = CheckedService
    if ($state.ServiceExisted -and -not $existing) { throw 'The previously registered service is missing; use the original installer or restore its configuration manually.' }
    Stop-DriverService
    foreach ($entry in $files) {
        $dest = LocalFile $target $entry.Relative
        if ($entry.Existed) {
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest) | Out-Null
            Copy-Item -LiteralPath (LocalFile (Join-Path $directory 'files') $entry.Relative) -Destination $dest -Force
        } elseif (Test-Path -LiteralPath $dest -PathType Leaf) { Remove-Item -LiteralPath $dest -Force }
    }
    Set-ApiRegistration $state.Registry $true
    Remove-CreatedRegistryKeys $state
    if (-not $state.ServiceExisted -and $existing) {
        & sc.exe delete $serviceName | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'Could not remove the service registration.' }
    } elseif ($state.ServiceWasRunning) { Start-DriverService }
    Remove-CreatedDirectories $state
    Write-Output "Runtime restored from $directory"
}

if ($Action -eq 'Restore') {
    if (-not $BackupDirectory) { throw 'Supply -BackupDirectory from the original Install command.' }
    $directory = (Resolve-Path -LiteralPath $BackupDirectory).Path
    if (-not $directory.StartsWith(([IO.Path]::GetFullPath($backupRoot) + '\'), [StringComparison]::OrdinalIgnoreCase)) { throw 'Not an installation backup directory.' }
    $state = Get-Content -Raw -LiteralPath (Join-Path $directory 'state.json') | ConvertFrom-Json
    Restore-Installation $state $directory $false
    return
}

$existing = CheckedService
if ($existing -and $existing.StartMode -eq 'Disabled') { throw 'The existing service is disabled. Enable it before upgrading.' }
$wasRunning = $existing -and $existing.State -eq 'Running'
if ($existing -and $existing.State -notin @('Running', 'Stopped')) { throw 'Wait for the existing service to reach Running or Stopped.' }
$registryBackup = @(Get-RegistryBackup)
$registryKeyBackup = @(Get-RegistryKeyBackup)
$directoryBackup = @(Get-PayloadDirectories | ForEach-Object {
    [pscustomobject]@{Path=$_; Existed=(Test-Path -LiteralPath $_ -PathType Container)}
})
$directory = Join-Path $backupRoot ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Path $directory -Force | Out-Null
Stop-DriverService

try {
    $files = foreach ($relative in $payloadFiles) {
        $dest = LocalFile $target $relative
        $source = LocalFile $payload $relative
        $existed = Test-Path -LiteralPath $dest -PathType Leaf
        $hash = $null
        if ($existed) {
            $saved = LocalFile (Join-Path $directory 'files') $relative
            New-Item -ItemType Directory -Path (Split-Path -Parent $saved) -Force | Out-Null
            Copy-Item -LiteralPath $dest -Destination $saved
            $hash = (Get-FileHash -LiteralPath $saved).Hash
        }
        [pscustomobject]@{Relative=$relative; Existed=[bool]$existed; OldHash=$hash; NewHash=(Get-FileHash -LiteralPath $source).Hash}
    }
    $state = [pscustomobject]@{Version=$package.version; Architecture=$package.architecture; Target=$target; Files=@($files); Registry=$registryBackup; RegistryKeys=$registryKeyBackup; Directories=$directoryBackup; ServiceExisted=[bool]$existing; ServiceWasRunning=[bool]$wasRunning}
    $state | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $directory 'state.json') -Encoding UTF8
} catch {
    if ($wasRunning) { Start-DriverService }
    throw
}

try {
    foreach ($entry in $state.Files) {
        $dest = LocalFile $target $entry.Relative
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest) | Out-Null
        Copy-Item -LiteralPath (LocalFile $payload $entry.Relative) -Destination $dest -Force
        if ((Get-FileHash -LiteralPath $dest).Hash -ne $entry.NewHash) { throw "Failed to verify installed file: $dest" }
    }
    Set-ApiRegistration $registryBackup $false
    if (-not $existing) {
        New-Service -Name $serviceName -BinaryPathName ('"{0}"' -f $serviceExe) -DisplayName 'SDRplay API Service' -StartupType Automatic | Out-Null
    }
    Start-DriverService
} catch {
    $failure = $_
    Write-Warning "Installation failed. Restoring from $directory."
    try { Restore-Installation $state $directory $true }
    catch { Write-Warning "Automatic restore failed: $_. Retain the backup at $directory." }
    throw $failure
}

Write-Output "Installed $($package.version) to $target"
Write-Output "BackupDirectory: $directory"
Write-Output 'The WinUSB device binding is separate; see INSTALL.md.'
if ($PassThru) { [pscustomobject]@{BackupDirectory=$directory} }
