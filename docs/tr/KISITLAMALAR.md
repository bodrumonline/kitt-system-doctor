# Bilinen kısıtlamalar

[English](../en/LIMITATIONS.md) · [Belgeler](../README.md) · 0.9.0-beta.1

## Ölçüm

- **Programa göre UDP ve QUIC**, yönetici sayacı çalışmadıkça tahmin ya da alt
  sınırdır. Sayaç bir gerçek bilgisayarda 18 süreçte baytı baytına doğru çıktı;
  tarayıcı trafiğiyle karşılaştırılmadı.
- **Başka kullanıcıların süreçleri**: disk ve ekran kartı kullanımları,
  bağlantılarının adı ve Cron görevleri yönetici yetkisi olmadan okunamaz. Kaç
  tanesinin eksik olduğu sayfada yazar.
- Kendi ağı olan **kapsayıcılar ve sanal makineler** dışarıdan görülmez;
  trafikleri "ölçülemeyen" olarak görünür.
- Ağınızdaki **başka cihazlar** görülemez. Dolu bir hattın nedeni onlardan biri
  olabilir.
- **Isıl kısıtlama** yalnızca Intel işlemcilerde doğrulanabilir; o sayaç gerçek
  bir Intel işlemcide hiç okunmadı. AMD işlemciler bunu bildirmez; program
  sıcaklığı, sınırı ve saat hızını gösterir, kısıtlamanın doğrulanamadığını
  söyler.
- **Sıcaklık sınırı**: Intel'de sürücüden, 15 masaüstü AMD Ryzen modelinde
  AMD'nin ürün sayfalarından bilinir. Diğer modellerde 90 °C yüksek sayılır ve
  kesinlik düşer.
- **İki ölçüm arasında başlayıp biten süreçler** hiçbir listede yoktur. İşlemci
  payları tek bir toplam olarak gösterilir.
- **Escape** onay penceresini kapatmaz; penceredeki *Vazgeç* düğmesini kullanın.
- **Çok kısa takılmalar** ölçülmez.
- **Hız testini durdurmak** normalde hemen etki eder. Yönlendirici son ping'i
  yanıtsız bırakırsa test en çok üç saniye sonra biter.
- **Wi-Fi güç tasarrufu** kuralı gerçek bir radyoda doğrulanmadı.
- **Çekirdek günlüğü**: Debian dahil bazı dağıtımlarda `adm` ya da
  `systemd-journal` grubunda olmayan kullanıcı günlüğü okuyamaz. O zaman geçmiş
  hatalar eksik kalır ve sayfa bunu söyler.
