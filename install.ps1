# PhantomSkill installer (Windows) - spec v0.2.0 section 1.2.
#
#   irm https://github.com/fhria5/phantomskill/releases/latest/download/install.ps1 | iex
#
# Skrip pendek dan terbaca: unduh manifest.json + paket binary dari
# GitHub Releases resmi, verifikasi SHA-256 SEBELUM ekstrak/menjalankan
# apa pun, pasang ke %LOCALAPPDATA%\PhantomSkill\bin (tanpa admin,
# tanpa mengedit PATH/registry), lalu jalankan
# `phantomskill init --yes --profile developer`.
# Alternatif manual terverifikasi: INSTALL.md.
#
# Env: PHANTOMSKILL_INSTALL_DIR, PHANTOMSKILL_VERSION (pin tag),
#      PHANTOMSKILL_NO_INIT=1, PHANTOMSKILL_RELEASE_BASE_URL (mirror/uji).
$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Repo = "fhria5/phantomskill"
$Target = "windows-x64"
if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64") {
    throw "Arsitektur $($env:PROCESSOR_ARCHITECTURE) tidak didukung. PhantomSkill Windows hanya x64."
}

$InstallDir = $env:PHANTOMSKILL_INSTALL_DIR
if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA "PhantomSkill\bin" }

if ($env:PHANTOMSKILL_RELEASE_BASE_URL) {
    $Base = $env:PHANTOMSKILL_RELEASE_BASE_URL.TrimEnd("/")
} elseif ($env:PHANTOMSKILL_VERSION) {
    if ($env:PHANTOMSKILL_VERSION -notmatch '^[A-Za-z0-9._-]+$') {
        throw "PHANTOMSKILL_VERSION tidak valid: $($env:PHANTOMSKILL_VERSION)"
    }
    $Base = "https://github.com/$Repo/releases/download/$($env:PHANTOMSKILL_VERSION)"
} else {
    $Base = "https://github.com/$Repo/releases/latest/download"
}

$Tmp = Join-Path ([IO.Path]::GetTempPath()) ("phantomskill-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
try {
    Write-Host "PhantomSkill: target $Target, tujuan $InstallDir"
    Write-Host "Mengunduh manifest dari $Base/manifest.json"
    $ManifestPath = Join-Path $Tmp "manifest.json"
    Invoke-WebRequest -Uri "$Base/manifest.json" -OutFile $ManifestPath -MaximumRedirection 5
    $Manifest = Get-Content $ManifestPath -Raw | ConvertFrom-Json
    $Entry = @($Manifest.packages | Where-Object { $_.name -eq "phantomskill" -and $_.target -eq $Target })
    if ($Entry.Count -ne 1) {
        throw "manifest tidak punya tepat satu paket phantomskill untuk $Target; berhenti."
    }
    $File = $Entry[0].file
    $Sha = $Entry[0].sha256
    if ($File -ne "phantomskill-$Target.zip") {
        throw "nama file binary di manifest tidak terduga: $File; berhenti."
    }
    if ($Sha -notmatch '^[0-9a-fA-F]{64}$') {
        throw "sha256 di manifest tidak valid; berhenti."
    }

    Write-Host "Mengunduh $File"
    $ZipPath = Join-Path $Tmp $File
    Invoke-WebRequest -Uri "$Base/$File" -OutFile $ZipPath -MaximumRedirection 5

    # Verifikasi SEBELUM ekstrak/menjalankan apa pun.
    $Actual = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Sha.ToLowerInvariant()) {
        throw "checksum tidak cocok untuk ${File}: manifest $Sha, file $Actual - berhenti, tidak diekstrak."
    }
    Write-Host "Checksum cocok: $Sha"

    $ExtractDir = Join-Path $Tmp "extract"
    Expand-Archive -Path $ZipPath -DestinationPath $ExtractDir -Force
    $Exe = Join-Path $ExtractDir "phantomskill.exe"
    if (-not (Test-Path $Exe)) {
        throw "paket binary tidak berisi phantomskill.exe; berhenti."
    }
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $Dest = Join-Path $InstallDir "phantomskill.exe"
    $DestTmp = Join-Path $InstallDir ".phantomskill.tmp.exe"
    Copy-Item $Exe $DestTmp -Force
    Move-Item $DestTmp $Dest -Force
    Write-Host "Terpasang: $Dest"
    try { & $Dest --version } catch { Write-Host "Peringatan: --version gagal: $_" }

    $PathParts = $env:Path -split ";"
    if ($PathParts -notcontains $InstallDir) {
        Write-Host "Catatan: $InstallDir belum ada di PATH. Tambahkan sendiri (installer tidak mengedit registry):"
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', `"$InstallDir;`$env:Path`", 'User')"
    }

    if ($env:PHANTOMSKILL_NO_INIT -eq "1") {
        Write-Host "PHANTOMSKILL_NO_INIT=1: init dilewati. Jalankan sendiri:"
        Write-Host "  $Dest init --profile developer"
    } else {
        Write-Host "Menjalankan init (unduh scanner+model+baselines, SHA-256 terverifikasi)..."
        & $Dest init --yes --profile developer
        if ($LASTEXITCODE -ne 0) { throw "phantomskill init gagal (exit $LASTEXITCODE)." }
    }

    Write-Host ""
    Write-Host "Langkah berikut (installer tidak menjalankan sync sendiri):"
    Write-Host "  phantomskill sync    # clone + pindai repo starter, belasan menit pertama kali"
    Write-Host "  phantomskill index"
    Write-Host "  phantomskill doctor"
    Write-Host "Registrasi MCP: command `"$Dest`", args [`"mcp`", `"serve`"]."
} finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}
