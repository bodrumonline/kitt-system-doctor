# Bilinen kısıtlamalar

[English](../en/LIMITATIONS.md) · [Belgeler](../README.md) · 0.6.0-beta.1

## Ölçüm

- **Programa göre UDP ve QUIC**, yönetici sayacı çalışmadıkça tahmin ya da alt
  sınırdır. Sayaç bir gerçek bilgisayarda 18 süreçte baytı baytına doğru çıktı;
  tarayıcı trafiğiyle karşılaştırılmadı.
- **Başka kullanıcıların süreçleri**: disk ve ekran kartı kullanımları,
  bağlantılarının adı ve Cron görevleri yönetici yetkisi olmadan okunamaz. Kaç
  tanesinin eksik olduğu sayfada yazar.
- Kendi ağı olan **kapsayıcılar ve sanal makineler** dışarıdan görülmez;
  trafikleri "ölçülemeyen" olarak görünür.
- Ağınızdaki **başka cihazlar** görülemez. Dolu bir hattın nedeni onlardan biri
  olabilir.
- **Isıl kısıtlama** yalnızca Intel işlemcilerde doğrulanabilir; o sayaç gerçek
  bir Intel işlemcide hiç okunmadı. AMD işlemciler bunu bildirmez; program
  sıcaklığı, sınırı ve saat hızını gösterir, kısıtlamanın doğrulanamadığını
  söyler.
- **Sıcaklık sınırı**: Intel'de sürücüden, 15 masaüstü AMD Ryzen modelinde
  AMD'nin ürün sayfalarından bilinir. Diğer modellerde 90 °C yüksek sayılır ve
  kesinlik düşer.
- **İki ölçüm arasında başlayıp biten süreçler** hiçbir listede yoktur. İşlemci
  payları tek bir toplam olarak gösterilir.
- **Escape** onay penceresini kapatmaz; penceredeki *Vazgeç* düğmesini kullanın.
- **Çok kısa takılmalar** ölçülmez.
- **Wi-Fi güç tasarrufu** kuralı gerçek bir radyoda doğrulanmadı.
- **Çekirdek günlüğü**: Debian dahil bazı dağıtımlarda `adm` ya da
  `systemd-journal` grubunda olmayan kullanıcı günlüğü okuyamaz. O zaman geçmiş
  hatalar eksik kalır ve sayfa bunu söyler.
- **Sistem hataları**: yalnızca bilinen kayıt türleri açıklanır; çekirdeğin
  diğer uyarıları yargısız, önemsiz olarak listelenir. USB, Wi-Fi ya da ekran
  kartı hatasının sürüp sürmediği yalnızca yeni kayıtlardan anlaşılır.
- **Tek seferlik komutlar**: günlük komutu ve isteyen süreci yazar, uygulamayı
  yazmaz. Birimin adı ya da komutun yolu da söylemiyorsa uygulama bilinmez.
- Birçok anakartta kasa ve işlemci fanları görünmez, çünkü sensör yongasının
  sürücüsü yüklü değildir.

## Sistemler

- Yalnızca x86-64. ARM denenmedi.
- Hizmetler, görevler ve günlük için systemd gerekir. Başka sistemlerde o
  sayfalar boş kalır.
- Paket yalnızca Ubuntu 26.04 ve Kali 2026.4'e, ikisi de sanal makinede kuruldu.
  Bkz. [kurulum](KURULUM.md).
- GNOME (Wayland) ve XFCE (X11) denendi. KDE Plasma, Cinnamon, COSMIC ve
  diğerleri denenmedi.
- AMD dışındaki [donanım](DONANIM.md) büyük ölçüde doğrulanmadı.

## Program

- Paket imzasızdır ve paket deposu yoktur; güncellemeler elle kurulur.
- Kullanım sayfası (`man`) ve yazılım merkezlerinde kayıt henüz yok.
- Bir değişiklik tek tıkla geri alınamaz.
- Uzak rotalar yalnızca IPv4 üzerinden incelenir.
- Sürecin tuttuğu bellek uzun oturumlarda yavaşça büyür: 45 dakikalık sürekli
  kullanımda 31 MB'tan 34 MB'a. Sızıntı bulunmadı. Sekiz saatlik koşu yapılmadı.
- Ekran okuyucularla denenmedi.
- Birim adları ve açıklamaları sistemden gelir, çevrilmez.
