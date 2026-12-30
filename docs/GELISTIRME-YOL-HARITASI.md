# Geliştirme yol haritası

Temel kurallar: [MIMARI-KARAR.md](MIMARI-KARAR.md). Süre tahmini verilmez.

## Var olanlar

Ölçüm katmanı, kurala dayalı teşhis, ağ merkezi, donanım sayfaları, onaylı işlemler, komut satırı, Türkçe ve İngilizce, ilk DEB paketi.

## Sonraki sürümde düzeltilecek küçük kusurlar

0.8.0-beta.1 sınanırken görüldü; ikisi de 0.7.0-beta.1'de de vardı. Ölçümü ve teşhisi etkilemezler.

- **Yenileme hızı saklanmıyor.** Ayarlar sayfasında seçilen hız program kapanınca unutulur; öteki ayarlar saklanır (`ksd-arayuz/src/ui/settings.rs`).
- **Geçmiş dosya sistemi olayının kısa özeti yarım kalıyor.** Özet iki noktada kesilir ve "2 kayıt; en sonuncuları" diye biter; kayıtlar yalnızca ayrıntıda görünür (`ksd-teshis/src/rules/hardware.rs`).

## Sıradaki adaylar

- **Mikro takılma ölçümü** ([CULPRIT-KARSILASTIRMA.md](CULPRIT-KARSILASTIRMA.md)): teşhis sırasında zamanlayıcı gecikmesi. Culprit'ten kod alınmaz (GPL-3.0).
- **Debian 12 ve Ubuntu 22.04 üzerinde kurulum sınaması**, ardından RPM ve Arch paketi ([DAGITIM-RAPORU.md](DAGITIM-RAPORU.md)).
- UDP/QUIC sayacını gerçek tarayıcı trafiğiyle karşılaştırmak ([YETKILI-OLCUM-TEST-PLANI.md](YETKILI-OLCUM-TEST-PLANI.md)).
- Wi-Fi güç tasarrufu kuralını gerçek radyoda doğrulamak.
- NVIDIA, Intel, SATA ve dizüstü piliyle gerçek sınama ([DONANIM.md](tr/DONANIM.md)).
- Eylemden sonra tek tıkla geri alma; Cron satırlarını düzenleme.
- İsteğe bağlı, boyutu sınırlı olay geçmişi; varsayılan kapalı.

## Yayın kabulü

- Temiz Ubuntu 26.04 kurulumunda çalışır, kaldırınca iz bırakmaz: **görüldü** (sanal makine).
- Temiz Debian kararlı sürümünde aynısı: denenmedi; Debian testing tabanlı Kali'de görüldü.
- 8 saatlik koşuda RAM artışı 10 MB altındadır: denenmedi. Kararlı sürümden önce gerekir.
