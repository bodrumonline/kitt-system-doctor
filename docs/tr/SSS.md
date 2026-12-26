# Sık sorulan sorular

[English](../en/FAQ.md) · [Belgeler](../README.md)

**Görev yöneticisinden farkı ne?**
Görev yöneticisi sayı gösterir. Bu program sayıları karşılaştırır; yavaşlığı
hangisinin açıkladığını, kimin neden olduğunu ve bunun ne kadar kesin olduğunu
da söyler. Hiçbiri açıklamıyorsa bunu da söyler.

**Gerçekten ücretsiz mi? Bir hilesi var mı?**
Bütün özellikler ücretsizdir ve öyle kalır. Reklam, abonelik, hesap ve telemetri
yoktur. İsteyen **Destek Ol** sayfasından çalışmayı destekleyebilir; hiçbir şey
buna bağlı değildir. Bkz. [yayın politikası](../YAYIN-POLITIKASI.md).

**Destek nasıl işliyor, tutarı neden kendim yazıyorum?**
**Destek Ol**, tarayıcınızda PayPal'ın kendi sayfasını açar. O sayfada tek bir boş
tutar alanı vardır ve dışarıdan tutar almaz; bu yüzden program seçtiğinizi
hatırlatır, siz orada yazarsınız. PayPal onaydan önce toplamı gösterir. Program
ödeme bilgisi istemez, ödeme yapıp yapmadığınızı öğrenmez, sayfayı kendiliğinden
açmaz. Ödemeler vergiden düşülebilen bağış sayılmaz.

**Yapay zekâ ya da bulut hizmeti kullanıyor mu?**
Hayır. Teşhis, bilgisayarınızda çalışan sabit kurallardan oluşur. Aynı ölçümler
aynı yanıtı verir. Raporlar sayfasındaki **Yapay Zekâ İçin Kopyala** raporu
yalnızca panoya koyar; istediğiniz yere siz yapıştırırsınız.

**AI Repair Bridge nedir? Yapay zekâ bununla bilgisayarımı onarabilir mi?**
Yapay zekâ plan yazabilir; onu yalnızca siz uygulayabilirsiniz. Raporlar
sayfasındaki **Yapay Zekâdan Çözüm İste** raporu, hedefleri ve izin verilen
işlemleri tek metinde toplar. Metni seçtiğiniz yapay zekâya siz verir, yanıtı
Çözüm Merkezi'ne siz getirirsiniz. Plan sabit bir işlem listesini kullanır, kendi
komutunu ekleyemez. Program her adımı bilgisayarınızda denetler ve yalnızca seçip
onayladıklarınızı çalıştırır. [Dosya biçimleri](DOSYA-BICIMLERI.md) açıktır; hangi
yapay zekâ olduğu fark etmez. Yapay zekâ yanılabilir: denetim bir adımın ne
yapacağını gösterir, akıllıca olup olmadığını değil.

**Bilgisayarım dondu ya da kendiliğinden yeniden başladı. Nedenini söyler mi?**
Çoğu zaman öncesinde ne olduğunu söyler: **Çöküş Analizi** oturumun son saatini,
ilgili aygıtları ve her olası nedeni destekleyenle karşı çıkanı gösterir. Donma ya
da elektrik kesintisi hiç kayıt bırakmayabilir; o zaman neden açık kalır. Aynı
sayfada açabileceğiniz kara kutu, bir sonraki sefer için son ölçümleri saklar.

**İnternet gerekiyor mu?**
Hayır. Yalnızca gecikme, rota ve hız ölçümleri ağı kullanır, onlar da siz
başlatınca. Bkz. [mahremiyet politikası](../../PRIVACY.tr.md).

**Kendisi bilgisayarı yavaşlatıyor mu?**
Sınama bilgisayarında (8 çekirdek, Ryzen 7) açılış sayfası bir çekirdeğin
yaklaşık %0,4'ünü ve 15–40 MB bellek kullandı. En ağır sayfa olan süreç listesi
bir çekirdeğin yaklaşık %1,7'sini kullandı. Pencere kapanınca hiçbir şey
çalışmaz; tek istisna, açtıysanız kara kutudur.

**Neden parola istiyor?**
İsteyen program değil, sistem. İki durumda olur: sistem hizmeti gibi yönetici
yetkisi isteyen bir değişikliği onayladınız ya da UDP/QUIC sayacını başlattınız. Program parolayı
hiç görmez ve kendisi yönetici olarak çalışmaz.

**Ağ trafiğinde neden "tahmin" ya da "≥" yazıyor?**
Çekirdek TCP baytlarını bağlantı bazında sayar, UDP ve QUIC baytlarını programa
göre saymaz. Video ve tarayıcı trafiği sık sık QUIC kullanır. Yönetici sayacı
bunları on saniye boyunca ölçer.

**Bir değerde "sistem bildirmiyor" yazıyor. Donanımım mı bozuk?**
Hayır. Sürücü ya da aygıt böyle bir değer sunmuyor. Program sıfır göstermek
yerine bunu söyler.

**Bir şey bulmadı ama bilgisayar yavaş.**
Ayrıntılı teşhisi yavaşlık sürerken çalıştırın ve Seçenekler altında ne
yaşadığınızı seçin. Çok kısa takılmalar henüz ölçülmüyor; bkz.
[bilinen kısıtlamalar](KISITLAMALAR.md).

**Hangi donanımlarda çalışır?**
AMD işlemci ve ekran kartları ile NVMe diskler gerçek bir bilgisayarda sınandı.
NVIDIA, Intel, SATA ve dizüstü pilleri sınanmadı. Bkz. [donanım](DONANIM.md);
bildirimleriniz değerlidir.

**Flatpak, Snap ya da AppImage olacak mı?**
Flatpak ve Snap olmayacak: yalıtımları diğer süreçleri gizler, "neden yavaş"
sorusu yanıtlanamaz. Sırada RPM ve Arch paketleri var.

**Windows ya da macOS sürümü var mı?**
Hayır. Linux çekirdeğinin ve systemd'nin arayüzlerini okur.

**Sunucuda kullanabilir miyim?**
`ksd-cli` masaüstü olmadan, örneğin SSH üzerinden çalışır.

**rproc ile ilgisi ne?**
Trystan Sarrade'nin [rproc](https://github.com/Trystan-SA/rproc) projesinden
(MIT) çatallanarak başladı; geçmişini ve telif bildirimini korur. Ayrı bir
projedir, rproc tarafından desteklenmez. Bkz. [NOTICE](../../NOTICE.md).
