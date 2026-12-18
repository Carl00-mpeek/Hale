# Kurulum dosyasını gerçekten kurar, üstüne yeniden kurar ve kaldırır.
# Makinedeki Hale kurulumunu değiştirdiği için yalnızca GitHub Actions'ta çalışır.

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'yalnızca GitHub Actions içinde çalışır' }

$setup = Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\Hale-Setup.exe'
$dir = "$env:LOCALAPPDATA\Programs\Hale"
$exe = "$dir\Hale.exe"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Hale.lnk"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

function Assert-That($ok, $what) {
    if (-not $ok) { throw "BAŞARISIZ: $what" }
    Write-Host "tamam: $what"
}
function Invoke-Quiet($file) {
    $p = Start-Process $file '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru
    if (-not $p.WaitForExit(120000)) { throw "$file bitmedi" }
    Assert-That ($p.ExitCode -eq 0) "$(Split-Path $file -Leaf) çıkış kodu $($p.ExitCode)"
}
function Start-Hale {
    $p = Start-Process $exe '--tray' -PassThru
    Assert-That (-not $p.WaitForExit(4000)) 'Hale açılıyor ve açık kalıyor'
    $p
}

Invoke-Quiet $setup
Assert-That (Test-Path $exe) 'Hale.exe kuruldu'
Assert-That (Test-Path $link) 'Başlat menüsü kısayolu var'

$p = Start-Hale
Invoke-Quiet $setup
Assert-That $p.HasExited 'üstüne kurarken açık Hale kapandı'

$p = Start-Hale
Set-ItemProperty $run Hale "`"$exe`" --tray"
Add-Content "$dir\hale.ini" '# deneme'
Invoke-Quiet "$dir\unins000.exe"
for ($i = 0; $i -lt 50 -and (Test-Path $exe); $i++) { Start-Sleep -Milliseconds 200 }
Assert-That $p.HasExited 'kaldırırken açık Hale kapandı'
Assert-That (-not (Test-Path $exe)) 'Hale.exe silindi'
Assert-That (-not (Test-Path $link)) 'kısayol silindi'
Assert-That (-not (Get-ItemProperty $run).PSObject.Properties['Hale']) 'başlangıç kaydı silindi'
Assert-That (Test-Path "$dir\hale.ini") 'ayarlar sorulmadan silinmedi'
