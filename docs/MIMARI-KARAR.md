# Mimari karar

Tarih: 24 Aralık 2026. Durum: **kabul edildi ve uygulandı.** Gerekçe karar günündeki ölçümlere dayanır.

## Karar

**rproc'u temel alıyoruz.** Arayüz kabuğunu ve başlangıç kodunu ondan alacağız. Ölçüm katmanını düzeltip ayıracak, teşhis motorunu sıfırdan yazacağız. Mission Center'ın ölçüm motoru Magpie'yi kod kaynağı olarak değil, sonuçlarımızı karşılaştıracağımız referans olarak kullanacağız.

rproc'un ölçümleri daha iyi olduğu için seçilmiyor; Magpie bu konuda açıkça önde. Belirleyici olan şu: rproc'un eksikleri onarılabilir, Mission Center'ın engelleri ise temelinden geliyor.

## Gerekçe

| Ölçüt | rproc | Mission Center | Üstün |
|---|---|---|---|
| Performans | 19 MB PSS, tek çekirdeğin %0,57'si (pencere arkadayken) | 338 MB PSS, %5,6 | rproc |
| Ölçüm doğruluğu | Beş doğrulanmış hata | Doğru ve ayrıntılı | Mission Center |
| Geliştirme kolaylığı | `cargo` ile derlenir, küçük kod | Üç katman, C bağımlılıkları | rproc |
| Lisans esnekliği | MIT | GPL-3.0; türev ürün de GPL olur | rproc |
| Sürdürülebilirlik | Tek kişi, 6 aydır durgun | Etkin topluluk | Mission Center |
| AMD | Temel | Süreç bazında dahil | Mission Center |
| NVIDIA | NVML hazır, denenmedi | nvtop hazır, denenmedi | Belirsiz |
| Dağıtım | Tek ikili dosya (16 MB) | 40 MB AppImage | rproc |

1. **RAM hedefi eleyici.** Mission Center hiçbir ekleme yapılmadan sınırın 3,4 katında. Yalnız arayüz süreci 235 MB. Bu, birkaç düzeltmeyle 100 MB altına inecek bir fark değil.
2. **Lisans geri alınamaz bir seçim.** GPL kodundan türeyen ürün GPL olarak dağıtılmak zorunda. MIT temelinde bu karar bize kalıyor.
3. **Asıl ürün iki tarafta da yok.** PSI, gecikme, Wi-Fi güç tasarrufu, olay günlüğü ve kural motoru her durumda yeni yazılacak.
4. **rproc'un hataları sınırlı.** Beşi de ölçüm katmanında ve nedenleri biliniyor.

## Reddedilen seçenekler

- **Mission Center'ı çatallamak:** en zengin ölçüm, ama RAM hedefi ve GPL nedeniyle uygun değil. RAM hedefinden vazgeçilir ve GPL kabul edilirse karar yeniden değerlendirilmeli.
- **Magpie'yi ayrı süreç olarak kullanmak:** tek başına 103 MB. Ekran kartını da uyandırıyor.
- **Her şeyi sıfırdan yazmak:** çalışan arayüz, grafikler, simgeler ve otomatik başlatma yönetimi boşa giderdi.

## Hedef mimari

```
ksd-arayuz (Slint)      ksd-cli
        \                 /
         ksd-teshis  — kurallar, kanıt, güven düzeyi, TR/EN açıklama
              |
         ksd-olcum   — toplayıcılar (arayüzden bağımsız)
              |
         ksd-eylem   — onaylı işlemler (süreç, hizmet, ayar)
              :
         ksd-yetkili — isteğe bağlı, yalnız gerektiğinde açılan yardımcı
```

### Bağlayıcı kurallar

1. **Ölçülemeyen değer sıfır olamaz.** Her ölçüm ya `Değer(kaynak, zaman)` ya da `Ölçülemedi(neden)` taşır. Tür sistemi bunu zorunlu kılar.
2. **Hızlar gerçek geçen süreye bölünür.** Yenileme aralığı varsayılmaz.
3. **Uyuyan GPU uyandırılmaz.**
4. **Süreç kimliği PID + başlangıç zamanıdır.** Sinyaller `pidfd` ile gönderilir; böylece yeniden kullanılan PID yanlışlıkla durdurulmaz. rproc bugün yalnız PID ile `kill` çağırıyor.
5. **Teşhis kanıtsız sonuç üretmez.** Her sonuç sayı, kaynak, güven düzeyi ve karşı kanıt içerir. Neden kesin değilse "muhtemel" yazılır.
6. **Her eylem onay ister** ve ne yapacağını önceden gösterir.
7. **Kapanışta süreç kalmaz.** rproc'un ayrık arka plan süreci (`--daemon`) kaldırılır. Geçmiş, uygulama açıkken sınırlı bir tamponda tutulur.
8. **Dış ağa istek yapılmaz.** rproc'un Google arama eylemi kaldırılır. Gecikme hedefi varsayılan ağ geçididir; dış hedefi kullanıcı seçer.

