# Kullanım kılavuzu

[English](../en/USER-GUIDE.md) · [Belgeler](../README.md)

## Bilgisayar yavaş: ne yapmalı?

1. **KITT System Doctor**'u yavaşlık sürerken açın.
2. Açılış sayfasının en üstündeki satırı okuyun. Şu anda bir sorun olup
   olmadığını söyler.
3. **Akıllı Teşhis**'e, sonra **Ayrıntılı teşhis**'e tıklayın. Yaklaşık
   12 saniye sürer. **Seçenekler** altında ne yaşadığınızı (internet yavaş, fare
   durdu, sistem dondu) ve ne zaman olduğunu yazabilirsiniz.
4. En üstteki bulgunun **Kanıt ve çözümler** bölümünü açın.

Program kendiliğinden hiçbir şeyi değiştirmez. Çözümler öneridir.

## Bulgu nasıl okunur

| Bölüm | Anlamı |
|---|---|
| Başlık | yavaş olan şey |
| Sorumlu | biliniyorsa arkasındaki program, hizmet ya da aygıt |
| Kanıt | ölçülen değerler |
| Kesinlik | **Kesin kanıt**: çekirdek ya da aygıtın kendisi söylüyor. **Güçlü kanıt**: birkaç ölçüm aynı şeyi gösteriyor. **Olası neden**: ölçümler uyuyor ama başka bir neden de uyabilir. **Kanıt yetersiz**: çok az şey ölçülebildi |
| Bilinmeyen | ölçülemeyen ve yanıtı değiştirebilecek olan |

Üç küme ayrı tutulur: **şu anda olanlar**, **sınırında çalışan ama arıza
olmayanlar** (tam hızda bir indirme hattın tamamını kullanır, işi budur) ve
sistem günlüğündeki **geçmiş olaylar**.

Eksik değer hiçbir zaman sıfır diye görünmez. Neden eksik olduğu yazar: "okuma
izni yok", "aygıt uykuda", "sistem bildirmiyor". `≥` en az, `~` tahmin demektir.

## Sayfalar

| Sayfa | Hangi soruyu yanıtlar |
|---|---|
| Genel Bakış | Bir sorun var mı? Şu anda bilgisayarı en çok kim kullanıyor? |
| Akıllı Teşhis | Neden yavaş? |
| Ağ ve İnternet | Hattı hangi program kullanıyor, kime bağlı, gecikme Wi-Fi'de mi, modemde mi, ötesinde mi? |
| İşlemci, Bellek, GPU ve VRAM, Diskler ve Depolama | Zaman içinde yük, sıcaklık ve sınırı, frekans, sağlık, en çok kullananlar |
| Pil | Doluluk, güç, sağlık. Yalnızca pil varsa görünür |
| Donanım ve Sensörler | Sistemin bildirdiği her sıcaklık ve fan, aygıtın kendi sınırlarıyla |
| USB ve Çevre Birimleri | Ne bağlı, hangi hızda, ne koptu |
| Süreçler | Bütün programlar, küme ya da ağaç olarak. Fazlası için sağ tıklayın |
| Hizmetler | Bellek, işlemci süresi ve günlüğüyle systemd hizmetleri |
| Başlangıç Uygulamaları | Bilgisayarla birlikte ne başlıyor, ne kadar sürmüş |
| Otomatik Görevler | Zamanlayıcılar, Cron görevleri, dosya izleyen ve bağlantı bekleyenler |
| Sistem Hataları | Ne ters gitti, sürüyor mu, kodlar ne demek, ne yapılabilir? |
| Ayarlar | Tema, dil, yenileme sıklığı, boyut, hakkında |

### Ağ sayfası

- **Programlar** trafiği uygulama ve hizmete göre gösterir. Olağan (TCP) trafik
  ölçülür. Çekirdek UDP ve QUIC trafiğini programa göre saymaz (video ve
  tarayıcı bağlantılarının çoğu bunu kullanır); o kısım tahmindir. **Yönetici
  izniyle 10 saniye say…** bunu ölçer; `bpftrace` ister.
- **Bağlantılar**: birine tıklayınca amacı, gecikmesi ve sunucusuna giden yol
  görünür.
- **Gecikme ve DNS** modemi, ad sunucusunu ve interneti karşılaştırır.
- **Hız ve kapasite**: sözleşmenizdeki hızı girin ya da hız testini başlatın.
  En çok 25, 100 ya da 300 MB kullanır ve önce sunucusunun adını söyler.

### Sistem Hataları sayfası

Çekirdeğin, systemd'nin ve programların birbirine ait kayıtları tek kart olur:
aynı aygıt, hizmet ya da program ve aynı tür olay.

- **Sürüyor** yalnızca az önce denetlenen şey için yazılır: başarısız durumdaki
  bir hizmet, salt okunura düşmüş bir dosya sistemi ya da daha önce de birkaç
  kez olup son beş dakikada yeniden yazılan bir hata. **Tekrarlıyor** ayrı
  zamanlarda olmuştur, **geçmiş** bir kez olmuştur.
- Her kartta ilk ve son zaman, tekrar sayısı, kodların anlamı, olası nedenler,
  öneriler ve bilinmeyenler vardır. Kayıt bir şeyin olduğunu kanıtlar, hangi
  parçanın bozuk olduğunu değil.
- **Aynı anda** beş saniye içindeki öteki hataları sayar. Bu bir ipucudur,
  neden değildir.
- **Ham kayıtlar** günlükte yazanı olduğu gibi gösterir. **Çekirdek günlüğü**
  son yedi günün bütün uyarılarını açar.
- **Önemsizleri göster** tek seferlik komutları (`systemd-run`, `bwrap`),
  kapanış sırasında yazılanları ve arıza göstermeyen uyarıları ekler. Tek
  seferlik komutun kartında komutu, günlük ya da dosya yolu söylüyorsa
  uygulaması yazar.

## İşlemler

Bir programı bitirmek, bir hizmeti durdurmak, başlatmak ya da yeniden başlatmak,
bir başlangıç kaydını kapatmak: her biri etkileri ve tam komutu gösteren bir pencere
açar. Siz onaylamadan hiçbir şey olmaz.
Oturumunuzun ya da ağınızın bağlı olduğu hizmetler ikinci bir onay ister. Gereken
yerde yönetici parolasını sistem sorar.

"Zorla kapat" kaydedilmemiş işi kaybettirir. Önce "Görevi bitir"i deneyin.

## Komut satırı

```sh
ksd-cli teshis                              # neden yavaş, yaklaşık 12 saniye
ksd-cli teshis --belirti internet --hiz-testi-inen 40
ksd-cli teshis --belirti donma --saat 19:40-19:51
ksd-cli ozet                                # sistemin durumu
ksd-cli ag 3                                # hizmet ve sürece göre TCP
ksd-cli gecikme                             # modemin yanıt süresi
sudo ksd-cli udp 10                         # programa göre UDP/QUIC
```

Dil sistemi izler (`LANG`): Türkçe ya da İngilizce. Komut adları her iki dilde de
çalışır.

## Bilmekte yarar var

- Uyuyan ekran kartı ölçmek için uyandırılmaz.
- Pencere kapanınca hiçbir şey çalışmaya devam etmez.
- **Raporu kopyala** teşhisi panoya koyar. Ad ve adres içerebilir; paylaşmadan
  önce okuyun.
