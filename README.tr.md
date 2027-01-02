# KITT System Doctor

[English](README.md)

**Sorunu bulun. Nedenini anlayın. Güvenli çözümü uygulayın. Sonucu doğrulayın.**

Bu bilgisayar neden yavaş, neden çöktü? KITT System Doctor bir Linux bilgisayarı
ölçer; nedeni, sorumlu programı ya da aygıtı, kanıtı ve ne kadar kesin olduğunu
söyler. Ölçemediğini de söyler; hiçbir zaman sıfır diye göstermez.

**Sonsuza dek ücretsizdir:** bütün özellikler açık, reklam, abonelik, hesap ve
telemetri yok. Bkz. [yayın politikası](docs/YAYIN-POLITIKASI.md).

![Bir yedekleme yükleme hattını dolduruyor: açılış sayfası hizmeti, zamanlayıcısını, ölçülen gecikmeyi ve çözümü söylüyor](img/overview-tr.png)

> **Herkese açık beta, sürüm 0.9.0-beta.1.** Bir AMD bilgisayarda, Ubuntu ve
> Kali Linux ile, ayrıca sanal makinelerde geliştirildi ve sınandı. Lütfen
> [bilinen kısıtlamaları](docs/tr/KISITLAMALAR.md) okuyun.

## Ne yapar

- **Akıllı teşhis.** İşlemci, bellek, disk, ekran kartı, Wi-Fi, DNS, modem,
  internet hattı ve uzak sunucu darboğazlarını adıyla söyler; şu an olanı,
  sistem günlüğündeki geçmiş olaydan ayırır.
- **Ağ merkezi.** Program, hizmet ve protokole göre trafik, uzak adresler,
  gecikme, kayıp, rota, Wi-Fi, VPN ve istenince hız testi.
- **Donanım sayfaları.** İşlemci, bellek, her ekran kartı, sağlığıyla her disk,
  sensörler, fanlar, piller, USB ve çevre birimleri.
- **Yazılım sayfaları.** Süreçler, hizmetler, başlangıç uygulamaları ve otomatik
  görevler.
- **Sistem hataları.** Olaylara gruplanmış günlük kayıtları; kodlarının anlamı,
  nedenleri, önerileri ve hâlâ sürüp sürmediği. Ekran kartı ve PCIe hataları
  geldikleri aygıta bağlanır.
- **Çöküş analizi.** Önceki oturumlar nasıl bitti, çöküşten önceki saatte hangi
  aygıtta ne oldu, çöküşlerin ortak yanı ne; BIOS, çekirdek ya da yapılandırma
  değişikliğinden sonra azaldılar mı.
- **Kara kutu (Black Box Recorder).** İsteğe bağlı, varsayılan olarak kapalı.
  Yükün, sıcaklıkların, belleğin, disklerin ve ekran kartlarının son 30 dakikasını
  saklar; çöküş iz bırakır.
- **Raporlar.** Markdown, PDF, Excel, JSON ya da düz metin; bilgisayarınızda
  oluşturulur, kişisel bilgiler gizlenir, önce önizleme gösterilir. İki rapor
  karşılaştırılabilir.
- **AI Repair Bridge.** Raporu, olası hedefleri ve izin verilen işlemleri
  seçtiğiniz yapay zekâ için tek metinde toplar. Program yapay zekâ içermez ve
  hiçbirine bağlanmaz: metni siz iletirsiniz, dönen plan bilgisayarınızda adım
  adım denetlenir.
- **Çözüm Merkezi.** Böyle bir planı ya da bir kişinin yazdığını açık dosya
  biçiminden yükler. Her adımın hedefini, riskini, tam komutunu ve geri alınışını
  gösterir, yalnızca seçip onayladıklarınızı çalıştırır; önce ve sonra ölçer, geri
  alınabileni geri alır.
- **Komut satırı.** `ksd-cli` aynı ölçümleri ve teşhisi yazar.

Türkçe ve İngilizce.

## Ne yapmaz

- Arkada hizmet bırakmaz; pencere kapanınca hiçbir şey çalışmaz. Tek istisna
  çöküşler için kara kutudur; o da yalnızca siz açık tuttuğunuz sürece.
