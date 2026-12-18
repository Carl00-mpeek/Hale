# Yeni sürüm yayınlar: sürümü yazar, testleri çalıştırır, commit'ler ve vX.Y.Z
# etiketini gönderir. Exe'yi GitHub Actions (release.yml) derleyip yayınlar.
#
# Sürüm kuralı: her hane 0-9. 1.0.9'dan sonra 1.1.0, 1.9.9'dan sonra 2.0.0.
# Önce docs\release-notes.md yazılmalı: içinde "Hale X.Y.Z" geçmezse durur.
#
#   powershell -ExecutionPolicy Bypass -File tools\release.ps1                  sonraki sürüm
#   powershell -ExecutionPolicy Bypass -File tools\release.ps1 -Version 2.0.0
#   -DryRun  yalnızca denetler, hiçbir şey değiştirmez

param([string]$Version = '', [switch]$DryRun)

$ErrorActionPreference = 'Stop'
if (-not (Get-Command git -ErrorAction Ignore)) { throw 'git PATH içinde bulunamadı' }
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $toml = Join-Path (Get-Location) 'Cargo.toml'
    $text = [IO.File]::ReadAllText($toml)
    $m = [regex]::Match($text, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $m.Success) { throw 'Cargo.toml içinde sürüm bulunamadı' }
    $cur = $m.Groups[1]
    if ($Version -eq '') {
        $p = $cur.Value.Split('.') | ForEach-Object { [int]$_ }
        $p[2]++
        if ($p[2] -gt 9) { $p[2] = 0; $p[1]++ }
        if ($p[1] -gt 9) { $p[1] = 0; $p[0]++ }
        $Version = $p -join '.'
    }
    if ($Version -notmatch '^\d+\.\d\.\d$') { throw "Sürüm kurala uymuyor: $Version" }
    $tag = "v$Version"
    Write-Host "Sürüm: $($cur.Value) -> $Version"

    if ((git rev-parse --abbrev-ref HEAD) -ne 'main') { throw 'main dalında olunmalı' }
    if (git tag --list $tag) { throw "$tag etiketi zaten var" }
    $dirty = git status --porcelain | Where-Object { $_ -notmatch 'docs/release-notes\.md$' }
    if ($dirty) { throw "Commit'lenmemiş değişiklik var:`n$($dirty -join "`n")" }
    $notes = [IO.File]::ReadAllText((Join-Path (Get-Location) 'docs\release-notes.md'))
    if ($notes -notmatch "Hale $([regex]::Escape($Version))(?!\d)") { throw "docs\release-notes.md içinde 'Hale $Version' yok: önce notları yaz" }
    if ($DryRun) { Write-Host 'Deneme: hiçbir şey değiştirilmedi.'; return }

    $text = $text.Remove($cur.Index, $cur.Length).Insert($cur.Index, $Version)
    [IO.File]::WriteAllText($toml, $text, (New-Object Text.UTF8Encoding $false))
    cargo update --workspace
    if ($LASTEXITCODE -ne 0) { throw 'Cargo.lock güncellenemedi' }
    cargo test --locked
    if ($LASTEXITCODE -ne 0) { throw "testler başarısız: commit'lenmedi (Cargo.toml ve Cargo.lock değişti)" }

    git add Cargo.toml Cargo.lock docs/release-notes.md
    git commit -q -m "Sürüm $Version"
    if ($LASTEXITCODE -ne 0) { throw 'commit başarısız' }
    git tag -a $tag -m "Hale $tag"
    if ($LASTEXITCODE -ne 0) { throw 'etiket oluşturulamadı' }
    git push -q --atomic origin main $tag
    if ($LASTEXITCODE -ne 0) { throw 'gönderme başarısız' }
    Write-Host "$tag gönderildi; GitHub Actions derleyip yayınlayacak."
} finally {
    Pop-Location
}
