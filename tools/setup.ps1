# Hale.exe'yi derler ve kurulum dosyasını (dist\Hale-Setup.exe) hazırlar.
# Inno Setup 6.3 ya da sonrası gerekir: https://jrsoftware.org/isinfo.php
#
#   powershell -ExecutionPolicy Bypass -File tools\setup.ps1
#   -NoTest  testleri atlar

param([switch]$NoTest)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$iscc = @("${env:ProgramFiles(x86)}", $env:ProgramFiles, "$env:LOCALAPPDATA\Programs") |
    ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 kurulu değil: https://jrsoftware.org/isinfo.php' }

$dist = Join-Path $root 'dist'
& "$PSScriptRoot\build.ps1" -Out $dist -NoTest:$NoTest

$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$icon = Get-ChildItem "$root\target\release\build" -Recurse -Filter hale.ico | Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $icon) { throw 'hale.ico bulunamadı' }

& $iscc /Qp "/DVersion=$version" "/DIcon=$($icon.FullName)" "/DOut=$dist" "$PSScriptRoot\setup.iss"
if ($LASTEXITCODE -ne 0) { throw 'kurulum dosyası derlenemedi' }
Write-Host "Hazır: $dist\Hale-Setup.exe"
