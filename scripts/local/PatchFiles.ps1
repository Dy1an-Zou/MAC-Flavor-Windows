# Shared by the offline installer and its isolated file-system tests.
Set-StrictMode -Version Latest

function Read-MuelleSession {
    $session = [Diagnostics.Process]::GetCurrentProcess().SessionId
    Get-CimInstance Win32_Process -Filter "Name='muelle.exe' OR Name='muelle-settings.exe'" -ErrorAction Stop |
        Where-Object { $_.SessionId -eq $session }
}

function Get-MuelleActive([Parameter(Mandatory)][string]$Folder) {
    # CIM may lose ExecutablePath between listing a process and reading it
    # during --quit. Retry the whole snapshot, never ignore a live unknown PID.
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        $rows = @(Read-MuelleSession)
        $unknown = $false
        foreach ($row in $rows) {
            if ($row.Name -ieq 'muelle-settings.exe') { throw 'Close Muelle Settings before applying the patch.' }
            if ([string]::IsNullOrWhiteSpace($row.ExecutablePath)) {
                $unknown = $true
                continue
            }
            if ($row.Name -ine 'muelle.exe' -or $row.ExecutablePath -ine (Join-Path $Folder $row.Name)) {
                throw 'Another Muelle installation is running.'
            }
        }
        if (!$unknown) { return $rows }
        if ($attempt -lt 3) { Start-Sleep -Milliseconds 120 }
    }
    throw 'Cannot confirm the path of a running Muelle process.'
}

function Get-MuelleDigest([string]$File) {
    if (-not [IO.File]::Exists($File)) { return '' }
    if ([IO.File]::GetAttributes($File).HasFlag([IO.FileAttributes]::ReparsePoint)) {
        throw "Refusing a linked file: $File"
    }
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $File -ErrorAction Stop).Hash
}

function Get-MuellePair([string]$Folder, [hashtable]$Original, [hashtable]$Patched, [hashtable]$Previous = $null) {
    $stock = $true
    $local = $true
    $old = $null -ne $Previous
    foreach ($name in 'muelle.exe','muelle-settings.exe') {
        $hash = Get-MuelleDigest (Join-Path $Folder $name)
        $stock = $stock -and $hash.Length -eq 64 -and $hash -ceq $Original[$name]
        $local = $local -and $hash.Length -eq 64 -and $hash -ceq $Patched[$name]
        $old = $old -and $hash.Length -eq 64 -and $hash -ceq $Previous[$name]
    }
    if ($stock -and !$local) { return 'Original' }
    if ($local -and !$stock) { return 'Patched' }
    if ($old -and !$stock -and !$local) { return 'Previous' }
    return 'Other'
}

function Get-MuelleNewPreferences([string]$Raw, [string]$RestoreFrom = '') {
    # Edit exactly two existing scalar values. Preserve every other byte,
    # including nested custom settings, unknown keys, ordering and whitespace.
    $now = ConvertFrom-Json -InputObject $Raw -ErrorAction Stop
    $pet = 'xiatiao'
    $automatic = 'false'
    if ($RestoreFrom) {
        $before = ConvertFrom-Json -InputObject $RestoreFrom -ErrorAction Stop
        $pet = if ($now.mascotCharacter -ceq 'xiatiao') { $before.mascotCharacter } else { $now.mascotCharacter }
        $automatic = if ($now.autoUpdate -or $before.autoUpdate) { 'true' } else { 'false' }
    }
    if ($pet -cnotmatch '^[a-zA-Z0-9_-]+$' -or $now.mascotCharacter -isnot [string] -or
        $now.autoUpdate -isnot [bool]) { throw 'Unknown preference schema' }
    $a = [regex]'("mascotCharacter"\s*:\s*)"[a-zA-Z0-9_-]+"'
    $b = [regex]'("autoUpdate"\s*:\s*)(?:true|false)(?=\s*[,}])'
    if ($a.Matches($Raw).Count -ne 1 -or $b.Matches($Raw).Count -ne 1) { throw 'Ambiguous preference keys' }
    $changed = $a.Replace($Raw, ('$1"' + $pet + '"'))
    $changed = $b.Replace($changed, ('$1' + $automatic))
    $verified = ConvertFrom-Json -InputObject $changed -ErrorAction Stop
    if ($verified.mascotCharacter -cne $pet -or $verified.autoUpdate -ne ($automatic -ceq 'true')) {
        throw 'Failed to verify updated preferences'
    }
    return $changed
}

