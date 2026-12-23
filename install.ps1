<#
.SYNOPSIS
  LingXia CLI installer for Windows PowerShell (rustup / deno / bun style).

.DESCRIPTION
  Downloads a prebuilt `lingxia.exe` binary from GitHub Releases, verifies its
  sha256 against the release SHASUMS file, and installs it to %USERPROFILE%\.local\bin
  (adding that directory to the user PATH).

  This is the PowerShell counterpart to install.sh. POSIX-shell users (Git Bash,
  MSYS, Cygwin) should use install.sh instead.

.EXAMPLE
  irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex

.EXAMPLE
  # Pin a version (set the env var first, then pipe):
  $env:LINGXIA_VERSION = "0.8.0"
  irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex

.NOTES
  Environment:
    LINGXIA_VERSION      Version to install: a release (0.33.2, 0.31.0-preview.1) or a
                         line (0.33, its newest patch); default: the latest stable
                         release. Previews install only by name.
    LINGXIA_FORCE        Set to 1 to reinstall a version that is already installed
    LINGXIA_NO_SKILL     Set to 1 to leave the agent skill alone
#>

$ErrorActionPreference = 'Stop'
# Invoke-WebRequest's progress bar slows downloads to a crawl on PS 5.1.
$ProgressPreference = 'SilentlyContinue'
# Windows PowerShell 5.1 defaults to TLS 1.0/1.1; GitHub requires TLS 1.2+.
try {
    [Net.ServicePointManager]::SecurityProtocol = `
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {}

function Write-Info { param([string]$Message) Write-Host $Message }
function Stop-WithError {
    param([string]$Message)
    Write-Host "error: $Message" -ForegroundColor Red
    exit 1
}

function Get-WindowsVersion {
    try {
        $currentVersion = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
        if ($null -ne $currentVersion.CurrentMajorVersionNumber) {
            $major = [int]$currentVersion.CurrentMajorVersionNumber
            $minor = if ($null -ne $currentVersion.CurrentMinorVersionNumber) { [int]$currentVersion.CurrentMinorVersionNumber } else { 0 }
            $build = if ($currentVersion.CurrentBuildNumber) { [int]$currentVersion.CurrentBuildNumber } else { 0 }
            return [version]::new($major, $minor, $build)
        }
    } catch {}

    return [Environment]::OSVersion.Version
}

function Assert-SupportedWindows {
    $version = Get-WindowsVersion
    if ($version.Major -lt 10) {
        Stop-WithError "LingXia for Windows requires Windows 10 or later (detected Windows $version)"
    }
}

Assert-SupportedWindows

$Repo       = 'LingXia-Dev/LingXia'
$InstallDir = Join-Path $HOME '.local\bin'
$TagPrefix  = 'lingxia-cli-v'

# --- Detect architecture -----------------------------------------------------
# PROCESSOR_ARCHITEW6432 is set when a 32-bit process runs on 64-bit Windows;
# it reports the *true* OS arch, so prefer it over PROCESSOR_ARCHITECTURE.
$rawArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
$Arch = switch ($rawArch) {
    'AMD64' { 'x86_64' }
    'ARM64' {
        if ((Get-WindowsVersion).Build -lt 22000) {
            Stop-WithError 'Windows on Arm requires Windows 11 for x64 emulation'
        }
        'x86_64'
    }
    default { Stop-WithError "unsupported architecture '$rawArch'" }
}

# Binaries shipped together in the lingxia-cli release, installed as peers:
# the CLI (`lingxia`) and the devtools client (`lxdev`). Asset name scheme
# matches .github/workflows/release-cli.yml exactly.
$Binaries = @('lingxia', 'lxdev')

# --- Resolve version ---------------------------------------------------------
# The repo ships several components, each with its own tag prefix (e.g.
# lingxia-cli-v*, sdk-v*), so /releases/latest is NOT reliable -- it returns the
# newest release of ANY component. Instead we list the stable "lingxia-cli-v"
# releases and take the newest by version: a preview installs only when
# LINGXIA_VERSION names it, and a line (0.33) takes its newest patch.
function Resolve-Version {
    $requested = $env:LINGXIA_VERSION
    if ($requested -match '^\d+\.\d+\.\d+') { return $requested }
    if ($requested -and $requested -notmatch '^\d+\.\d+$') {
        Stop-WithError "LINGXIA_VERSION=$requested is not a release (0.33.2) or a line (0.33)"
    }

    # Every component releases here, so an old CLI line can sit pages deep.
    try {
        $releases = @()
        foreach ($page in 1..10) {
            $batch = @(Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases?per_page=100&page=$page" `
                -Headers @{ 'User-Agent' = 'lingxia-installer'; 'Accept' = 'application/vnd.github+json' })
            $releases += $batch
            if ($batch.Count -lt 100) { break }
        }
    } catch {
        Stop-WithError "failed to query releases for $Repo : $($_.Exception.Message)"
    }

    $versions = $releases |
        Where-Object { $_.tag_name -like "$TagPrefix*" } |
        ForEach-Object { $_.tag_name.Substring($TagPrefix.Length) } |
        Where-Object { $_ -match '^\d+\.\d+\.\d+$' }
    if ($requested) { $versions = $versions | Where-Object { $_ -like "$requested.*" } }
    $newest = $versions | Sort-Object { [version]$_ } | Select-Object -Last 1
    if (-not $newest) {
        if ($requested) { Stop-WithError "no lingxia release is on the $requested line in $Repo" }
        Stop-WithError "could not find a $TagPrefix release in $Repo"
    }
    return $newest
}

