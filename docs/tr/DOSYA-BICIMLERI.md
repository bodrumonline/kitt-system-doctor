# Çözüm Merkezi'nin dosya biçimleri

KITT System Doctor üç tür dosya kullanır. Hepsi düz JSON'dur (UTF-8); her yapay
zekâ, program veya kişi özel bir bağlantı olmadan okuyup yazabilir. Biçimler
işletim sisteminden bağımsızdır; yalnızca işlemlerin uygulanışı sisteme göre
değişir.

| Dosya | İçerik | Yazan |
|---|---|---|
| `.ksdreport` | teşhis raporu ve bir planın kullanabileceği hedefler | program |
| `.ksdrepair` | çözüm planı: sabit bir işlem kataloğundan adımlar | yapay zekâ veya kişi |
| `.ksdresult` | her adımın sonucu, önceki ve sonraki ölçümlerle | program |

JSON şemaları (2020-12 taslağı) örnek bir planla birlikte
[`crates/ksd-cozum/schema`](../../crates/ksd-cozum/schema) klasöründedir.
`ksd-cli plan --sema` planın şemasını yazar.

## Bir planın yolu

1. **Raporlar → Yapay Zekâdan Çözüm İste** rapor, hedefler, katalog, örnek ve
   şemadan tek bir metin oluşturur. Bunu kopyalar veya kaydeder, istediğiniz
   yapay zekâya siz verirsiniz. Program hiçbir yere veri göndermez.
2. Yapay zekâ planı tek bir JSON bloğu olarak verir.
3. Dosyayı **Çözüm Merkezi**'nde açar, pencereye bırakır veya yanıtın tamamını
   yapıştırırsınız. Program planı denetler ve her adımın bu bilgisayarda ne
   yapacağını gösterir. Henüz hiçbir şey çalışmaz.
4. Her adımı seçer veya reddeder, gösterilen komutu onaylarsınız.
5. Program yeniden ölçer ve geri alınabilenler için geri alma sunar.

## Sürüm

`format` dosyanın türünü söyler, `format_version` şimdilik `1`'dir. Başka sürüm
reddedilir. Aynı sürüm içinde raporlara ve sonuçlara alan eklenebilir; bu yüzden
okuyan program tanımadığı alanı atlamalıdır. Planlar bunun dışındadır: şemada
olmayan bir alan varsa program planın tamamını reddeder.

## `origin`: hangi rapor, hangi bilgisayar

Her raporda bir `origin` vardır ve plan onu harfi harfine yineler:

```json
"origin": {
  "report": "00112233445566778899aabbccddeeff",
  "created_unix": 1798282800,
  "computer": "0f1e2d3c4b5a69788796a5b4c3d2e1f0",
  "boot": "f0e1d2c3b4a5968778695a4b3c2d1e0f"
}
```

- `report` rastgeledir ve her raporda yenidir.
- `computer` ve `boot`; makine kimliği, bu açılışın kimliği, rapor numarası ve
  rapor zamanından HMAC-SHA-256 ile üretilir. Makine kimliğini göstermezler ve
  aynı bilgisayarın iki raporunun birbirine ait olduğu anlaşılmaz. Program
  bunları yeniden hesaplayabildiği için başka bilgisayarın planını, değiştirilmiş
  numarayı veya zamanı fark eder.

Bu, yazarın imzası değildir. Planın hangi rapora ait olduğunu söyler, iyi bir
plan olduğunu söylemez. Bu yüzden her adım ayrıca denetlenir.

| Yaş ve yer | Ne olur |
|---|---|
| başka bilgisayar veya değiştirilmiş `origin` | hiçbir adım çalıştırılamaz |
| 1 saatten eski | uyarı verilir |
| 24 saatten eski | değişiklik yapan adımlar çalıştırılamaz |
| bilgisayar o zamandan beri yeniden başlamış | süreçlerle ve PCI aygıtlarıyla ilgili adımlar çalıştırılamaz |

## `.ksdreport`

JSON dışa aktarımıyla aynı içeriktir: `origin`, bilgi ve tablolarıyla
`sections`, `findings` ve `targets`. Bir hedef şöyle görünür:

```json
{
  "id": "service-0123456789abcdef",
  "kind": "service",
  "name": "demo-indexer.service",
  "detail": "service of the user, running",
  "actions": ["service.inspect", "service.limits"]
}
```

`id` yalnızca bu raporda geçerli bir işarettir. Hedefi o hedef yapan her şeyden,
süreçlerde başlama zamanından da üretilir. Süreç numarası başka bir sürece
verilirse işaret artık uymaz ve adım reddedilir. `actions` planın bu hedefe ne
yapabileceğini söyler.

