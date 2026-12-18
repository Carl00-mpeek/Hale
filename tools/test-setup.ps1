# Kurulum dosyasını gerçekten kurar, üstüne yeniden kurar ve kaldırır.
# Makinedeki Hale kurulumunu değiştirdiği için yalnızca GitHub Actions'ta çalışır.
# Ara sıra çıkan hatalar da görülsün diye hepsi $Rounds kez yinelenir.

param([int]$Rounds = 3)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'yalnızca GitHub Actions içinde çalışır' }

$setup = Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\Hale-Setup.exe'
$dir = "$env:LOCALAPPDATA\Programs\Hale"
$exe = "$dir\Hale.exe"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Hale.lnk"
$log = ''
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

function Assert-That($ok, $what) {
    if (-not $ok) { throw "BAŞARISIZ: $what" }
    Write-Host "tamam: $what"
}
function Invoke-Quiet($file) {
    $script:log = Join-Path $env:RUNNER_TEMP "hale-$([guid]::NewGuid()).log"
    $p = Start-Process $file "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=`"$log`"" -PassThru
    if (-not $p.WaitForExit(120000)) { throw "$file bitmedi" }
    Assert-That ($p.ExitCode -eq 0) "$(Split-Path $file -Leaf) çıkış kodu $($p.ExitCode)"
}
function Start-Hale {
    $p = Start-Process $exe '--tray' -PassThru
    Assert-That (-not $p.WaitForExit(4000)) 'Hale açılıyor ve açık kalıyor'
    $p
}

try {
    for ($round = 1; $round -le $Rounds; $round++) {
        Write-Host "--- tur $round / $Rounds"
        Invoke-Quiet $setup
        Assert-That (Test-Path $exe) 'Hale.exe kuruldu'
        Assert-That (Test-Path $link) 'Başlat menüsü kısayolu var'

        $p = Start-Hale
        Invoke-Quiet $setup
        Assert-That $p.HasExited 'üstüne kurarken açık Hale kapandı'

        $p = Start-Hale
        # Bazı GitHub makinelerinde bu anahtar hiç yok.
        if (-not (Test-Path $run)) { New-Item $run -Force | Out-Null }
        Set-ItemProperty $run Hale "`"$exe`" --tray"
        Add-Content "$dir\hale.ini" '# deneme'
        Invoke-Quiet "$dir\unins000.exe"
        # unins000.exe işi geçici bir kopyaya bırakıp önce kendisi kapanabilir.
        for ($i = 0; $i -lt 50 -and ((Test-Path "$dir\unins000.exe") -or (Get-Process '_unins*')); $i++) { Start-Sleep -Milliseconds 200 }
        Assert-That $p.HasExited 'kaldırırken açık Hale kapandı'
        Assert-That (-not (Test-Path $exe)) 'Hale.exe silindi'
        Assert-That (-not (Test-Path "$dir\unins000.exe")) 'kaldırma tamamlandı'
        Assert-That (-not (Test-Path $link)) 'kısayol silindi'
        Assert-That (-not (Get-ItemProperty $run).PSObject.Properties['Hale']) 'başlangıç kaydı silindi'
        Assert-That (Test-Path "$dir\hale.ini") 'ayarlar sorulmadan silinmedi'
    }
} catch {
    # Günlükler oturum açmadan okunamıyor; hata notu herkese açık.
    $last = if ($log -and (Test-Path $log)) { (Get-Content $log -Tail 25) -join '%0A' } else { 'günlük yok' }
    Write-Host "::error title=Kurulum denemesi, tur ${round}::$($_.Exception.Message) (satır $($_.InvocationInfo.ScriptLineNumber))%0A$last"
    throw
}
