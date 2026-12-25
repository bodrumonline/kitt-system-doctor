# Yetkili UDP/QUIC sayacı: inceleme, test planı ve sonuç

## Neden yetki gerekiyor

Çekirdek TCP baytlarını her bağlantı için kendisi sayar ve sıradan kullanıcıya verir. UDP için böyle bir sayaç yoktur. QUIC de (HTTP/3, birçok tarayıcı trafiği) UDP üzerinden gider. Pencere bu yüzden UDP'yi yalnızca **tahmin** eder: hattın toplamı eksi TCP, paket sayacıyla sınanmış olarak. Hangi sürecin ne kadar UDP kullandığını yalnızca çekirdeğin içine konan bir sayaç söyleyebilir; bunu da yalnızca yönetici koyabilir.

## Bugünkü yapı

| Kural | Nasıl sağlanıyor |
|---|---|
| Ana uygulama root değil | Yönetici olarak yalnızca tek bir `bpftrace` komutu çalışır |
| Kullanıcı onayı | Pencere tam komutu gösterir, sonra masaüstünün kendi parola sorusu (`pkexec`) gelir. Parolayı uygulama görmez |
| Kalıcı yetki yok | Hizmet, `sudoers` kaydı, `setcap`, polkit kuralı ya da setuid dosya kurulmaz |
| Süre sınırı | Sayaç 10 saniyede kendiliğinden biter; isteyen program kapanırsa hemen biter |
| Yol güvenliği | `bpftrace` yalnızca `/usr/bin` ve `/usr/sbin` içinde aranır, `PATH` kullanılmaz |
| Okunan veri | Yalnızca süreç numarası ve bayt sayısı. Adres, içerik ve alan adı okunmaz |

## İncelemede bulunan ve düzeltilen hata

Önceki sayaç gönderimi doğru, **alımı yanlış** sayıyordu:

1. Çekirdek işlevleri 32 bitlik değer döndürür. Sayaç bunu 64 bit okuyordu. "Şu an veri yok" yanıtı (eksi bir sayı) böylece yaklaşık 4 GB'lık alım sayılıyordu. Tarayıcılar UDP'yi tam bu biçimde okur.
2. İşlevin dönüşünü izleyen sonda, aynı anda bekleyen çok sayıda iş parçacığı varken çağrı kaçırıyordu. Sınamada %13 ile %97 arasında eksik sayım görüldü.
3. Paketi yalnızca gözetleyen okuma (`MSG_PEEK`) ikinci kez sayılıyordu.

Yeni sayaç baytı, çekirdeğin paketi programa teslim ettiği yerde (`skb_consume_udp`) alır.

## Yapılan sınama (sanal makine, gerçek çekirdek)

Ağ kartı ve diski olmayan bir QEMU makinesi kullanıldı: 6.6 serisi hazır bir çekirdek, `bpftrace` 0.25 ve miktarı önceden bilinen UDP trafiği. Trafik yalnızca makinenin kendi içinde aktı.

| Trafik biçimi | Gönderim | Alım, eski | Alım, yeni |
|---|---|---|---|
| IPv4 | tam | tam (yük altında %13 eksik) | tam |
| IPv6 | tam | tam | tam |
| IPv6 yuvasından IPv4 | tam | tam | tam |
| Önce gözetleyen alıcı | tam | 2 kat | tam |
| 100 bekleyen iş parçacığı | tam | 25.000 kat fazla | tam |
| Boş yuvayı yoklayan alıcı | tam | 179.000 kat fazla | tam |
| Birleşik gönderim (GSO) | tam | %42 eksik | tam |

Ayrıca: `ksd-cli udp` uçtan uca 8,00 Mbit/sn'lik trafiği 8,00 olarak gösterdi; sayacı isteyen program kapanınca sayaç bitti; bittikten sonra çekirdekte sonda ve arkada `bpftrace` süreci kalmadı.

Sanal makine `pkexec` parola penceresini ve 7.0 serisi Ubuntu çekirdeğini göstermez; onlar aşağıda sınandı.

## Gerçek sistemde sınama (25 Aralık 2026)

Ubuntu, çekirdek 7.0.0-56, `/usr/bin/bpftrace`. Kullanıcı testi kendi terminalinden başlattı ve parolayı masaüstünün penceresine kendisi girdi. Test programı pencerenin kullandığı işlevi (`ksd_eylem::counter::count`, 10 saniye) çağırdı ve root değildi; root olarak yalnızca `bpftrace` çalıştı.

### İlk deneme: geçersiz

Sayaç çalıştı ve temiz kapandı, ama trafik üretilemedi; **doğruluk sınanmadı**. Neden: Ubuntu'da `kernel.apparmor_restrict_unprivileged_userns = 1`. Sıradan bir terminalden başlayan `unshare` AppArmor'ın `unprivileged_userns` profiline geçer, profil `sys_admin` yetkisini reddeder. Kusur sayaçta değil test düzeneğindeydi. Güvenlik ayarı değiştirilmedi; düzenek `unshare` gerektirmeyecek biçimde yeniden yazıldı.

### İkinci deneme: geçti

