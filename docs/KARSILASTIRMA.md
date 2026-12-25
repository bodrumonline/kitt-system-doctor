# Karşılaştırma: Mission Center ve rproc

İnceleme tarihi: 24 Aralık 2026. Kapsam: kaynak kodu ve eksik özellikler. "rproc" sütunu çatallanan sürümü anlatır, bu ürünü değil. Karar: [MIMARI-KARAR.md](MIMARI-KARAR.md).

## 1. İncelenen sürümler

| | Mission Center | rproc |
|---|---|---|
| Yerel kaynak | `9858807` (20.12.2026) | `9d53a25` (11.06.2026) |
| Son resmî sürüm | v1.2.0 (26.07.2026) | v0.3.7 (11.06.2026) |
| Ölçüm motoru | Magpie `63b60a1`, ayrı depo (`gng`) | Uygulamanın içinde |

- Yerel Mission Center klonunda alt modüller boş. Ölçüm motoru bu yüzden klonda yok. Magpie'yi, klonun sabitlediği commit ile ayrıca aldım.
- Yerel rproc kaynağı ile v0.3.7 arasında yalnız sürüm numarası ve tema kodu farklı.

## 2. Mimari, kalite ve lisans

| Ölçüt | Mission Center | rproc |
|---|---|---|
| Dil ve arayüz | Rust, GTK4 ve libadwaita 1.9 | Rust, Slint 1.16.1, yazılımsal çizim |
| Süreç yapısı | Arayüz + `missioncenter-magpie` yardımcı süreci (NNG + protobuf) | Tek süreç, ayrı örnekleme iş parçacığı |
| Boyut (Rust) | Arayüz yaklaşık 28.000, Magpie yaklaşık 19.500 satır | Yaklaşık 11.600 satır (Slint dosyaları dahil) |
| Test işlevi | 33 (arayüz) + 81 (Magpie) | 143 |
| `unsafe` geçen satır | 20 + 147 | 6 |
| Lisans | GPL-3.0-or-later | MIT |
| Derleme | Meson, Blueprint, GTK 4 / GNOME 50 kitaplıkları, nvtop ve NNG (C) | `cargo build` |
| Arayüz dili | 46 çeviri dosyası, Türkçe dahil | Yalnız İngilizce, çeviri altyapısı yok |
| Erişilebilirlik | GTK ile gelir | Slint'in erişilebilirlik özelliği kapalı derleniyor |

**Modülerlik.** Mission Center'ın arayüz ile ölçümü ayırması iyi bir tasarım. Ancak yeni bir ölçüm eklemek protobuf şeması, Magpie ve arayüzde eşzamanlı değişiklik gerektiriyor. rproc'un ölçüm modülleri küçük ve bağımsız: `monitor/`, `daemon/` ve `settings.rs` dosyalarını değiştirmeden, arayüzsüz bir programda derleyip çalıştırabildim. Bu kopyada 65 birim testinin tamamı geçti.

**Türkçe.** Mission Center'ın `tr.po` dosyasında 620 kaydın 81'i boş, 36'sı "belirsiz" işaretli.

### Bakım durumu

| | Mission Center | Magpie | rproc |
|---|---|---|---|
| Toplam commit | 1.705 | 428 | 62 |
| Son 6 ay | 131 | 41 | **0** |
| Katkıcı kaydı | 261 | 22 | 5 |
| Proje başlangıcı | Mart 2023 | – | Mayıs 2026 |

rproc fiilen tek kişilik bir proje ve altı aydan uzun süredir değişmedi. Üzerine kurulacaksa "takip edilen upstream" değil, bakımını üstlendiğimiz bir başlangıç kodu sayılmalı.

## 3. Ölçüm mekanizmaları

