# Test-owned files only. No Muelle launch, real preferences or live process manipulation.
$ErrorActionPreference='Stop'
$module = Join-Path $PSScriptRoot 'PatchFiles.ps1'
$source = [IO.File]::ReadAllText($module)
$root = Join-Path ([IO.Path]::GetTempPath()) ('muelle-files-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
function Assert-Patch([bool]$Ok,[string]$Name) {
    if (!$Ok) { throw "Invariant: $Name" }
}
function Test-PatchFiles([string]$ScriptPath,[string]$Id) {
    . $ScriptPath
    $install = Join-Path $root "$Id\live"
    $package = Join-Path $root "$Id\payload"
    $backup = Join-Path $root "$Id\last"
    $config = Join-Path $root "$Id\config.json"
    [void][IO.Directory]::CreateDirectory($install)
    [void][IO.Directory]::CreateDirectory($package)
    if ($Id -eq 'unchanged' -or $Id -like 'process-*') {
        # Repeat a real shutdown race in isolation. No desktop enumeration.
        $probe = @{live=$null; first=$null; calls=0}
        function Read-MuelleSession {
            $probe.calls++
            if ($probe.calls -eq 1) { return $probe.first }
            if ($null -ne $probe.live) { return $probe.live }
        }
        $gone=[pscustomobject]@{Name='muelle.exe';ExecutablePath=$null}
        $valid=[pscustomobject]@{Name='muelle.exe';ExecutablePath=(Join-Path $install 'muelle.exe')}
        $foreign=[pscustomobject]@{Name='muelle.exe';ExecutablePath=(Join-Path $package 'muelle.exe')}
        $settings=[pscustomobject]@{Name='muelle-settings.exe';ExecutablePath=(Join-Path $install 'muelle-settings.exe')}
        $probe.first=@($valid,$gone)
        Assert-Patch (@(Get-MuelleActive $install).Count -eq 0 -and $probe.calls -eq 2) 'exited-snapshot'
        $probe.live=$valid
        $probe.calls=0
        $present=@(Get-MuelleActive $install)
        Assert-Patch ($present.Count -eq 1 -and $present[0] -eq $valid -and $probe.calls -eq 2) 'renew-snapshot'
        foreach ($case in @(
            @('unknown-live',$gone,'Cannot confirm the path of a running Muelle process.'),
            @('foreign-live',$foreign,'Another Muelle installation is running.'),
            @('settings-live',$settings,'Close Muelle Settings before applying the patch.')
        )) {
            $probe.live=$case[1]
            $probe.calls=0
            $problem=''
            try { [void](Get-MuelleActive $install) } catch { $problem=$_.Exception.Message }
            Assert-Patch ($problem -ceq $case[2]) $case[0]
        }
    }
    $stock=@{}
    $localPair=@{}
    foreach ($name in 'muelle.exe','muelle-settings.exe') {
        $path=Join-Path $install $name
        $src=Join-Path $package $name
        [IO.File]::WriteAllText($path,"stock/$name")
        [IO.File]::WriteAllText($src,"build/$name")
        $stock[$name]=Get-MuelleDigest $path
        $localPair[$name]=Get-MuelleDigest $src
    }
    $initial = '{ "mascotCharacter":"cat","mascot":true, "autoUpdate":true,"checkUpdates": true, "nested": {"tag":"untouched", "n": 1.00}}'
    [IO.File]::WriteAllText($config,$initial)
    Assert-Patch ((Get-MuellePair $install $stock $localPair) -ceq 'Original') 'stock'
    Assert-Patch ((Get-MuellePair $package $stock $localPair) -ceq 'Patched') 'payload'
    $main=Join-Path $install 'muelle.exe'
    $options=Join-Path $install 'muelle-settings.exe'
    [IO.File]::WriteAllText($main,'future-official')
    Assert-Patch ((Get-MuellePair $install $stock $localPair) -ceq 'Other') 'future-main'
    [IO.File]::WriteAllText($options,'build/muelle-settings.exe')
    Assert-Patch ((Get-MuellePair $install $stock $localPair) -ceq 'Other') 'mixed'
    [IO.File]::WriteAllText($main,'stock/muelle.exe')
    Assert-Patch ((Get-MuellePair $install $stock $localPair) -ceq 'Other') 'future-settings'
    [IO.File]::WriteAllText($options,'stock/muelle-settings.exe')
    $rejected=$false
    try { Set-MuelleFile $main ([byte[]]@(1,2,3)) ('0'*64) } catch { $rejected=$true }
    Assert-Patch ($rejected -and (Get-MuelleDigest $main) -ceq $stock['muelle.exe']) 'concurrent-write'
    $unknown=$false
    try { [void](Get-MuelleNewPreferences '{"mascotCharacter":"cat","autoUpdate":true,"addon":{"autoUpdate":false}}') } catch { $unknown=$true }
    Assert-Patch $unknown 'ambiguous'
    $rejected=$false
    try { Invoke-MuellePublish $install $package $config $backup $stock $localPair $false { throw 'Startup-failed' } }
    catch { if ($_.Exception.Message -cne 'Startup-failed') { throw }; $rejected=$true }
    Assert-Patch $rejected 'verify'
    Assert-Patch ((Get-MuellePair $install $stock $localPair) -ceq 'Original') 'rollback-pair'
    Assert-Patch ([IO.File]::ReadAllText($config) -ceq $initial) 'rollback-config'
    Assert-Patch ((Get-MuellePair $backup $stock $localPair) -ceq 'Original') 'backup'
    Invoke-MuellePublish $install $package $config $backup $stock $localPair $false {}
    Assert-Patch ((Get-MuellePair $install $stock $localPair) -ceq 'Patched') 'published'
    $expected=$initial.Replace('"cat"','"xiatiao"').Replace('"autoUpdate":true','"autoUpdate":false')
    Assert-Patch ([IO.File]::ReadAllText($config) -ceq $expected) 'targeted-config'
    # Upgrade a recognized local pair. Never overwrite an intervening pet
    # choice or replace the recovery set with another local build.
    $prior = $localPair
    $localPair = @{}
    foreach ($name in 'muelle.exe','muelle-settings.exe') {
        $next = Join-Path $package $name
        [IO.File]::WriteAllText($next,"fix/$name")
        $localPair[$name] = Get-MuelleDigest $next
    }
    Assert-Patch ((Get-MuellePair $install $stock $localPair $prior) -ceq 'Previous') 'known-prior'
    [IO.File]::WriteAllText($main,'fix/muelle.exe')
    Assert-Patch ((Get-MuellePair $install $stock $localPair $prior) -ceq 'Other') 'mixed-prior'
    [IO.File]::WriteAllText($main,'build/muelle.exe')
    $custom = $expected.Replace('xiatiao','fox')
    [IO.File]::WriteAllText($config,$custom)
    $rejected = $false
    try { Invoke-MuellePublish $install $package $config $backup $prior $localPair $false -Upgrade -Verify {throw 'upgrade failed'} }
    catch { if ($_.Exception.Message -cne 'upgrade failed') {throw}; $rejected=$true }
    Assert-Patch ($rejected -and (Get-MuellePair $install $stock $localPair $prior) -ceq 'Previous') 'rollback-upgrade'
    Invoke-MuellePublish $install $package $config $backup $prior $localPair $false -Upgrade -Verify {}
    Assert-Patch ((Get-MuellePair $install $stock $localPair $prior) -ceq 'Patched') 'upgraded'
    Assert-Patch ([IO.File]::ReadAllText($config) -ceq $custom) 'upgrade-choice'
    Assert-Patch ((Get-MuellePair $backup $stock $localPair $prior) -ceq 'Original') 'original-preserved'
    Assert-Patch ([IO.File]::ReadAllText((Join-Path $backup 'config.json')) -ceq $initial) 'original-config-preserved'
    [IO.File]::WriteAllText($config, $expected.Replace('untouched','new choice'))
    Invoke-MuellePublish $install $backup $config $backup $localPair $stock $true {}
    Assert-Patch ((Get-MuellePair $install $stock $localPair) -ceq 'Original') 'restored'
    Assert-Patch ([IO.File]::ReadAllText($config) -ceq $initial.Replace('untouched','new choice')) 'restore-user-edit'
    [IO.File]::WriteAllText((Join-Path $package 'muelle-settings.exe'),'future')
    $rejected=$false
    try { Invoke-MuellePublish $install $package $config $backup $stock $localPair $false {} } catch { $rejected=$true }
    Assert-Patch ($rejected -and (Get-MuellePair $install $stock $localPair) -ceq 'Original') 'changed-payload'
}
$problems=$null
[void][Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'Apply-Muelle.ps1'),[ref]$null,[ref]$problems)
if ($problems) { throw $problems[0] }
Test-PatchFiles $module 'unchanged'
$variants = @(
    @('stock-first','$stock = $stock -and $hash.Length','$stock = $hash.Length','future-main'),
    @('local-first','$local = $local -and $hash.Length','$local = $hash.Length','mixed'),
    @('stale-write','(Get-MuelleDigest $Target) -cne $Expected','$false','concurrent-write'),
    @('duplicate-setting','$b.Matches($Raw).Count -ne 1','$false','ambiguous'),
    @('lost-rollback','Set-MuelleFile $path $previous[$path] $wanted[$path]','[void]$path','rollback-pair'),
    @('auto-install',('$automatic = '+"'false'"),('$automatic = '+"'true'"),'targeted-config'),
    @('skip-verification','& $Verify','[void]$Verify','verify'),
    @('old-first','$old = $old -and $hash.Length','$old = ($null -ne $Previous) -and $hash.Length','mixed-prior'),
    @('reject-known-prior','if ($old -and !$stock -and !$local)', 'if ($false)','known-prior'),
    @('process-skip-unknown','$unknown = $true','$unknown = $false','exited-snapshot'),
    @('process-ignore-foreign','$row.ExecutablePath -ine (Join-Path $Folder $row.Name)','$false','foreign-live'),
    @('process-unknown-as-gone',"throw 'Cannot confirm the path of a running Muelle process.'",'return','unknown-live')
)
$caught=0
foreach ($v in $variants) {
    $mutated=$source.Replace($v[1],$v[2])
    if ($mutated -ceq $source) { throw "No change for $($v[0])" }
    $file=Join-Path $root ($v[0]+'.ps1')
    [IO.File]::WriteAllText($file,$mutated)
    try { Test-PatchFiles $file $v[0] }
    catch {
        if ($_.Exception.Message -cne ('Invariant: '+$v[3])) { throw }
        Write-Output "caught $($v[0]) by $($v[3])"
        $caught++
    }
}
if ($caught -ne $variants.Count) { throw 'A publication gate mutant survived' }
Write-Output "MUELLE_PATCH caught=$caught missed=0 unviable=0 timeout=0"