- **Sistem hataları**: yalnızca bilinen kayıt türleri açıklanır; çekirdeğin
  diğer uyarıları yargısız listelenir, teşhis ve raporlar kaç hatayı
  sınıflandıramadığını yazar. AMD ekran kartı ve uyuyan PCIe aygıtı kuralları
  gerçek günlüklerden gelir. NVIDIA ve Intel ekran kartı, EDAC, AER, USB4 ve NVMe
  kuralları iletilerin bilinen yazımına göre hazırlandı, bu arızaları yaşayan bir
  bilgisayarda denenmedi. USB, Wi-Fi ya da ekran
  kartı hatasının sürüp sürmediği yalnızca yeni kayıtlardan anlaşılır. Neyin
  gerçek, neyin sentetik sınandığı
  [Desteklenen donanımlar](DONANIM.md#günlükteki-hatalar) sayfasındadır.
- **Çöken programlar**: günlük bir sürecin ne zaman başladığını yazmaz. Bu yüzden
  bir çökme, ekran kartının yanıtsız kalmasına şimdilik en çok "muhtemel" diye
  bağlanır, "kesinleşmiş" denmez. Apport günlüğünü
  yaklaşık bir hafta tutar, daha eski çökmeler eksik olabilir. Raporları programı
  çöken kullanıcıya aittir; başkalarınınki açılmaz, yalnızca sayılır. Kapsayıcı
  içindeki programların adı yazılmamış olabilir. Programın çökmeden önce yazdığı,
  yalnızca günlüğe düştüyse bulunur. Çökme bildiricisi ve çekirdek satırı yoksa
  çökme yalnızca başarısız hizmet olarak görünür.
- **Masaüstü çökmeleri**: gerçek bilgisayarda yalnızca GNOME görüldü. KDE, sway,
  Hyprland, Xorg, Xfce ve Cinnamon uydurma kayıtlarla denendi. Görüntüyü hangi
  kartın verdiği yalnızca bilgisayarın açılışı için bilinir. `systemd` ve günlüğü
  gerekir.
- **Çökme kayıtları**: `systemd-coredump` yalnızca
  uydurma kayıtlarla sınandı.
- **Çöküş analizi** yalnızca diske ulaşanı görür. Donmada ya da elektrik
  kesintisinde son saniyeler çoğunlukla eksiktir; öncesinde hiç kayıt olmayan
  çöküş açıklanamaz. Çekirdeğin çöküş dökümleri (pstore) yalnızca yönetici
  yetkisiyle okunur; sayfa o zaman bakamadığını yazar.
- **Kara kutu**: donma ya da elektrik kesintisinden önceki son saniyeler eksik
  kalabilir. Yalnızca oturumunuz açıkken çalışır. NVIDIA kartların değerleri ve Intel
  grafiğin yükü kaydedilmez. 5 saniyeden kısa süren olaylar görünmeyebilir.
- **Yapılandırma**: AGESA yalnızca yöneticiye açıktır, ölçülemedi olarak gösterilir.
  RAM hızı firmware'in kendi tablosundan okunur. Sorunsuz sürenin olasılık
  tahmini, çöküşlerin eşit dağıldığını varsayar; gerçekte nadiren öyledir.
- **Tek seferlik komutlar**: günlük komutu ve isteyen süreci yazar, uygulamayı
  yazmaz. Birimin adı ya da komutun yolu da söylemiyorsa uygulama bilinmez.
- Birçok anakartta kasa ve işlemci fanları görünmez, çünkü sensör yongasının
  sürücüsü yüklü değildir.

## Raporlar

- **Kişisel bilgiler** kurallarla tanınır: bu bilgisayarın kendisi hakkında
  bildiği adlar ve adresler ile adres, dosya yolu, seri numarası ve anahtar gibi
  biçimler. Başka bir programın serbest metnindeki bir ad ya da parola olduğu belirtilmeden
  yazılmış bir parola fark edilmeyebilir. Önce önizlemeyi okuyun.
- **Karşılaştırma** sorunları türüne ve aygıtına ya da programına göre eşler.
  Arada aygıtın adı değiştiyse sorun bir kez ortadan kalkmış, bir kez yeni
  görünür.
- **Ortalamalar** yalnızca ölçülen süre içindir. Bekleme (PSI) değerleri ve
  hizmet sayıları tek okumadır ve öyle işaretlenir.
- Latin, Yunan ve Kiril dışındaki harfler PDF'te kutu olarak görünür; diğer
  biçimler korur.
- Dosyalar Poppler, Ghostscript ve hesap tablosunun yapısı okunarak denetlendi.
  Microsoft Excel denenmedi.

## Çözüm Merkezi

- **Program planın ne yapacağını denetler, akıllıca olup olmadığını değil.** Yapay
  zekâ yanılabilir. Her adımın amacını, değişikliğini ve riskini okuyun.
- **Plan raporuna bağlıdır, imzalı değildir.** Program başka bilgisayarın planını
  ve eski raporu fark eder. Planı kimin yazdığını bilemez.
- **Çözülen sorun yalnızca 10 saniyelik ölçümlerle görülür.** Gelip giden bir
  sorun rastlantıyla çözülmüş görünebilir.
- **Hizmet önceliği ve sınırları** bilgisayar yeniden başlayınca kalkar; bunları
  kalıcı yapan bir işlem yoktur.
- **İşlemci önceliği** bir uygulamanın ya da hizmetin tamamının payını değiştirir;
  yalnızca işlemci yetmediğinde ve aynı gruptakilere göre etkilidir.
- **Disk önceliği** `bfq` ya da `mq-deadline` zamanlayıcısı ister. NVMe disklerin
  çoğunda zamanlayıcı yoktur; orada adım reddedilir.
- **Wi-Fi güç tasarrufu** `iw` programını ve yönetici yetkisini ister. Bağlantı
  yenilenince eski değerine dönebilir.
- **PCI aygıtının uyku izni** (`pci.runtime_pm`) yeniden başlatana kadar geçerlidir ve
  yönetici yetkisi ister. Uyanık tutulan aygıt daha çok güç tüketir; ne kadar
  olduğu ölçülmez. Uyanamayan bir aygıt, uyanık kalması istendiği anda bilgisayarı
  kilitleyebilir. Arızaya yarayıp yaramadığını yalnızca zaman gösterir.
- BIOS, RAM hızı, firmware, sürücü ve genel güç yönetimi hiçbir zaman
  değiştirilmez; program bunları yalnızca gösterir.
- Durdurulan ya da yeniden başlatılan hizmetin yarıda kalan işi geri gelmez.

## Sistemler

- Yalnızca x86-64. ARM denenmedi.
- Hizmetler, görevler ve günlük için systemd gerekir. Başka sistemlerde o
  sayfalar boş kalır.
- Paket yalnızca Ubuntu 26.04'e sanal makinede, Kali Linux'a ise hem sanal makinede
  hem gerçek bir bilgisayarda (7.2.15 çekirdeği, USB bellekten) kuruldu. Bkz. [kurulum](KURULUM.md).
- GNOME (Wayland) ve XFCE (X11) denendi. KDE Plasma, Cinnamon, COSMIC ve
  diğerleri denenmedi.
- AMD dışındaki [donanım](DONANIM.md) büyük ölçüde doğrulanmadı.

## Program

- Paket imzasızdır ve paket deposu yoktur; güncellemeler elle kurulur.
- Kullanım sayfası (`man`) ve yazılım merkezlerinde kayıt henüz yok.
- Yalnızca çözüm planıyla yapılan değişiklikler tıklayarak geri alınabilir;
  süreç, hizmet ve başlangıç sayfalarında yapılanlar alınamaz.
- Çözüm Merkezi sanal makinelerde denendi. Wi-Fi güç tasarrufu yalnızca benzetilmiş
  bir kartla, dosya bırakma yalnızca GNOME (Wayland) ile denendi.
- Disk önceliği yalnızca onu tanıyan zamanlayıcılarda çalışır (BFQ, kısmen
  mq-deadline). Öncelik ve sınır değişiklikleri yeniden başlatınca kalkar.
- Uzak rotalar yalnızca IPv4 üzerinden incelenir.
- **Destek sayfası**: PayPal'ın sayfası dışarıdan tutar almaz, orada siz yazarsınız.
  Sayfa programdan internetsiz sanal makinelerde açıldı; sınama için ödeme
  yapılmadı.
- Pencere ekrandan büyük açılmaz. 1280×720, 1366×768, 1600×900 ve 1920×1080
  boylarında kullanıldı; daha küçük ekranlar denenmedi.
- Sürecin tuttuğu bellek uzun oturumlarda yavaşça büyür: 45 dakikalık sürekli
  kullanımda 31 MB'tan 34 MB'a. Sızıntı bulunmadı. Sekiz saatlik koşu yapılmadı.
- Ekran okuyucularla denenmedi.
- Birim adları ve açıklamaları sistemden gelir, çevrilmez.
