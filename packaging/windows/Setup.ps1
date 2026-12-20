param(
    [Parameter(Mandatory)]
    [ValidateSet('Install', 'Restore')][string]$Action,
    [switch]$WinUsb
)

$ErrorActionPreference = 'Stop'
$receipt = Join-Path (Split-Path -Parent $PSScriptRoot) 'setup-state.json'
$driver = Join-Path $PSScriptRoot 'driver'
$helper = Join-Path $driver 'openrsp_winusb.exe'
$runtime = Join-Path $PSScriptRoot 'Install.ps1'
$log = Join-Path (Split-Path -Parent $PSScriptRoot) 'setup.log'

function Save-State($state) {
    $temporary = "$receipt.tmp"
    $state | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $temporary -Encoding UTF8
    Move-Item -LiteralPath $temporary -Destination $receipt -Force
}

function Get-UsbState {
    $lines = @(& $helper status)
    if ($LASTEXITCODE -ne 0) { throw 'WinUSB status failed.' }
    $summary = @($lines | Where-Object { $_ -match '^OpenRSP packages: \d+, SDRplay packages: \d+, OpenRSP certificates \(Root \+ TrustedPublisher\): \d+$' })
    if ($summary.Count -ne 1 -or $summary[0] -notmatch '^OpenRSP packages: (\d+), SDRplay packages: (\d+), OpenRSP certificates \(Root \+ TrustedPublisher\): (\d+)$') {
        throw 'Unexpected WinUSB status.'
    }
    $ours = [int]$Matches[1]; $vendor = [int]$Matches[2]; $certs = [int]$Matches[3]
    $identity = @($lines | Where-Object { $_ -match '^\s+OpenRSP package:' } | ForEach-Object { $_.Trim() })
    foreach ($store in 'Root', 'TrustedPublisher') {
        $identity += @(Get-ChildItem "Cert:\LocalMachine\$store" | Where-Object {
            $_.Subject -eq 'CN=OpenRSP WinUSB driver package (created on this PC)'
        } | ForEach-Object { "$store/$($_.Thumbprint)" })
    }
    [pscustomobject]@{OpenRsp=$ours; Vendor=$vendor; Certificates=$certs; Identity=@($identity | Sort-Object)}
}

try {
    Start-Transcript -Path $log -Append | Out-Null
    & (Join-Path $PSScriptRoot 'Verify-Package.ps1') | Out-Host
    if ($Action -eq 'Install') {
        if (Test-Path -LiteralPath $receipt) { throw 'Restore the previous setup through Windows Apps first.' }
        $before = if ($WinUsb) { Get-UsbState } else { $null }
        $result = @(& $runtime -Action Install -PassThru)
        $result | Out-Host
        $backup = @($result | Where-Object { $_.PSObject.Properties.Name -contains 'BackupDirectory' })
        if ($backup.Count -ne 1) { throw 'Runtime did not return a backup directory.' }
        $state = [pscustomobject]@{BackupDirectory=$backup[0].BackupDirectory; RuntimeRestored=$false; WinUsbOwned=$false; WinUsbIdentity=@()}
        try { Save-State $state }
        catch { & $runtime -Action Restore -BackupDirectory $state.BackupDirectory | Out-Host; throw }
        if ($WinUsb -and $before.OpenRsp -eq 0 -and $before.Vendor -eq 0 -and $before.Certificates -eq 0) {
            & $helper auto $driver | Out-Host
            $code = $LASTEXITCODE
            $after = Get-UsbState
            $state.WinUsbOwned = $after.OpenRsp -gt 0 -or $after.Certificates -gt 0
            $state.WinUsbIdentity = $after.Identity
            Save-State $state
            if ($code -eq 3) { exit 3 }
            if ($code -notin 0,4 -or ($code -eq 0 -and $after.OpenRsp -eq 0)) { exit 10 }
        } elseif ($WinUsb) {
            Write-Output 'Existing WinUSB package or OpenRSP certificate detected and preserved.'
        }
    } else {
        $state = Get-Content -Raw -LiteralPath $receipt | ConvertFrom-Json
        if (-not $state.RuntimeRestored) {
            & $runtime -Action Restore -BackupDirectory $state.BackupDirectory | Out-Host
            $state.RuntimeRestored = $true
            Save-State $state
        }
        if ($state.WinUsbOwned) {
            $current = Get-UsbState
            if ($current.OpenRsp -eq 0 -and $current.Certificates -eq 0) { exit 0 }
            if (@($state.WinUsbIdentity).Count -ne @($current.Identity).Count -or
                (Compare-Object @($state.WinUsbIdentity) @($current.Identity))) {
                Write-Warning 'WinUSB packages or certificates changed since setup. The current binding was preserved.'
                exit 11
            }
            & $helper uninstall | Out-Host
            $code = $LASTEXITCODE
            if ($code -notin 0,3) { throw 'WinUSB removal failed; retry the uninstall after checking the device.' }
            if ($code -eq 3) { exit 3 }
        }
    }
    exit 0
} catch {
    Write-Error -ErrorAction Continue $_
    exit 1
} finally {
    Stop-Transcript -ErrorAction SilentlyContinue | Out-Null
}
