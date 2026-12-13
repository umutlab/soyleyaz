# Söyleyaz

[![CI](https://github.com/umutlab/soyleyaz/actions/workflows/ci.yml/badge.svg)](https://github.com/umutlab/soyleyaz/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

Windows için internetsiz çalışan dikte uygulaması. Kısayolu basılı tut, konuş;
söylediklerin noktalamasıyla birlikte o an açık olan pencereye yazılsın.

[English](README.md)

<p align="center"><img src="docs/screenshot.png" alt="SöyleYaz dikte ekranı (örnek görünüm)" width="600"></p>

## Özellikler

- Ses tanıma [whisper.cpp](https://github.com/ggml-org/whisper.cpp) ile kendi bilgisayarında
  yapılır. Hesap, API anahtarı ve telemetri yok.
- `Ctrl+Shift+Space`: basılı tutup konuş ya da bir kez bas, bitince tekrar bas. `Esc` iptal eder.
- Saatin yanında arka planda durur, Windows ile birlikte başlayabilir.
- Mikrofon düğmesi metni Dikte ekranına getirir. Kısayol etkin pencereye yazar.
- Yazım bölümünde uygulama profilleri, Türkçe sesli noktalama ve sözcük dönüşümleri vardır.
  Geçmişte yaptığın bir düzeltmeyi kurala dönüştürmek için öneriyi inceleyip kaydet.
- Dosyalar bölümüne en fazla 256 MiB büyüklüğünde tek bir ses veya video dosyası bırak.
  WebView2 tarafından çözülebilen sesler bellekte işlenir. Uzun dosyalar daha fazla bellek kullanır.
  Dökümü TXT, Markdown, JSON, SRT veya WebVTT olarak dışa aktarabilirsin.
- Geçmişte arama, düzenleme, favoriler ve kelime sayımı vardır. En fazla 100 metin tutulur.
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
İlk açılışta Modeller ekranında seçtiğin modeli indir. Mikrofonu test et ve kurulumu bitir.

## İsteğe bağlı yerel asistan

Yazım ekranında bu bilgisayarda çalışan Ollama için kurulu bir yerel modelin adını gir
ve ayarları kaydet. Yeniden yazma, özet ve çeviri için metni girip Uygula düğmesini kullan.
Dikte ekranında düğmeyle başlatılan kayıtlar için otomatik çeviri açabilirsin.
Kısayolla başka uygulamaya yazılan metinler otomatik çevrilmez.
Yerel model seçimini destekleyen bir Ollama sürümü gerekir. Hizmet pakete dahil değildir.

## Gizlilik

Uygulama mikrofon sesini diske yazmaz. Varsayılan geçmiş oturum bitince silinir.
Oturumu bitirmek için sistem tepsisinden çıkış yap. Geçmişi kapatabilir veya Windows hesabına
bağlı şifreli saklamayı seçebilirsin. Sözlük ve yazım kuralları düz metin ayar dosyalarında tutulur.
Yerel asistan açıkken 127.0.0.1 adresindeki hizmeti kullanır.

İnternet erişimi Hugging Face'ten
model indirme (HTTPS, sabit SHA-256 ile doğrulanır) ve en son sürüm numarasıyla notları için
günde bir GitHub'a yapılan istektir (kapatılabilir). Güncelleme kendiliğinden indirilmez ya da
çalıştırılmaz. WebView2 bulunmayan bir bilgisayarda kurulum programı onu da Microsoft'tan
indirir. Depoyu çatallayan, `src-tauri/.cargo/config.toml` içindeki `DIKTE_REPO` ve `DIKTE_REPO_ID`
(deponun sayısal kimliği) değerlerini kendine göre değiştirmelidir. Sürümlerdeki `SHA256SUMS.txt`
ile indirilen dosyalar doğrulanabilir.

## Nasıl çalışır

```mermaid
flowchart LR
    K[Genel kısayol] --> C[Denetleyici<br/>durum makinesi]
    M[Mikrofon<br/>cpal] --> R[16 kHz mono<br/>yeniden örnekleme]
    R --> C
    C --> E[Motor iş parçacığı<br/>whisper.cpp + Silero VAD]
    E --> W[Yazım kuralları<br/>profiller, noktalama]
    W --> I[Odaktaki pencereye<br/>yapıştır veya yaz]
    W --> H[Geçmiş<br/>oturum veya DPAPI]
    UI[Ayarlar penceresi<br/>TypeScript + Vite] <-->|Tauri IPC| C
```

- **Rust arka ucu** (`src-tauri/src`): ses yakalama, kayıt durum makinesi, ayrı iş
  parçacığında whisper.cpp motoru, Windows panosu veya `SendInput` ile metin ekleme,
  geçmiş, model indirme ve güncelleme denetimi.
- **Ön yüz** (`src`): çatısız TypeScript, Vite ile derlenir. Arka uca yalnızca
  `src-tauri/capabilities` içinde izin verilen Tauri komutlarıyla erişir.
- Kayıt göstergesi yalnızca olayları dinleyebilir, komut izni yoktur.

## Güvenlik modeli

- Sıkı CSP: uzak betik ve satır içi kod yok, yalnızca IPC. Güvenilmeyen metin HTML olarak
  değil, `textContent` ile gösterilir.
- Her Tauri komutu açık izin ister ve izinler yalnızca ayarlar penceresindedir. Dosya sistemi
  veya kabuk eklentisi yoktur. Dosya dökümü yalnızca çözülmüş PCM alır.
- Modeller bir Hugging Face sürümüne sabitlenir, boyutları sınırlanır ve kullanılmadan önce
  ve her yüklemede SHA-256 ile doğrulanır.
- Güncelleme denetimi deponun sayısal kimliğini sabitler, yönlendirmeleri yalnızca
  `api.github.com` üzerinde izler, yanıt boyutunu sınırlar ve hiçbir şey indirip çalıştırmaz.
- Yerel asistan yalnızca vekil sunucu ve yönlendirme olmadan `127.0.0.1` ile konuşur ve
  bulut modellerini reddeder.
- Ayar ve geçmiş dosyaları boyut sınırıyla okunur. Yerleştirilen büyük bir dosya belleği
  tüketemez.
- Güvenlik açıklarını herkese açık issue yerine GitHub'daki *Report a vulnerability*
  düğmesiyle gizlice bildir.

## Sınırlar

- Windows, normal bir programın yönetici olarak çalışan bir pencereye yazmasına izin
  vermez. Bu durumda metin panoda bırakılır.
- Yapıştırmadan sonra eski pano metnin geri yüklenir. Panoda başka bir şey varsa
  (resim, dosya, biçimli metin) panoya dokunulmaz, metin karakter karakter yazılır.

Derleme adımları için [English README](README.md#build).

## Lisans

[MIT](LICENSE)