$Version = Resolve-Version
$Tag     = "$TagPrefix$Version"
$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$Shasums = "SHASUMS256-$Version.txt"

# Already there: nothing to download. `lingxia --version` prints `lingxia <version> (...)`.
$InstalledExe = Join-Path $InstallDir 'lingxia.exe'
if ($env:LINGXIA_FORCE -ne '1' -and (Test-Path $InstalledExe) -and (Test-Path (Join-Path $InstallDir 'lxdev.exe'))) {
    # Set so a .lingxia-version around the working directory does not answer instead.
    $env:LINGXIA_CLI_PINNED = 'install'
    try { $installed = (& $InstalledExe --version 2>$null | Select-Object -First 1) -split ' ' | Select-Object -Index 1 }
    finally { Remove-Item Env:LINGXIA_CLI_PINNED -ErrorAction SilentlyContinue }
    if ($installed -eq $Version) {
        Write-Info "lingxia $Version is already installed in $InstallDir (LINGXIA_FORCE=1 reinstalls it)"
        return
    }
}

Write-Info "Installing lingxia $Version (windows/$Arch) from $Repo"

# --- Download into a temp dir ------------------------------------------------
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("lingxia-" + [System.IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Path $TmpDir -Force | Out-Null

try {
    # The SHASUMS file covers every release asset; download it once and verify
    # each binary against it.
    $ShasumsPath = Join-Path $TmpDir $Shasums
    Write-Info "Downloading checksums ..."
    try {
        Invoke-WebRequest -Uri "$BaseUrl/$Shasums" -OutFile $ShasumsPath `
            -Headers @{ 'User-Agent' = 'lingxia-installer' }
    } catch {
        Stop-WithError "failed to download $Shasums from $BaseUrl : $($_.Exception.Message)"
    }

    if (-not (Test-Path $InstallDir)) {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }

    # Download, verify, and install each binary (the CLI and the devtools client).
    foreach ($bin in $Binaries) {
        $asset     = "$bin-windows-$Arch.exe"
        $binName   = "$bin.exe"
        $assetPath = Join-Path $TmpDir $asset

        Write-Info "Downloading $asset ..."
        try {
            Invoke-WebRequest -Uri "$BaseUrl/$asset" -OutFile $assetPath `
                -Headers @{ 'User-Agent' = 'lingxia-installer' }
        } catch {
            Stop-WithError "failed to download $asset from $BaseUrl : $($_.Exception.Message)"
        }

        # Isolate this asset's line (separator may be two spaces or " *").
        $line = Get-Content $ShasumsPath |
            Where-Object { $_ -match "[\s\*]$([regex]::Escape($asset))\s*$" } |
            Select-Object -First 1
        if (-not $line) { Stop-WithError "no checksum entry for $asset in $Shasums" }
        $expectedHash = ($line -split '\s+')[0]
        $actualHash   = (Get-FileHash -Path $assetPath -Algorithm SHA256).Hash
        if ($actualHash -ne $expectedHash) {
            Stop-WithError "checksum verification failed for $asset (expected $expectedHash, got $actualHash)"
        }

        $dest = Join-Path $InstallDir $binName
        # Windows does not overwrite a running executable, but it renames one.
        $aside = Join-Path $InstallDir ".$bin-old-$([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())"
        if (Test-Path $dest) { Move-Item -Path $dest -Destination $aside }
        try {
            Move-Item -Path $assetPath -Destination $dest
        } catch {
            if (Test-Path $aside) { Move-Item -Path $aside -Destination $dest }
            throw
        }
        # One still running stays until a later `lingxia upgrade` clears it.
        Remove-Item -Path $aside -Force -ErrorAction SilentlyContinue
        Write-Info "Installed $binName -> $dest"
    }

    $MetaPath = Join-Path $InstallDir 'lingxia-cli-install.json'
    $InstallPath = Join-Path $InstallDir 'lingxia.exe'
    $Metadata = [ordered]@{
        channel      = 'github-release'
        repo         = $Repo
        version      = $Version
        install_path = [System.IO.Path]::GetFullPath($InstallPath)
    }
    $MetadataJson = $Metadata | ConvertTo-Json -Depth 4
    $Utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    [System.IO.File]::WriteAllText($MetaPath, $MetadataJson, $Utf8NoBom)
    Write-Info "Installed update metadata -> $MetaPath"
}
finally {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}

Write-Info ""
Write-Info "Installed lingxia + lxdev $Version to $InstallDir; run ``lingxia.exe version``"

# The agent skill ships inside the CLI: the new binary writes it to
# ~/.agents/skills/lingxia (linked for Claude Code) or brings an existing copy up
# to date, keeping one you edited or linked. A release without the step says so.
if ($env:LINGXIA_NO_SKILL -ne '1') {
    # PS 5.1 turns a native command's stderr into errors, which 'Stop' would throw.
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $skillOut = & (Join-Path $InstallDir 'lingxia.exe') __sync-skill --create 2>&1 | Out-String
        $skillOk = $LASTEXITCODE -eq 0
    } catch {
        $skillOk = $false
    } finally {
        $ErrorActionPreference = $previous
    }
    if ($skillOk) {
        if ($skillOut.Trim()) { Write-Info $skillOut.Trim() }
    } else {
        Write-Info "note: the agent skill was not installed; run ``lingxia skill install``"
    }
}

# --- Ensure the install dir is on PATH ---------------------------------------
# Persist to the *user* PATH (idempotent) and update the current session so the
# new binary is usable right away.
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$pathEntries = @($userPath -split ';' | Where-Object { $_ -ne '' })
if ($pathEntries -notcontains $InstallDir) {
    [Environment]::SetEnvironmentVariable('Path', (($pathEntries + $InstallDir) -join ';'), 'User')
    Write-Info ""
    Write-Info "Added $InstallDir to your user PATH."
    Write-Info "Open a new terminal (or restart your shell) for it to take effect."
}
# Reflect it in the current session regardless, so `lingxia` works immediately.
if (($env:Path -split ';') -notcontains $InstallDir) {
    $env:Path = "$env:Path;$InstallDir"
}
