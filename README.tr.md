# KITT System Doctor

[English](README.md)

Bu bilgisayar neden yavaş? KITT System Doctor bir Linux bilgisayarı ölçer ve
nedeni, sorumlu programı, kanıtı ve ne kadar kesin olduğunu söyler. Ölçemediğini
de söyler; hiçbir zaman sıfır diye göstermez.

**Sonsuza dek ücretsizdir:** bütün özellikler açık, reklam, abonelik, hesap ve
telemetri yok. Bkz. [yayın politikası](docs/YAYIN-POLITIKASI.md).

> Henüz yayımlanmadı. 0.1.0 bir sınama sürümüdür.

## Ne yapar

- **Akıllı teşhis.** İşlemci, bellek, disk, ekran kartı, Wi-Fi, DNS, modem,
  internet hattı ve uzak sunucu darboğazlarını adıyla söyler; şu an olanı,
  sistem günlüğündeki geçmiş olaydan ayırır.
- **Ağ merkezi.** Program, hizmet ve protokole göre trafik, uzak adresler,
  gecikme, kayıp, rota, Wi-Fi, VPN ve istenince hız testi.
- **Donanım sayfaları.** İşlemci, bellek, her ekran kartı, sağlığıyla her disk,
  sensörler, fanlar, piller, USB ve çevre birimleri.
- **Yazılım sayfaları.** Süreçler, hizmetler, başlangıç uygulamaları, otomatik
  görevler ve sistem hataları.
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

Henüz indirme yok. Paketi kendiniz derleyin:

```sh
packaging/deb/build.sh
sudo apt install ./target/deb/kitt-system-doctor_0.1.0_amd64.deb
```

glibc 2.34 ya da yenisi gerekir (Debian 12, Ubuntu 22.04). Kaldırmak için:
`sudo apt remove kitt-system-doctor`. Diğer dağıtımlar:
[dağıtım raporu](docs/DAGITIM-RAPORU.md).

## Kaynaktan derleme

2024 sürümünü destekleyen bir Rust ve Debian adlarıyla `libfontconfig1-dev`,
`libxkbcommon-dev`, `libx11-dev`, `libxcb1-dev`, `libwayland-dev` gerekir.

```sh
cargo build --release --locked
target/release/ksd              # pencere
target/release/ksd-cli teshis   # teşhis, yaklaşık 11 saniye
target/release/ksd-cli ozet     # sistem özeti
target/release/ksd-cli ag 3     # hizmet, süreç ve bağlantıya göre TCP
target/release/ksd-cli gecikme  # modeme gidiş-dönüş süresi
```

`packaging/kullanici/kur.sh` bu klasördeki derlemeyi yalnızca sizin uygulamalar
menünüze ekler, `kur.sh kaldir` çıkarır.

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
  dizüstü pilleri, SATA diskler ve sanal makineler yalnızca taklit sistem
  dosyalarıyla sınandı. [Uyumluluk listesi](docs/DONANIM-UYUMLULUGU.md) gerçek
  ve taklit sınamayı ayrı gösterir.
- Başka kullanıcılara ait olanlar (süreçlerinin disk ve ekran kartı kullanımı,
  Cron görevleri) yönetici yetkisi olmadan okunamaz.
- Kendi ağ alanındaki kapsayıcılar görülmez.
- Flatpak ve Snap diğer süreçleri programdan gizler; bu yüzden sunulmaz.

## Bağış

İsteyen 1 USD ya da daha fazla bağış yapabilir. Yapmayan için kilitli özellik,
bekleme ya da hatırlatma yoktur. Henüz bağış bağlantısı yok.

## Lisans

MIT, bkz. [LICENSE](LICENSE). Trystan Sarrade'nin
[rproc](https://github.com/Trystan-SA/rproc) projesinden, `9d53a25b` commit'inden
çatallandı; onun geçmişi bu deponun parçasıdır. Bkz. [NOTICE.md](NOTICE.md). Pencere
[Slint](https://slint.dev)'i Royalty-free License 2.0 ile kullanır. Bütün
bileşenler ve bildirimleri: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
