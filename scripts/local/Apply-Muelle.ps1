#Requires -Version 5.1
# Default is read-only. Official updates need their own verified port.
[CmdletBinding()]
param([ValidateSet('Check','Install','Restore')][string]$Mode='Check')
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'PatchFiles.ps1')
$userLocal = [Environment]::GetFolderPath('LocalApplicationData')
$installed = Join-Path $userLocal 'Programs\Muelle'
$backup = Join-Path $userLocal 'Muelle\backup\0.1.46-original'
$config = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'Muelle\config.json'
$payload = Join-Path $PSScriptRoot 'payload'
$exe = Join-Path $installed 'muelle.exe'
$stock = @{
    'muelle.exe'='0D8B9E85E34C8986E3C957FAAF91958A1D4C9E13760A6A29F958F7FE40407595'
    'muelle-settings.exe'='A052CC9AAB61D89B4FF988D49C08DEC71F01360188AF0ED13109AD5538DFC6BD'
}
$hook = '003050C7D69DBA6DB9200CDF0743A862BDFAD7DDB10F0147DD22CF253EAD3E1C'
$localPair = @{
    'muelle.exe'='@DOCK_SHA256@'
    'muelle-settings.exe'='@SETTINGS_SHA256@'
}
# Only verified local 0.1.46 pairs may upgrade without touching preferences.
$previousLocal = @{
    'muelle.exe'='5610864C21D68187BB4BBEF6EF53A020E289F487C4C9EB7C5993DA2E7330663E'
    'muelle-settings.exe'='23262351FDC8678914ECC1A0259C61E1482B4A85D40504602D5D7FF18E2F2C61'
}
$stackLocal = @{
    'muelle.exe'='5A4798186A568EAFB6B7CEC4D699A7A5458F67AABF5788FEA8151751A202FA16'
    'muelle-settings.exe'=$previousLocal['muelle-settings.exe']
}
$initialLocal = @{
    'muelle.exe'='EA5740CF9DDE99791921BAC8ED07EDC7176317BE268D4427ACE67906E4ACECD1'
    'muelle-settings.exe'='23262351FDC8678914ECC1A0259C61E1482B4A85D40504602D5D7FF18E2F2C61'
}
function Close-MuelleGracefully {
    if (@(Get-MuelleActive $installed).Count -eq 0) { return }
    $quit = Start-Process -FilePath $exe -ArgumentList '--quit' -WorkingDirectory $installed -WindowStyle Hidden -PassThru
    if (!$quit.WaitForExit(8000) -or $quit.ExitCode -ne 0) { throw 'Muelle --quit failed' }
    $timeout = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 300
        if (@(Get-MuelleActive $installed).Count -eq 0) { return }
    } while ($timeout.Elapsed.TotalSeconds -lt 20)
    throw 'Muelle is still running. No forced termination.'
}
function Start-MuelleChecked {
    $main = Start-Process -FilePath $exe -WorkingDirectory $installed -WindowStyle Hidden -PassThru
    $wait = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 500
        $main.Refresh()
        if ($main.HasExited) { throw "Muelle exited during startup, code $($main.ExitCode)" }
        if ($wait.Elapsed.TotalSeconds -ge 9) {
            $rows = @(Get-MuelleActive $installed)
            $guard = @($rows | Where-Object { $_.CommandLine -match ('--guard\s+' + $main.Id + '(\s|$)') })
            if ($guard.Count -eq 1 -and $main.Responding) {
                Write-Output "Muelle running: PID $($main.Id), guard $($guard[0].ProcessId)"
                return
            }
        }
    } while ($wait.Elapsed.TotalSeconds -lt 25)
    throw 'Muelle did not confirm its watchdog'
}
function Assert-MuelleFiles {
    if ((Get-MuelleDigest (Join-Path $installed 'muelle_hook.dll')) -cne $hook) {
        throw 'Unrecognized hook. Please port the source patch to the current Muelle version.'
    }
    $state = Get-MuellePair $installed $stock $localPair $previousLocal
    if ($state -ceq 'Other') { throw 'Unknown or mixed version. The installed files were left alone.' }
    if ((Get-MuellePair $payload $stock $localPair) -cne 'Patched') { throw 'Invalid local payload' }
    if ($state -cne 'Original' -and (Get-MuellePair $backup $stock $localPair) -cne 'Original') {
        throw 'Missing or modified original files'
    }
    return $state
}

$mutex = New-Object Threading.Mutex($false,'Local\Muelle.LocalPatch.046')
$held = $false
try {
    $held = $mutex.WaitOne(0)
    if (!$held) { throw 'Another patch operation is in progress.' }
    if ((Get-MuellePair $installed $stock $localPair $initialLocal) -ceq 'Previous') {
        $previousLocal = $initialLocal
    } elseif ((Get-MuellePair $installed $stock $localPair $stackLocal) -ceq 'Previous') {
        $previousLocal = $stackLocal
    }
    $state = Assert-MuelleFiles
    Write-Output "Muelle 0.1.46: $state"
    if ($Mode -eq 'Check') { return }
    $restore = $Mode -ceq 'Restore'
    if (($restore -and $state -ceq 'Original') -or (!$restore -and $state -ceq 'Patched')) {
        Write-Output 'Already in the requested state.'
        return
    }
    $upgrade = $state -ceq 'Previous' -and !$restore
    $from = $stock
    $to = $localPair
    $package = $payload
    $saved = ''
    if ($restore) {
        $from = $localPair
        $to = $stock
        $package = $backup
        $saved = [IO.File]::ReadAllText((Join-Path $backup 'config.json'))
    }
    if ($state -ceq 'Previous') { $from = $previousLocal }
    if (!$upgrade) { [void](Get-MuelleNewPreferences ([IO.File]::ReadAllText($config)) $saved) }
    $running = @(Get-MuelleActive $installed).Count -gt 0
    if ($state -ceq 'Original') { Save-MuelleOriginal $installed $config $backup $stock }
    if ((Assert-MuelleFiles) -cne $state) { throw 'Muelle changed during preflight.' }
    try {
        if ($running) { Close-MuelleGracefully }
        if (@(Get-MuelleActive $installed).Count -ne 0 -or (Assert-MuelleFiles) -cne $state) {
            throw 'Muelle changed or restarted during preflight.'
        }
        Invoke-MuellePublish $installed $package $config $backup $from $to $restore -Upgrade:$upgrade -Verify {
            if ($running) {
                try { Start-MuelleChecked }
                catch { Close-MuelleGracefully; throw }
            }
        }
    } catch {
        $failure = $_
        if ($running -and @(Get-MuelleActive $installed).Count -eq 0 -and (Assert-MuelleFiles) -ceq $state) { Start-MuelleChecked }
        throw $failure
    }
    Write-Output "Verified: $(Assert-MuelleFiles). Recovery: $backup"
} finally {
    if ($held) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
