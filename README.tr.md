# KITT System Doctor

[English](README.md)

Bu bilgisayar neden yavaş? KITT System Doctor bir Linux bilgisayarı ölçer ve
nedeni, sorumlu programı, kanıtı ve ne kadar kesin olduğunu söyler. Ölçemediğini
de söyler; hiçbir zaman sıfır diye göstermez.

**Sonsuza dek ücretsizdir:** bütün özellikler açık, reklam, abonelik, hesap ve
telemetri yok. Bkz. [yayın politikası](docs/YAYIN-POLITIKASI.md).

![Bir yedekleme yükleme hattını dolduruyor: açılış sayfası hizmeti, zamanlayıcısını, ölçülen gecikmeyi ve çözümü söylüyor](img/overview-tr.png)

> **Herkese açık ilk beta, sürüm 0.6.0-beta.1.** Bir AMD bilgisayarda ve iki sanal
> makinede geliştirildi ve sınandı. Lütfen [bilinen kısıtlamaları](docs/tr/KISITLAMALAR.md)
> okuyun.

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
  nedenleri, önerileri ve hâlâ sürüp sürmediği.
- **Komut satırı.** `ksd-cli` aynı ölçümleri ve teşhisi yazar.

Türkçe ve İngilizce.

## Ne yapmaz

- Arkada hizmet bırakmaz; pencere kapanınca hiçbir şey çalışmaz.
- Hiçbir yere veri göndermez. Gecikme, rota ve hız testi yalnızca siz
  başlatınca çalışır.
- Kendiliğinden hiçbir şeyi değiştirmez. Her işlem önce etkilerini ve tam
  komutu gösterir, onayınızı bekler.
- Pencere hiçbir zaman yönetici olarak çalışmaz.

## Debian, Ubuntu, Linux Mint, Pop!_OS üzerine kurulum

[Paketi](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.6.0-beta.1/kitt-system-doctor_0.6.0-beta.1_amd64.deb)
ve [SHA-256 özetini](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.6.0-beta.1/kitt-system-doctor_0.6.0-beta.1_amd64.deb.sha256)
aynı klasöre indirin, sonra:

```sh
sha256sum -c kitt-system-doctor_0.6.0-beta.1_amd64.deb.sha256
sudo apt install ./kitt-system-doctor_0.6.0-beta.1_amd64.deb
```

Kaldırmak için: `sudo apt remove kitt-system-doctor`. Ubuntu 26.04 ve Kali
2026.4 üzerinde kurulup kullanıldı; çalışması beklenen diğer sistemler ve
sorunların çözümü: [Kurulum ve kaldırma](docs/tr/KURULUM.md).

## Görüntüler

Sanal makinede çekildi. Durumlar hazırlandı, ölçümler gerçektir.

| | |
|---|---|
| ![Kanıt, kesinlik ve bilinmeyenler](img/diagnosis-tr.png) | ![Olaylara gruplanmış günlük hataları (İngilizce)](img/errors-en.png) |

## Komut satırı

```sh
ksd-cli teshis    # neden yavaş, yaklaşık 12 saniye
ksd-cli ozet      # sistemin durumu
ksd-cli ag 3      # hizmet, süreç ve bağlantıya göre TCP
ksd-cli gecikme   # modemin yanıt süresi
```

## Belgeler

| | |
|---|---|
| [Kullanım kılavuzu](docs/tr/KULLANIM.md) | bulgu okuma, bütün sayfalar, işlemler |
| [Kurulum ve kaldırma](docs/tr/KURULUM.md) | kaynaktan derleme de burada |
| [Sık sorulan sorular](docs/tr/SSS.md) | |
| [Donanım](docs/tr/DONANIM.md) | gerçek aygıtta ne sınandı, ne sınanmadı |
| [Bilinen kısıtlamalar](docs/tr/KISITLAMALAR.md) | |
| [Sürüm notları](CHANGELOG.tr.md) | |
| [Mahremiyet](PRIVACY.tr.md) · [Güvenlik](SECURITY.tr.md) · [Katkı](CONTRIBUTING.tr.md) | |

## İsteğe bağlı programlar

| Program | Eklediği |
|---|---|
| `udisks2` | disk sağlığı |
| `upower` | kablosuz aygıtların pili |
| `curl` | hız testi |
| `bpftrace` ve `pkexec` | programa göre UDP/QUIC trafiği; yönetici parolası ister, 10 saniyede biter |

## Sınırlar

- Çekirdek UDP/QUIC baytlarını süreç bazında saymaz. Yukarıdaki sayaç
  kullanılmazsa bu değerler tahmin ya da alt sınırdır ve öyle işaretlenir.
- Tek bir AMD bilgisayarda geliştirildi ve sınandı. NVIDIA ve Intel kartlar,
  dizüstü pilleri ve SATA diskler yalnızca taklit sistem dosyalarıyla sınandı
  ya da hiç sınanmadı. [Donanım listesi](docs/tr/DONANIM.md) bunları ayrı gösterir.
- Başka kullanıcılara ait olanlar (süreçlerinin disk ve ekran kartı kullanımı,
  Cron görevleri) yönetici yetkisi olmadan okunamaz.
- Kendi ağ alanındaki kapsayıcılar görülmez.
- Flatpak ve Snap diğer süreçleri programdan gizler; bu yüzden sunulmaz.

## Bağış

İsteyen 1 USD ya da daha fazla bağış yapabilir. Yapmayan için kilitli özellik,
bekleme ya da hatırlatma yoktur. Henüz bağış bağlantısı yok.

## Lisans

Gökhan Arslan tarafından KITT markasıyla geliştirilmiştir. MIT, bkz. [LICENSE](LICENSE). Trystan Sarrade'nin
[rproc](https://github.com/Trystan-SA/rproc) projesinden, `9d53a25b` commit'inden
çatallandı; onun geçmişi bu deponun parçasıdır. Bkz. [NOTICE.md](NOTICE.md). Pencere
[Slint](https://slint.dev)'i Royalty-free License 2.0 ile kullanır. Bütün
bileşenler ve bildirimleri: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
