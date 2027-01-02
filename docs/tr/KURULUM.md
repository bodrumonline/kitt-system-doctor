# Kurulum ve kaldırma

[English](../en/INSTALL.md) · [Belgeler](../README.md)

## Gerekenler

- 64 bit bilgisayar (x86-64), systemd kullanan Linux, glibc 2.34 ya da yenisi.
- Wayland ya da X11 masaüstü. Yoksa `ksd-cli` yine çalışır.
- Diskte yaklaşık 33 MB. Açık pencere sınama bilgisayarında 15–40 MB bellek
  kullandı.

| Sistem | Paket | Durum |
|---|---|---|
| Ubuntu 26.04 | DEB | temiz bir sanal makinede kuruldu, kullanıldı, kaldırıldı |
| Kali Linux (rolling, Debian testing tabanlı) | DEB | aynı, X11 masaüstüyle (XFCE); ayrıca USB bellekten açılan gerçek bir bilgisayarda |
| Ubuntu 24.04 | DEB | 24.04'ün kitaplıklarıyla açıldı, üzerine kurulmadı |
| Ubuntu 22.04, Debian 12 ve 13, Linux Mint 22, Pop!_OS | DEB | gereksinimlerine göre çalışmalı, **denenmedi** |
| Fedora, openSUSE, Arch | henüz yok | kaynaktan derleyin, **denenmedi** |

## Debian, Ubuntu ve akrabaları

Paketi ve `.sha256` dosyasını [sürüm sayfasından](https://github.com/bodrumonline/kitt-system-doctor/releases/tag/v0.9.0-beta.1)
aynı klasöre indirin. Paket imzasızdır.

```sh
sha256sum -c kitt-system-doctor_0.9.0-beta.1_amd64.deb.sha256
sudo apt install ./kitt-system-doctor_0.9.0-beta.1_amd64.deb
```

`./` önemlidir: `apt`'ye dosyayı kurmasını söyler. Sonra uygulamalar menüsünden
**KITT System Doctor**'u açın ya da `ksd` yazın.

Paket iki program (`ksd`, `ksd-cli`), bir menü kaydı, bir simge ve belgeler
ekler. Hizmet başlatmaz, zamanlayıcı ya da başlangıç kaydı eklemez, ayar
değiştirmez. İsteğe bağlı kara kutunun dosyası pakettedir, ama kapalıdır.

### İsteğe bağlı programlar

| Program | Eklediği |
|---|---|
| `udisks2` | disk sağlığı |
| `upower` | kablosuz aygıtların pili |
| `iproute2` | bağlantı ayrıntıları |
| `curl` | hız testi |
| `bpftrace` ve `pkexec` | programa göre UDP/QUIC trafiği |

Önerilen paketleri kapatmadıysanız `apt` ilk üçünü birlikte kurar.

## Güncelleme

Yeni paketi aynı yolla kurun; ayarlar kalır. Program kendiliğinden güncelleme
aramaz.

## Kaldırma

```sh
sudo apt remove kitt-system-doctor
```

Önce pencereyi kapatın. Kara kutuyu kullanıyorsanız ondan önce Çöküş Analizi
sayfasında durdurun ve kendiliğinden başlamasını kapatın ya da
`ksd-cli kara-kutu durdur` ve `ksd-cli kara-kutu otomatik-kapat` yazın.

Geriye ev dizininizdeki ayarlar ve küçük bir önbellek kalır; kullandıysanız kara
kutu kayıtları, kaydedilen yapılandırmalar ve geri alınabilecek değişikliklerin
listesi de. Onları da silmek için:

```sh
rm -r ~/.config/kitt-system-doctor ~/.cache/kitt-system-doctor ~/.local/state/kitt-system-doctor
```

Kaydettiğiniz raporlar koyduğunuz yerde kalır.

## Kaynaktan derleme

2024 sürümünü destekleyen Rust ve Debian adlarıyla `libfontconfig1-dev`,
`libxkbcommon-dev`, `libx11-dev`, `libxcb1-dev`, `libwayland-dev` gerekir.

```sh
cargo build --release --locked
target/release/ksd        # pencere
target/release/ksd-cli    # komut satırı
```

`packaging/kullanici/kur.sh` bu derlemeyi yalnızca sizin uygulamalar menünüze
ekler, `kur.sh kaldir` çıkarır. Sonradan paketi kurarsanız önce bu kaydı
kaldırın: paketinkinin önüne geçer. Paket kuruluyken `kur.sh` kayıt eklemez. Kaydı
sonradan kaldırdıysanız oturumu bir kez kapatıp açın: GNOME menüsü eski kaydı
oturum boyunca bellekte tutabilir.

Paketi kendiniz üretmek için: `packaging/deb/build.sh`. `dpkg-deb`, `cc` ve Noto
Sans (`fonts-noto-core`) ister, crate'ler indirildikten sonra
(`cargo fetch --locked`) ağsız çalışır, çıktıyı `target/deb/` içine yazar.

## Bir şey ters giderse

| Gördüğünüz | Nedeni ve çözümü |
|---|---|
| `apt` dosyayı bulamıyor | adın önüne `./` yazın |
| `GLIBC_2.34 not found` | sistem çok eski |
| `ksd` ekranla ilgili bir ileti verip kapanıyor | masaüstü olmadan, örneğin SSH ile başlatılmış; `ksd-cli` kullanın |
| Yazı ya da pencere çok küçük | Ayarlar, Arayüz ölçeği |
| Disk sağlığı "okunamadı" | `udisks2` kurun; USB kutuların çoğu bu soruyu iletmez |
