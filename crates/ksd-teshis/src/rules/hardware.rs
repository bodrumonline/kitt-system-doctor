//! What the kernel recorded about devices. A record proves the event, never
//! the broken part.

use ksd_olcum::faults::{Class, Fault, Faults, Level};
use ksd_olcum::journal::{Event, Kind};
use ksd_olcum::schedule::local_time;

use super::unmeasured;
use crate::chain;
use crate::evidence::Evidence;
use crate::faults as texts;
use crate::finding::{Certainty, Finding, Report, Severity, UNRECOVERED};
use crate::text::{Lang, Text, text};

/// How long before an unexpected end its last faults are named.
const BEFORE_END: f64 = 900.0;

pub fn check(e: &Evidence, r: &mut Report) {
    if let Err(w) = &e.events {
        return r
            .unmeasured
            .push(unmeasured(text!("Çekirdek günlüğü", "Kernel log"), *w));
    }
    for kind in [Kind::DiskError, Kind::FilesystemError, Kind::Overheated] {
        let hits: Vec<&Event> = e.events().iter().filter(|x| x.kind == kind).collect();
        if !hits.is_empty() {
            r.findings.push(recorded(&kind, &hits));
        }
    }
    usb(e, r);
    match &e.faults {
        Ok(f) => faults(f, r),
        Err(w) => r.unmeasured.push(unmeasured(
            text!("Donanım ve sürücü olayları", "Device and driver events"),
            *w,
        )),
    }
}

fn faults(all: &Faults, r: &mut Report) {
    let mut groups: Vec<(Class, String, Vec<&Fault>)> = Vec::new();
    // A reset that answers a hang is told with the hang.
    let own = |f: &&Fault| f.class != Class::UncleanEnd && f.part_of.is_none();
    for f in all.grave().filter(own) {
        let subject = f.subject();
        match (groups.iter_mut()).find(|(c, s, _)| *c == f.class && *s == subject) {
            Some((.., v)) => v.push(f),
            None => groups.push((f.class, subject, vec![f])),
        }
    }
    let grave = groups.len();
    for (class, subject, v) in groups {
        r.findings.push(fault(class, &subject, &v, all));
    }
    let ends: Vec<&Fault> = (all.all.iter())
        .filter(|f| f.class == Class::UncleanEnd)
        .collect();
    if !ends.is_empty() {
        r.findings.push(unclean(&ends, all));
    }
    // Whether a program crashed beside a hang is only known if crashes are.
    if all.grave().any(texts::hung) {
        r.unmeasured.extend(all.gaps.iter().map(|g| texts::gap(*g)));
    }
    // Neither of these is a fault, but neither is it "nothing".
    let notes = all.all.iter().filter(|f| f.level == Level::Note).count();
    let unsorted = all.unsorted.len();
    if unsorted > 0 {
        r.unmeasured.push(text!(l =>
            format!("Çekirdek günlüğündeki {unsorted} hata kaydını bu program sınıflandıramıyor; önemli olup olmadıkları bilinmiyor. Sistem Hataları sayfasında görünürler."),
            format!("This program cannot classify {unsorted} error records of the kernel log; whether they matter is unknown. The System Errors page shows them.")));
    }
    if grave == 0 && ends.is_empty() {
        r.fine.push(if notes == 0 {
            text!(
                "Çekirdek günlüğünde bilinen bir donanım ya da sürücü arızası kaydı bulunmadı.",
                "No record of a known hardware or driver fault was found in the kernel log."
            )
        } else {
            text!(l =>
                format!("Çekirdek günlüğünde bilinen bir donanım ya da sürücü arızası bulunmadı; {notes} küçük uyarı var."),
                format!("No known hardware or driver fault was found in the kernel log; it has {notes} small warnings."))
        });
    }
}

fn fault(class: Class, subject: &str, hits: &[&Fault], all: &Faults) -> Finding {
    let about = texts::about_found(class, hits.iter().copied());
    let title = about.title;
    let level = hits.iter().map(|f| f.level).max().unwrap_or(Level::Note);
    let mut evidence = Vec::new();
    let newest: Vec<&&Fault> = hits.iter().rev().take(3).collect();
    for f in &newest {
        let (pattern, ended) = (texts::pattern(f.pattern), texts::ended(f));
        let (when, times) = (clock(f.first), texts::counted(&[*f]));
        let records = texts::number(f.records, "kayıt", "record");
        evidence.push(text!(l =>
            format!("{when} · {} · {}, {} · {}", pattern.get(l), times.get(l), records.get(l), ended.get(l)),
            format!("{when} · {} · {}, {} · {}", pattern.get(l), times.get(l), records.get(l), ended.get(l))));
        evidence.extend(texts::resets(&[**f]));
    }
    if let Some(h) = newest.first().and_then(|f| f.hardware.as_ref()) {
        evidence.push(texts::device(h));
    }
    // The record that decided it, which need not be the last one.
    let record = newest.first().and_then(|f| match f.moments.last() {
        Some(m) if f.gpu.is_some() => Some((m.at, &m.text)),
        _ => f.raw.last().map(|(at, m)| (*at, m)),
    });
    if let Some((at, m)) = record {
        evidence.push(Text::name(&format!("{} · {m}", clock(at))));
    }
    if let Some(who) = texts::affected(hits.iter().copied()) {
        evidence.push(text!(l =>
            format!("Etkilenen program: {}", who.get(l)),
            format!("Affected program: {}", who.get(l))));
    }
    evidence.extend(chain::crashes(hits, &all.links));
    let mut open = vec![text!(
        "Kayıt olayın olduğunu kanıtlar; hangi parçanın bozuk olduğunu göstermez.",
        "The record proves that it happened, not which part is faulty."
    )];
    if newest.iter().any(|f| !f.related.is_empty()) {
        open.push(text!(
            "Aynı dakikalarda başka olaylar da var; sıra neden-sonuç ilişkisini kanıtlamaz.",
            "There are other events in the same minutes; their order does not prove cause and effect."
        ));
    }
    let causes = |l: Lang| -> String {
        let all: Vec<&str> = about.causes.iter().map(|c| c.get(l)).collect();
        all.join("; ")
    };
    Finding {
        id: if texts::unrecovered(hits.iter().copied(), &all.boots) {
            UNRECOVERED
        } else {
            "kernel-record"
        },
        places: vec![],
        severity: if level >= Level::Serious {
            Severity::Serious
        } else {
            Severity::Warning
        },
        problem: match subject {
            "" => title,
            s => {
                text!(l => format!("{}: {s}", title.get(l)), format!("{}: {s}", title.get(l)))
            }
        },
        responsible: None,
        cause: text!(l =>
            format!("Kanıtlanmadı. Olabilecekler: {}.", causes(l)),
            format!("Not proven. It may be: {}.", causes(l))),
        certainty: Certainty::Unknown,
        evidence,
        impact: about.meaning,
        open,
        remedies: crate::remedy::texts(&about.remedies),
    }
}

