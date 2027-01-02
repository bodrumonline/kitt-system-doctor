# Kullanım kılavuzu

[English](../en/USER-GUIDE.md) · [Belgeler](../README.md)

## Bilgisayar yavaş: ne yapmalı?

1. **KITT System Doctor**'u yavaşlık sürerken açın.
2. Açılış sayfasının en üstündeki satırı okuyun. Şu anda bir sorun olup
   olmadığını söyler.
3. **Akıllı Teşhis**'e, sonra **Ayrıntılı teşhis**'e tıklayın. Yaklaşık
   12 saniye sürer. **Seçenekler** altında ne yaşadığınızı (internet yavaş, fare
   durdu, sistem dondu) ve ne zaman olduğunu yazabilirsiniz.
4. En üstteki bulgunun **Kanıt ve çözümler** bölümünü açın.

Program kendiliğinden hiçbir şeyi değiştirmez. Çözümler öneridir.

## Bulgu nasıl okunur

| Bölüm | Anlamı |
|---|---|
| Başlık | yavaş olan şey |
| Sorumlu | biliniyorsa arkasındaki program, hizmet ya da aygıt |
| Kanıt | ölçülen değerler |
| Kesinlik | **Kesin kanıt**: çekirdek ya da aygıtın kendisi söylüyor. **Güçlü kanıt**: birkaç ölçüm aynı şeyi gösteriyor. **Olası neden**: ölçümler uyuyor ama başka bir neden de uyabilir. **Kanıt yetersiz**: çok az şey ölçülebildi |
| Bilinmeyen | ölçülemeyen ve yanıtı değiştirebilecek olan |

Üç küme ayrı tutulur: **şu anda olanlar**, **sınırında çalışan ama arıza
olmayanlar** (tam hızda bir indirme hattın tamamını kullanır, işi budur) ve
sistem günlüğündeki **geçmiş olaylar**.

Eksik değer hiçbir zaman sıfır diye görünmez. Neden eksik olduğu yazar: "okuma
izni yok", "aygıt uykuda", "sistem bildirmiyor". `≥` en az, `~` tahmin demektir.

## Sayfalar

| Sayfa | Hangi soruyu yanıtlar |
|---|---|
| Genel Bakış | Bir sorun var mı? Şu anda bilgisayarı en çok kim kullanıyor? |
| Akıllı Teşhis | Neden yavaş? |
| Ağ ve İnternet | Hattı hangi program kullanıyor, kime bağlı, gecikme Wi-Fi'de mi, modemde mi, ötesinde mi? |
| Raporlar | Bunu nasıl saklarım, sonra karşılaştırırım ya da birine gösteririm? |
| Çözüm Merkezi | Bir çözüm planı burada ne yapardı, hangi adımlarını istiyorum? |
| İşlemci, Bellek, GPU ve VRAM, Diskler ve Depolama | Zaman içinde yük, sıcaklık ve sınırı, frekans, sağlık, en çok kullananlar |
| Pil | Doluluk, güç, sağlık. Yalnızca pil varsa görünür |
| Donanım ve Sensörler | Sistemin bildirdiği her sıcaklık ve fan, aygıtın kendi sınırlarıyla |
| USB ve Çevre Birimleri | Ne bağlı, hangi hızda, ne koptu |
| Süreçler | Bütün programlar, küme ya da ağaç olarak. Fazlası için sağ tıklayın |
| Hizmetler | Bellek, işlemci süresi ve günlüğüyle systemd hizmetleri |
| Başlangıç Uygulamaları | Bilgisayarla birlikte ne başlıyor, ne kadar sürmüş |
| Otomatik Görevler | Zamanlayıcılar, Cron görevleri, dosya izleyen ve bağlantı bekleyenler |
| Sistem Hataları | Ne ters gitti, sürüyor mu, kodlar ne demek, ne yapılabilir? |
| Çöküş Analizi | Önceki oturumlar nasıl bitti, öncesinde ne oldu? |
| Ayarlar | Tema, dil, yenileme sıklığı, boyut, hakkında |
| Destek Ol | İstersem çalışmayı nasıl desteklerim? |

### Ağ sayfası

