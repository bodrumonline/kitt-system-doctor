# Sürüm notları

[English](CHANGELOG.md)

## 0.6.0-beta.1 (henüz yayımlanmadı)

Herkese açık ilk beta.

### İçindekiler

- Akıllı teşhis: işlemci, bellek, disk, ekran kartı, Wi-Fi, ad sunucusu, modem,
  internet hattı, uzak sunucu, USB ve arka plan programları için neden, sorumlu
  program, kanıt, kesinlik ve çözüm.
- Ağ merkezi: program, hizmet ve protokole göre trafik, bağlantılar, gecikme, ad
  sunucuları, rota, isteğe bağlı hız testi, isteğe bağlı kesin UDP ve QUIC sayımı.
- İşlemci, bellek, ekran kartları, sağlığıyla diskler, pil, sensörler, USB,
  süreçler, hizmetler, başlangıç uygulamaları, otomatik görevler ve sistem
  hataları sayfaları.
- Her değişiklik etkileri ve tam komutuyla gösterilir, onay bekler.
- Olaylara ayrılmış sistem hataları: aygıta, hizmete, programa ve zamana göre
  gruplanan kayıtlar; ayrı duran süren, tekrarlayan ve geçmiş hatalar; nedenleri
  ve önerileriyle açıklanan kodlar; gerçek hataları gölgelemeyen tek seferlik
  komutlar; bir tık uzakta ham kayıtlar.
- `ksd-cli`: Türkçe ve İngilizce komut adları, `--version` ve `--help`.
- Türkçe ve İngilizce, açık ve koyu tema.
- Debian paketi.

### Son sınama derlemesinden bu yana düzeltilenler

- Kurulum diski ya da belleği hep doludur ve "dolmak üzere" diye bildiriliyordu.
  Artık yazılacak disk sayılmıyor.
- Kullanıcının sistem günlüğünü okuma izni yoksa teşhis "okunamadı" diyordu.
  Artık "okuma izni yok" diyor.
- Sanal makinenin diskine dönen disk deniyor, eksik sağlık bilgisi UDisks2'ye
  yükleniyordu. İkisi de artık "bildirilmiyor" olarak yazılıyor.

- Sıcaklık sınırına yaklaşan işlemci, sınırı tam 95 °C değilse ya da yük sensör
  okunmadan bittiyse uyarı almıyordu. Sınır artık sürücüden ya da AMD'nin o
  model için ürün sayfasından geliyor; yüksek sıcaklık, doğrulanmış ısıl
  kısıtlamadan ayrı gösteriliyor.
- Derlemedeki derleyiciler gibi saniyeler içinde biten süreçlerin işi, sorumlu
  hizmetin payında eksikti ve süreç listesinde açıklanmıyordu.
- Kendi kapsamında çalışan bir görev artık onu başlatan uygulamayı da söylüyor.
- Bitmiş bir yükün bulgusu açılış sayfasında on dakikaya kadar kalabiliyordu.
  Artık önceki ölçüm olarak işaretleniyor ve yeniden ölçülüyor.
- Saat geri alındıktan sonra sistem günlüğü boş görünüyor, program da "okuma izni
  yok" diyordu. Artık günlüğü bu durumda da okuyor.

### Bilmeniz gerekenler

- Tek bir AMD bilgisayarda ve iki sanal makinede sınandı. [Donanım](docs/tr/DONANIM.md)
  ve [Bilinen kısıtlamalar](docs/tr/KISITLAMALAR.md) sayfalarını okuyun.
- Paket imzasızdır.
- Trystan Sarrade'nin [rproc](https://github.com/Trystan-SA/rproc) projesinden
  çatallandı.
