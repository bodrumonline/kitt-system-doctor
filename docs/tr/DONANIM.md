# Desteklenen donanımlar

[English](../en/HARDWARE.md) · [Belgeler](../README.md)

Üç kanıt düzeyi ayrı tutulur:

- **Gerçek:** sınama bilgisayarında, gerçek aygıtla sınandı.
- **Sentetik:** başka makinelerin `/sys` dosyaları taklit edilerek ya da kayıtlı metinlerle sınandı. Programın o dosyaları doğru okuduğunu gösterir. Gerçek sürücünün o dosyaları doğru yazdığını **göstermez**.
- **Doğrulanmadı:** kod var, hiçbir düzeyde uçtan uca sınanamadı.

Sınama bilgisayarı: AMD masaüstü işlemci, ayrı ve dahili AMD ekran kartı, iki NVMe disk, Wi-Fi, USB çevre birimleri. Pil, SATA disk, dönen disk, NVIDIA ve Intel kart yok. Ubuntu 26.04 ile, 0.9.0-beta.1 için ayrıca Kali Linux ile (X11'de XFCE, 7.2.15 çekirdeği) çalıştırıldı: ekran kartı, NVMe diskler, PCI ve USB aygıtları ve sıcaklıklar çekirdeğin bildirdikleriyle aynıydı.

## Ekran kartları

| Durum | Kaynak | Kanıt |
|---|---|---|
| AMD ayrı kart (`amdgpu`): yük, VRAM, sıcaklık, güç, fan, saat, bağlantı | `/sys`, hwmon | Gerçek |
| AMD dahili kart | aynı | Gerçek |
| İki kart bir arada | PCI listesi | Gerçek (AMD + AMD); sentetik (Intel + NVIDIA) |
| Uyuyan kartı uyandırmama | `runtime_status` önce okunur | Gerçek; sınama bilgisayarında ayrı kartın uykusu sistemce kapalı |
| Süreç başına GPU yükü ve belleği | `/proc/*/fdinfo` | Gerçek, yalnızca kullanıcının kendi süreçleri; başkalarınınki yönetici ister ve öyle yazılır |
| Intel dahili (`i915`): frekans, süreçlerden toplanan yük | `/sys`, fdinfo | Sentetik |
| Intel ayrı (`xe`): frekans, sıcaklık, enerji sayacından güç | aynı | Sentetik; süreç yükü **doğrulanmadı** |
| NVIDIA, kapalı sürücü | NVML | **Doğrulanmadı**. NVML yalnızca kart uyanıkken ve kullanılırken açılır |
| NVIDIA, `nouveau` | hwmon | Sentetik; yük bildirilmez, öyle yazılır |
| Sürücüsüz kart | PCI listesi | Sentetik; ad ve üretici görünür, uyarı çıkar, değer uydurulmaz |
| Harici kart (Thunderbolt/USB4) | PCI listesi 10 saniyede bir yeniden okunur | Çalışırken eklenen/çıkan kart sentetik; gerçek kutuyla **doğrulanmadı** |
| Sanal makine kartı, virtio | PCI listesi | Gerçek sanal makinede; "sanal kart" ve "yükünü bildirmiyor" yazılır |
| Diğer sanal kartlar (QXL, VMware…) | PCI listesi | Sentetik |

## Depolama

| Durum | Kanıt |
|---|---|
| NVMe: hız, gecikme, kuyruk, sıcaklık | Gerçek |
| NVMe sağlık (yazılan veri, aşınma, uyarılar) | Gerçek, UDisks2 üzerinden; yönetici istemez |
| SATA SSD ve dönen disk: tür, hız | Sentetik |
| SATA SMART | Kayıtlı yanıtla sınandı, gerçek diskle **doğrulanmadı** |
| Dönen diskin uykusunu bozmama | Sıcaklığı hiç sorulmaz, "uykuda olabilir" yazılır; gerçek diskle **doğrulanmadı** |
| USB bellek, boş kart okuyucu | Sentetik; çıkarma ve takma 13 saniye içinde görüldü |
| USB kutuların çoğunda SMART | Kutu sorunun geçmesine izin vermezse "okunamadı" yazılır |
| UDisks2 yoksa | Sağlık "okunamadı", diğer disk ölçümleri sürer (sentetik) |
| Ağ ve bulut diskleri | Bilerek dokunulmaz |

## Pil

| Durum | Kanıt |
|---|---|
| Dizüstü pili: doluluk, güç, sağlık, çevrim, kalan süre | Sentetik |
| İki pil birden | Sentetik; tek pil gibi toplanır |
| Eksik bilgi veren pil | Sentetik; her eksik alan "bildirilmiyor" yazılır |
| Kablosuz fare/klavye pili | Bilgisayar pili sayılmaz (sentetik). USB sayfasında UPower üzerinden gösterilir; sınama bilgisayarındaki kablosuz alıcı pil bildirmediği için **doğrulanmadı** |

## Sensörler ve sanal makineler

- İşlemci sıcaklığı: AMD (`k10temp`) gerçek; Intel (`coretemp`) **doğrulanmadı**, ad eşleşmesi birim testinde.
- Sıcaklık sınırına yaklaşma uyarısı: Ryzen 7 9800X3D üzerinde 92–94 °C ile gerçek; diğer modeller sentetik. Intel kısıtlama sayacı: sentetik.
- Sensör yoksa ilgili satır nedeniyle birlikte boş kalır; `0 °C` yazılmaz (sentetik).
- Sanal makine: pencerenin 18 sayfası QEMU/KVM üzerinde iki tam masaüstünde açıldı (Ubuntu 26.04 GNOME/Wayland, Kali 2026.4 XFCE/X11). VirtualBox ve VMware **denenmedi**.

## Günlükteki hatalar

Programın çekirdek günlüğünde ve çökme kayıtlarında tanıyabildikleri. Sentetik
durumlar sürücünün kaynak kodundan ya da iletilerin bilinen yazımından hazırlandı.
Böyle bir kaydın doğru okunduğunu gösterir; gerçek kartın onu öyle yazdığını
**göstermez**.

| Durum | Kanıt |
|---|---|
| AMD (`amdgpu`): zaman aşımı, motor reseti, tam reset, etkilenen program | Gerçek, ayrı ve dahili kartta |
| AMD: başarısız tam reset, iki kartın aynı anda yanıtsız kalması | Sentetik |
| Intel (`i915`, `xe`): yanıtsız kalma, reset, başarısız reset | Sentetik; gerçek kartla **doğrulanmadı** |
| NVIDIA, kapalı sürücü: Xid iletileri, kartın kaybolması | Sentetik; gerçek kartla **doğrulanmadı** |
| NVIDIA, `nouveau`: yanıtsız kalma, durdurulan program | Sentetik; gerçek kartla **doğrulanmadı** |
| İşlevlerini hatalı tanıtan USB klavye (HID) | Gerçek, tek klavye; diğer aygıtlar sentetik |
| Kurulurken yanıt vermeyen USB aygıtı | Gerçek, tek aygıt; diğer aygıtlar sentetik |
| Kendini eksik tanıtan NVMe disk | Gerçek, iki disk; diğer üreticiler sentetik |
| Birden çok kart: görüntüyü veren ve hata veren | Gerçek (AMD + AMD); Intel + NVIDIA sentetik |
| Oturumu kapatan masaüstü çökmesi | Gerçek, Wayland'de GNOME; KDE, sway ve Xorg sentetik |
| Oturum sürerken masaüstü çökmesi | Sentetik (KDE, Xfce, Cinnamon, Hyprland, Xwayland) |
| Kendini durduran program (`int3`, geçersiz komut) | Gerçek, Chrome; Electron sentetik |
| Apport'tan çöken programlar | Gerçek (Ubuntu 26.04) |
| `systemd-coredump`tan çöken programlar | Sentetik; gerçek sistemle **doğrulanmadı** |

## Düzeltilen kusurlar

- Sürücüsüz ya da bilinmeyen kart boşta kalan kart gibi görünüyordu; artık ayrı bir durum.
- Yükü bildirilmeyen Intel kart `%0` yerine "bildirilmiyor".
- Pilin bildirmediği güç, çevrim ve sağlık sıfır yerine "bildirilmiyor".
- Kart, disk ve USB değişiklikleri pencere açıkken algılanıyor.
- Kurulum diski ve CD hep dolu olduğu için "disk dolmak üzere" uyarısı veriyordu; artık disk sayılmıyor.
- Sanal diske "dönen plakalı" deniyordu; artık türü "bildirilmiyor".
- Yalnızca IPv6 kullanan makineye "internete çıkış yolu yok" denmiyor.

## Yayından önce gereken gerçek sınamalar

1. NVIDIA kapalı sürücülü bir makine (yük, VRAM, uyku).
2. Hibrit ekran kartlı bir dizüstü (pil, uykuya geçen kart, kapağı kapatıp açma).
3. SATA SSD ve dönen disk (SMART, uyku).
4. Intel Arc ya da yeni Intel dahili kart.
5. VirtualBox ya da VMware içinde bir masaüstü.
6. Intel ya da NVIDIA kartın gerçekten yanıtsız kaldığı bir günlük ve `systemd-coredump` kullanan bir sistem.