- **Programlar** trafiği uygulama ve hizmete göre gösterir. Olağan (TCP) trafik
  ölçülür. Çekirdek UDP ve QUIC trafiğini programa göre saymaz (video ve
  tarayıcı bağlantılarının çoğu bunu kullanır); o kısım tahmindir. **Yönetici
  izniyle 10 saniye say…** bunu ölçer; `bpftrace` ister.
- **Bağlantılar**: birine tıklayınca amacı, gecikmesi ve sunucusuna giden yol
  görünür.
- **Gecikme ve DNS** modemi, ad sunucusunu ve interneti karşılaştırır.
- **Hız ve kapasite**: sözleşmenizdeki hızı girin ya da hız testini başlatın.
  En çok 25, 100 ya da 300 MB kullanır ve önce sunucusunun adını söyler.

### Sistem Hataları sayfası

Çekirdeğin, systemd'nin ve programların birbirine ait kayıtları tek kart olur:
aynı aygıt, hizmet ya da program ve aynı tür olay.

- **Sürüyor** yalnızca az önce denetlenen şey için yazılır: başarısız durumdaki
  bir hizmet, salt okunura düşmüş bir dosya sistemi ya da daha önce de birkaç
  kez olup son beş dakikada yeniden yazılan bir hata. Bir dakika içinde birkaç
  kez yanıt vermeyen ekran kartı, bu sürdükçe "sürüyor" sayılır. **Tekrarlıyor**
  ayrı zamanlarda olmuştur, **geçmiş** bir kez olmuştur.
- Kırmızı **Kurtarılamadı**, bilgisayar açıldığından beri son kurtarması
  başarısız olan ve sonradan çalıştığını gösteren kaydı bulunmayan aygıt
  olayıdır. Kurtarılmış ciddi olaylar bunun altında, bitmiş olsalar bile daha
  küçük her şeyin üstünde durur. Akıllı Teşhis de ilk türü aynı biçimde
  işaretler.
- Her kartta ilk ve son zaman, kodların anlamı, olası nedenler, öneriler ve
  bilinmeyenler vardır. **Tekrar** birbirinden ayrı olayları ve kayıtlarını sayar:
  "1 kez, 14 kayıt", çekirdeğin 14 satırla anlattığı tek olaydır. Günlük bir kaydı
  ikinci kez tutuyorsa o satır kopya olarak ayrıca yazılır ve sayılmaz. Kayıt bir şeyin olduğunu kanıtlar, hangi
  parçanın bozuk olduğunu değil.
- **Donanım**, **Kurtarma** ve **Olay kimliği** aygıt ve sürücü hatalarında
  görünür. Adresler açılıştan açılışa değişebildiği için aygıt, kaydın ait olduğu
  açılışın PCI listesinden alınır; o liste yoksa bugünkü listenin kullanıldığı
  yazılır. Kurtarma satırı tekil olayı, tekrarlayan hatayı, başarısız kurtarmayı
  ve çekirdeğin kendi yazdığı çöküşü ayırır. Günlük bir kurtarma denemesi
  yazmıyorsa satırın adı **Sonuç** olur. Ekran kartlarında olayları, zaman
  aşımlarını, tek motorun ve bütün kartın resetlerini sayar; her reset için
  başarılı, başarısız ya da sonucu yazmıyor der. Raporlarda aynı olay kimlikleri
  bulunur.
- **Olay zinciri** ekran kartının yanıtsız kalmasını, resetleri ve o sırada
  çöken programları zaman sırasıyla dizer ve her bağın ne kadar kesin olduğunu
  yazar: **kesinleşmiş** (kayıtlar aynı kartı ya da olaydan önce çalıştığı
  bilinen aynı süreci adlandırıyor), **muhtemel** (aynı süreç numarası ve program, ama sürecin ne zaman başladığı
  günlükte yok) ya da **doğrulanamadı** (yalnızca zamanca yakın). Bağ hangi
  sürecin çöktüğünü gösterir; nedenin ekran kartı olduğunu kanıtlamaz.
- **Program çöktü** olayları çekirdekten, `systemd-coredump`tan ve Ubuntu'nun
  çökme bildiricisi Apport'tan gelir. Birkaçının birden yazdığı çökme bir kez
  sayılır. Aynı programın aynı yerdeki çökmeleri tek kart olur: onları tutmayan
  denetim, programdaki yer ya da en üstteki işlevler ayırır; satır numarası ve
  adres ayırmaz. Kendini durduran programa (`int3`) bellek hatası denmez. Apport
  raporları "görülmüş" sayılmayacak biçimde okunur; böyle
  okunamayanlar açılmaz ve sayfa kaç tane olduğunu yazar.
