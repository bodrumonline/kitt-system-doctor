# Linux dağıtım raporu

## Programın sistemden istedikleri

| Gereksinim | Neden | Yoksa |
|---|---|---|
| x86-64, glibc 2.34+ | Rust standart kitaplığı | Çalışmaz |
| `libfontconfig` | Yazı tipi seçimi | Çalışmaz |
| Wayland ya da X11 kitaplıkları, `libxkbcommon`, klavye verisi | Pencere | Pencere açılmaz; `ksd-cli` çalışır |
| `/proc`, `/sys` (sistemin kendisi, kopyası değil) | Bütün ölçümler | Ölçüm eksik kalır, öyle yazılır |
| systemd (`systemctl`, `busctl`, `journalctl`) | Hizmetler, görevler, günlük | O sayfalar boş kalır, nedeni yazılır |
| UDisks2 | Disk sağlığı | "okunamadı" |
| UPower | Kablosuz aygıt pili | "bildirilmiyor" |
| `bpftrace` + `pkexec` | Süreç bazında UDP/QUIC | Düğme eksik programı söyler |
| `curl` | Hız testi (yalnızca istenince) | Hız testi yapılamaz |

Kurulumdan sonra çalışan hizmet, zamanlayıcı, kernel modülü, `setuid` dosya ya da polkit kuralı **yoktur**.

## Dağıtımlar

glibc sürümleri dağıtımların bilinen değerleridir; yayından önce her biri gerçek kurulumda denenmelidir.

| Dağıtım | glibc | Paket | Durum |
|---|---|---|---|
| Ubuntu 26.04 | 2.43 | DEB | **Gerçek:** temiz bir sanal makinede `apt` ile kuruldu, GNOME menüsünden açıldı, 15 sayfası gezildi, kaldırıldı |
| Kali 2026.4 (Debian testing tabanlı) | 2.43 | DEB | **Gerçek:** aynı sınama, XFCE ve X11 ile; 0.9.0-beta.1 ayrıca gerçek bir bilgisayarda, kalıcı USB bellekten (7.2.15 çekirdeği) kuruldu, güncellendi, kaldırıldı |
| Ubuntu 24.04 | 2.39 | DEB | **Kısmen gerçek:** pencere ve komut satırı 24.04'ün kendi kitaplıklarıyla çalıştırıldı (çekirdek 26.04'ünki) |
| Linux Mint 22, Pop!_OS 24.04 | 2.39 | DEB | 24.04 tabanı; masaüstleri (Cinnamon, COSMIC) **denenmedi** |
| Ubuntu 22.04, Pop!_OS 22.04 | 2.35 | DEB | Simge denetimi geçti, **çalıştırılmadı** |
| Debian 12 / 13 | 2.36 / 2.41 | DEB | Simge denetimi geçti, **çalıştırılmadı** |
| Fedora | 2.41+ | RPM | Aynı ikili dosya uygun; paket **hazırlanmadı** |
| openSUSE Tumbleweed / Leap 16 | 2.40+ | RPM | Aynı; bağımlılık adları Fedora'dan farklı |
| Arch Linux | güncel | PKGBUILD | Kaynaktan derlemek doğal yol; **hazırlanmadı** |

Dağıtıma özgü farklar:

- Debian'da `pkexec`, sürüme göre `pkexec` ya da `policykit-1` paketindedir; ikisi de tanımlı.
- Fedora ve openSUSE'de SELinux masaüstü programlarını sınırlamaz; yönetici sayacı (`bpftrace`) etkilenebilir. Denenmedi.
- systemd kullanmayan dağıtımlar (Devuan, Artix, Void) kapsam dışı: ölçümler sürer, hizmet sayfaları boş kalır.
- ARM64 için derleme denenmedi.

## Paket biçimleri

