# Güvenlik bildirimi politikası

[English](SECURITY.md)

## Desteklenen sürümler

| Sürüm | Güvenlik düzeltmesi |
|---|---|
| 0.6.0-beta | var |
| önceki sınama derlemeleri | yok |

## Sorun bildirme

Proje sayfasında **Security → Report a vulnerability** yolunu kullanın:
<https://github.com/bodrumonline/kitt-system-doctor>. Böyle bir bildirimi
yalnızca geliştirici görür. Açığın ayrıntısını herkese açık bir kayda yazmayın.

Proje sayfası henüz açılmadı; bu yol sayfa açıldığı gün çalışır.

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
- Yönetici sayacı (`pkexec bpftrace`) üzerinden yetki kazanmak.
- Kullanıcı başlatmadan bilgisayardan veri çıkması.
- Paketin içinde derleme bilgisayarına ait klasör, adres ya da ad.

Açık sayılmaz: program yalnızca kullanıcınızın okuyabildiğini gösterir;
oturumunuzu kullanabilen herkes aynısını görebilir.

## Güvenli olması için

- Pencere hiçbir zaman root olarak çalışmaz; paket hizmet, `setuid` dosya ya da
  polkit kuralı kurmaz.
- Her değişiklik, tam komutu gösteren tek bir onay penceresinden geçer.
- Süreçler numara ve başlangıç zamanıyla tanınır; yeniden kullanılmış bir
  numara yanlışlıkla hedef alınmaz.
- Paket bu betada **imzasızdır**. Yanında yayımlanan SHA-256 özetiyle
  karşılaştırın.
