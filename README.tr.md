# Söyleyaz

Windows için internetsiz çalışan dikte uygulaması. Kısayolu basılı tut, konuş;
söylediklerin noktalamasıyla birlikte o an açık olan pencereye yazılsın.

[English](README.md)

<p align="center"><img src="docs/screenshot.png" alt="Söyleyaz ayar penceresi" width="600"></p>

## Özellikler

- Ses tanıma [whisper.cpp](https://github.com/ggml-org/whisper.cpp) ile kendi bilgisayarında
  yapılır. Hesap, API anahtarı ve telemetri yok.
- `Ctrl+Shift+Space`: basılı tutup konuş ya da bir kez bas, bitince tekrar bas. `Esc` iptal eder.
- Saatin yanında arka planda durur, Windows ile birlikte başlayabilir.
- Adlar ve terimler için kişisel sözlük, başlama ve bitiş sesi ve yalnızca bellekte tutulan
  son metinler listesi.
- Türkçe ve İngilizce arayüz; Türkçe, İngilizce ya da otomatik konuşma dili.
- Kurulumlu ve taşınabilir sürüm.

## Gereksinimler

- 64 bit Windows 10 veya 11 ve Vulkan destekli ekran kartı sürücüsü.
- WebView2 (güncel Windows'ta vardır).
- AVX2 destekli işlemci (Intel 2013, AMD 2015 ve sonrası).
- Büyük model için yaklaşık 600 MB, küçük model için 190 MB disk alanı.

RTX 3050 ile büyük modelde 10 saniyelik kayıt yaklaşık 1 saniyede yazıya çevrilir.

## Kurulum

- **Setup:** `Soyleyaz_<sürüm>_x64-setup.exe` dosyasını çalıştır. Yönetici yetkisi gerekmez.
- **Portable:** zip'i aç, `Soyleyaz.exe` dosyasını çalıştır. Ayarlar ve modeller `data` klasöründe kalır.

Dosyalar imzalı olmadığı için Windows SmartScreen ilk açılışta uyarabilir.
Dikte etmeden önce ayarlar penceresinden bir model indir.

## Gizlilik

Ses yalnızca bellekte tutulur, diske yazılmaz. Tek internet erişimi Hugging Face'ten
model indirme (HTTPS, sabit SHA-256 ile doğrulanır) ve en son sürüm numarasıyla notları için
günde bir GitHub'a yapılan istektir (kapatılabilir). Güncelleme kendiliğinden indirilmez ya da
çalıştırılmaz. WebView2 bulunmayan bir bilgisayarda kurulum programı onu da Microsoft'tan
indirir. Depoyu çatallayan, `src-tauri/.cargo/config.toml` içindeki `DIKTE_REPO` ve `DIKTE_REPO_ID`
(deponun sayısal kimliği) değerlerini kendine göre değiştirmelidir. Sürümlerdeki `SHA256SUMS.txt`
ile indirilen dosyalar doğrulanabilir.

## Sınırlar

- Windows, normal bir programın yönetici olarak çalışan bir pencereye yazmasına izin
  vermez. Bu durumda metin panoda bırakılır.
- Yapıştırmadan sonra eski pano metnin geri yüklenir. Panoda başka bir şey varsa
  (resim, dosya, biçimli metin) panoya dokunulmaz, metin karakter karakter yazılır.

Derleme adımları için [English README](README.md#build).

## Lisans

[MIT](LICENSE)
