param(
    [ValidateSet('Install', 'Restore', 'Verify')]
    [string]$Action = 'Verify',
    [string]$BackupDirectory = '',
    [switch]$PassThru
)

$ErrorActionPreference = 'Stop'
Import-Module -Name (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1')
Import-Module -Name (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Security/Microsoft.PowerShell.Security.psd1')
& (Join-Path $PSScriptRoot 'Verify-Package.ps1')
if ($Action -eq 'Verify') { return }

$package = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'PACKAGE.json') | ConvertFrom-Json
$nativeArch = if ([Environment]::Is64BitOperatingSystem) { 'x64' } else { 'x86' }
if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') { throw 'Windows on ARM is not supported by this package.' }
if ($nativeArch -ne $package.architecture) { throw "Use the $nativeArch package for this Windows installation." }
if ([Environment]::Is64BitOperatingSystem -and -not [Environment]::Is64BitProcess) { throw 'Use native 64-bit PowerShell.' }
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run this command in an elevated PowerShell window.' }
if (Get-Process -Name 'rsp-service-panel' -ErrorAction SilentlyContinue) { throw 'Close RSP Service Panel before installation or restore.' }

$target = Join-Path $env:ProgramFiles 'SDRplay'
$serviceName = 'SDRplayAPIService'
$serviceExe = Join-Path $target 'sdrplay_apiService.exe'
$payload = Join-Path $PSScriptRoot 'payload'
# Use an independent protected location. Previous releases' backup directories
# may inherit ordinary-user write access from ProgramData; leave those intact.
$backupBase = Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'RSP1SDRDriver-v2'
$backupRoot = Join-Path $backupBase 'backups'
$trustedSid = @('S-1-5-18', 'S-1-5-32-544') # SYSTEM and built-in Administrators
$registryPath = 'SOFTWARE\SDRplay\Service\API'
$registryPaths = @('SOFTWARE\SDRplay', 'SOFTWARE\SDRplay\Service', $registryPath)
$registryValues = @{ Install_Dir = (Join-Path $target 'API'); Version = '3.15'; Release_Type = 'Stable'; SubVersion = '1' }
$views = if ([Environment]::Is64BitOperatingSystem) { @('Registry32', 'Registry64') } else { @('Registry32') }
$payloadFiles = @(Get-ChildItem -LiteralPath $payload -Recurse -File | ForEach-Object {
    $_.FullName.Substring($payload.Length + 1).Replace('\', '/')
})

function Backup-Acl([bool]$directory) {
    $acl = if ($directory) { New-Object Security.AccessControl.DirectorySecurity } else { New-Object Security.AccessControl.FileSecurity }
    $acl.SetAccessRuleProtection($true, $false)
    $acl.SetOwner([Security.Principal.SecurityIdentifier]::new($trustedSid[1]))
    foreach ($sid in $trustedSid) {
        $inheritance = if ($directory) { 'ContainerInherit,ObjectInherit' } else { 'None' }
        $rule = New-Object Security.AccessControl.FileSystemAccessRule(
            [Security.Principal.SecurityIdentifier]::new($sid), 'FullControl', $inheritance, 'None', 'Allow')
        $acl.AddAccessRule($rule)
    }
    return $acl
}

function Assert-ProtectedBackupItem([string]$path) {
    $item = Get-Item -LiteralPath $path -Force
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Backup path is a reparse point: $path" }
    $acl = Get-Acl -LiteralPath $path
    if ($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -notin $trustedSid) {
        throw "Backup path has an untrusted owner: $path"
    }
    foreach ($rule in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference.Value -notin $trustedSid) {
            throw "Backup path has an untrusted access rule: $path"
        }
    }
}

function New-ProtectedBackupDirectory([string]$path) {
    if (-not (Test-Path -LiteralPath $path)) {
        # Set the protected DACL at creation, not after inheriting ProgramData rights.
        [void][IO.Directory]::CreateDirectory($path, (Backup-Acl $true))
    }
    Assert-ProtectedBackupItem $path
}

function New-ProtectedBackupFile([string]$path) {
    return [IO.FileStream]::new($path, 'CreateNew', [Security.AccessControl.FileSystemRights]::Write,
        'None', 4096, 'None', (Backup-Acl $false))
}

function Assert-ProtectedBackupTree([string]$path) {
    Assert-ProtectedBackupItem $path
    foreach ($item in Get-ChildItem -LiteralPath $path -Force) {
        Assert-ProtectedBackupItem $item.FullName
        if ($item.PSIsContainer) { Assert-ProtectedBackupTree $item.FullName }
    }
}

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
    $directory = [IO.Path]::GetFullPath($BackupDirectory)
    if (-not [string]::Equals((Split-Path -Parent $directory), $backupRoot, [StringComparison]::OrdinalIgnoreCase)) { throw 'Not an installation backup directory.' }
    Assert-ProtectedBackupItem $backupBase
    Assert-ProtectedBackupItem $backupRoot
    Assert-ProtectedBackupTree $directory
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
New-ProtectedBackupDirectory $backupBase
New-ProtectedBackupDirectory $backupRoot
New-ProtectedBackupDirectory $directory
Stop-DriverService

try {
    $files = foreach ($relative in $payloadFiles) {
        $dest = LocalFile $target $relative
        $source = LocalFile $payload $relative
        $existed = Test-Path -LiteralPath $dest -PathType Leaf
        $hash = $null
        if ($existed) {
            $saved = LocalFile (Join-Path $directory 'files') $relative
            $parent = Split-Path -Parent $saved
            $parents = @()
            while ($parent -ne $directory) {
                $parents = @($parent) + $parents
                $parent = Split-Path -Parent $parent
            }
            foreach ($parent in $parents) { New-ProtectedBackupDirectory $parent }
            $inputFile = [IO.File]::OpenRead($dest)
            try {
                $outputFile = New-ProtectedBackupFile $saved
                try { $inputFile.CopyTo($outputFile) }
                finally { $outputFile.Dispose() }
            } finally { $inputFile.Dispose() }
            $hash = (Get-FileHash -LiteralPath $saved).Hash
        }
        [pscustomobject]@{Relative=$relative; Existed=[bool]$existed; OldHash=$hash; NewHash=(Get-FileHash -LiteralPath $source).Hash}
    }
    $state = [pscustomobject]@{Version=$package.version; Architecture=$package.architecture; Target=$target; Files=@($files); Registry=$registryBackup; RegistryKeys=$registryKeyBackup; Directories=$directoryBackup; ServiceExisted=[bool]$existing; ServiceWasRunning=[bool]$wasRunning}
    $receiptFile = New-ProtectedBackupFile (Join-Path $directory 'state.json')
    try {
        $writer = [IO.StreamWriter]::new($receiptFile, [Text.UTF8Encoding]::new($true))
        try { $writer.WriteLine(($state | ConvertTo-Json -Depth 6)) }
        finally { $writer.Dispose() }
    } finally { $receiptFile.Dispose() }
    Assert-ProtectedBackupTree $directory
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
Write-Output "RSP Service Panel: $(Join-Path $target 'Panel\rsp-service-panel.exe')"
Write-Output "BackupDirectory: $directory"
Write-Output 'The WinUSB device binding is separate; see INSTALL.md.'
if ($PassThru) { [pscustomobject]@{BackupDirectory=$directory} }
