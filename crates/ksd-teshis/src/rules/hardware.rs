//! What the kernel recorded about devices. A record proves the event, never
//! the broken part.

use ksd_olcum::journal::{Event, Kind};
use ksd_olcum::schedule::local_time;

use super::unmeasured;
use crate::evidence::Evidence;
use crate::finding::{Certainty, Finding, Report, Severity};
use crate::text::{Text, text};

pub fn check(e: &Evidence, r: &mut Report) {
    if let Err(w) = &e.events {
        return r
            .unmeasured
            .push(unmeasured(text!("Çekirdek günlüğü", "Kernel log"), *w));
    }
    let before = r.findings.len();
    for kind in [
        Kind::HardwareError,
        Kind::Lockup,
        Kind::DiskError,
        Kind::FilesystemError,
        Kind::GpuFault,
        Kind::Overheated,
    ] {
        let hits: Vec<&Event> = e.events().iter().filter(|x| x.kind == kind).collect();
        if !hits.is_empty() {
            r.findings.push(recorded(&kind, &hits));
        }
    }
    usb(e, r);
    if let Some(n) = unclean_ends(e.events()) {
        r.findings.push(unclean(n));
    }
    if r.findings.len() == before {
        r.fine.push(text!(
            "Çekirdek günlüğünde donanım ya da sürücü hatası yok.",
            "The kernel log has no hardware or driver errors."
        ));
    }
}

/// "25.12. 14:03 · …": a record without its time could be taken for the present.
fn dated(x: &Event) -> Text {
    let at = local_time(x.at).map_or(String::new(), |(_, mon, day, h, m, _)| {
        format!("{day:02}.{mon:02}. {h:02}:{m:02} · ")
    });
    Text::name(&format!("{at}{}", x.text))
}

fn recorded(kind: &Kind, hits: &[&Event]) -> Finding {
    let (problem, impact, check) = match kind {
        Kind::HardwareError => (
            text!(
                "İşlemci ya da PCIe aygıtı donanım hatası bildirdi",
                "The processor or a PCIe device reported a hardware error"
            ),
            text!(
                "Düzeltilen hatalar yalnız yavaşlatır; düzeltilemeyenler çökme yaratır.",
                "Corrected errors only cost time; uncorrected ones cause crashes."
            ),
            text!(
                "Hız aşırtma ve bellek profili (EXPO/XMP) açıksa kapatıp gözleyin; bellek testi yapın.",
                "Turn off overclocking and memory profiles (EXPO/XMP) and watch; run a memory test."
            ),
        ),
        Kind::Lockup => (
            text!(
                "Çekirdek ilerlemeyen bir iş ya da çekirdek bildirdi",
                "The kernel reported a task or core that made no progress"
            ),
            text!(
                "Sistem o sırada kısmen ya da tamamen donmuştur.",
                "The system was partly or completely frozen at that time."
            ),
            text!(
                "Kayıtta adı geçen sürücü ya da sürece bakın.",
                "Look at the driver or process named in the record."
            ),
        ),
        Kind::DiskError => (
            text!(
                "Bir disk okuma ya da yazma hatası verdi",
                "A disk reported a read or write error"
            ),
            text!(
                "Dosyalar zarar görebilir; program disk beklerken donabilir.",
                "Files may be damaged; programs may freeze while waiting."
            ),
            text!(
                "Önce yedek alın, sonra diskin SMART değerlerine ve kablosuna bakın.",
                "Back up first, then check the disk's SMART values and its cable."
            ),
        ),
        Kind::FilesystemError => (
            text!(
                "Dosya sisteminde hata kaydı var",
                "The file system reported an error"
            ),
            text!(
                "Disk salt okunur olabilir; programlar kaydedemez.",
                "The disk may become read-only; programs cannot save."
            ),
            text!(
                "Önce yedek alın, sonra disk bağlı değilken fsck çalıştırın.",
                "Back up first, then run fsck while the disk is not mounted."
            ),
        ),
        Kind::GpuFault => (
            text!(
                "Ekran kartı sürücüsü yanıt alamadı ya da kartı yeniden başlattı",
                "The graphics driver got no answer or reset the card"
            ),
            text!(
                "Ekran birkaç saniye donar; kartı kullanan programlar kapanabilir.",
                "The screen freezes for seconds; programs that use the card may close."
            ),
            text!(
                "Hangi programda olduğuna bakın; sürücü ve çekirdek güncellemesini deneyin.",
                "Note which program was running; try a driver and kernel update."
            ),
        ),
        _ => (
            text!(
                "Çekirdek aşırı ısınma bildirdi",
                "The kernel reported overheating"
            ),
            text!(
                "Donanım kendini korumak için yavaşlar.",
                "The hardware slows down to protect itself."
            ),
            text!(
                "Soğutmayı ve hava akışını kontrol edin.",
                "Check the cooling and the airflow."
            ),
        ),
    };
    let n = hits.len();
    let mut evidence = vec![
        text!(l => format!("{n} kayıt; en sonuncuları:"), format!("{n} records; the latest:")),
    ];
    evidence.extend(hits.iter().rev().take(3).map(|x| dated(x)));
    Finding {
        id: "kernel-record",
        places: vec![],
        severity: if *kind == Kind::Overheated {
            Severity::Warning
        } else {
            Severity::Serious
        },
        problem,
        responsible: None,
        cause: text!(
            "Kayıt olayın olduğunu kanıtlar; hangi parçanın bozuk olduğunu göstermez.",
            "The record proves that it happened, not which part is faulty."
        ),
        certainty: Certainty::Unknown,
        evidence,
        impact,
        open: vec![text!(
            "Aynı kaydı bozuk parça, kablo, güç, sürücü hatası ya da ayar üretebilir.",
            "A faulty part, a cable, the power supply, a driver bug or a setting can all cause the same record."
        )],
        remedies: vec![check],
    }
}

