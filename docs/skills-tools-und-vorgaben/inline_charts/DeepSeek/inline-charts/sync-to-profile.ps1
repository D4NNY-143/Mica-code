#!/usr/bin/env pwsh
# Sync this plugin to the location the DSH Desktop profile installs from.
#
# WHY TWO COPIES: the authoritative installed plugin lives inside the DSH
# profile, while the working source stays in the project folder because only
# there do the build-time tools run (vendor bundles, client bundle, tests) and
# only the profile copy is what the running Host loads. This script makes the
# direction explicit: project source -> installed plugin.
#
# Usage:  powershell -NoProfile -File .\sync-to-profile.ps1 [-Target <plugin-dir>]
#         powershell -NoProfile -File .\sync-to-profile.ps1 -DryRun
#         powershell -NoProfile -File .\sync-to-profile.ps1 -Verify   # exit 1 on drift
#
# Exit codes: 0 = in sync (or synced), 1 = drift detected with -Verify, 2 = error.

[CmdletBinding()]
param(
    [switch]$DryRun,
    [switch]$Verify,
    [string]$Target
)

$ErrorActionPreference = 'Stop'

$source = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $Target) {
    $Target = Join-Path $HOME '.dsh\profiles\desktop\plugins\inline-charts'
}
$target = $Target.TrimEnd('\', '/')

if (-not (Test-Path $target)) {
    Write-Error "Target plugin directory not found: $target"
    exit 2
}

# `node_modules` is intentionally excluded: the installed copy owns its own
# pnpm-linked tree and the source tree reaches it through a directory junction.
$skipDirs = @('node_modules', '.git')

function Get-SyncFiles {
    param([string]$Root)
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $stack.Push($Root)
    $found = [System.Collections.Generic.List[string]]::new()
    while ($stack.Count -gt 0) {
        $dir = $stack.Pop()
        foreach ($entry in [System.IO.Directory]::GetFileSystemEntries($dir)) {
            $name = [System.IO.Path]::GetFileName($entry)
            if ([System.IO.Directory]::Exists($entry)) {
                if ($skipDirs -contains $name) { continue }
                $stack.Push($entry)
                continue
            }
            $found.Add($entry)
        }
    }
    return $found
}

function Get-HashOf {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

$files = Get-SyncFiles -Root $source
$copied = [System.Collections.Generic.List[string]]::new()
$same = [System.Collections.Generic.List[string]]::new()
$drifted = [System.Collections.Generic.List[string]]::new()

foreach ($file in $files) {
    $relative = $file.Substring($source.Length + 1)
    $destination = Join-Path $target $relative
    $exists = Test-Path -LiteralPath $destination
    if ($exists -and ((Get-HashOf $file) -eq (Get-HashOf $destination))) {
        $same.Add($relative)
        continue
    }
    $drifted.Add($relative)
    if ($Verify) { continue }
    $destinationDir = Split-Path -Parent $destination
    if (-not (Test-Path -LiteralPath $destinationDir)) {
        if (-not $DryRun) { New-Item -ItemType Directory -Force -Path $destinationDir | Out-Null }
    }
    if (-not $DryRun) { Copy-Item -LiteralPath $file -Destination $destination -Force }
    $copied.Add($relative)
}

# Files that exist only in the installed copy are drift too.
foreach ($file in (Get-SyncFiles -Root $target)) {
    $relative = $file.Substring($target.Length + 1)
    if (-not (Test-Path -LiteralPath (Join-Path $source $relative))) {
        $drifted.Add("(only installed) $relative")
    }
}

Write-Host "source : $source"
Write-Host "target : $target"
Write-Host ("unchanged: {0} file(s)" -f $same.Count)

if ($Verify) {
    if ($drifted.Count -eq 0) {
        Write-Host 'in sync'
        exit 0
    }
    Write-Host ("DRIFT: {0} file(s)" -f $drifted.Count)
    foreach ($name in $drifted) { Write-Host "  ! $name" }
    exit 1
}

Write-Host ("copied : {0} file(s)" -f $copied.Count)
foreach ($name in $copied) { Write-Host "  + $name" }
if ($DryRun) { Write-Host '(dry run: nothing was written)' }

Write-Host ''
Write-Host 'Next steps after a sync that touched index.js or lib/client.js:'
Write-Host '  1. reload the bundle in DSH (Plugins page, or restart the app)'
Write-Host '  2. reload the page so the browser loads the new client bundle'
Write-Host '  3. node --test "test/*.test.mjs"   (from the target directory)'
exit 0