- **Masaüstü çökmeleri** aynı sürecin önceden ekran kartıyla ilgili ne yazdığını,
  oturumun kapanıp kapanmadığını ve hangi hizmetlerin birlikte düştüğünü de
  gösterir. Oturumun kapandığı yalnızca oturum yöneticisinin, `systemd-logind`in
  ya da sizin systemd'nizin kaydıyla söylenir. Ekran bağlantısını yitirdiğini
  yazan ya da oturum kapanırken başarısız olan hizmetler çökmenin altına alınır;
  yalnızca zamanca yakın olanlar kendi kartında kalır.
- **Ekran kartları**, birden çok kartlı bilgisayarda açılışta görüntüyü hangisinin
  verdiğini ve hatanın hangisine ait olduğunu yazar.
- **Önem ve gerekçesi** her düzeyin nedenini verir. Ciddi: oturum kapandı, aygıt
  kurtarılamadı, veri kaybı olabilir. Bilgi: görünen etkisi yok.
- **Zarar ölçütleri**, bir sürücü uyarısına zararsız denmeden önce nelere
  bakıldığını sayar: aygıt çalıştı mı, yalnızca kurulurken mi yazıldı, reset, zaman
  aşımı ya da sayılmış hata var mı. Biri eksikse sayfa belirsiz der.
- **Kanıtlanan**, **Muhtemel neden ya da sonuç** ve **Doğrulanmamış olasılık**
  sayfada ve bütün raporlarda ayrı durur.
- **Öneri** risksiz adımlarla başlar. Bir şeyi değiştiren adım neyi değiştirdiğini
  ve nasıl geri alınacağını yazar. Program hiçbirini kendisi yapmaz.
- **Aynı anda** beş saniye içindeki öteki hataları sayar. Bu bir ipucudur,
  neden değildir.
- **Ham kayıtlar** günlükte yazanı olduğu gibi gösterir. **Çekirdek günlüğü**
  son yedi günün bütün uyarılarını açar.
- **Önemsizleri göster** tek seferlik komutları (`systemd-run`, `bwrap`),
  kapanış sırasında yazılanları ve arıza göstermeyen uyarıları ekler. Tek
  seferlik komutun kartında komutu, günlük ya da dosya yolu söylüyorsa
  uygulaması yazar.

### Çöküş Analizi sayfası

Açılış sayfasındaki **Son Çöküşü İncele** düğmesi, son beklenmeyen bitiş seçili
olarak açar. Oturum, bilgisayarın bir açılışından o açılışın sonuna kadar sürer;
günlük bunları açılış kimliğiyle (boot ID) ayırır.

- **Oturumlar** en çok 25 tanesini listeler. Günlükte kapanış adımları varsa bitiş
  **düzgün**, günlük onlarsız kesiliyorsa **beklenmeyen** bitiştir. Elle zorla
  kapatma, elektrik kesintisi ve donma günlükte aynı görünür. Yalnızca çekirdek
  kendisi yazdıysa **kayıtlı çöküş** denir.
- **Son bir saat** son kayıttan geriye sayar. Aynı olayın bir dakika içindeki
  kayıtları tek adımdır. Saat bu arada geri alındıysa sıra, çekirdeğin kendi
  çalışma süresine göredir. Disk, dosya sistemi, bellek, sıcaklık ve USB hataları da
  çizelgededir, ama neden adayı olarak gösterilmez.
- **Olası nedenler** adaydır; olayın türüne, sonucuna ve bitişe yakınlığına göre
  sıralanır. Her biri kendisini destekleyeni ve karşı çıkanı yazar. Bir şeyin
  çöküşten önce olması, çöküşe yol açtığını kanıtlamaz.
- Kayıtlardaki **aygıtlar** o açılışın kendi PCI listesinden adlandırılır, çünkü
  adresler açılıştan açılışa değişebilir. Bugünkü aygıtlarla eşleşme kesin
  değilse sayfa bunu yazar.
- **Yeniden açılıştan sonra** sonraki oturumun ilk on dakikasını, çöken oturumdan
  ayrı gösterir.
