<#
.SYNOPSIS
    Copies the signed NSIS installer to miko-assistant/website/downloads and generates updates/latest.json.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version,

    [string]$Notes = "MIKO v$Version update. See CHANGELOG.md for details.",

    [string]$WebsiteDir = "",

    [string]$BaseUrl = "https://miko-assistant.netlify.app"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($WebsiteDir)) {
    $WebsiteDir = Join-Path (Split-Path -Parent $RepoRoot) "miko-assistant\website"
}

$NsisDir = Join-Path $RepoRoot "src-tauri\target\release\bundle\nsis"
$ExeName = "MIKO_${Version}_x64-setup.exe"
$ExePath = Join-Path $NsisDir $ExeName
$SigPath = "$ExePath.sig"

if (-not (Test-Path $ExePath)) {
    throw "Signed installer not found: $ExePath"
}
if (-not (Test-Path $SigPath)) {
    throw "Updater signature (.sig) not found: $SigPath. Ensure TAURI_SIGNING_PRIVATE_KEY was set during tauri build."
}

$Signature = [System.IO.File]::ReadAllText($SigPath).Trim()
if ([string]::IsNullOrWhiteSpace($Signature)) {
    throw "Signature file is empty: $SigPath"
}

$DownloadsDir = Join-Path $WebsiteDir "downloads"
$UpdatesDir = Join-Path $WebsiteDir "updates"
New-Item -ItemType Directory -Force -Path $DownloadsDir | Out-Null
New-Item -ItemType Directory -Force -Path $UpdatesDir | Out-Null

$DestExePath = Join-Path $DownloadsDir $ExeName
Copy-Item -Path $ExePath -Destination $DestExePath -Force

$PubDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
$Manifest = [ordered]@{
    version   = $Version
    notes     = $Notes
    pub_date  = $PubDate
    platforms = [ordered]@{
        "windows-x86_64" = [ordered]@{
            signature = $Signature
            url       = "$($BaseUrl.TrimEnd('/'))/downloads/$ExeName"
        }
    }
}

$ManifestPath = Join-Path $UpdatesDir "latest.json"
$Json = $Manifest | ConvertTo-Json -Depth 5
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($ManifestPath, $Json, $Utf8NoBom)

$FileInfo = Get-Item $DestExePath
$SizeMb = [math]::Round($FileInfo.Length / 1MB, 2)
Write-Host "Copied installer: $DestExePath ($($FileInfo.Length) bytes / $SizeMb MB)"
Write-Host "Generated manifest: $ManifestPath"
