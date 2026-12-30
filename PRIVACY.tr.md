# Mahremiyet politikası

[English](PRIVACY.md) · KITT System Doctor 0.8.0-beta.1 ve sonrası için geçerlidir

KITT System Doctor veri toplamaz. Telemetri, hesap, çökme bildirimi, güncelleme
denetimi ve reklam yoktur. Geliştiriciye bilgisayarınızdan hiçbir şey gitmez.

## Ne okur

Kendi kullanıcınızın okuyabildiklerini okur: `/proc`, `/sys`, sistem günlüğü,
systemd hizmetlerinin durumu, kuruluysa UDisks2 ve UPower. Program adları ve
komut satırları, bağlantıların uzak adresleri ve günlükteki olaylar buna
dahildir. Bunlar ekranınızda gösterilir ve pencere kapanana kadar bellekte
tutulur. Dosyalarınızın, web sayfalarının ya da iletilerin içeriği okunmaz.
Çökme bildiricisi Apport'un günlüğünü okur; `/var/crash` içindeki kendi
raporlarınızdan yalnızca programı, süreç numarasını, sinyali ve zamanı alır,
içlerindeki bellek, ortam ve komut satırını kullanmaz. Okumak bu dosyalarda iz
bırakmaz: Apport görmediğiniz raporu size yine sunar. USB aygıtlarının seri
numaraları okunmaz.

## Ne saklar

Ev dizininizde şu yerler, başka hiçbir şey:

| Yer | İçerik |
|---|---|
| `~/.config/kitt-system-doctor/` | Ayarlar: tema, dil, boyut, ekran kartı ölçümü; girdiyseniz ya da kaydettiyseniz hattınızın hızı; belirlediyseniz başka bir hız testi sunucusu |
| `~/.cache/kitt-system-doctor/` | Hangi simgenin hangi programa ait olduğu; süreç listesinin sütun düzeni |
| `~/.local/state/kitt-system-doctor/setups.json` | Yalnızca çöküş analizi sayfasında yapılandırma kaydettiyseniz ya da değişiklik bildirdiyseniz |
| `~/.local/state/kitt-system-doctor/black-box/` | Yalnızca kara kutuyu başlattıysanız: yük, sıcaklık, bellek, diskler, ekran kartları, aygıtların uykusu ve çekirdeğin hata iletileri; her açılışın son 30 dakikası. En çok 50 MB; yalnızca kendi kullanıcınız okuyabilir |
| `~/.local/state/kitt-system-doctor/changes/` | Yalnızca bir çözüm planı uyguladıysanız: geri alınabilsin diye neyin değiştiği ve önceki ayar. Son 50 plan; yalnızca kendi kullanıcınız okuyabilir |

Siz kara kutuyu başlatmadıkça ya da rapor kaydetmedikçe ölçümler ve teşhisler diske yazılmaz. Rapor, düğmenin
yanında gördüğünüz klasöre konur ve yalnızca kendi kullanıcınız okuyabilir.
Program kaldırılınca bu klasörler kalır;
istemiyorsanız kendiniz silin.

## Ne gönderir

Kendiliğinden hiçbir şey. Aşağıdakiler yalnızca siz başlatınca çalışır:

| Başlattığınız | Bağlandığı yer |
|---|---|
| Ayrıntılı teşhis, `ksd-cli teshis` | Modeminiz, ad sunucunuz ve bir internet adresi; birkaç küçük paket |
| Gecikme ölçümü, `ksd-cli gecikme` | Modem ya da yazdığınız adres |
| Bir bağlantının rotası ve adı | Tıkladığınız uzak adres; kendi ad sunucunuz |
| Hız testi | Onay penceresinde adı yazan sunucu; başkasını belirlemediyseniz `speed.cloudflare.com`. O sunucu, her web sayfasında olduğu gibi internet adresinizi görür ve kendi işletmecisinin mahremiyet politikası geçerlidir |
| Destek sayfasındaki "PayPal sayfasını aç" | Tarayıcınız PayPal'ın bir sayfasını açar; program kendisi hiçbir yere bağlanmaz. Ne tutarı ne de sizinle ya da bilgisayarla ilgili bir şeyi iletir, ödeme yapıp yapmadığınızı öğrenmez, kayıt tutmaz. Orada PayPal'ın mahremiyet politikası geçerlidir; PayPal bir ödemenin göndericisini alıcıya gösterir |

Pencereyi açmak, sayfaları izlemek ve açılış sayfasındaki kendiliğinden bakış
tek bir paket göndermez.

## Sizin elinizle çıkanlar

"Raporu kopyala" ve diğer kopyalama işlevleri metni panoya koyar. Böyle bir
metinde program, hizmet ve aygıt adları ile ağ adresleri bulunabilir. Bir yerde
paylaşmadan önce okuyun.

Raporlar sayfası, siz kapatmadıkça kullanıcı ve bilgisayar adlarını, ağ
adreslerini, Wi-Fi adlarını, seri numaralarını, kişisel yolları, e-posta
adreslerini ve komutların hassas değerlerini yer tutucularla değiştirir; parola
ya da erişim anahtarına benzeyeni her zaman çıkarır. "Yapay Zekâ İçin Kopyala"
yalnızca panoyu doldurur; program hiçbir yapay zekâ hizmetine bağlanmaz.
Kurallar her kişisel sözcüğü tanıyamaz, bu yüzden önce önizlemeye bakın.

"Yapay Zekâdan Çözüm İste" (AI Repair Bridge) raporu, hedefleri ve bir planın kullanabileceği
işlemleri içeren talebi gösterir; siz kopyalayıp ya da kaydedip birine vermedikçe
bilgisayardan çıkmaz. Seçtiğiniz yapay zekânın onunla ne yapacağı o hizmetin kendi
kurallarına bağlıdır. Dönen plan bilgisayarınızda denetlenir. `.ksdresult` dosyası da siz kapatmadıkça aynı biçimde
anonimleştirilir. Bu dosyalardaki bir işaret, programın bu bilgisayara ait planı
tanımasını sağlar; başkası ondan hangi bilgisayar olduğunu ya da iki raporun aynı
bilgisayardan geldiğini anlayamaz.

## Yönetici yetkisi

Pencere kendi kullanıcınızla çalışır. Yönetici isteyen tek ölçüm, programa göre
UDP/QUIC trafiğidir: parolayı sistem sorar, program görmez, sayaç 10 saniyede
biter. İçeriği değil, baytları sayar. Çözüm planında bir sistem hizmetini ya da Wi-Fi kartını değiştiren
adım da parolayı aynı biçimde, yalnızca o tek komut için ister.

## Değişiklikler

Bu politikadaki değişiklikler [sürüm notlarına](CHANGELOG.tr.md) yazılır.