- **Ortak olaylar** bütün beklenmeyen bitişlerden önceki son saati düzgün kapanan
  oturumlarla karşılaştırır. Düzgün kapananlarda da olan bir olay tek başına
  çöküşe yol açmıyordur.
- **Yapılandırma** firmware, sürücü, RAM hızı, PCIe güç yönetimi ve disk
  sayaçlarını kaynağıyla gösterir, bir değişiklikten önceki ve sonraki dönemi
  karşılaştırır. Ayrıntısı aşağıdadır.
- **Son kayıtlar** bütün programların son satırlarını olduğu gibi gösterir.
- **Çöküş raporu** Raporlar sayfasını bu tür seçili olarak açar.

Önceki oturumlar okunamıyorsa ya da günlük yeterince geriye gitmiyorsa sayfa bunu
yazar. Günlükte beklenmeyen bitiş olmaması, hiç yaşanmadığı anlamına gelmez.

#### Değişiklikten önce ve sonra

Yeni BIOS sürümü, mikrokod ve çekirdek günlükten kendiliğinden bulunur. Gerisi
ancak siz bildirirseniz bilinir:

- **Yapılandırmayı kaydet** şimdiki değerleri saklar. Bir şey değiştirmeden önce
  basın; sonraki inceleme bütün farkları bulur, disk sayaçları da diskin ömrü
  boyunca saydığı sayının yanında artışı gösterir.
- **Değişiklik bildir** kendi yaptığınız değişikliği alır. Sizin bildiriminiz olarak
  işaretlenir; ölçülebiliyorsa bugünkü değerle karşılaştırılır.

İkisi de bu bilgisayarda `~/.local/state/kitt-system-doctor/setups.json` dosyasında
durur. Bir gün içindeki değişiklikler tek kümedir, çünkü etkileri ayırt edilemez.
Altındaki metin, hiçbir şey değişmeseydi de bu kadar sorunsuz süre geçme olasılığını
yazar. Değişiklikten sonra çöküş olmaması en çok iyi bir işarettir, kanıt değildir.

#### Kara kutu

Günlük, programların ve çekirdeğin yazdıklarını anlatır; bitişten önceki
dakikalarda bilgisayarın ne kadar sıcak, dolu ya da sıkışık olduğunu anlatmaz.
Kara kutu bunu saklar. Siz başlatana kadar **kapalı** duran, pencere kapanınca da
çalışmayı sürdüren küçük bir kaydedicidir.

- **Başlat** ve **Durdur** sayfanın **Kara kutu** bölümündedir; ikisi de önce tam
  komutu gösterir. **Otomatik başlat** onu oturum açılışında başlatır; seçmedikçe bu
  da kapalıdır. Hiçbiri yönetici yetkisi istemez.
- Her 5 saniyede işlemcinin yükünü ve sıcaklığını, belleği ve takası, işlerin
  belleği ve diski ne kadar beklediğini, disklerin yükünü, ekran kartlarının yükünü,
  belleğini, sıcaklığını ve gücünü, PCI aygıtlarının uyku durumunu ve çekirdeğin
  hata iletilerini alır. Program adı, pencere, dosya ve ağ trafiği almaz.
- Uyuyan ekran kartını uyandırmaz; o sırada değeri de olmaz. NVIDIA kartların
  değerleri ve Intel grafiğin yükü alınmaz: biri kaydediciden büyük bir sürücü
  kütüphanesi, öteki bütün süreçlere bakmayı gerektirir.
- Bilgisayarın her açılışı için, döngüsel yazılan ve son 30 dakikayı tutan 0,44 MB'lık
  bir dosya vardır. Düzgün biten son on kayıt saklanır, yarıda kalanlar daha uzun
  tutulur; hepsi birlikte 50 MB'ı geçmez. Yerleri
  `~/.local/state/kitt-system-doctor/black-box/`; yalnızca siz okuyabilirsiniz,
  istemiyorsanız oradan silin.
- Ölçümler diske 10 saniyede bir, çekirdek hatasından sonra hemen yazılır.
  **Donmada ya da elektrik kesintisinde son saniyeler eksik kalabilir.**

