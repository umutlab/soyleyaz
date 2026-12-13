# SöyleYaz 0.2.0 doğrulama raporu

13 Aralık 2026 · Windows x64 · Başlangıç sürümü 604fe0a

## Kontroller

- Windows x64 için NSIS kurulum paketi ve taşınabilir ZIP oluşturuldu. ZIP içindeki EXE, derleme çıktısıyla SHA-256 üzerinden eşleşti. Açılan test kopyasının ilk kurulum ekranı ve model seçenekleri Windows üzerinde doğrulandı. Kurulum programı çalıştırılmadı.
- cargo fmt --check ve cargo clippy --all-targets --locked -- -D warnings geçti.
- npm test ile 19 test geçti. Dosya zamanlamaları, altyazı biçimleri, arama ve düzeltme önerileri dahil.
- npm run build ile TypeScript denetimi ve Vite üretim derlemesi geçti.
- cargo test --locked -- --include-ignored ile 114 test geçti. Küçük test modeli ve VAD dosyalarının SHA-256 özetleri doğrulandı. Sessizlik, örnek konuşma, zaman damgaları ve Windows şifreleme döngüsü test edildi.
- Edge üzerinde 1050 × 750 ve 620 × 480 boyutlarında altı bölüm gezildi. Deneme verileri ve taklit Tauri çağrılarıyla düğmeden kayıt, iptal, geçici metni gizleme, sayfa değiştirirken kısayol yakalamayı bırakma ve WAV dosyasını SRT görünümüne taşıma denetlendi.
- npm audit bilinen açık bildirmedi. cargo audit 565 bağımlılığı kontrol etti. Dört bakım uyarısı var. Araç bunlar için düzeltilmiş sürüm bildirmedi.

| Paket | RustSec kimliği |
|---|---|
| chrono | RUSTSEC-2026-0543 |
| zbus_names | RUSTSEC-2026-0371 |
| zvariant | RUSTSEC-2026-0370 |
| zvariant_derive | RUSTSEC-2026-0372 |

cargo tree --locked --target x86_64-pc-windows-msvc çıktısında bu dört paket yok. Başka platformlara geçişte yeniden değerlendirilmeli.

## İnceleme sonrası değişiklikler

- Dikte ekranındaki mikrofon düğmesi metni önizlemeye gönderir. Kısayolun yapıştırma işlemi başarısız olursa metin geçmiş kapalıyken de Dikte ekranından alınabilir.
- Metin kopyalama işlemi Windows panosunun bulut eşitlemesini dışlar.
- Dosya işlenirken model, dil ve sözlük denetimleri kilitlenir.
- Ayarlardan ayrılırken kısayol yakalama ve mikrofon testi durdurulur.
- Yerel yardımcı açıkça etkinleştirilir. Bağlantı sabit geri döngü adresi kullanır. Proxy ve yönlendirmeler kapalıdır. Modelin yerel olduğu doğrulanamazsa metni göndermeden durur.
- Geçmiş varsayılan olarak oturum belleğinde kalır. Şifreli saklama Windows hesabına bağlıdır. Sözlük ve yazım kuralları düz metindir.

## Sınırlar

Fiziksel mikrofondan başka uygulamaya canlı dikte, tüm medya kodlayıcıları, canlı Ollama modeli ve farklı Windows donanımları doğrulanmadı. Bu kontroller tüm hataların giderildiği garantisini vermez.
