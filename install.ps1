<#
.SYNOPSIS
Install push4 and p4-lsp from a GitHub release on Windows.

.DESCRIPTION
Downloads the x64 release archive, verifies it against the release's
SHA256SUMS, and installs push4.exe and p4-lsp.exe into
%LOCALAPPDATA%\Programs\push4\bin by default. That directory is added to the
user PATH when needed. No administrator rights are required.

.EXAMPLE
powershell -ExecutionPolicy Bypass -c "irm https://github.com/armand1m/macropad/releases/latest/download/install.ps1 | iex"

.EXAMPLE
.\install.ps1 -Version v0.1.0 -InstallDir C:\Tools\push4
#>
[CmdletBinding()]
param(
    [string]$Version = $env:PUSH4_VERSION,
    [string]$InstallDir = $env:PUSH4_INSTALL_DIR,
    [string]$ReleasesUrl = $env:PUSH4_RELEASES_URL
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

if (-not $Version) { $Version = "latest" }
if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA "Programs\push4\bin" }
if (-not $ReleasesUrl) { $ReleasesUrl = "https://github.com/armand1m/macropad/releases" }
$ReleasesUrl = $ReleasesUrl.TrimEnd("/")

if ($Version -eq "latest") {
    $baseUrl = "$ReleasesUrl/latest/download"
} else {
    $trimmed = $Version.TrimStart("v")
    if ($trimmed -notmatch '^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$') {
        throw "Invalid version '$Version' (expected latest, 0.1.0 or v0.1.0)."
    }
    $baseUrl = "$ReleasesUrl/download/v$trimmed"
}

$architecture = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
if ($architecture -ne "X64") {
    throw "Windows architecture '$architecture' has no prebuilt release. Build from source: see https://armand1m.github.io/macropad/#install"
}

$target = "x86_64-pc-windows-msvc"
$asset = "push4-$target.zip"
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("push4-install-" + [System.Guid]::NewGuid().ToString("N"))
$stage = $null

function Get-ReleaseFile {
    param([string]$Name, [string]$Destination)
    $uri = "$baseUrl/$Name"
    try {
        Invoke-WebRequest -Uri $uri -OutFile $Destination -UseBasicParsing
    } catch {
        throw "Could not download $uri. Check your connection and that version '$Version' exists. $($_.Exception.Message)"
    }
}

try {
    New-Item -ItemType Directory -Path $temp -Force | Out-Null
    Write-Host "Downloading $asset from $baseUrl"
    Get-ReleaseFile -Name $asset -Destination (Join-Path $temp $asset)
    Get-ReleaseFile -Name "SHA256SUMS" -Destination (Join-Path $temp "SHA256SUMS")

    $entry = Get-Content -Path (Join-Path $temp "SHA256SUMS") |
        Where-Object { ($_ -split '\s+').Count -ge 2 -and ($_ -split '\s+')[1] -eq $asset } |
        Select-Object -First 1
    if (-not $entry) {
        throw "SHA256SUMS has no entry for $asset. Nothing was installed."
    }
    $expected = (($entry -split '\s+')[0]).ToLowerInvariant()
    $actual = (Get-FileHash -Algorithm SHA256 -Path (Join-Path $temp $asset)).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "Checksum mismatch for $asset (expected $expected, got $actual). Nothing was installed."
    }

    $unpack = Join-Path $temp "unpack"
    Expand-Archive -Path (Join-Path $temp $asset) -DestinationPath $unpack -Force
    foreach ($name in @("push4.exe", "p4-lsp.exe")) {
        if (-not (Test-Path (Join-Path $unpack $name))) {
            throw "$asset does not contain $name"
        }
    }

    if (-not (Test-Path $InstallDir)) {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }
    $stage = Join-Path $InstallDir (".push4-install-" + [System.Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $stage -Force | Out-Null
    Copy-Item -Path (Join-Path $unpack "push4.exe") -Destination (Join-Path $stage "push4.exe")
    Copy-Item -Path (Join-Path $unpack "p4-lsp.exe") -Destination (Join-Path $stage "p4-lsp.exe")
    Move-Item -Path (Join-Path $stage "push4.exe") -Destination (Join-Path $InstallDir "push4.exe") -Force
    Move-Item -Path (Join-Path $stage "p4-lsp.exe") -Destination (Join-Path $InstallDir "p4-lsp.exe") -Force
    Remove-Item -Path $stage -Force -ErrorAction SilentlyContinue
    $stage = $null

    $normalized = $InstallDir.TrimEnd([System.IO.Path]::DirectorySeparatorChar).ToLowerInvariant()
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $segments = @()
    if ($userPath) {
        $segments = @($userPath.Split(";", [System.StringSplitOptions]::RemoveEmptyEntries))
    }
    $alreadyOnPath = $false
    foreach ($segment in $segments) {
        if ($segment.TrimEnd([System.IO.Path]::DirectorySeparatorChar).ToLowerInvariant() -eq $normalized) {
            $alreadyOnPath = $true
        }
    }
    if (-not $alreadyOnPath) {
        $newPath = (@($segments) + $InstallDir) -join ";"
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    }
    $processOnPath = $false
    foreach ($segment in @($env:Path.Split(";", [System.StringSplitOptions]::RemoveEmptyEntries))) {
        if ($segment.TrimEnd([System.IO.Path]::DirectorySeparatorChar).ToLowerInvariant() -eq $normalized) {
            $processOnPath = $true
        }
    }
    if (-not $processOnPath) {
        $env:Path = "$InstallDir;$env:Path"
    }

    Write-Host "Installed push4 and p4-lsp to $InstallDir"
    & (Join-Path $InstallDir "push4.exe") --version
    & (Join-Path $InstallDir "p4-lsp.exe") --version
    if (-not $alreadyOnPath -or -not $processOnPath) {
        Write-Host ""
        Write-Host "Note: $InstallDir was added to your user PATH. Open a new terminal (and restart your editor) to use it there."
    }
} finally {
    if ($stage -and (Test-Path $stage)) {
        Remove-Item -Path $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path $temp) {
        Remove-Item -Path $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