Beklenmeyen bir bitişten sonra **Oturumlar** bölümünde o oturumun son ölçüme kadar
eğrileri görünür. Kanıtlar göze çarpanı yazar: uykudan dönemeyen aygıt, yanıt
vermeyi kesen sürücü, yüksek sıcaklık, tükenen bellek. Çekirdeğin günlüğe ulaşamayan
iletileri çizelgeye katılır ve sayıları yazılır. Bunlar gözlemdir, kanıtlanmış neden
değildir. Kayıt bulunmaması arıza olmadığını göstermez.

### Raporlar sayfası

Açılış sayfasındaki **Rapor Oluştur** düğmesi açar. Türü seçin, önizlemeye
bakın, sonra kaydedin ya da kopyalayın.

- **Türler**: tam sistem, yalnızca sorunlar, ağ, donanım, sistem hataları, çöküşler,
  süreç ve hizmetler, tek bir teşhis ya da seçtiğiniz bölümler.
- **Ölçüm**: pencerenin zaten ölçtüklerinden hemen, ya da 10 saniye, 30 saniye,
  1 veya 5 dakika boyunca, ortalamalarıyla. Süren ölçüm iptal edilebilir. Hız
  testi ve yönetici yetkisi isteyen hiçbir ölçüm başlatılmaz. **Ağ gecikmesini
  de ölç** birkaç küçük paket gönderir ve kapalı gelir.
- **Hata kayıtlarının aralığı**: 1 saatten 30 güne kadar.
- **Biçimler**: Markdown, PDF, Excel, JSON ve düz metin. Dosyalar bu
  bilgisayarda oluşturulur; başka bir yer yazmadıysanız belgeler klasörünüze
  konur ve yalnızca siz okuyabilirsiniz. Var olan dosyanın üzerine yazılmaz.
- **Kişisel bilgiler** `[user-1]` ya da `[public-ip-2]` gibi yer tutucularla
  değiştirilir; aynı yer tutucu rapor boyunca aynı şeyi gösterir. Bunu bir
  uyarıdan sonra kapatabilirsiniz. Parola ya da erişim anahtarına benzeyen metin
  her durumda çıkarılır. Raporu birine vermeden önce önizlemeyi okuyun: diğer
  programların serbest metinlerinde hiçbir kuralın tanımadığı kişisel sözcükler
  kalabilir.
- **Yapay Zekâ İçin Kopyala** bir inceleme talebini ve raporu panoya koyar.
  Program böyle bir hizmete bağlanmaz; nereye yapıştıracağınıza siz karar
  verirsiniz.
- **Karşılaştır** JSON olarak kaydedilmiş iki rapor ister, örneğin onarımdan önce
  ve sonra. Ortadan kalkan, süren ve yeni sorunları, tüketimdeki farkları
  listeler. İkisi farklı yöntemle ya da farklı sürede ölçüldüyse bunu söyler ve
  fark hesaplamaz. İkinci kez görülmeyen bir sorunun çözüldüğü kanıtlanmış
  olmaz.

- **Yapay Zekâdan Çözüm İste** rapora, yapay zekânın çözüm planı yazmak için
  bilmesi gerekenleri ekler: programın tanıdığı işlemler, bu bilgisayardaki
  hedefler ve dosya biçimi. Talebi kopyalayın ya da kaydedin; isterseniz
  yanındaki `.ksdreport` dosyasını kaydedin. Hiçbir şey gönderilmez. Çözüm
  Merkezi ile birlikte buna **AI Repair Bridge** diyoruz: talebi seçtiğiniz yapay
  zekâya siz götürür, planını siz getirirsiniz; program planı bu bilgisayarda
  denetler.

### Çözüm Merkezi sayfası

Yapay zekânın ya da bir kişinin yazdığı çözüm planını (`.ksdrepair`) alır.
Dosyayı pencereye bırakın, yolunu yazın ya da yapay zekânın yanıtını kopyalayıp
**Panodan yapıştır** düğmesine basın. Plan yüklemek hiçbir şeyi başlatmaz.

1. Program dosyayı denetler. İçinde bilinmeyen bir şey olan plan bütünüyle
   reddedilir; yapay zekâya geri verebileceğiniz bir hata listesi gösterilir.
2. Planın bu bilgisayara ve son 24 saatin bir raporuna ait olduğuna bakar, 10
   saniye ölçer ve her hedefi yeniden arar. Biten bir süreç, aynı numarayı alan
   başka bir süreçle karıştırılmaz.