fn usb(e: &Evidence, r: &mut Report) {
    let mut ports: Vec<(&str, Vec<&Event>)> = Vec::new();
    for x in e.events().iter().filter(|x| x.kind == Kind::UsbError) {
        // `5-2` and `5-2.2` are messages about the same socket.
        match ports
            .iter_mut()
            .find(|(p, _)| x.device.starts_with(p) || p.starts_with(x.device.as_str()))
        {
            Some((_, v)) => v.push(x),
            None => ports.push((&x.device, vec![x])),
        }
    }
    for (port, hits) in ports.into_iter().filter(|(_, v)| v.len() >= 3) {
        let n = hits.len();
        let mut evidence = vec![
            text!(l => format!("{port} yuvasında {n} hata kaydı:"), format!("{n} error records at port {port}:")),
        ];
        evidence.extend(hits.iter().rev().take(2).map(|x| dated(x)));
        r.findings.push(Finding {
            id: "usb",
            places: vec![],
            severity: Severity::Note,
            problem: text!(l => format!("{port} yuvasındaki USB aygıtı tanınamadı"), format!("The USB device at port {port} could not be set up")),
            responsible: None,
            cause: text!("Aygıt bilgisayarın ilk sorularına yanıt vermedi.", "The device did not answer the computer's first questions."),
            certainty: Certainty::Unknown,
            evidence,
            impact: text!("O aygıt çalışmaz; diğer USB aygıtları bu kayıttan etkilenmiş sayılmaz.", "That device does not work; the record says nothing against other USB devices."),
            open: vec![text!("Aygıtın adı alınamadığı için ne olduğu bilinmiyor. Aygıt, kablo, çoklayıcı ya da yuva aynı kaydı üretir.", "Its name was never received, so it is unknown what it is. The device, cable, hub or socket can all cause this.")],
            remedies: vec![text!("Aygıtı kabloyu değiştirerek ve doğrudan bilgisayara takarak deneyin.", "Try another cable and a socket directly on the computer.")],
        });
    }
}

/// Starts that were not preceded by an orderly shutdown.
pub fn unclean_ends(events: &[Event]) -> Option<usize> {
    let mut orderly = true;
    let mut n = 0;
    // The first start on record has an unknown past.
    let mut seen = false;
    for x in events {
        match x.kind {
            Kind::Boot => {
                n += usize::from(seen && !orderly);
                (seen, orderly) = (true, false);
            }
            Kind::ShutdownBegun => orderly = true,
            _ => {}
        }
    }
    (n > 0).then_some(n)
}

fn unclean(n: usize) -> Finding {
    Finding {
        id: "unclean-end",
        places: vec![],
        severity: Severity::Warning,
        problem: text!(
            "Sistem düzgün kapanmadan yeniden başladı",
            "The system restarted without shutting down"
        ),
        responsible: None,
        cause: text!(
            "Günlük kapanış başlamadan kesiliyor.",
            "The journal ends before a shutdown began."
        ),
        certainty: Certainty::Unknown,
        evidence: vec![
            text!(l => format!("Kapanış kaydı olmayan {n} yeniden başlama."), format!("{n} restarts without a shutdown record.")),
        ],
        impact: text!(
            "Kaydedilmemiş iş kaybolur, dosya sistemi zarar görebilir.",
            "Unsaved work is lost and the file system may be damaged."
        ),
        open: vec![text!(
            "Elektrik kesintisi, güç tuşu, donma ve ani çökme günlükte aynı görünür.",
            "A power cut, the power button, a freeze and a sudden crash look the same in the journal."
        )],
        remedies: vec![text!(
            "O anda ne yaptığınızı ve ekranda ne olduğunu not edin; tekrarında karşılaştırın.",
            "Note what you were doing and what the screen showed, and compare if it happens again."
        )],
    }
}