# Optional packaged-patch rehearsal in the managed temporary directory.
if ($env:MUELLE_PORT_CHECK) {
    $dir = $env:MUELLE_PORT_CHECK
    $port = Join-Path $dir 'Port-Muelle.ps1'
    $patch = Join-Path $dir 'Muelle-local.patch'
    $copy = Join-Path ([IO.Path]::GetTempPath()) ('src-' + [guid]::NewGuid().ToString('N').Substring(0,12))
    $top = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
    $commit = '163475836f1905cfc0cbb725d06813cb2a1b46d6'
    function Invoke-PortGit {
        & git -c core.longpaths=true -c core.safecrlf=false -c core.hooksPath=NUL @args
        if ($LASTEXITCODE -ne 0) { throw "Failed: git $args" }
    }
    Invoke-PortGit clone --local --shared --quiet --no-checkout --no-tags -- $top $copy
    Invoke-PortGit -C $copy checkout --quiet --detach $commit
    & $port -Repo $copy
    Assert-Patch (@(Invoke-PortGit -C $copy status --porcelain).Count -eq 0) 'check-is-read-only'
    & $port -Repo $copy -Mode Apply
    Invoke-PortGit -C $copy add -N -- apps crates scripts/local
    $generated = Join-Path $root 'replay.patch'
    Invoke-PortGit -C $copy diff --binary --full-index --no-textconv --no-ext-diff --output=$generated HEAD
    Assert-Patch ((Get-FileHash -LiteralPath $patch).Hash -ceq (Get-FileHash -LiteralPath $generated).Hash) 'binary-diff'
    Invoke-PortGit -C $copy apply --check --reverse --whitespace=nowarn -- $patch
    $rejected = $false
    try { & $port -Repo $copy -Mode Apply }
    catch {
        if ($_.Exception.Message -notmatch 'Use a clean Muelle checkout') { throw }
        $rejected = $true
    }
    Assert-Patch $rejected 'preserve-edits'
    Write-Output "MUELLE_PORT source=$commit match=exact reverse=clean edited=refused"
}
