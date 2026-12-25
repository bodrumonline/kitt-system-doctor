# Culprit incelemesi

İncelenen: [ProjectHax/culprit](https://github.com/ProjectHax/culprit), commit `0544777` (29 Ekim 2026). Kaynağı bu depoya girmedi. Kod okundu, derlenmedi: Qt 6 geliştirme paketleri kurulu değil. Culprit'e ait tüketim sayıları kendi belgesinden alındı ve burada ölçülmedi.

## Sonuç

- Culprit'in güçlü yanı masaüstü donması ve mikro takılma. Bizde bunun karşılığı yok; en önemli eksiğimiz bu.
- Bizim güçlü yanımız ağ teşhisi, hizmet ve zamanlayıcıyla bağ kurma, disk sağlığı, AMD kartlar ve Türkçe.
- Lisansı GPL-3.0-or-later, bizimki MIT. **Kod aktarılamaz**; yöntem düşüncesi lisansa tabi değildir.

## Karşılaştırma

| Konu | Culprit | KITT System Doctor |
|---|---|---|
| Masaüstü donması | Var: Wayland "ping" ve pencere yöneticisinin iş parçacıkları | Yok |
| İşlemci zamanlayıcısı gecikmesi | Var: uyanma yoklaması, ms altı | Yalnız ortalama bekleme (PSI) |
| Donma öncesi kayıt | Var: 10 sn'lik halka | Yok |
| Çekirdek kilitlenmesi (günlük) | Yok | Var |
| Dönemli takılma (her N saniyede bir) | Var | Yok |
| Kesme (IRQ/softirq) fırtınası | Var | Yok |
| Grafik sürücüsü kilidi | Yalnız NVIDIA | Yok |
| Grafik sürücüsü hatası (günlük) | Yok | Var (amdgpu zaman aşımı) |
| GPU ölçümü | Yalnız NVIDIA | AMD gerçek kartta doğrulandı; NVIDIA ve Intel yalnız kodda |
| Girdi aygıtı gecikmesi | Doğrudan ölçmüyor; yalnız pencere yöneticisinin girdi iş parçacığı | Ölçmüyor; USB kopması ve klavye/fare teşhisi günlükten |
| Hizmetin işlemci kotasıyla yavaşlatılması | Var | Yok; bellek sınırı var |
| D durumunda takılan iş parçacıkları | Var, bekleme yeriyle | Yalnız disk beklemesi |
| Kayıt ve sonradan oynatma | Var | Yok |
| Ağ: hat dolması, DNS, Wi-Fi, uzak sunucu | Yok | Var |
| Sorumlu hizmet ve onu başlatan zamanlayıcı | Yalnız birim adı | Var |
| Disk sağlığı, USB, Cron, başlangıç uygulamaları | Yok | Var |
| Kanıtın kesinlik derecesi | Puanlı şüpheli listesi | Kesin / güçlü / olası / yetersiz |
| Root gereken kısım | İsteğe bağlı yardımcı, stdin kapanınca biter | İsteğe bağlı sayaç, 10 sn'de biter |
| Sürekli çalışan kayıt hizmeti | İsteğe bağlı | Yok; ürün kuralı gereği eklenmez |

## Yöntemler

### Zamanlayıcı gecikmesi

Bir iş parçacığı belirli bir ana kadar uyur ve ne kadar geç uyandığına bakar. Kendi `/proc/thread-self/schedstat` dosyası gecikmenin ne kadarının işlemci sırasında geçtiğini söyler:

- Çoğu sırada geçtiyse başka bir program çekirdeği tutuyordu.
- Azı sırada geçtiyse uyandırmanın kendisi geç kaldı: kesme, çekirdek ya da aygıt yazılımı.
- Birkaç çekirdek aynı anda geciktiyse neden sistem genelidir.

### Masaüstü donması

- Uygulama kendi Wayland bağlantısından küçük bir istek yollar. Yanıt 100 ms'yi aşarsa pencere yöneticisinin ana döngüsü takılmıştır.
- Ana, KMS ve girdi iş parçacıkları saniyede 25 kez örneklenir; takılma kuşkusunda 100 kez.
- Neden, sürenin nerede geçtiğinden çıkar: işlemcide çalışma, sırada bekleme, sürücü içinde uyku, başka iş parçacığını bekleme.

### Zaman ilişkisi ve kök neden

- Olay penceresi (600 ms öncesi, 200 ms sonrası) ondan önceki durumla karşılaştırılır. Yalnız artan sayaçlar şüpheli olur.
- Şüpheliler puanlanır. Olay anında aynı çekirdekte çalışan süreç, başka çekirdekte çalışandan önde gelir.
- Son beş olayın aralığı eşitse (%5 pay) neden bir zamanlayıcı olabilir.
- Araç kendi yavaş okumasıyla çakışan olayı kendine yazar. Bu dürüstlük kuralını almalıyız.

Zayıf yanı: yetkisiz modda puanlama sezgiseldir ve kısa ömürlü süreçleri adlandıramaz. Culprit de belgesinde bunu söylüyor.

## Bu bilgisayarda denenenler

Culprit'in kodu kullanılmadan, yalnız uyanma gecikmesini ölçen küçük bir deneme programı yazıldı (15 saniye, boşta):

| Yoklama | Tek çekirdeğin yüzdesi | En geç uyanma |
|---|---|---|
| 1 iş parçacığı, 20 ms arayla | %0,05 | 0,03 ms |
| 2 iş parçacığı, 10 ms arayla | %0,18 | 0,03 ms |
| 2 iş parçacığı, 2 ms arayla | %0,46 | 0,04 ms |
| 16 iş parçacığı, 2 ms arayla | %2,28 | 0,39 ms |

Culprit iki yoklama için yaklaşık %0,4 bildiriyor; sonuç bununla uyumlu. Culprit'in toplamı kendi belgesine göre yoklamasız yaklaşık %1,2, yoklamayla %2,1. Sürekli açık bırakmak bizim %0,5 boşta hedefimizi aşar.

Yetkisiz erişim (Ubuntu 26.04):

| Kaynak | Okunuyor mu |
|---|---|
| Pencere yöneticisinin `schedstat` ve `wchan` dosyaları | Evet |
| Aynı iş parçacığının `syscall` dosyası | Hayır (`ptrace_scope=1`); sürücüdeki isteğin adı görülemez |
| `/dev/input` | Hayır; aygıttan ekrana gecikme bu yolla ölçülemez |

## Önerilen sıra

Hiçbiri bu aşamada yazılmadı.

| Sıra | Özellik | Maliyet | Not |
|---|---|---|---|
| 1 | Ayrıntılı teşhise zamanlayıcı yoklaması | Yalnız teşhisin birkaç saniyesinde | En ucuz kazanç |
| 2 | İşlemci kotası, IRQ/softirq ve gerçek zamanlı görev kuralları | Teşhis sırasında birkaç dosya | Mevcut kural yapısına uyar |
| 3 | "Donmayı yakala" kipi: kullanıcı başlatır, pencere kapanınca biter | Hedef %0,5 altı | Wayland ping, iş parçacığı örneği, 10 sn'lik halka |
| 4 | Dönemli takılmayı zamanlayıcı ve Cron çizelgesiyle eşleştirme | Yok denecek kadar az | Culprit'te yok; bizde çizelge zaten okunuyor |
| 5 | Donma kaydını yerel dosyaya alma | Yalnız istenince | Varsayılan kapalı |

Bağımsız geliştirme kuralı: bu özellikler çekirdek ve Wayland belgelerinden, kendi eşiklerimizle yazılır. Culprit'in kaynağına bakılarak satır satır yeniden yazım yapılmaz; eşik tabloları ve metinleri alınmaz.
