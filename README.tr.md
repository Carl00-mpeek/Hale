<p align="center"><a href="README.md">İngilizce</a> · <b>Türkçe</b></p>

<h1 align="center">Hale</h1>

<p align="center">
  Ekranın kenarındaki renkleri monitörün arkasındaki LED şeride taşıyan<br>
  küçük ortam ışığı uygulaması. Windows için, Rust ile yazıldı.
</p>

<p align="center">
  <a href="https://github.com/Carl00-mpeek/Hale/releases/latest"><b>Hale-Setup.exe indir</b></a>
  &nbsp;·&nbsp; Windows 10 ve 11 &nbsp;·&nbsp; yönetici izni istemez &nbsp;·&nbsp; MIT
</p>

<p align="center"><img src="docs/hale.png" width="760" alt="Hale'nin ana ekranı, hazır dizilim ve elle dizme sayfaları"></p>

## Neler yapar

- **Ekran:** Kenarlardaki renkleri canlı izler. Film bantlarını (siyah şeritleri) atlayabilir.
- **Renk ve Akış:** Tek renk ya da şerit boyunca akan renkler.
- **Hazır dizilim:** Ekran boyu, şeridin yapıştığı dikdörtgenin eni boyu ve LED aralığı gerçek ölçüleriyle girilir; LED'ler buna göre yerleşir. Şeridin olduğu yerleri fareyle basılı tutup sürükleyerek seçersin.
- **Elle diz:** LED'leri tek tek sürükle. Tıkladığın LED şeritte beyaz yanar, böylece hangisi olduğunu görürsün.
- **Derinlik:** Her LED'in ekranın ne kadar içini okuyacağı: ince bir kenardan (%3) ortaya kadar (%50).
- **Prismatik'ten al:** Prismatik'te ayarladığın LED yerlerini olduğu gibi alır. İlk açılışta port ve renk sırası da gelir.
- Ekran kilitlenince, kapanınca ya da bilgisayar uyuyunca ışıklar söner.
- Açılışta ve günde bir GitHub'a bakar, yeni sürüm çıktıysa haber verir. Kendisi indirmez ve kurmaz.

## Gerekenler

- Windows 10 ya da 11, 64 bit
- Adreslenebilir LED şerit (WS2812B gibi) ve USB'den seri port olarak görünen bir Arduino
- Arduino'da **Adalight protokolünü** kullanan bir yazılım. Prismatik'te "Adalight" aygıtıyla çalışan kurulum Hale ile de çalışır.

Kartın sürücüsü (CH340 gibi) Windows'ta kurulu olmalı; Hale kartla COM portu üzerinden konuşur.

## Başlarken

1. [Son sürümden](https://github.com/Carl00-mpeek/Hale/releases/latest) `Hale-Setup.exe` dosyasını indirip kur. Hale `%LOCALAPPDATA%\Programs\Hale` klasörüne kurulur; ayarlar aynı yerdeki `hale.ini` dosyasına yazılır.
2. Prismatik açıksa kapat: portu aynı anda tek program kullanabilir.
3. Dişli simgesinden portu seç. Kırmızı ile yeşil karışıyorsa renk sırasını değiştir.
4. Ekran simgesinden LED sayısını ve ölçüleri gir, şeridin olduğu kenarları sürükleyerek seç, ilk LED'e tıkla.

Pencereyi kapatınca Hale tepside çalışmayı sürdürür. Tamamen kapatmak için tepsi simgesine sağ tıkla, **Çıkış**'ı seç.

Kurulum dosyası imzalı olmadığı için Windows açarken uyarabilir. Her sürümün notlarında dosyanın SHA-256 özeti yazar.

## Arduino tarafı

Hale varsayılan olarak 115200 baud, 8N1 kullanır. Hız `hale.ini` içindeki `baud=` satırından değişir. Her kare şöyle gider:

| Bayt | İçerik |
| --- | --- |
| 0–2 | `A` `d` `a` |
| 3–4 | LED sayısı − 1, önce yüksek bayt |
| 5 | `bayt3 ^ bayt4 ^ 0x55` |
| 6… | LED başına 3 bayt, seçili renk sırasıyla |

Arduino yazılımındaki LED sayısı ve hız Hale'dekiyle aynı olmalı.

## Kaynaktan derleme

[Rust](https://rustup.rs) ve Visual Studio C++ derleme araçları gerekir.

```powershell
powershell -ExecutionPolicy Bypass -File tools\build.ps1
```

Testleri çalıştırır ve `Hale.exe` dosyasını proje klasörüne koyar. Kurulum dosyası için [Inno Setup 6](https://jrsoftware.org/isinfo.php) kurup `tools\setup.ps1` çalıştır.

Yeni sürüm için `docs\release-notes.md` yazılır, sonra `tools\release.ps1` çalıştırılır. Gönderilen etiketi GitHub Actions derleyip yayınlar.

## Lisans

[MIT](LICENSE)
