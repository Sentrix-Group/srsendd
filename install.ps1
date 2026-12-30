# Installs srsendd for the current user, with no admin rights:
#
#   irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
#
# It downloads the Windows archive from a GitHub release over HTTPS, checks it
# against the release's SHA256SUMS (and stops if they differ), puts srsendd.exe in
# %LOCALAPPDATA%\Programs\srsendd and adds that folder to your user PATH, once.
# Running it again updates. To remove it, see the last lines it prints.
#
# For testing only: $env:SRSENDD_BASE_URL points at a folder (https, file:// or a
# local path) holding srsendd-x86_64-pc-windows-msvc.zip and SHA256SUMS;
# $env:SRSENDD_VERSION picks a release; $env:SRSENDD_INSTALL_DIR picks the folder;
# $env:SRSENDD_NO_PATH = "1" leaves your PATH alone.
#
# The copy in the nightly pre-release says $channel = "nightly": it installs the
# newest nightly build as srsendd-nightly, in its own folder, beside srsendd.
$ErrorActionPreference = "Stop"
$channel = "stable"
if ($channel -eq "nightly") { $name = "srsendd-nightly" } else { $name = "srsendd" }
Set-StrictMode -Version 2

function Fail($message) {
    Write-Host "install: $message" -ForegroundColor Red
    throw "install: $message"
}

try {
    # Older Windows PowerShell does not offer TLS 1.2 by default.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {}

$repo = "Sentrix-Group/srsendd"
$archive = "srsendd-x86_64-pc-windows-msvc.zip"
$arch = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }
if ($arch -ne "AMD64" -and $arch -ne "ARM64") {
    Fail "no build for $arch (Windows on x64 or ARM64 is supported; ARM64 runs the x64 build)"
}

if ($env:SRSENDD_INSTALL_DIR) { $dir = $env:SRSENDD_INSTALL_DIR }
else { $dir = Join-Path $env:LOCALAPPDATA "Programs\$name" }

if ($env:SRSENDD_BASE_URL) { $base = $env:SRSENDD_BASE_URL }
elseif ($channel -eq "nightly") { $base = "https://github.com/$repo/releases/download/nightly" }
elseif ($env:SRSENDD_VERSION) { $base = "https://github.com/$repo/releases/download/v$($env:SRSENDD_VERSION.TrimStart('v'))" }
else { $base = "https://github.com/$repo/releases/latest/download" }

$local = $false
if ($base -match '^https://') { }
elseif ($base -match '^file://') { $local = $true; $base = ([Uri]$base).LocalPath }
elseif (Test-Path -LiteralPath $base) { $local = $true }
else { Fail "refusing to download over anything but HTTPS: $base" }
if ($local) { Write-Host "install: reading from a local folder ($base), which is for testing" }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("srsendd-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    function Get-Part($name) {
        $to = Join-Path $tmp $name
        if ($local) { Copy-Item -LiteralPath (Join-Path $base $name) -Destination $to }
        else { Invoke-WebRequest -UseBasicParsing -Uri "$base/$name" -OutFile $to }
        return $to
    }

    Write-Host "Downloading $archive"
    try {
        $zip = Get-Part $archive
        $sums = Get-Part "SHA256SUMS"
    } catch { Fail "cannot download from ${base}: $($_.Exception.Message)" }

    $want = $null
    foreach ($line in Get-Content -LiteralPath $sums) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$' -and $Matches[2].Trim() -eq $archive) { $want = $Matches[1].ToLower() }
    }
    if (-not $want) { Fail "SHA256SUMS has no entry for $archive; nothing was installed" }
    $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower()
    if ($got -ne $want) { Fail "the download does not match SHA256SUMS (wanted $want, got $got); nothing was installed" }
    Write-Host "Checked: SHA-256 $got"

    $out = Join-Path $tmp "x"
    Expand-Archive -LiteralPath $zip -DestinationPath $out
    $exe = Join-Path $out "srsendd.exe"
    if (-not (Test-Path -LiteralPath $exe)) { Fail "the archive has no srsendd.exe" }

    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $target = Join-Path $dir "$name.exe"
    $had = Test-Path -LiteralPath $target
    # A running copy cannot be overwritten, but it can be renamed away.
    $new = Join-Path $dir "$name.exe.new"
    Copy-Item -LiteralPath $exe -Destination $new -Force
    if ($had) {
        $old = Join-Path $dir "$name.exe.old"
        Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue
        Move-Item -LiteralPath $target -Destination $old -Force
    }
    Move-Item -LiteralPath $new -Destination $target -Force
    Remove-Item -LiteralPath (Join-Path $dir "$name.exe.old") -Force -ErrorAction SilentlyContinue
    if ($had) { Write-Host "Updated $target" } else { Write-Host "Installed $target" }
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

# PATH: the user's own, once.
if ($env:SRSENDD_NO_PATH -ne "1") {
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($null -eq $user) { $user = "" }
    $parts = $user -split ';' | Where-Object { $_ -ne "" }
    $have = $false
    foreach ($p in $parts) { if ($p.TrimEnd('\') -ieq $dir.TrimEnd('\')) { $have = $true } }
    if (-not $have) {
        $new = (@($parts) + $dir) -join ';'
        [Environment]::SetEnvironmentVariable("Path", $new, "User")
        Write-Host "Added $dir to your PATH (open a new terminal)."
    }
    # This window too.
    if (($env:Path -split ';' | ForEach-Object { $_.TrimEnd('\') }) -notcontains $dir.TrimEnd('\')) { $env:Path = "$env:Path;$dir" }
} else {
    Write-Host "Add $dir to your PATH to type $name anywhere."
}

try { & (Join-Path $dir "$name.exe") --version } catch {}
Write-Host ""
Write-Host "Done. Type $name in a new terminal."
Write-Host "To uninstall: delete the folder $dir"
Write-Host "and remove it from your PATH (Settings > System > About > Advanced system settings > Environment Variables > Path)."