### Veri kaynakları

| Alan | Yöntem | Yetki |
|---|---|---|
| Süreç, CPU, bellek, disk | `/proc`, `/sys/block` | Yok |
| Darboğaz | PSI, sistem ve cgroup düzeyi | Yok |
| Ağ, RTT, hizmet | netlink `sock_diag` + cgroup kimliği | Yok |
| Wi-Fi | nl80211 | Okuma için yok |
| systemd, timer | D-Bus | Okuma için yok |
| NVMe sağlığı | UDisks2 D-Bus | Yok |
| Çekirdek hataları | systemd günlüğü | `adm` grubu |
| AMD | sysfs + DRM fdinfo | Yok |
| NVIDIA | NVML, çalışma anında yüklenir | Yok |
| UDP dahil tam ağ sayımı | eBPF, isteğe bağlı | Root |

### Ağ teşhisinin dayanacağı ölçümler

`ksd-olcum` bu kanıtları toplar, kurallar `ksd-teshis` içindedir.

| Soru | Kanıt | Sınırı |
|---|---|---|
| Hattı kim dolduruyor? | Süreç ve hizmet bazında TCP indirme/yükleme, arayüz toplamı | UDP/QUIC yalnız "paylaştırılamayan" olarak görünür |
| Bufferbloat var mı? | Bağlantının RTT'si ile en düşük RTT farkı, ağ geçidine isteğe bağlı ping, hattın doluluğu | Tek başına RTT artışı kanıt sayılmaz |
| Wi-Fi mi yavaşlatıyor? | Sinyal, kanal genişliği, bağlantı hızı, güç tasarrufu | Komşu ağ yoğunluğu ölçülmüyor |
| Uzak sunucu mu sınırlıyor? (yükleme) | Karşı pencere payı, gönderim tamponu payı, yeniden gönderim | Doğrudan kanıt |
| Uzak sunucu mu sınırlıyor? (indirme) | Hat boş, RTT düşük, buna rağmen hız sabit | Gönderenin durumu görülmez; sonuç en fazla "muhtemel" |

Ağ yalnız ekrandayken saniyede bir, aksi hâlde 10 sn'de bir örneklenir: bir okuma çekirdekte yaklaşık 7 ms tutuyor. Hız her zaman gerçek geçen süreye bölündüğü için seyrek örnekleme doğruluğu bozmaz.

Hattı bir yedeklemenin doldurduğu vakada temel teşhis root yetkisi gerektirmiyor; sentetik testte doğrulandı.

### Performans bütçesi

| Durum | RAM (PSS) | CPU (tek çekirdek) |
|---|---|---|
| Boşta, özet ekranı | ≤ 50 MB | ≤ %0,5 |
| Süreç ekranı, 1 sn | ≤ 70 MB | ≤ %3 |
| Üst sınır | 100 MB | – |

Bunlar ölçülmüş sonuç değil, hedeftir. Pahalı taramalar yalnız ilgili ekran açıkken veya PSI ya da gecikme eşiği aşıldığında çalışır.

## Lisans yükümlülükleri

- rproc'un MIT metni ve telif bildirimi üründe korunur.
- Slint üç seçenek sunar: GPL-3.0, ücretsiz (Royalty-free) ve ticari. Ücretsiz lisans kapalı kaynak masaüstü ürüne izin verir. Koşulu, "Hakkında" ekranında `AboutSlint` bileşenini ya da indirme sayfasında Slint rozetini göstermektir.
- Bu metni Slint'in güncel sürümünden okudum. Kullanılan 1.16.1 sürümünün metni de denetlendi: [LISANSLAR.md](LISANSLAR.md).
- Magpie ve Mission Center kodu kopyalanmaz. Türkçe çeviri dosyası da GPL kapsamındadır; metinler özgün yazılır.

## Riskler

| Risk | Önlem |
|---|---|
| rproc upstream'i durgun | Bir kez çatallanır, bakım bize geçer |
| Slint'in lisans ya da API değişikliği | Teşhis ve ölçüm arayüzden bağımsız; arayüz değiştirilebilir |
| Türkçe altyapısı yok | Metinler baştan çeviri anahtarlarıyla yazılır |
| Erişilebilirlik kapalı | RAM etkisi ölçülerek açılması değerlendirilir |
| Yanlış teşhis | Her kural için olumlu ve olumsuz sentetik test |
| NVIDIA denenmedi | "Deneysel" etiketi, kart gelince kabul testi |
| Süreç taraması pahalı | Seçici tarama ve CPU bütçesi testi |
