# Mahremiyet politikası

[English](PRIVACY.md) · KITT System Doctor 0.6.0-beta.1 için geçerlidir

KITT System Doctor veri toplamaz. Telemetri, hesap, çökme bildirimi, güncelleme
denetimi ve reklam yoktur. Geliştiriciye bilgisayarınızdan hiçbir şey gitmez.

## Ne okur

Kendi kullanıcınızın okuyabildiklerini okur: `/proc`, `/sys`, sistem günlüğü,
systemd hizmetlerinin durumu, kuruluysa UDisks2 ve UPower. Program adları ve
komut satırları, bağlantıların uzak adresleri ve günlükteki olaylar buna
dahildir. Bunlar ekranınızda gösterilir ve pencere kapanana kadar bellekte
tutulur. Dosyalarınızın, web sayfalarının ya da iletilerin içeriği okunmaz. USB
aygıtlarının seri numaraları okunmaz.

## Ne saklar

Ev dizininizde iki klasör, başka hiçbir şey:

| Yer | İçerik |
|---|---|
| `~/.config/kitt-system-doctor/` | Ayarlar: tema, dil, boyut, ekran kartı ölçümü; girdiyseniz ya da kaydettiyseniz hattınızın hızı; belirlediyseniz başka bir hız testi sunucusu |
| `~/.cache/kitt-system-doctor/` | Hangi simgenin hangi programa ait olduğu; süreç listesinin sütun düzeni |

Ölçümler ve teşhisler diske yazılmaz. Program kaldırılınca bu iki klasör kalır;
istemiyorsanız kendiniz silin.

## Ne gönderir

Kendiliğinden hiçbir şey. Aşağıdakiler yalnızca siz başlatınca çalışır:

| Başlattığınız | Bağlandığı yer |
|---|---|
| Ayrıntılı teşhis, `ksd-cli teshis` | Modeminiz, ad sunucunuz ve bir internet adresi; birkaç küçük paket |
| Gecikme ölçümü, `ksd-cli gecikme` | Modem ya da yazdığınız adres |
| Bir bağlantının rotası ve adı | Tıkladığınız uzak adres; kendi ad sunucunuz |
| Hız testi | Onay penceresinde adı yazan sunucu; başkasını belirlemediyseniz `speed.cloudflare.com`. O sunucu, her web sayfasında olduğu gibi internet adresinizi görür ve kendi işletmecisinin mahremiyet politikası geçerlidir |

Pencereyi açmak, sayfaları izlemek ve açılış sayfasındaki kendiliğinden bakış
tek bir paket göndermez.

## Sizin elinizle çıkanlar

"Raporu kopyala" ve diğer kopyalama işlevleri metni panoya koyar. Böyle bir
raporda program, hizmet ve aygıt adları ile ağ adresleri bulunabilir. Bir yerde
paylaşmadan önce okuyun.

## Yönetici yetkisi

Pencere kendi kullanıcınızla çalışır. Yönetici isteyen tek ölçüm, programa göre
UDP/QUIC trafiğidir: parolayı sistem sorar, program görmez, sayaç 10 saniyede
biter. İçeriği değil, baytları sayar.

## Değişiklikler

Bu politikadaki değişiklikler [sürüm notlarına](CHANGELOG.tr.md) yazılır.
