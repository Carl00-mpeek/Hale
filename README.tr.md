<p align="center"><a href="README.md">English</a> · <b>Türkçe</b></p>

<h1 align="center">Hale</h1>

<p align="center">
  Ekranın kenarındaki renkleri monitörün arkasındaki LED şeride taşıyan<br>
  küçük ambilight uygulaması. Windows için, Rust ile yazıldı.
</p>

<p align="center">
  <a href="https://github.com/Carl00-mpeek/Hale/releases/latest"><b>Hale.exe indir</b></a>
  &nbsp;·&nbsp; tek dosya &nbsp;·&nbsp; kurulum gerekmez &nbsp;·&nbsp; MIT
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

## Gerekenler

- Windows 10 ya da 11, 64 bit
- Adreslenebilir LED şerit (WS2812B gibi) ve USB'den seri port olarak görünen bir Arduino
- Arduino'da **Adalight protokolünü** kullanan bir yazılım. Prismatik'te "Adalight" aygıtıyla çalışan kurulum Hale ile de çalışır.

Kartın sürücüsü (CH340 gibi) Windows'ta kurulu olmalı; Hale kartla COM portu üzerinden konuşur.

## Başlarken

1. [Son sürümden](https://github.com/Carl00-mpeek/Hale/releases/latest) `Hale.exe` dosyasını indir, kendi klasörüne koy ve aç. Ayarlar yanındaki `hale.ini` dosyasına yazılır.
2. Prismatik açıksa kapat: portu aynı anda tek program kullanabilir.
3. Dişli simgesinden portu seç. Kırmızı ile yeşil karışıyorsa renk sırasını değiştir.
4. Ekran simgesinden LED sayısını ve ölçüleri gir, şeridin olduğu kenarları sürükleyerek seç, ilk LED'e tıkla.

Pencereyi kapatınca Hale tepside çalışmayı sürdürür. Tamamen kapatmak için tepsi simgesine sağ tıkla, **Çıkış**'ı seç.

Exe imzalı olmadığı için Windows ilk açılışta uyarabilir. Her sürümün notlarında dosyanın SHA-256 özeti yazar.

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

Testleri çalıştırır ve `Hale.exe` dosyasını proje klasörüne koyar.

Yeni sürüm için `docs\release-notes.md` yazılır, sonra `tools\release.ps1` çalıştırılır. Gönderilen etiketi GitHub Actions derleyip yayınlar.

## Lisans

[MIT](LICENSE)