| Alan | Mission Center (Magpie) | rproc |
|---|---|---|
| CPU | `/proc`; toplam, çekirdek bazında, çekirdek modu payı, güç | `sysinfo`; toplam ve çekirdek bazında |
| Süreç RAM | PSS (paylaşılan bellek bölüştürülür) | RSS (paylaşılan bellek tekrar sayılır) |
| Disk | Meşguliyet, yanıt süresi, okuma/yazma hızı | Yalnız okuma/yazma hızı |
| Süreç diski | `/proc/PID/io`, geçen süreye bölünür | `/proc/PID/io`, **geçen süreye bölünmez** |
| Süreç ağı | Harici `nethogs` çıktısını metin olarak ayrıştırır | Yok |
| AMD GPU | nvtop kodu: ad, güç, saat, süreç bazında GPU/VRAM | sysfs: kullanım, VRAM, sıcaklık |
| NVIDIA | nvtop üzerinden | NVML; süreç bazında kullanım isteğe bağlı |
| Wi-Fi | NetworkManager: sinyal yüzdesi, frekans, azami hız | `/proc/net/wireless` |
| systemd | D-Bus ile sistem ve kullanıcı birimleri | `systemctl` çıktısını ayrıştırır |

### rproc'ta sınama bilgisayarında doğrulanan hatalar

1. **Süreç disk hızı yanlış.** `monitor/processes.rs` iki örnek arasındaki baytı "bayt/sn" diye sunuyor. Sabit 50 MiB/sn yazma 250 ms yenilemede 12–13, 2 sn'de 100 okundu. Yalnız 1 sn'de doğru.
2. **Ekran kartı adı yanlış.** Ad, etkin GPU'yu bildiren `glxinfo` çıktısından alınıyor. Ayrı ekran kartı, işlemcinin adıyla görünüyor.
3. **Ölçülmeyen değer `0` gösteriliyor.** AMD güç ve saat hızı kodda sabit `0`. Kart 160 W çekerken `0` okundu. Kart uykudayken gelen `EBUSY` hatası da `%0` oluyor.
4. **Wi-Fi sinyali hiç gelmiyor.** Bilgisayarın Wi-Fi 7 sürücüsü (`ath12k`) `/proc/net/wireless` dosyasına satır yazmıyor.
5. **Süreç taraması pahalı.** İsteğe bağlı süreç ilişkilendirmesi açıkken CPU bir çekirdeğin %22,5'ine çıkıyor.

### Mission Center'da sınama bilgisayarında görülen sınırlar

1. **Süreç ağı varsayılan kurulumda çalışmıyor.** Magpie yetki/araç hatası döndürdü. `nethogs` kurulmalı ve root ile `cap_net_admin, cap_net_raw, cap_dac_read_search, cap_sys_ptrace` yetkileri verilmeli.
2. **Ekran kartını uyanık tutuyor.** Ayrı kart uykudayken 12 saniyelik çalışmada kart 11,9 saniye açık kaldı.
3. **Wi-Fi hızı gerçek bağlantı hızı değil.** Erişim noktasının azami değeri olan 1.170 Mbit/sn bildirildi. Aynı sıradaki gerçek bağlantı 72–96 Mbit/sn idi.
4. **RAM hedefin üç katından fazla:** 338 MB.

## 4. İstenen yetenekler

Durum: **Hazır** = kullanılabilir · **Kısmi** = eksik ya da kusurlu · **Yok** = koddan doğrulandı.
"Yetkisiz" sütunu, verinin sınama bilgisayarında root olmadan okunup okunamadığını gösterir; aksi belirtilmedikçe denendi.

