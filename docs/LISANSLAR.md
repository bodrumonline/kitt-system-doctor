# Lisanslar ve atıflar

Denetim: 25 Aralık 2026, `Cargo.lock` içindeki sürümlerle, Linux derlemesi için.

## Bu ürün

MIT. [LICENSE](../LICENSE) rproc'un özgün metnidir ve değiştirilmedi: *Copyright (c) 2026 Trystan Sarrade*. MIT, bu bildirimin her kopyada kalmasını ister. Kökeni ve değişikliklerin telifi: [NOTICE.md](../NOTICE.md).

Mission Center ve Magpie (GPL-3.0) yalnız ölçüm karşılaştırmasında kullanıldı. Kod ya da çeviri metni alınmadı.

## Bağlı bileşenler

Uygulamaya 367 paket bağlanıyor. Tam liste, seçilen lisanslar ve telif bildirimleri: [THIRD-PARTY-LICENSES.txt](../THIRD-PARTY-LICENSES.txt).

| Lisans | Paket |
|---|---|
| MIT | 309 |
| Unicode-3.0 | 22 |
| BSD-3-Clause, BSD-2-Clause | 14 |
| Slint Royalty-free 2.0 | 9 |
| Apache-2.0 | 8 |
| Zlib, ISC | 3 |
| Birden çok lisans birlikte (MIT ve Unicode-3.0, Apache-2.0 ve MIT) | 2 |

- Birden çok lisans sunan pakette MIT seçildi. Yalnız GPL ile kullanılabilen paket yok.
- 13 paket lisans dosyası taşımıyor. Hepsi MIT bildiriyor; adları ve yazarları dosyada yazıyor.
- Bağımlılık değişince `scripts/third_party.py` yeniden çalıştırılır. Betik, kabul edilmeyen bir lisans görürse durur.

## Slint

Slint üç lisans sunuyor: GPL-3.0, Royalty-free 2.0 ve ticari. Royalty-free kullanılıyor; metni 1.16.1 paketinden okundu. Koşulları:

- `AboutSlint` bileşeni bir "Hakkında" ekranında gösterilir **ya da** indirme sayfasına Slint rozeti konur. 0.8.0-beta.1'e kadar bileşen Hakkında kartındaydı; 0.8.0-beta.2'den beri rozet kullanılıyor: `README.md` ve `README.tr.md` sonunda, kullanılan teknolojiler ve üçüncü taraf lisansları bölümünde. Rozet kalkarsa ya da bileşensiz bir paket rozetsiz bir sayfadan dağıtılırsa lisans koşulu bozulur. Rozetin resmi (`img/MadeWithSlint-logo-whitebg.png`, CC BY-ND 4.0) değiştirilmez.
- Masaüstü, mobil ve web uygulaması içindir; gömülü sistemler kapsam dışıdır.
- Slint tek başına dağıtılamaz, programlama arayüzü dışarı açılamaz.

## Yazı tipi

Slint'in yazılımsal çizimi, yazı şekillerini derleme sırasında bilgisayardaki varsayılan yazı tipinden alıp uygulamaya gömer. Bu bilgisayarda bu yazı tipi Noto Sans (SIL Open Font License 1.1; uygulamaya gömülmesine izin verir). Dağıtılan paket hangi bilgisayarda derlenirse derlensin Noto Sans ile yapılır: `packaging/deb/build.sh` yazı tipini sabitler, OFL metnini ve telif satırını pakete koyar. PDF raporları için `crates/ksd-rapor/font/` altında Noto Sans'ın azaltılmış bir kopyası bulunur (`scripts/pdf_font.py` üretir); aynı lisans geçerlidir ve OFL raporların içine gömülmesine izin verir.

## Dağıtım

`LICENSE`, `NOTICE.md` ve `THIRD-PARTY-LICENSES.txt` kaynakla birlikte kalır. DEB paketi lisans metinlerini `/usr/share/doc/kitt-system-doctor/` altına koyar.