/// "25.12. 14:03"
fn clock(at: f64) -> String {
    local_time(at).map_or(String::new(), |(_, mon, day, h, m, _)| {
        format!("{day:02}.{mon:02}. {h:02}:{m:02}")
    })
}

/// A record without its time could be taken for the present.
fn dated(x: &Event) -> Text {
    Text::name(&format!("{} · {}", clock(x.at), x.text))
}

/// The newest records. The latest stands in the first line, for that is all a
/// short view shows.
fn latest(head: Text, hits: &[&Event], most: usize) -> Vec<Text> {
    let mut lines: Vec<Text> = hits.iter().rev().take(most).map(|x| dated(x)).collect();
    if let Some(first) = lines.first_mut() {
        *first =
            text!(l => format!("{}: {}", head.tr, first.tr), format!("{}: {}", head.en, first.en));
    }
    lines
}

fn recorded(kind: &Kind, hits: &[&Event]) -> Finding {
    let (problem, impact, check) = match kind {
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
    let head = match hits.len() {
        1 => text!("1 kayıt", "1 record"),
        n => {
            text!(l => format!("{n} kayıt; en sonuncusu"), format!("{n} records; the latest"))
        }
    };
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
        evidence: latest(head, hits, 3),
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
        let head = text!(l => format!("{port} yuvasında {n} hata kaydı; en sonuncusu"), format!("{n} error records at port {port}; the latest"));
        r.findings.push(Finding {
            id: "usb",
            places: vec![],
            severity: Severity::Note,
            problem: text!(l => format!("{port} yuvasındaki USB aygıtı tanınamadı"), format!("The USB device at port {port} could not be set up")),
            responsible: None,
            cause: text!("Aygıt bilgisayarın ilk sorularına yanıt vermedi.", "The device did not answer the computer's first questions."),
            certainty: Certainty::Unknown,
            evidence: latest(head, &hits, 2),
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

fn unclean(ends: &[&Fault], all: &Faults) -> Finding {
    let about = texts::about(Class::UncleanEnd);
    let n = ends.len();
    let mut evidence = vec![
        text!(l => format!("Kapanış kaydı olmayan {n} yeniden başlama."), format!("{n} restarts without a shutdown record.")),
    ];
    for end in ends.iter().rev().take(2) {
        let (last, next) = (clock(end.first), end.raw.last().map_or(end.first, |r| r.0));
        let next = clock(next);
        evidence.push(text!(l =>
            format!("Son kayıt {last}, sonraki açılış {next}."),
            format!("Last record {last}, next start {next}.")));
        let before = |f: &&Fault| {
            f.boot == end.boot
                && f.class != Class::UncleanEnd
                && f.level > Level::Note
                && end.first - f.last <= BEFORE_END
        };
        for f in all.all.iter().filter(before) {
            let line = texts::line(f);
            evidence.push(text!(l =>
                format!("Bitişten önceki 15 dakikada: {}", line.get(l)),
                format!("In the 15 minutes before the end: {}", line.get(l))));
        }
    }
    Finding {
        id: "unclean-end",
        places: vec![],
        severity: Severity::Warning,
        problem: about.title,
        responsible: None,
        cause: about.meaning,
        certainty: Certainty::Unknown,
        evidence,
        impact: text!(
            "Kaydedilmemiş iş kaybolur, dosya sistemi zarar görebilir.",
            "Unsaved work is lost and the file system may be damaged."
        ),
        open: vec![text!(
            "Elektrik kesintisi, güç tuşu, donma ve ani çökme günlükte aynı görünür. Bitişten önceki olaylar neden olduğunu kanıtlamaz.",
            "A power cut, the power button, a freeze and a sudden crash look the same in the journal. Events before the end do not prove that they caused it."
        )],
        remedies: crate::remedy::texts(&about.remedies),
    }
}
