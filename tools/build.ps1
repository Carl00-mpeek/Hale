# Testleri çalıştırır, Hale.exe'yi derler ve proje klasörüne koyar.
#
#   powershell -ExecutionPolicy Bypass -File tools\build.ps1
#   -NoTest      testleri atlar
#   -Out klasör  exe'yi başka bir klasöre koyar

param([string]$Out = '', [switch]$NoTest)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    if (-not $NoTest) {
        cargo test --locked
        if ($LASTEXITCODE -ne 0) { throw 'testler başarısız' }
    }
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'derleme başarısız' }

    if ($Out -eq '') { $Out = $root }
    New-Item -ItemType Directory -Force $Out | Out-Null
    $exe = Join-Path (Resolve-Path $Out) 'Hale.exe'
    try {
        Copy-Item target\release\hale.exe $exe -Force
    } catch [System.IO.IOException] {
        throw "Hale şu an açık: tepsideki simgeden Çıkış'a basıp yeniden dene"
    }
    Write-Host "Hazır: $exe"
} finally {
    Pop-Location
}
