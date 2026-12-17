# PhantomSkill installer (Windows) - spec v0.2.0 section 1.2.
#
#   irm https://github.com/fhria5/phantomskill/releases/latest/download/install.ps1 | iex
#
# Short, readable script: downloads manifest.json + the binary package from
# the official GitHub Releases, verifies SHA-256 BEFORE extracting/running
# anything, installs to %LOCALAPPDATA%\PhantomSkill\bin (no admin,
# no editing PATH/registry), then runs
# `phantomskill init --yes --profile developer`.
# Verified manual alternative: INSTALL.md.
#
# Env: PHANTOMSKILL_INSTALL_DIR, PHANTOMSKILL_VERSION (pin tag),
#      PHANTOMSKILL_NO_INIT=1, PHANTOMSKILL_RELEASE_BASE_URL (mirror/testing).
$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Repo = "fhria5/phantomskill"
$Target = "windows-x64"
if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64") {
    throw "Architecture $($env:PROCESSOR_ARCHITECTURE) is not supported. PhantomSkill on Windows is x64 only."
}

$InstallDir = $env:PHANTOMSKILL_INSTALL_DIR
if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA "PhantomSkill\bin" }

if ($env:PHANTOMSKILL_RELEASE_BASE_URL) {
    $Base = $env:PHANTOMSKILL_RELEASE_BASE_URL.TrimEnd("/")
} elseif ($env:PHANTOMSKILL_VERSION) {
    if ($env:PHANTOMSKILL_VERSION -notmatch '^[A-Za-z0-9._-]+$') {
        throw "PHANTOMSKILL_VERSION is invalid: $($env:PHANTOMSKILL_VERSION)"
    }
    $Base = "https://github.com/$Repo/releases/download/$($env:PHANTOMSKILL_VERSION)"
} else {
    $Base = "https://github.com/$Repo/releases/latest/download"
}

$Tmp = Join-Path ([IO.Path]::GetTempPath()) ("phantomskill-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
try {
    Write-Host "PhantomSkill: target $Target, destination $InstallDir"
    Write-Host "Downloading manifest from $Base/manifest.json"
    $ManifestPath = Join-Path $Tmp "manifest.json"
    Invoke-WebRequest -Uri "$Base/manifest.json" -OutFile $ManifestPath -MaximumRedirection 5
    $Manifest = Get-Content $ManifestPath -Raw | ConvertFrom-Json
    $Entry = @($Manifest.packages | Where-Object { $_.name -eq "phantomskill" -and $_.target -eq $Target })
    if ($Entry.Count -ne 1) {
        throw "manifest does not have exactly one phantomskill package for $Target; stopping."
    }
    $File = $Entry[0].file
    $Sha = $Entry[0].sha256
    if ($File -ne "phantomskill-$Target.zip") {
        throw "unexpected binary file name in manifest: $File; stopping."
    }
    if ($Sha -notmatch '^[0-9a-fA-F]{64}$') {
        throw "sha256 in manifest is invalid; stopping."
    }

    Write-Host "Downloading $File"
    $ZipPath = Join-Path $Tmp $File
    Invoke-WebRequest -Uri "$Base/$File" -OutFile $ZipPath -MaximumRedirection 5

    # Verify BEFORE extracting/running anything.
    $Actual = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Sha.ToLowerInvariant()) {
        throw "checksum mismatch for ${File}: manifest $Sha, file $Actual - stopping, not extracted."
    }
    Write-Host "Checksum matches: $Sha"
    Write-Host "Warning: no cosign/SLSA signature is published or verified yet; integrity is SHA-256 against manifest.json from the same release only."

    $ExtractDir = Join-Path $Tmp "extract"
    Expand-Archive -Path $ZipPath -DestinationPath $ExtractDir -Force
    $Exe = Join-Path $ExtractDir "phantomskill.exe"
    if (-not (Test-Path $Exe)) {
        throw "binary package contains no phantomskill.exe; stopping."
    }
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $Dest = Join-Path $InstallDir "phantomskill.exe"
    $DestTmp = Join-Path $InstallDir ".phantomskill.tmp.exe"
    Copy-Item $Exe $DestTmp -Force
    Move-Item $DestTmp $Dest -Force
    Write-Host "Installed: $Dest"
    try { & $Dest --version } catch { Write-Host "Warning: --version failed: $_" }

    $PathParts = $env:Path -split ";"
    if ($PathParts -notcontains $InstallDir) {
        Write-Host "Note: $InstallDir is not on PATH yet. Add it yourself (the installer does not edit the registry):"
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', `"$InstallDir;`$env:Path`", 'User')"
    }

    if ($env:PHANTOMSKILL_NO_INIT -eq "1") {
        Write-Host "PHANTOMSKILL_NO_INIT=1: init skipped. Run it yourself:"
        Write-Host "  $Dest init --profile developer"
    } else {
        Write-Host "Running init (download scanner+model+baselines, SHA-256 verified)..."
        & $Dest init --yes --profile developer
        if ($LASTEXITCODE -ne 0) { throw "phantomskill init failed (exit $LASTEXITCODE)." }
    }

    Write-Host ""
    Write-Host "Installed size: about 350 MB total (binary + scanner/model/baselines data)."
    Write-Host "Next steps (the installer does not run sync itself; absolute paths, because the install dir may not be on PATH yet):"
    Write-Host "  $Dest sync    # clone + scan starter repos, a dozen-plus minutes the first time"
    Write-Host "  $Dest index"
    Write-Host "  $Dest doctor"
    Write-Host "MCP registration: command `"$Dest`", args [`"mcp`", `"serve`"]."
} finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}