Trafik yalnızca `127.0.0.1` ve `::1` üzerinde aktı, kapıları çekirdek seçti. Her biçim farklı miktar üretti ki karışan süreç görülsün. Beklenen değer, süreçlerin kendi çağrılarından toplandı; QUIC süreçlerinde bunu ayrı bir ara kitaplık yaptı.

| Trafik | Gönderen: beklenen = sayılan | Alan: beklenen = sayılan |
|---|---|---|
| IPv4 | 658.450 | 658.450 |
| IPv6 | 718.200 | 718.200 |
| IPv6 yuvasından IPv4 | 779.250 | 779.250 |
| Önce gözetleyen alıcı | 841.600 | 841.600 |
| 100 bekleyen iş parçacığı | 905.250 | 905.250 |
| Boş yuvayı yoklayan alıcı | 970.200 | 970.200 |
| Birleşik gönderim (GSO) | 1.036.450 | 1.036.450 |
| İki yönlü, süreç A | 992.700 | 160.250 |
| İki yönlü, süreç B | 160.250 | 992.700 |
| QUIC istemcisi | 32.954.251 | 167.320 |
| QUIC sunucusu | 167.868 | 32.954.251 |

- **18 sürecin 18'inde iki yön de baytı baytına aynı.** Tek yönlü süreçlerin öbür yönü sıfır sayıldı; hiçbir bayt başka sürece yazılmadı.
- QUIC ile taşınan veri 31.981.568 bayt; UDP yükü bundan %3,0 fazla (QUIC başlıkları ve şifreleme).
- Sayaç, parola girildikten sonra 11,7 saniyede bitti (10 saniye ölçüm, kalanı kurulum ve kapanış).

### Temizlik

`bpftrace` süreci, test süreçleri ve açık UDP kapısı kalmadı. Sayacın 8 çekirdek programı kalktı; önceden var olan 34 BPF programı yerinde. Çalışan hizmetler, ilgili çekirdek ayarları, AppArmor kısıtlaması ve polkit dosyaları öncekiyle aynı. Çekirdek uyarısı yok. İzin kalıcı değil: polkit kuralı `auth_admin`, her seferinde parola sorar.

### Bu sınamanın göstermediği

- Gerçek ağ kartından geçen trafik. Sayaç karttan bağımsız bir yerde ölçer, ama tarayıcıyla karşılaştırma (4. adım) yapılmadı.
- Penceredeki düğme ve sonucun orada gösterimi; aynı işlev doğrudan çağrıldı.
- Parola penceresinin iptali (1. adım) ve sayaç sürerken pencerenin kapatılması (5. adım). İkincisi sanal makinede sınandı.

## Sınama planı

Her adım tek bir parola sorusu demektir. Parolayı yalnızca kullanıcı girer. Hiçbir adım hizmet durdurmaz, ağ ayarı değiştirmez, dışarıya trafik göndermez (4. adım hariç).

| Adım | Ne yapılır | Geçme ölçütü | Durum |
|---|---|---|---|
| 0 | Hazırlık: `bpftrace` süreci ve UDP sondası olmadığı görülür | İkisi de yok | geçti |
| 1 | Pencerede "UDP/QUIC ölç" → onay → parola penceresi **iptal edilir** | "yönetici izni verilmedi" yazar, hiçbir şey çalışmaz | yapılmadı |
| 2 | Kapalı bir ağ alanında bilinen miktarda UDP akarken sayaç çalıştırılır | Sayılan bayt, üretilenle birebir aynı | geçti (kapalı ağ alanı yerine localhost) |
| 3 | Aynı düzende yerel QUIC aktarımı | Gönderen ve alan süreç doğru; UDP yükü, aktarılan veriden en çok %10 fazla (QUIC başlıkları) | geçti |
| 4 | Kullanıcının kendi açtığı bir tarayıcı sayfası izlenirken sayaç | Tarayıcı listede; toplam, hat sayacından gelen UDP tahminiyle %10 içinde | yapılmadı |
| 5 | Sayaç sürerken pencere kapatılır | 1 saniye içinde `bpftrace` kalmaz | yapılmadı |
| 6 | Temizlik denetimi | Süreç ve sonda kalmadı; sistem günlüğünde çekirdek uyarısı yok | geçti |

Durdurma koşulu: çekirdek uyarısı, 15 saniyeden uzun süren sayaç ya da beklenmeyen bir yetki isteği. O durumda kalan adımlar yapılmaz.

Test araçları (trafik üreticiler ve karşılaştırma programı) depoda değildir.

## Bilinen sınırlar

- Çekirdeğin kendi içindeki tüneller (WireGuard) hiçbir sürece ait değildir; tahminde "ölçülemeyen" ya da UDP olarak kalır.
- Sayı UDP yüküdür: IP ve UDP başlıkları hariçtir (paket başına 28 ya da 48 bayt).
- `bpftrace` yoksa ya da çekirdekte `kprobe` kapalıysa sayaç çalışmaz; pencere bunu söyler, sıfır göstermez.
- Bir çekirdekte `skb_consume_udp` çağrısı derleyici tarafından içe katılmışsa sayaç eski yönteme düşer; o durumda çok iş parçacıklı programlarda eksik sayabilir.
- Kernel lockdown "confidentiality" kipinde yönetici de sayaç kuramaz.
