#Requires -Version 5.1
# Works on a separate Git checkout. Never starts, stops or replaces an application.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Repo,
    [ValidateSet('Check','Apply')][string]$Mode='Check'
)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$patch=Join-Path $PSScriptRoot 'Muelle-local.patch'
$hash='@SOURCE_SHA256@'
if (!(Test-Path -LiteralPath $patch -PathType Leaf) -or
    (Get-FileHash -LiteralPath $patch -Algorithm SHA256).Hash -cne $hash) {
    throw 'Missing or modified source patch.'
}
$repoDir=(Resolve-Path -LiteralPath $Repo).ProviderPath.TrimEnd('\','/')
if ($env:GIT_DIR -or $env:GIT_WORK_TREE -or $env:GIT_INDEX_FILE) {
    throw 'Use a new shell without Git path overrides.'
}
$gitRoot=& git -c core.longpaths=true -C $repoDir rev-parse --show-toplevel
if ($LASTEXITCODE -ne 0 -or !$gitRoot -or [IO.Path]::GetFullPath($gitRoot) -ine $repoDir) {
    throw 'Pass the root of a Muelle Git checkout.'
}
foreach ($item in 'Cargo.toml','apps/dock/src/menubar.rs','apps/settings/src/App.tsx','crates/muelle-config/src/config.rs') {
    if (!(Test-Path -LiteralPath (Join-Path $repoDir $item) -PathType Leaf)) {
        throw "Missing Muelle file: $item"
    }
}
$changes=@(& git -c core.longpaths=true -C $repoDir status --porcelain --untracked-files=normal)
if ($LASTEXITCODE -ne 0 -or $changes.Count -gt 0) {
    throw 'Use a clean Muelle checkout. No files were changed.'
}
$head=& git -c core.longpaths=true -C $repoDir rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Cannot resolve HEAD.' }
Write-Output "Target checkout: $head"
& git -c core.longpaths=true -C $repoDir -c core.safecrlf=false apply --check --index --binary --whitespace=nowarn -- $patch
if ($LASTEXITCODE -ne 0) {
    throw 'Patch conflicts with this version. Port the reported files before building. Nothing was applied.'
}
if ($Mode -ceq 'Check') { Write-Output 'Source patch fits. No build or installation was performed.'; return }
& git -c core.longpaths=true -C $repoDir -c core.safecrlf=false apply --binary --whitespace=nowarn -- $patch
if ($LASTEXITCODE -ne 0) { throw 'Apply failed. Inspect the worktree.' }
Write-Output 'Applied to the source worktree only. Review the changes and rebuild for that version before installing.'
