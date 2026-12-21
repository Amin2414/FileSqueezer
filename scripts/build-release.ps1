# Builds FileSqueezer.exe and the release ZIP into dist\.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host '== cargo fmt =='
cargo fmt --all
if ($LASTEXITCODE -ne 0) { throw 'cargo fmt failed' }

Write-Host '== cargo test =='
cargo test
if ($LASTEXITCODE -ne 0) { throw 'tests failed' }

Write-Host '== cargo build --release =='
cargo build --release --bin FileSqueezer
if ($LASTEXITCODE -ne 0) { throw 'release build failed' }

$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item (Join-Path $root 'target\release\FileSqueezer.exe') (Join-Path $dist 'FileSqueezer.exe') -Force
Copy-Item (Join-Path $root 'README.md') (Join-Path $dist 'README.md') -Force
Compress-Archive -Path (Join-Path $dist 'FileSqueezer.exe'), (Join-Path $dist 'README.md') `
    -DestinationPath (Join-Path $dist 'FileSqueezer-win64.zip') -Force

Get-ChildItem (Join-Path $dist 'FileSqueezer.exe'), (Join-Path $dist 'FileSqueezer-win64.zip') |
    ForEach-Object {
        $hash = (Get-FileHash $_.FullName -Algorithm SHA256).Hash
        '{0}  {1} bytes  SHA256 {2}' -f $_.Name, $_.Length, $hash
    }
