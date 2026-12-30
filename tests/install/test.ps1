# Runs install.ps1 against a fake release made from a local build:
#   tests/install/test.ps1 path\to\srsendd.exe
param([Parameter(Mandatory)][string]$Binary)
$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$work = Join-Path ([IO.Path]::GetTempPath()) ("srsendd-installtest-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work, "$work\rel", "$work\pkg" | Out-Null
Copy-Item $Binary "$work\pkg\srsendd.exe"
$zip = "$work\rel\srsendd-x86_64-pc-windows-msvc.zip"
Compress-Archive -Path "$work\pkg\srsendd.exe" -DestinationPath $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
"$hash  srsendd-x86_64-pc-windows-msvc.zip" | Set-Content "$work\rel\SHA256SUMS" -Encoding ascii

$failures = 0
function Check($ok, $what) { if ($ok) { Write-Host "ok   $what" } else { Write-Host "FAIL $what"; $script:failures++ } }

$dir = "$work\home\Programs\srsendd"
$env:SRSENDD_BASE_URL = "$work\rel"
$env:SRSENDD_INSTALL_DIR = $dir
$env:SRSENDD_NO_PATH = "1"   # the real PATH of the machine is not touched by a test
& "$root\install.ps1" *>&1 | Tee-Object -Variable first | Out-Null
Check (Test-Path "$dir\srsendd.exe") "installs into the user folder"
Check (($first -join "`n") -match "Checked: SHA-256") "checks the hash"
& "$dir\srsendd.exe" --version | Out-Null
Check ($LASTEXITCODE -eq 0) "the installed program runs"
& "$root\install.ps1" *>&1 | Tee-Object -Variable second | Out-Null
Check (($second -join "`n") -match "Updated") "running again updates"
Check (($second -join "`n") -match "To uninstall") "prints how to uninstall"

# The nightly build goes beside it, and does not change it.
New-Item -ItemType Directory -Path "$work\night" | Out-Null
(Get-Content "$root\install.ps1" -Raw).Replace('$channel = "stable"', '$channel = "nightly"') | Set-Content "$work\night\install.ps1"
$written = (Get-Item "$dir\srsendd.exe").CreationTimeUtc.Ticks
$local = $env:LOCALAPPDATA
$env:LOCALAPPDATA = "$work\home"
$env:SRSENDD_INSTALL_DIR = ""
try { & "$work\night\install.ps1" *>&1 | Out-Null } finally { $env:LOCALAPPDATA = $local; $env:SRSENDD_INSTALL_DIR = $dir }
Check (Test-Path "$work\home\Programs\srsendd-nightly\srsendd-nightly.exe") "the nightly build installs as srsendd-nightly in its own folder"
Check ((Get-Item "$dir\srsendd.exe").CreationTimeUtc.Ticks -eq $written) "srsendd is left alone"

# The PATH step, against a copy of the user's variable: made once, not repeated.
$env:SRSENDD_NO_PATH = "0"
$saved = [Environment]::GetEnvironmentVariable("Path", "User")
try {
    & "$root\install.ps1" *>&1 | Out-Null
    & "$root\install.ps1" *>&1 | Out-Null
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    $count = ($user -split ';' | Where-Object { $_.TrimEnd('\') -ieq $dir.TrimEnd('\') }).Count
    Check ($count -eq 1) "the folder is in the user PATH exactly once"
    # A new process sees it and finds the program from another folder.
    $found = & powershell -NoProfile -Command "Set-Location $env:TEMP; (Get-Command srsendd).Source"
    Check ($found -like "*srsendd.exe") "typing srsendd works in a new shell from another folder"
} finally {
    [Environment]::SetEnvironmentVariable("Path", $saved, "User")
}

# A changed archive is refused and what was installed stays.
$env:SRSENDD_NO_PATH = "1"
$before = (Get-FileHash "$dir\srsendd.exe").Hash
Add-Content $zip "tampered"
$refused = $false
try { & "$root\install.ps1" *>&1 | Out-Null } catch { $refused = $true }
Check $refused "stops when the hash differs"
Check ((Get-FileHash "$dir\srsendd.exe").Hash -eq $before) "the installed copy was left alone"
$env:SRSENDD_BASE_URL = "http://example.invalid/x"
$refused = $false
try { & "$root\install.ps1" *>&1 | Out-Null } catch { $refused = $true }
Check $refused "refuses plain http"

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host "install.ps1 passed"
