# Sürüm notları

[English](CHANGELOG.md)

## 0.9.0-beta.1 (02.01.2027)

Beşinci açık beta. 0.8.0-beta.2 ayarları korunur.

- Çökmeler neyin tutmadığına göre ayrılır: assertion metni, Rust panic, C++ ya da
  Qt hatası, programdaki yer ya da en üstteki işlevler.
- Düzeltildi: yalnızca çekirdeğin yazdığı çökmeler eksikti; kendini durduran
  (`int3`) ya da geçersiz komuta rastlayan programlar da bunlardandı.
- Masaüstü çökmesi öncesini, oturumun kapanıp kapanmadığını ve birlikte düşen
  hizmetleri gösterir. Bu hizmetler artık ayrı hata olarak durmaz. Oturumu kapatan
  çökme ciddidir.
- PCI ve USB aygıtlarının tek kimliği var: yer, numaralar, ad ve sürücü. Birden çok
  ekran kartında görüntüyü verenle hata veren ayrı yazılır.
- Giriş aygıtı, USB kurulumu ve NVMe uyarıları açıklanır. Zararsız yalnızca aygıt
  çalıştıysa ve aksini gösteren bir şey yoksa denir.
- Her düzeyin gerekçesi yazılır; kanıtlanan, muhtemel ve doğrulanmamış sayfada ve
  bütün raporlarda ayrı durur. Öneriler riskini ve geri almayı yazar.
- Düzeltildi: aralarında bir milisaniyeden az olan aynı metinli kayıtlar kopya
  sanılıyor, 14 kayıtlı bir olay 4 kayıtla gösteriliyordu. Olaylar, kayıtlar ve
  günlük satırları ayrı sayılır; yalnızca gerçek kopyalar elenir ve kartta yazılır.
- Düzeltildi: USB denetleyicisinin hızı "Gbit/s" ortasından bölünüyordu. Her yol
  kendi satırında durur.
- Aynı şey iki dilde de tek sözcükle anlatılır; kesinlik dereceleri de böyle.
- Ubuntu 26.04'te ve ilk kez gerçek bir bilgisayarda Kali Linux'ta sınandı. Intel ve
  NVIDIA ekran kartları gerçek donanımda hâlâ doğrulanmadı.
  [Bilinen kısıtlamalar](docs/tr/KISITLAMALAR.md).

## 0.8.0-beta.2 (31.12.2026)

Dördüncü açık beta. 0.8.0-beta.1 ayarları korunur.

- Hakkında bölümünde ürün, sürüm, geliştirici, lisans ve Free Forever ilkeleri
  yazar. Slint rozeti, Slint lisansının izin verdiği gibi, oradan projenin GitHub
  sayfasına taşındı.
- Düzeltildi: Ayarlar sayfasında seçilen yenileme hızı program kapanınca
  unutuluyordu.
- Düzeltildi: geçmiş dosya sistemi, disk, aşırı ısınma ve USB hatalarının kısa
  açıklaması, duyurduğu kayıttan önce bitiyordu. Artık en son kaydı yazar.

## 0.8.0-beta.1 (31.12.2026)

Üçüncü açık beta. 0.7.0-beta.1 ayarları korunur.

- Ekran kartının yanıtsız kalması AMD, Intel, NVIDIA ve nouveau için tek modelle
  izlenir: olaylar, zaman aşımları, tek motorun ve bütün kartın resetleri her kart
  için ayrı sayılır; her reset başarılı, başarısız ya da sonucu yazmıyor diye
  ayrılır. Eskiden yanıtsız kalma ve reseti iki ayrı olaydı. Gerçek kartta yalnızca
  AMD sınandı.
- Olay zinciri: yanıtsız kalma, resetler ve çöken programlar zaman sırasıyla; her
  bağ kesinleşmiş, olası ya da doğrulanamadı diye işaretli. Zamanca yakınlığa
  hiçbir yerde neden denmez.
- Çöken programlar Apport ve `systemd-coredump` kayıtlarından da okunur. Apport
  raporları bu okumayla görülmüş sayılmaz. Okunamayan raporlar varsa ya da
  `/var/crash` klasörü bütünüyle kapalıysa sayfa bunu söyler.
- Kurtarılamayan aygıt olayları Sistem Hataları sayfasında ve Akıllı Teşhis'te
  kırmızıdır; teşhisin lambası o zaman yeşil kalmaz. Ciddi olaylar bitmiş olsalar
  da küçüklerden önce gelir.
- Rapor özeti, hem teşhisin hem günlüğün anlattığı olayı bir kez sayar.
- Düzeltildi: kartlardaki uzun etiketler kesiliyordu.

## 0.7.0-beta.1 (27.12.2026)

İkinci açık beta. 0.6.0-beta.1 ayarları korunur.

- Menünün en altında altın kalpli destek sayfası: 1, 3, 5 ya da 10 USD. Düğmesi
  tarayıcınızda PayPal'ın kendi sayfasını açar, tutarı orada siz yazarsınız.
  Gönüllüdür; hiçbir özellik buna bağlı değildir, sayfa kendiliğinden açılmaz.
  Gerçek bir ödeme henüz sınanmadı.
