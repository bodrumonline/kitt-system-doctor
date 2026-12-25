# Donanım uyumluluğu

Üç kanıt düzeyi ayrı tutulur:

- **Gerçek:** bu bilgisayarda, gerçek aygıtla sınandı.
- **Sentetik:** başka makinelerin `/sys` dosyaları taklit edilerek ya da kayıtlı metinlerle sınandı. Programın o dosyaları doğru okuduğunu gösterir. Gerçek sürücünün o dosyaları doğru yazdığını **göstermez**.
- **Doğrulanmadı:** kod var, hiçbir düzeyde uçtan uca sınanamadı.

Sınama bilgisayarı: AMD masaüstü işlemci, ayrı ve dahili AMD ekran kartı, iki NVMe disk, Wi-Fi, USB çevre birimleri. Pil, SATA disk, dönen disk, NVIDIA ve Intel kart yok.

## Ekran kartları

| Durum | Kaynak | Kanıt |
|---|---|---|
| AMD ayrı kart (`amdgpu`): yük, VRAM, sıcaklık, güç, fan, saat, bağlantı | `/sys`, hwmon | Gerçek |
| AMD dahili kart | aynı | Gerçek |
| İki kart bir arada | PCI listesi | Gerçek (AMD + AMD); sentetik (Intel + NVIDIA) |
| Uyuyan kartı uyandırmama | `runtime_status` önce okunur | Gerçek; bu makinede ayrı kartın uykusu sistemce kapalı |
| Süreç başına GPU yükü ve belleği | `/proc/*/fdinfo` | Gerçek, yalnızca kullanıcının kendi süreçleri; başkalarınınki yönetici ister ve öyle yazılır |
| Intel dahili (`i915`): frekans, süreçlerden toplanan yük | `/sys`, fdinfo | Sentetik |
| Intel ayrı (`xe`): frekans, sıcaklık, enerji sayacından güç | aynı | Sentetik; süreç yükü **doğrulanmadı** |
| NVIDIA, kapalı sürücü | NVML | **Doğrulanmadı**. NVML yalnızca kart uyanıkken ve kullanılırken açılır |
| NVIDIA, `nouveau` | hwmon | Sentetik; yük bildirilmez, öyle yazılır |
| Sürücüsüz kart | PCI listesi | Sentetik; ad ve üretici görünür, uyarı çıkar, değer uydurulmaz |
| Harici kart (Thunderbolt/USB4) | PCI listesi 10 saniyede bir yeniden okunur | Çalışırken eklenen/çıkan kart sentetik; gerçek kutuyla **doğrulanmadı** |
| Sanal makine kartı (virtio, QXL, VMware…) | PCI listesi | Sentetik; "sanal kart" yazılır |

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
| Kablosuz fare/klavye pili | Bilgisayar pili sayılmaz (sentetik). USB sayfasında UPower üzerinden gösterilir; bu makinedeki kablosuz alıcı pil bildirmediği için **doğrulanmadı** |

## Sensörler ve sanal makineler

- İşlemci sıcaklığı: AMD (`k10temp`) gerçek; Intel (`coretemp`) **doğrulanmadı**, ad eşleşmesi birim testinde.
- Sensör yoksa ilgili satır nedeniyle birlikte boş kalır; `0 °C` yazılmaz (sentetik).
- Sanal makine: sanal disk, sanal kart ve sensörsüz durum sentetik sınandı. Tam bir masaüstü sanal makinesinde pencere **açılmadı**; `ksd-cli` gerçek bir QEMU makinesinde çalıştı (yalnızca UDP sayacı).

## Düzeltilen kusurlar

- Sürücüsüz ya da bilinmeyen kart boşta kalan kart gibi görünüyordu; artık ayrı bir durum.
- Yükü bildirilmeyen Intel kart `%0` yerine "bildirilmiyor".
- Pilin bildirmediği güç, çevrim ve sağlık sıfır yerine "bildirilmiyor".
- Kart, disk ve USB değişiklikleri pencere açıkken algılanıyor.
- Yalnızca IPv6 kullanan makineye "internete çıkış yolu yok" denmiyor.

## Yayından önce gereken gerçek sınamalar

1. NVIDIA kapalı sürücülü bir makine (yük, VRAM, uyku).
2. Hibrit ekran kartlı bir dizüstü (pil, uykuya geçen kart, kapağı kapatıp açma).
3. SATA SSD ve dönen disk (SMART, uyku).
4. Intel Arc ya da yeni Intel dahili kart.
5. Tam masaüstü sanal makine (GNOME Boxes/VirtualBox).
