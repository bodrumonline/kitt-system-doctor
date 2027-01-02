# Güvenlik bildirimi politikası

[English](SECURITY.md)

## Desteklenen sürümler

| Sürüm | Güvenlik düzeltmesi |
|---|---|
| 0.9.0-beta | var |
| 0.8.0-beta | yok, lütfen güncelleyin |
| 0.7.0-beta | yok, lütfen güncelleyin |
| 0.6.0-beta | yok, lütfen güncelleyin |
| önceki sınama derlemeleri | yok |

## Sorun bildirme

Proje sayfasında **Security → Report a vulnerability** yolunu kullanın:
<https://github.com/bodrumonline/kitt-system-doctor>. Böyle bir bildirimi
yalnızca geliştirici görür. Açığın ayrıntısını herkese açık bir kayda yazmayın.

Bildirimde yararlı olanlar: sürüm (`ksd-cli --version`), dağıtım, ne yaptığınız,
ne olduğu, saldırganın ne kazanacağı. Paylaşmak istemediğiniz adları ve
adresleri çıkarın.

Bu tek kişilik bir projedir. Yanıt süresi sözü verilmez. Bildiren isterse adı
sürüm notlarına yazılır.

## Açık sayılanlar

- Programa onaysız ya da onay penceresinde yazandan farklı bir komut
  çalıştırtmak ya da bir sürece sinyal göndertmek.
- Gösterilmek yerine programa iş yaptıran bir süreç, hizmet, aygıt ya da uzak
  bilgisayar adı.
- Çözüm Merkezi'nin göstermediği bir şey yapan, seçilmemiş bir adımı çalıştıran ya
  da görünenden başka bir hedefi etkileyen çözüm planı (`.ksdrepair`).
- Yönetici sayacı (`pkexec bpftrace`) üzerinden yetki kazanmak.
- Kullanıcı başlatmadan bilgisayardan veri çıkması.
- Paketin içinde derleme bilgisayarına ait klasör, adres ya da ad.

Açık sayılmaz: program yalnızca kullanıcınızın okuyabildiğini gösterir;
oturumunuzu kullanabilen herkes aynısını görebilir.

## Güvenli olması için

- Pencere hiçbir zaman root olarak çalışmaz; paket hizmet başlatmaz, `setuid`
  dosya ya da polkit kuralı kurmaz. İsteğe bağlı kara kutu kullanıcı hizmetidir,
  varsayılan olarak kapalıdır ve ağa erişemez.
- Her değişiklik, tam komutu gösteren tek bir onay penceresinden geçer.
- Süreçler numara ve başlangıç zamanıyla tanınır; yeniden kullanılmış bir
  numara yanlışlıkla hedef alınmaz.
- İçinde bilinmeyen bir şey olan çözüm planı bütünüyle reddedilir. Planlar komut
  değil, yalnızca sabit bir listedeki işlemleri yazabilir; riski program belirler.
- Program hiçbir yapay zekâ hizmetine bağlanmaz. Yapay zekânın yazdığı plan,
  yabancıdan gelen herhangi bir dosya sayılır: bu bilgisayarda denetlenir,
  gösterilir ve yalnızca onayınızla adım adım çalışır.
- Destek sayfası PayPal'ın tek bir sabit HTTPS adresini açabilir, başka hiçbir şeyi
  açamaz. Programda ödeme kodu ve anahtar yoktur.
- Paket bu betada **imzasızdır**. Yanında yayımlanan SHA-256 özetiyle
  karşılaştırın.
