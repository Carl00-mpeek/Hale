## Hale 1.0.3

Birden fazla ekranı olanlar için ekran seçimi iyileşti.

- **Anlaşılır adlar:** Ayarlardaki Ekran satırı artık "1 / 2" yerine Sol, Sağ, Üst, Alt ya da Orta yazar; yanında çözünürlük ve birincil ekran notu durur
- **Kalıcı seçim:** Hale seçtiğin ekranı kimliğinden tanır; ekranların sırası değişse de doğru ekranı izler

Eski ayarların olduğu gibi çalışır. Ekranı başka bir porta takarsan yeniden seçmen gerekebilir.

**Kurulum:** `Hale-Setup.exe` dosyasını indirip aç. Yönetici izni istemez; Başlat menüsüne eklenir ve Windows ayarlarından kaldırılabilir.

Windows 10 ve 11, 64 bit. Arduino'da Adalight protokolünü kullanan bir yazılım olmalı. Kurulum dosyası imzalı olmadığı için Windows açarken uyarabilir.

---

Better screen selection for multi-monitor setups: the settings page now names screens by their position (left, right, top, bottom) instead of a number, and Hale remembers the chosen screen by its identity, so reordering displays no longer makes it follow the wrong one. Existing settings keep working. Download and run `Hale-Setup.exe`; it needs no administrator rights. Windows 10/11 x64, with an Adalight-compatible Arduino sketch. The interface is in Turkish. The installer is not code-signed, so Windows may warn when you open it.