3. Her adımın amacını ve faydasını planın anlattığı gibi; hedefini, riskini,
   değişikliğini, komutunu ve geri alınışını programın kendi bulduğu gibi
   gösterir.
   Bazı adımlar nedeni yazılarak engellenir: oturumun, ağın ya da bilgisayarın
   korumasının bağlı olduğu hizmetler, bekleyen bir başlatma ya da durdurma işi
   olanlar ve bir kapsayıcıya ait süreçler. Birlikte duracak başka hizmetler
   adıyla gösterilir.
4. Her adım için **Seç** ya da **Reddet** deyin; önceden seçili adım yoktur.
   **Seçilenleri uygula** hepsini bir kez daha gösterir ve onayınızı bekler.
   Yönetici isteyen adımda parolayı sistem sorar. systemd bunun için yaklaşık 25
   saniye bekler; sonra adım atlanır.
5. Adımlar sırayla çalışır. Biri başarısız olursa ona bağlı olanlar atlanır.
   **Durdur** yeni bir adımın başlamasını engeller.
6. Program yeniden ölçer; önceki ve sonraki değerleri, görülmeyen, süren ve yeni
   sorunları gösterir. Adımın başarılı olması sorunun çözüldüğü anlamına gelmez.
   Sonuç `.ksdresult` olarak kaydedilebilir.

**Geri al** bir adımın değiştirdiğini eski hâline getirir; **Yapılan
değişiklikler** altında sonradan da yapılabilir. Yeniden başlatma gibi geri
alınamayanlar bunu onaydan önce söyler. O zamandan beri başkasının değiştirdiği
bir ayara ya da başka hizmetleri de durduracak bir geri almaya dokunulmaz; program
bunu söyler. Biçimler
[Dosya biçimleri](DOSYA-BICIMLERI.md) belgesindedir.

## İşlemler

Bir programı bitirmek, bir hizmeti durdurmak, başlatmak ya da yeniden başlatmak,
bir başlangıç kaydını kapatmak: her biri etkileri ve tam komutu gösteren bir pencere
açar. Siz onaylamadan hiçbir şey olmaz.
Oturumunuzun ya da ağınızın bağlı olduğu hizmetler ikinci bir onay ister. Gereken
yerde yönetici parolasını sistem sorar.

"Zorla kapat" kaydedilmemiş işi kaybettirir. Önce "Görevi bitir"i deneyin.

## Komut satırı

```sh
ksd-cli teshis                              # neden yavaş, yaklaşık 12 saniye
ksd-cli teshis --belirti internet --hiz-testi-inen 40
ksd-cli teshis --belirti donma --saat 19:40-19:51
ksd-cli ozet                                # sistemin durumu
ksd-cli ag 3                                # hizmet ve sürece göre TCP
ksd-cli gecikme                             # modemin yanıt süresi
sudo ksd-cli udp 10                         # programa göre UDP/QUIC
ksd-cli rapor --dosya rapor.pdf             # biçimi dosya adının sonu belirler
ksd-cli rapor --tur ag --sure 30 --bicim md
ksd-cli rapor --tur cokus --dosya cokus.pdf # önceki oturumlar nasıl bitti
ksd-cli rapor --yapay-zeka                  # talep ve rapor, yapıştırmaya hazır
ksd-cli rapor --karsilastir once.json sonra.json
ksd-cli plan --talep --dosya talep.md       # yapay zekânın plan yazması için gerekenler
ksd-cli plan cozum.ksdrepair                # planı denetler; hiçbir şeyi değiştirmez
ksd-cli kara-kutu durum                     # çalışıyor mu, ne saklamış
ksd-cli kara-kutu baslat                    # ayrıca: durdur, otomatik-ac, otomatik-kapat
ksd-cli kara-kutu calis --sure 600          # hizmet olmadan bu terminalde kaydeder
```

Dil sistemi izler (`LANG`): Türkçe ya da İngilizce. Komut adları her iki dilde de
çalışır.

## Bilmekte yarar var

- Uyuyan ekran kartı ölçmek için uyandırılmaz.
- Pencere kapanınca hiçbir şey çalışmaya devam etmez.
- **Raporu kopyala** teşhisi panoya koyar. Ad ve adres içerebilir; paylaşmadan
  önce okuyun ya da bunları gizleyen raporu kullanın.