- Hiçbir yere veri göndermez. Gecikme, rota ve hız testi yalnızca siz
  başlatınca çalışır; destek sayfası PayPal'ı yalnızca düğmesine basınca açar.
- Kendiliğinden hiçbir şeyi değiştirmez. Her işlem önce etkilerini ve tam
  komutu gösterir, onayınızı bekler.
- Pencere hiçbir zaman yönetici olarak çalışmaz.

## Debian, Ubuntu, Linux Mint, Pop!_OS üzerine kurulum

[Paketi](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.9.0-beta.1/kitt-system-doctor_0.9.0-beta.1_amd64.deb)
ve [SHA-256 özetini](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.9.0-beta.1/kitt-system-doctor_0.9.0-beta.1_amd64.deb.sha256)
aynı klasöre indirin, sonra:

```sh
sha256sum -c kitt-system-doctor_0.9.0-beta.1_amd64.deb.sha256
sudo apt install ./kitt-system-doctor_0.9.0-beta.1_amd64.deb
```

Kaldırmak için: `sudo apt remove kitt-system-doctor`. Ubuntu 26.04 ve Kali
Linux üzerinde kuruldu, kullanıldı, kaldırıldı; çalışması beklenen diğer
sistemler ve sorunların çözümü: [Kurulum ve kaldırma](docs/tr/KURULUM.md).

## Görüntüler

Sanal makinede çekildi. Durumlar hazırlandı, ölçümler gerçektir. Yalnızca son
resimdeki ekran kartı olayı uydurma bir örnektir: sanal makinede böyle bir kart
yoktur.

| | |
|---|---|
| ![Kanıt, kesinlik ve bilinmeyenler](img/diagnosis-tr.png) | ![Beklenmeyen bir bitiş ve kara kutunun son ölçümleri](img/crash-tr.png) |
| ![Olaylara gruplanmış günlük hataları](img/errors-tr.png) | ![Hangi program kiminle konuşuyor, onu ne sınırlıyor](img/connections-tr.png) |
| ![Önizlemesiyle rapor; kişisel bilgiler gizlenir](img/reports-tr.png) | ![AI Repair Bridge: seçtiğiniz yapay zekâya vereceğiniz talep](img/bridge-tr.png) |
| ![Bu bilgisayarda denetlenen çözüm planı: her adımın hedefi, riski, değişikliği ve komutu](img/repair-tr.png) | ![Her değişiklik önce etkilerini ve tam komutu gösterir](img/approval-tr.png) |
| ![Kara kutu: neyi saklar, neyi almaz](img/black-box-tr.png) | ![Yanıt vermeyen ekran kartının olay zinciri: zaman aşımı, resetler ve çöken program; her bağın kesinliğiyle](img/chain-tr.png) |

## Komut satırı

```sh
ksd-cli teshis    # neden yavaş, yaklaşık 12 saniye
ksd-cli ozet      # sistemin durumu
ksd-cli ag 3      # hizmet, süreç ve bağlantıya göre TCP
ksd-cli gecikme   # modemin yanıt süresi
ksd-cli rapor --dosya rapor.pdf   # rapor; biçimi dosya uzantısı belirler
ksd-cli plan cozum.ksdrepair      # çözüm planını denetler; bir şey değiştirmez
```

## Belgeler

