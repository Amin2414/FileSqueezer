# Builds FileSqueezer.exe, the Explorer context-menu DLL, the signed sparse
# MSIX package and FileSqueezerSetup.exe into dist\.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'

function Invoke-Checked([string]$label, [scriptblock]$action) {
    Write-Host "== $label =="
    & $action
    if ($LASTEXITCODE -ne 0) { throw "$label failed (exit code $LASTEXITCODE)" }
}

$tools = $null
foreach ($edition in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
    if (-not $edition) { continue }
    $base = Join-Path $edition 'Windows Kits\10\bin'
    if (-not (Test-Path $base)) { continue }
    $candidates = Get-ChildItem $base -Directory | Where-Object {
        (Test-Path (Join-Path $_.FullName 'x64\makeappx.exe')) -and
        (Test-Path (Join-Path $_.FullName 'x64\signtool.exe'))
    } | Sort-Object Name -Descending
    if ($candidates) {
        $tools = Join-Path $candidates[0].FullName 'x64'
        break
    }
}
if (-not $tools) { throw 'Windows SDK (makeappx.exe, signtool.exe) not found' }

# The code-signing certificate lives in the current user's personal store.
# Override with FS_SIGN_THUMBPRINT if a different certificate is used.
$thumbprint = if ($env:FS_SIGN_THUMBPRINT) {
    $env:FS_SIGN_THUMBPRINT
} else {
    '36E3879509142401F8956EA5BAC2CFA8674FF1B5'
}

Set-Location $root
Invoke-Checked 'cargo fmt (app)' { cargo fmt --all }
Push-Location (Join-Path $root 'explorer')
Invoke-Checked 'cargo fmt (explorer)' { cargo fmt --all }
Pop-Location
Push-Location (Join-Path $root 'installer')
Invoke-Checked 'cargo fmt (installer)' { cargo fmt --all }
Pop-Location

Invoke-Checked 'cargo test (app)' { cargo test }
Push-Location (Join-Path $root 'explorer')
Invoke-Checked 'cargo test (explorer)' { cargo test }
Pop-Location

Invoke-Checked 'cargo build --release (app)' { cargo build --release --bin FileSqueezer }
Push-Location (Join-Path $root 'explorer')
Invoke-Checked 'cargo build --release (explorer)' { cargo build --release }
Pop-Location

if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory $dist | Out-Null

$sparse = Join-Path $root 'assets\windows\sparse'
$msix = Join-Path $dist 'FileSqueezer.msix'
Invoke-Checked 'pack MSIX' {
    & (Join-Path $tools 'makeappx.exe') pack /o /d $sparse /nv /p $msix
}
Invoke-Checked 'sign MSIX' {
    & (Join-Path $tools 'signtool.exe') sign /fd SHA256 /sha1 $thumbprint $msix
}

Push-Location (Join-Path $root 'installer')
Invoke-Checked 'cargo build --release (setup)' { cargo build --release }
Pop-Location

Copy-Item (Join-Path $root 'target\release\FileSqueezer.exe') (Join-Path $dist 'FileSqueezer.exe') -Force
Copy-Item (Join-Path $root 'explorer\target\release\FileSqueezerExplorer.dll') (Join-Path $dist 'FileSqueezerExplorer.dll') -Force
Copy-Item (Join-Path $root 'assets\FileSqueezer.ico') (Join-Path $dist 'FileSqueezer.ico') -Force
Copy-Item (Join-Path $root 'assets\windows\FileSqueezer.cer') (Join-Path $dist 'FileSqueezer.cer') -Force
Copy-Item (Join-Path $root 'installer\target\release\FileSqueezerSetup.exe') (Join-Path $dist 'FileSqueezerSetup.exe') -Force
Copy-Item (Join-Path $root 'README.md') (Join-Path $dist 'README.md') -Force

$portable = Join-Path $dist 'FileSqueezer-win64.zip'
Compress-Archive -Path (Join-Path $dist 'FileSqueezer.exe'), (Join-Path $dist 'README.md') `
    -DestinationPath $portable -Force

Get-ChildItem $dist -File | Sort-Object Name | Format-Table Name, Length -AutoSize