- Raporlar sayfası ve `ksd-cli rapor`: Markdown, PDF, Excel, JSON ya da düz metin
  olarak dokuz tür rapor; mevcut ölçümlerden ya da 10 saniyeden 5 dakikaya kadar
  ölçerek, önizlemeyle.
- Adlar, adresler, seri numaraları, kişisel yollar ve hassas komut değerleri
  varsayılan olarak yer tutucularla değiştirilir. Parola ya da erişim anahtarına
  benzeyen her zaman çıkarılır.
- "Yapay Zekâ İçin Kopyala" bir inceleme talebini ve raporu panoya koyar. Hiçbir
  şey gönderilmez.
- İki rapor karşılaştırılabilir: ortadan kalkan, süren ve yeni sorunlar ile
  ölçümler karşılaştırılabilir olduğunda tüketim farkları.
- Çözüm Merkezi: çözüm planını dosyadan, sürükleyip bırakarak ya da panodan
  yükler, bu bilgisayara göre denetler; her adımın hedefini, riskini,
  değişikliğini, komutunu ve geri alınışını gösterir, yalnızca seçip
  onayladıklarınızı çalıştırır. Önce ve sonra ölçer, değişiklikleri sonradan da
  geri alabilir.
- AI Repair Bridge: Raporlar sayfasındaki "Yapay Zekâdan Çözüm İste" raporu,
  hedefleri, işlem kataloğunu ve dosya biçimini seçtiğiniz yapay zekâ için tek
  metinde toplar. Hiçbir şey gönderilmez; dönen plan bu bilgisayarda denetlenir.
- JSON şemalarıyla açık dosya biçimleri `.ksdreport`, `.ksdrepair` ve
  `.ksdresult`; planı hiçbir şeyi değiştirmeden denetleyen `ksd-cli plan`.
- Çöküş Analizi: önceki oturumları açılış kimliğine göre listeler, düzgün ve
  beklenmeyen bitişi ayırır; çöküşten önceki son saati, ilgili aygıtları ve olası
  nedenleri destekleyen ve karşı çıkanla birlikte gösterir; bütün çöküşleri düzgün
  kapanan oturumlarla karşılaştırır, yeniden açılıştan sonraki kayıtları ayrı
  tutar. Her biçimde rapor olarak ve `ksd-cli rapor --tur cokus` ile de alınır.
- Yapılandırma: BIOS, mikrokod, çekirdek, Mesa, RAM hızı, PCIe güç yönetimi, ekran
  kartı firmware'i ve disk sayaçları kaynağı ve zamanıyla gösterilir. BIOS ve
  çekirdek değişiklikleri günlükten bulunur; diğerleri kaydedilen yapılandırmadan
  ya da sizin bildiriminizden gelir ve öyle işaretlenir. Çöküşler ve arızalar
  değişiklikten önce ve sonra karşılaştırılır; sorunsuz geçen süre çözüm sayılmaz.
- Kara kutu: varsayılan olarak kapalı, yönetici yetkisi istemeyen ve pencere olmadan
  çalışan isteğe bağlı kaydedici. Yükün, sıcaklıkların, belleğin, disklerin, ekran
  kartlarının ve aygıt uykusunun son 30 dakikasını saklar; toplamı 50 MB'ı geçmez.
  Beklenmeyen bitişten sonra çöküş analizi ve raporu son ölçümleri gösterir. Komut
  satırında `ksd-cli kara-kutu`.
- Çözüm planları tek bir PCI aygıtının çalışırken uyku iznini (runtime PM)
  değiştirebilir: yalnızca ekran kartı, USB4, NVMe ve onlara giden köprüler;
  yeniden başlatana kadar, onayla ve geri alınabilir.
- Düzeltildi: `ksd-cli rapor --yapay-zeka`, `.pdf` gibi her dosya adıyla Markdown
  yazıyordu; artık yalnızca Markdown ve metin kabul eder.
- Düzeltildi: kendi işlemci sınırına takılan bir hizmet, çekirdeklerin çoğu
  boşken "İşlemci tamamen dolu" olarak bildiriliyordu.
- Düzeltildi: ekran kartı ve PCIe aygıtı arızaları gözden kaçıyor, teşhis de
  çekirdek günlüğünde donanım hatası olmadığını söylüyordu. Gelmeyen bitti
  bildirimleri (fence), uykudan dönmeyen PCIe aygıtları, görüntü denetleyicisi
  zaman aşımları, AER, USB4, NVMe, EDAC, ACPI, takılan işler ve çekirdek
  çökmeleri artık tanınıyor. Tekil uyarı, tekrarlayan hata, başarısız kurtarma ve
  doğrulanmış çöküş birbirinden ayrılıyor; aygıt o açılışın kendi PCI
  listesinden belirleniyor; kuralı olmayan hata kayıtları atlanmayıp sayılıyor.
- Düzeltildi: pencere küçük ekranlarda ekrandan büyük açılıyor, menünün sonuna
  ulaşılamıyordu.
- Düzeltildi: bağlantı hızını okumak uyuyan bir PCIe aygıtını uyandırabiliyordu.
- Düzeltildi: takılan bir USB aygıtı aygıt listesini sonsuza dek bekletiyordu.

## 0.6.0-beta.1 (25.12.2026)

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
