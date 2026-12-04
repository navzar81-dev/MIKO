<#
.SYNOPSIS
    Bumps the MIKO SemVer version across package.json, Cargo.toml, and tauri.conf.json.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Update-FileRegex {
    param(
        [string]$Path,
        [string]$Pattern,
        [string]$Replacement
    )
    $raw = [System.IO.File]::ReadAllText($Path)
    $updated = [regex]::Replace($raw, $Pattern, $Replacement, 1)
    if ($updated -eq $raw) {
        throw "Pattern '$Pattern' did not match in $Path"
    }
    [System.IO.File]::WriteAllText($Path, $updated, $Utf8NoBom)
    Write-Host "Updated $Path -> $Version"
}

Update-FileRegex `
    -Path (Join-Path $RepoRoot "package.json") `
    -Pattern '"version":\s*"\d+\.\d+\.\d+"' `
    -Replacement "`"version`": `"$Version`""

Update-FileRegex `
    -Path (Join-Path $RepoRoot "src-tauri\Cargo.toml") `
    -Pattern '(?m)^version\s*=\s*"\d+\.\d+\.\d+"' `
    -Replacement "version = `"$Version`""

Update-FileRegex `
    -Path (Join-Path $RepoRoot "src-tauri\tauri.conf.json") `
    -Pattern '"version":\s*"\d+\.\d+\.\d+"' `
    -Replacement "`"version`": `"$Version`""

$changelogPath = Join-Path $RepoRoot "CHANGELOG.md"
if (Test-Path $changelogPath) {
    $changelog = [System.IO.File]::ReadAllText($changelogPath)
    if ($changelog -notmatch [regex]::Escape("## [$Version]")) {
        $today = (Get-Date).ToString("yyyy-MM-dd")
        $entry = "## [$Version] - $today`r`n`r`n### Added`r`n- TBD`r`n`r`n"
        $updatedChangelog = [regex]::Replace($changelog, '(?m)^## \[', "$entry## [", 1)
        if ($updatedChangelog -ne $changelog) {
            [System.IO.File]::WriteAllText($changelogPath, $updatedChangelog, $Utf8NoBom)
            Write-Host "Inserted section [$Version] in CHANGELOG.md"
        }
    }
}

Write-Host ""
Write-Host "Version bumped to $Version."
Write-Host "Next: build signed installer with TAURI_SIGNING_PRIVATE_KEY set, then run scripts\publish-update-manifest.ps1 -Version $Version"