| | |
|---|---|
| [Kullanım kılavuzu](docs/tr/KULLANIM.md) | bulgu okuma, bütün sayfalar, işlemler |
| [Kurulum ve kaldırma](docs/tr/KURULUM.md) | kaynaktan derleme de burada |
| [Dosya biçimleri](docs/tr/DOSYA-BICIMLERI.md) | `.ksdreport`, `.ksdrepair`, `.ksdresult` |
| [Sık sorulan sorular](docs/tr/SSS.md) | |
| [Donanım](docs/tr/DONANIM.md) | gerçek aygıtta ne sınandı, ne sınanmadı |
| [Bilinen kısıtlamalar](docs/tr/KISITLAMALAR.md) | |
| [Sürüm notları](CHANGELOG.tr.md) | |
| [Kullanılan teknolojiler ve üçüncü taraf lisansları](#kullanılan-teknolojiler-ve-üçüncü-taraf-lisansları) | bu sayfanın sonunda |
| [Mahremiyet](PRIVACY.tr.md) · [Güvenlik](SECURITY.tr.md) · [Katkı](CONTRIBUTING.tr.md) | |

## İsteğe bağlı programlar

| Program | Eklediği |
|---|---|
| `udisks2` | disk sağlığı |
| `upower` | kablosuz aygıtların pili |
| `curl` | hız testi |
| `bpftrace` ve `pkexec` | programa göre UDP/QUIC trafiği; yönetici parolası ister, 10 saniyede biter |

## Yapay zekâ

Bu program, yapay zekâ kodlama yardımcılarından önemli ölçüde yararlanılarak
geliştirildi. Programın kendisi yapay zekâ modeli çalıştırmaz ve bir yapay zekâ
hizmetine bağlanması gerekmez: teşhis, bilgisayarınızda çalışan sabit kurallardan
oluşur. AI Repair Bridge isteğe bağlıdır; hazırladığı metin dosyasını bir
yardımcıya verip vermeyeceğinize siz karar verirsiniz, program kendiliğinden bir
şey göndermez.

## Sınırlar

- Çekirdek UDP/QUIC baytlarını süreç bazında saymaz. Yukarıdaki sayaç
  kullanılmazsa bu değerler tahmin ya da alt sınırdır ve öyle işaretlenir.
- Tek bir AMD bilgisayarda geliştirildi ve sınandı. NVIDIA ve Intel kartlar,
  dizüstü pilleri ve SATA diskler yalnızca taklit sistem dosyalarıyla sınandı
  ya da hiç sınanmadı. KDE, Sway, Hyprland ve X11 çökmeleri uydurma kayıtlarla
  denendi. [Donanım listesi](docs/tr/DONANIM.md) bunları ayrı gösterir.
- Başka kullanıcılara ait olanlar (süreçlerinin disk ve ekran kartı kullanımı,
  Cron görevleri) yönetici yetkisi olmadan okunamaz.
- Kendi ağ alanındaki kapsayıcılar görülmez.
- Flatpak ve Snap diğer süreçleri programdan gizler; bu yüzden sunulmaz.

## Destek

İsterseniz çalışmayı 1, 3, 5 ya da 10 USD ile destekleyebilirsiniz: menünün en
altındaki altın kalp, **Destek Ol**, tarayıcınızda
[PayPal sayfasını](https://www.paypal.com/ncp/payment/625ELFAHCRSPA) açar. Tutarı
orada siz yazarsınız. Destek gönüllüdür ve karşılığında bir şey verilmez: bütün
özellikler ücretsiz kalır; destek vermeyen için kilitli özellik, bekleme ya da
hatırlatma yoktur. Proje bir yardım kuruluşu değildir; ödemeler vergiden
düşülebilen bağış sayılmaz. Sayfa açılıyor, ama gerçek bir ödeme henüz sınanmadı;
orada bir sorun yaşarsanız lütfen bildirin.

![Destek sayfası: 1, 3, 5 ya da 10 USD ve ücretsiz kalanlar](img/support-tr.png)

## Lisans

Gökhan Arslan tarafından KITT markasıyla geliştirilmiştir. MIT, bkz. [LICENSE](LICENSE). Trystan Sarrade'nin
[rproc](https://github.com/Trystan-SA/rproc) projesinden, `9d53a25b` commit'inden
çatallandı; onun geçmişi bu deponun parçasıdır. Bkz. [NOTICE.md](NOTICE.md).

## Kullanılan teknolojiler ve üçüncü taraf lisansları

KITT System Doctor Rust ile yazılmıştır. Penceresi Slint 1.16.1 ile yapılmıştır;
[Slint Royalty-free License 2.0](https://github.com/slint-ui/slint/blob/v1.16.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md)
ile kullanılır. Bütün bileşenler, lisansları ve telif bildirimleri:
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

<a href="https://slint.dev"><img src="img/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" width="212"></a>
