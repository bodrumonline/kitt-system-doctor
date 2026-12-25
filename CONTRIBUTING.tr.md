# Katkıda bulunma

[English](CONTRIBUTING.md)

Sorunlar ve değişiklikler proje sayfasına gönderilir:
<https://github.com/bodrumonline/kitt-system-doctor>. Sayfa henüz açılmadı.
Şunlar işe yarar.

## Başka donanımlardan bildirim

En değerli katkı budur. Program tek bir AMD bilgisayarda geliştirildi; bkz.
[neler doğrulandı](docs/tr/DONANIM.md). Lütfen yazın:

1. sürüm (`ksd-cli --version`), dağıtım, masaüstü, çekirdek (`uname -r`);
2. ekran kartı ve sürücüsü, disk türleri, dizüstü mü masaüstü mü;
3. sayfanın ne gösterdiği ve aynı anda başka bir aracın ne gösterdiği;
4. ekran görüntüsü ya da `ksd-cli ozet` çıktısı.

Bildirimlerde program adları ve adresler bulunabilir. Paylaşmadan önce okuyun.

## Kod

- Rust, 2024 sürümü. Kitaplıklar: [kurulum](docs/tr/KURULUM.md#kaynaktan-derleme).
- Kodun uyduğu kurallar [CLAUDE.md](CLAUDE.md) içinde (İngilizce): ölçülmeyeni
  sıfır gösterme, uyuyan ekran kartını uyandırma, onay penceresi olmadan hiçbir
  şeyi değiştirme, arka plan hizmeti ve telemetri yok.
- Görünen her metin Türkçe ve İngilizce olarak bulunur. Birini bilmiyorsanız
  söyleyin.
- Her teşhis kuralı, onu tetikleyen bir vaka ve tetiklememesi gereken bir
  benzer ister. Testlerde uydurma adlar ve belge adresleri (`192.0.2.0/24`)
  kullanın.
- GPL projelerinden kopyalamayın; bu program MIT lisanslıdır.
- Değişiklikleri küçük tutun, büyük olanları önce konuşun.

Göndermeden önce:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features --locked
```

`cargo test -- --ignored` ayrıca kullanıcı oturumunuzda kendi oluşturduğu iki
hizmeti başlatıp durdurur.

Bağımlılık değiştiyse `scripts/third_party.py` çalıştırın ve sonucu commit edin.

## Değişiklikler nasıl girer

Geliştirme tek bir depoda yapılır; testlerden ve mahremiyet denetiminden sonra
herkese açık depoya aktarılır. Kabul edilen değişiklik orada sizin adınızla
uygulanır, bir sonraki aktarımda burada görünür ve aktarımın iletisinde adınız
yazar. Bu yüzden görünmesi biraz sürebilir ve commit numarası farklı olur.

Katkıda bulunarak değişikliğinizin [MIT Lisansı](LICENSE) ile yayımlanmasını
kabul edersiniz.

## Davranış

Nazik olun, konuda kalın, iyi niyet varsayın. Tacize izin verilmez.