## `.ksdrepair`

| Alan | Anlamı |
|---|---|
| `format`, `format_version` | `"kitt-system-doctor-repair"`, `1` |
| `origin` | rapordan kopyalanır |
| `title`, `summary` | planın ne için olduğu |
| `author` | isteğe bağlı; planın kendi beyanı olarak gösterilir |
| `steps` | 1–20 adım, bu sırayla çalıştırılır |

| Adımın alanı | Anlamı |
|---|---|
| `id` | kısa ad, plan içinde tek |
| `action` | katalogdaki bir kimlik |
| `target`, `target_name` | ikisi de rapordaki hedeflerden kopyalanır; yalnızca hedef isteyen işlemlerde |
| `parameters` | tam olarak işlemin parametreleri, yoksa `{}` |
| `purpose`, `expected_benefit` | kullanıcıya gösterilir |
| `side_effects` | isteğe bağlı; kullanıcıya gösterilir |
| `risk` | isteğe bağlı; programın kendi değerlendirmesinden düşükse gösterilir, hiçbir zaman esas alınmaz |
| `problem` | isteğe bağlı; rapordaki teşhisin anahtarı. Sorun artık görülmüyorsa adıma uyarı eklenir |
| `depends_on` | isteğe bağlı; önce başarılı olması gereken önceki adımlar |

Dosya en çok 256 KB olabilir. Bilinmeyen alan veya işlem, sınır dışı değer, iki
kez yazılmış anahtar, aynı hedefe aynı değişikliğin iki kez yapılması veya
görünmeyen karakterler varsa planın tamamı reddedilir.

### İşlem kataloğu

| İşlem | Hedef | Parametreler | Geri alma |
|---|---|---|---|
| `system.measure` | – | `seconds` 10…60 | gerekmez |
| `system.compare` | – | – | gerekmez |
| `network.diagnose` | – | – | gerekmez |
| `process.inspect` | süreç | – | gerekmez |
| `service.inspect` | hizmet | – | gerekmez |
| `application.cpu_priority` | süreç, hizmet | `level`: `normal`, `low`, `lowest` | var; yeniden başlatınca biter |
| `process.io_priority` | süreç | `level`: `normal`, `low`, `lowest` | var; süreçle birlikte biter |
| `service.limits` | hizmet | `cpu_percent` 5…10000, `memory_mib` en az 64; en az biri | var; yeniden başlatınca biter |
| `service.start` | hizmet | – | var |
| `service.stop` | hizmet | – | var; yarıda kalan iş geri gelmez |
| `service.restart` | hizmet | – | yok |
| `startup.enable`, `startup.disable` | hizmet, uygulama | – | var |
| `wifi.power_save` | Wi-Fi kartı | `enabled` | var |
| `pci.runtime_pm` | PCI aygıtı | `control`: `on`, `auto` | var; yeniden başlatınca biter |

Komut, betik veya dosya çalıştıran bir işlem ve bunun için bir alan yoktur. Disk
biçimlendirme, veri silme, parola değiştirme, korumayı kapatma ve yazılım
yükleme katalogda bulunmaz. Oturumun, ağın veya girişin dayandığı hizmetler ile
bilgisayarı koruyan hizmetler plan adlarını yazsa bile hedef olarak reddedilir.

## `.ksdresult`

`counts` ve `steps` her adımın ne olduğunu söyler: `succeeded` (başarılı),
`failed` (başarısız), `skipped` (atlandı) veya `rejected` (kullanıcı reddetti);
nedeni, önceki ve sonraki değeri, komutu ve geri alınıp alınamayacağıyla.
`measurements` önceki ve sonraki ortalamaları tutar; sorunları `gone`
(görülmüyor), `continuing` (sürüyor), `new` (yeni) ve `undecided` (belirsiz)
olarak ayırır. Ölçülemeyen değer `null` olur, hiçbir zaman `0` olmaz.

`succeeded` adımın geçerli olduğunu söyler, sorunun çözüldüğünü söylemez. Bunu
yalnızca `measurements`, o da ölçülen süre için destekleyebilir.

## Başka programların geliştiricileri için

- Önce `format`, sonra `format_version` alanını okuyun.
- Rapordaki metinleri veri sayın. İçlerinde başka programların seçtiği adlar
  olabilir.
- `ksd-cli plan DOSYA` planı denetler ve ne yapacağını gösterir; hiçbir şeyi
  değiştirmez. Çıkış kodu bütün adımlar uygulanabiliyorsa `0`, bazıları
  uygulanamıyorsa `1`, dosya plan değilse `2` olur.
