# Geliştirme yol haritası

Temel kurallar: [MIMARI-KARAR.md](MIMARI-KARAR.md). Süre tahmini verilmez.

## Var olanlar

Ölçüm katmanı, kurala dayalı teşhis, ağ merkezi, donanım sayfaları, onaylı işlemler, komut satırı, Türkçe ve İngilizce, ilk DEB paketi.

## Sıradaki adaylar

- **Mikro takılma ölçümü** ([CULPRIT-KARSILASTIRMA.md](CULPRIT-KARSILASTIRMA.md)): teşhis sırasında zamanlayıcı gecikmesi. Culprit'ten kod alınmaz (GPL-3.0).
- **Temiz sistemlerde kurulum sınaması**, ardından RPM ve Arch paketi ([DAGITIM-RAPORU.md](DAGITIM-RAPORU.md)).
- UDP/QUIC sayacını gerçek tarayıcı trafiğiyle karşılaştırmak ([YETKILI-OLCUM-TEST-PLANI.md](YETKILI-OLCUM-TEST-PLANI.md)).
- Wi-Fi güç tasarrufu kuralını gerçek radyoda doğrulamak.
- NVIDIA, Intel, SATA ve dizüstü piliyle gerçek sınama ([DONANIM-UYUMLULUGU.md](DONANIM-UYUMLULUGU.md)).
- Eylemden sonra tek tıkla geri alma; Cron satırlarını düzenleme.
- İsteğe bağlı, boyutu sınırlı olay geçmişi; varsayılan kapalı.

## Yayın kabulü

Temiz bir Ubuntu ve Debian kurulumunda çalışır, kapanışta iz bırakmaz, 8 saatlik koşuda RAM artışı 10 MB altındadır.