| Biçim | Tam ölçüm | Artısı | Eksisi | Karar |
|---|---|---|---|---|
| **DEB** | Evet | Ubuntu, Debian, Mint, Pop!_OS; bağımlılıklar kendiliğinden | Güncelleme için depo gerekir | **Hazır** |
| **RPM** | Evet | Fedora, openSUSE | İki farklı bağımlılık listesi; bu bilgisayarda `rpmbuild` yok | Sıradaki |
| **Arch paketi** | Evet | AUR'da tek dosya | Bakım kullanıcı topluluğunda beklenir | Sıradaki, küçük iş |
| **Bağımsız arşiv** (`tar.gz`) | Evet | Her yerde, kurulumsuz; aynı ikili dosya | Menü kaydı ve bağımlılık denetimi yok | Kolay; yayında DEB'in yanında önerilir |
| **AppImage** | Evet, sınırsız çalışır | Tek dosya | Bazı sistemler FUSE ister; Wayland kitaplıklarını içine koymak hataya açık | Uygun, öncelikli değil |
| **Flatpak** | **Hayır** | Yazılım merkezleri | Aşağıda | **Önerilmez** |
| **Snap** (strict) | **Hayır** | Ubuntu mağazası | Aynı yalıtım; `classic` elle onay ister | Önerilmez |

### Flatpak neden uygun değil

Flatpak programı ayrı bir süreç alanında çalıştırır. Sınamada aynı türde bir alan (`bwrap --unshare-pid`) kuruldu ve şunlar görüldü:

- `/proc` yalnızca programın kendi süreçlerini gösterdi: sistemdeki 600'den fazla süreç yerine 2. Süreçler, bellek sorumlusu, süreç başına disk, ağ ve GPU kullanımı kaybolur. Bunu açan bir Flatpak izni yoktur.
- Süreçler görülmediği için teşhis, açık uygulamaları "kapanmış ama kaynak tüketiyor" sanıyordu. **Düzeltildi:** artık "korumalı alanın dışındaki süreçler: okuma izni yok" yazılır ve sonuç çıkarılmaz.
- `systemctl`, `journalctl` ve `pkexec` alanın içinde bulunmaz. `flatpak-spawn --host` ile dışarıda komut çalıştırmak mümkündür, ama o izin yalıtımı tümüyle kaldırır; mağaza denetimi bunu haklı olarak sorgular.
- `/sys` okunabilir: işlemci, disk, sıcaklık ve kart ölçümleri çalışır.

Kalan kısım bir "görev yöneticisi" olurdu, "neden yavaş" sorusunu yanıtlayamazdı.

## İlk DEB paketi

```sh
packaging/deb/build.sh            # çıktı: target/deb/kitt-system-doctor_0.9.0-beta.1_amd64.deb
sudo apt install ./target/deb/kitt-system-doctor_0.9.0-beta.1_amd64.deb
sudo apt remove kitt-system-doctor
```

9,1 MB; kurulu 34 MB. Betik ağ kullanmaz. Paket imzasızdır.

Betiğin kendi denetimleri (geçmezse paket çıkmaz):

- Programların içinde derleyenin klasör adı yok (önceki derlemede 726 iz vardı).
- glibc 2.34'ten yeni zorunlu simge yok. Üç matematik işlevi yeni sistemde yeni sürüm numarası aldığı için eskisine bağlanır.
- Bu bağlamanın çalıştığı. İlk deneme sonsuz döngüye girip pencereyi donduruyordu; sınamada yakalandı.

Temiz sanal makinelerde görüldü: paket yedi dosya ve bir klasör ekler; hizmet, zamanlayıcı ya da `setuid` dosya eklemez; kaldırınca sistemde hiçbiri kalmaz. Kullanıcının ev dizinindeki ayarlar ve önbellek kalır.

Önceki sınamalar: `apt` benzetimi bağımlılıkları çözdü; ayrı bir köke kurulum, dosya doğrulama ve iz bırakmadan kaldırma geçti; menü kaydı geçerli; pencere iki kitaplık kümesiyle açıldı, ölçtü ve temiz kapandı.

Bilinen eksikler: kullanım sayfası (`man`), AppStream bilgisi (yazılım merkezinde görünmek için proje adresi gerekir), imza ve `lintian` denetimi (bu bilgisayarda yok). Bakımcı alanında yalnızca ad vardır; adres kesinleşince eklenecek. Kendi menü kısayolunu `packaging/kullanici/kur.sh` ile kurmuş kullanıcıda o kısayol paketinkinin önüne geçer.