function Set-MuelleFile([string]$Target, [byte[]]$Bytes, [string]$Expected) {
    $at = [IO.Path]::GetDirectoryName($Target)
    $temp = Join-Path $at ('.muelle-' + [Guid]::NewGuid().ToString('N') + '.tmp')
    try {
        [IO.File]::WriteAllBytes($temp, $Bytes)
        if ((Get-MuelleDigest $Target) -cne $Expected) { throw "Concurrent modification: $Target" }
        [IO.File]::Replace($temp, $Target, [System.Management.Automation.Language.NullString]::Value)
    } finally {
        if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
    }
}

function Save-MuelleOriginal([string]$Installed, [string]$Config, [string]$Backup, [hashtable]$Stock) {
    if (![IO.Directory]::Exists($Backup)) { [void][IO.Directory]::CreateDirectory($Backup) }
    if ([IO.File]::GetAttributes($Backup).HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Linked backup' }
    foreach ($name in 'muelle.exe','muelle-settings.exe') {
        $file = Join-Path $Backup $name
        if (![IO.File]::Exists($file)) { [IO.File]::Copy((Join-Path $Installed $name), $file, $false) }
        if ((Get-MuelleDigest $file) -cne $Stock[$name]) { throw "Unexpected recovery file: $name" }
    }
    $saved = Join-Path $Backup 'config.json'
    if (![IO.File]::Exists($saved)) { [IO.File]::Copy($Config, $saved, $false) }
    [void](Get-MuelleDigest $saved)
    [void](Get-MuelleNewPreferences ([IO.File]::ReadAllText($saved)))
}

function Invoke-MuellePublish([string]$Installed, [string]$Package, [string]$Config, [string]$Backup,
                              [hashtable]$From, [hashtable]$To, [bool]$Restore, [scriptblock]$Verify,
                              [switch]$Upgrade) {
    if ($Upgrade -and $Restore) { throw 'Ambiguous update direction' }
    $previous = [ordered]@{}
    $wanted = [ordered]@{}
    $staged = [ordered]@{}
    $writes = [Collections.Generic.List[string]]::new()
    $lock = [IO.File]::Open(($Config+'.lock'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    try {
        foreach ($name in 'muelle.exe','muelle-settings.exe') {
            $path = Join-Path $Installed $name
            $src = Join-Path $Package $name
            $previous[$path] = Get-MuelleDigest $path
            if ($previous[$path] -cne $From[$name] -or (Get-MuelleDigest $src) -cne $To[$name]) {
                throw "Version or payload mismatch: $name"
            }
            if ($previous[$path] -ceq $To[$name]) { continue }
            $staged[$path] = [IO.File]::ReadAllBytes($src)
            $wanted[$path] = $To[$name]
        }
        # A point fix must not reselect a pet, reset preferences or replace
        # the sole upstream backup with a copy of the previous local build.
        if (!$Upgrade) {
            $previous[$Config] = Get-MuelleDigest $Config
            $raw = [IO.File]::ReadAllText($Config)
            $saved = if ($Restore) { [IO.File]::ReadAllText((Join-Path $Backup 'config.json')) } else { '' }
            $changed = Get-MuelleNewPreferences $raw $saved
            $staged[$Config] = [Text.Encoding]::UTF8.GetBytes($changed)
            $sha = [Security.Cryptography.SHA256]::Create()
            try {
                $wanted[$Config] = [BitConverter]::ToString($sha.ComputeHash($staged[$Config])).Replace('-','')
            } finally { $sha.Dispose() }
            if (!$Restore) { Save-MuelleOriginal $Installed $Config $Backup $From }
        }
        foreach ($path in $staged.Keys) {
            $old = [IO.File]::ReadAllBytes($path)
            Set-MuelleFile $path $staged[$path] $previous[$path]
            $previous[$path] = $old
            $writes.Add($path)
            if ((Get-MuelleDigest $path) -cne $wanted[$path]) { throw "Write verification failed: $path" }
        }
        $lock.Dispose()
        $lock = $null
        & $Verify
    } catch {
        $cause = $_
        $skipped = @()
        for ($i = $writes.Count - 1; $i -ge 0; $i--) {
            $path = $writes[$i]
            try {
                Set-MuelleFile $path $previous[$path] $wanted[$path]
            } catch { $skipped += $path }
        }
        if ($skipped.Count -gt 0) { throw "Recovery needs attention: $skipped. Cause: $cause" }
        throw $cause
    } finally {
        if ($null -ne $lock) { $lock.Dispose() }
    }
}