| Yetenek | Mission Center | rproc | Veri kaynağı | Yetkisiz |
|---|---|---|---|---|
| PSI darboğaz ölçümleri | Yok | Yok | `/proc/pressure`, cgroup `*.pressure` | Evet |
| Süreç bazında ağ | Kısmi | Yok | `sock_diag` / TCP_INFO; tam kapsam için eBPF | TCP evet, eBPF hayır |
| Gecikme ve bufferbloat | Yok | Yok | ping + soket RTT değeri | Evet |
| Wi-Fi sinyal | Hazır | Kısmi (sınamada boş) | nl80211 | Evet |
| Wi-Fi güç tasarrufu | Yok | Yok | nl80211 | Okuma evet, değiştirme hayır |
| CPU çekirdek kullanımı | Hazır | Hazır | `/proc/stat` | Evet |
| CPU darboğaz teşhisi | Yok | Yok | PSI + çekirdek kullanımı | Evet |
| GPU ve VRAM ölçümü | Hazır | Kısmi | sysfs + DRM fdinfo; NVIDIA için NVML | Kendi süreçleri için evet |
| GPU darboğaz teşhisi | Yok | Yok | Yukarıdakiler + kural | Evet |
| Bellek baskısı ve OOM | Yok | Yok | PSI, `memory.events`, çekirdek günlüğü | Evet (`adm` grubu) |
| Disk gecikmesi | Hazır | Yok | `/sys/block/*/stat` | Evet |
| NVMe sıcaklığı | Hazır | Hazır | hwmon | Evet |
| NVMe sağlığı | Hazır | Yok | UDisks2 D-Bus | Evet (`smartctl` ve `nvme` ise root ister) |
| USB ve kontrolcü hataları | Yok | Yok | Çekirdek günlüğü | Evet (`adm` grubu) |
| Donanım sensörleri | Hazır (fan, CPU, RAM, disk) | Kısmi (CPU, disk, GPU) | hwmon | Evet |
| Çekirdek ve sürücü hataları | Yok | Yok | systemd günlüğü | Evet (`adm` grubu) |
| systemd timer | Yok | Yok | systemd D-Bus | Evet |
| cron | Yok | Yok | crontab dosyaları | Kendi crontab'ı evet |
| Otomatik başlatma | Kısmi (yalnız hizmet) | Hazır (XDG + systemd) | XDG autostart, systemd | Evet |
| Üst/alt süreç | Hazır | Hazır | `/proc/PID/stat` | Evet |
| Süreç–hizmet ilişkisi | Kısmi (yalnız ana PID) | Kısmi (cgroup'tan yalnız uygulama adı) | `/proc/PID/cgroup` | Evet |
| Soket–hizmet ilişkisi | Yok | Yok | `sock_diag` cgroup kimliği | Evet, root hizmetleri dahil |
| Türkçe teşhis açıklaması | Yok | Yok | Kural motoru | – |
| Süreç yönetimi | Hazır | Hazır | sinyaller | Kendi süreçleri evet |
| Hizmet yönetimi | Hazır (günlük dahil) | Hazır | systemd | Kullanıcı birimleri evet |
| Sınırlı olay geçmişi | Yok | Kısmi (60 örnek, varsayılan kapalı) | Yerel halka tampon | Evet |

Hizmet ve süreç yönetimi yalnız koddan incelendi; gerçek hizmetlerde başlatma/durdurma denenmedi.

**Özet:** Teşhis tarafı iki projede de yok. Ham ölçümde Mission Center belirgin biçimde daha zengin ve doğru. Ürünü farklılaştıran bütün parçaları her iki durumda da biz yazacağız.

## 5. Değerlendirilen diğer bileşenler

Lisanslar 24.12.2026'da crates.io kayıtlarından okundu.

| Bileşen | Lisans | Kullanım |
|---|---|---|
| `zbus` | MIT | systemd ve UDisks2 erişimi |
| `netlink-packet-sock-diag` | MIT | Soket, RTT ve cgroup bilgisi |
| `procfs` | MIT / Apache-2.0 | `/proc` okuma |
| `nvml-wrapper` | MIT / Apache-2.0 | NVIDIA |
| `libamdgpu_top` | MIT | Ek AMD ayrıntısı; ilk sürümde gerekmez |
| `aya` | MIT / Apache-2.0 | İsteğe bağlı eBPF |
| Resources 1.10.2 (kurulu sürüm) | – | Yalnız performans kıyası; 123 MB PSS |
