//! Disks that make programs wait, and full ones.

use super::{culprit, unmeasured};
use crate::evidence::Evidence;
use crate::finding::{Certainty, Finding, Place, Report, Severity};
use crate::text::{megabytes_per_sec, ms, pct, text};

/// Share of time in which some program waited for a disk.
const WAITING: f64 = 0.2;
/// Above this, reading back swapped memory is a part of the waiting.
const SWAPPING: f64 = 5e6;
/// Solid state drives answer in well under a millisecond, hard disks in ten.
const SLOW_MS: f64 = 30.0;

pub fn check(e: &Evidence, r: &mut Report) {
    waiting(e, r);
    for d in &e.disks {
        let share = d.used as f64 / d.total.max(1) as f64;
        if d.total == 0 || share < 0.97 {
            continue;
        }
        let name = &d.name;
        r.findings.push(Finding {
            id: "disk-space",
            places: vec![Place::Disk(name.clone())],
            severity: Severity::Warning,
            problem: text!(l => format!("{name} neredeyse dolu"), format!("{name} is nearly full")),
            responsible: None,
            cause: text!("Diskte boş yer kalmamak üzere.", "The disk is about to run out of space."),
            certainty: Certainty::Proven,
            evidence: vec![text!(l => format!("Doluluk {}.", pct(l, share)), format!("{} used.", pct(l, share)))],
            impact: text!("Programlar dosya yazamaz; bazı diskler doldukça yavaşlar.", "Programs cannot write files; some drives slow down when full."),
            open: vec![],
            remedies: vec![text!("Büyük ve gereksiz dosyaları taşıyın ya da silin.", "Move or delete large files you do not need.")],
        });
    }
}

fn waiting(e: &Evidence, r: &mut Report) {
    let wait = match &e.pressure {
        Ok(p) => p.io,
        Err(w) => {
            return r.unmeasured.push(unmeasured(
                text!("Disk bekleme süresi", "Time spent waiting for disks"),
                *w,
            ));
        }
    };
    let slowest = e
        .disks
        .iter()
        .filter_map(|d| Some((d, d.latency_ms.get()?)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let slow = slowest.filter(|(_, m)| *m >= SLOW_MS);
    if wait.some < WAITING {
        r.fine.push(text!(l =>
            format!("Programlar sürenin {} kadarında disk bekledi.", pct(l, wait.some)),
            format!("Programs waited for a disk {} of the time.", pct(l, wait.some))));
        return;
    }
    let mut evidence = vec![text!(l =>
        format!("Sürenin {} kadarında en az bir iş disk bekledi.", pct(l, wait.some)),
        format!("At least one task waited for a disk {} of the time.", pct(l, wait.some)))];
    let busiest = slow.map(|(d, _)| d).or_else(|| {
        e.disks.iter().max_by(|a, b| {
            let k = |d: &ksd_olcum::disks::DiskInfo| d.busy_share.get().unwrap_or(0.0);
            k(a).total_cmp(&k(b))
        })
    });
    if let Some(d) = busiest {
        let name = &d.name;
        let speed = d.read_bps.get().unwrap_or(0.0) + d.write_bps.get().unwrap_or(0.0);
        evidence.push(match d.latency_ms.get() {
            Some(m) => text!(l =>
                format!("{name}: {}, istek başına {}.", megabytes_per_sec(l, speed), ms(l, m)),
                format!("{name}: {}, {} per request.", megabytes_per_sec(l, speed), ms(l, m))),
            None => text!(l => format!("{name}: {}.", megabytes_per_sec(l, speed)), format!("{name}: {}.", megabytes_per_sec(l, speed))),
        });
    }
    let device: f64 = e
        .disks
        .iter()
        .map(|d| d.read_bps.get().unwrap_or(0.0) + d.write_bps.get().unwrap_or(0.0))
        .sum();
    let total: f64 = e.programs.values().filter_map(|p| p.disk_bps).sum();
    let main = culprit(e, total, 0.5, |p| p.disk_bps.unwrap_or(0.0)).filter(|(_, b)| *b >= 1e6);
    if let Some((_, b)) = main {
        evidence.push(text!(l =>
            format!("Sorumlunun okuduğu ve yazdığı {}.", megabytes_per_sec(l, b)),
            format!("The responsible one reads and writes {}.", megabytes_per_sec(l, b))));
    }
    // Journal writes and other accounts' programs belong to nobody we can see.
    let most = main.as_ref().is_some_and(|(_, b)| *b >= device / 2.0);
    // Waiting for swapped memory shows up as waiting for a disk, but the kernel
    // does not say how much of it that was.
    let swap = e
        .memory
        .as_ref()
        .ok()
        .map(|m| m.swap_in_bps)
        .filter(|b| *b >= SWAPPING);
    let mut open = vec![text!(
        "Başka kullanıcıların süreçlerinin disk trafiği yetkisiz okunamaz.",
        "Disk traffic of other users' processes cannot be read without privileges."
    )];
    if let Some(b) = swap {
        evidence.push(text!(l =>
            format!("Aynı anda takastan {} geri okundu.", megabytes_per_sec(l, b)),
            format!("Meanwhile {} were read back from swap.", megabytes_per_sec(l, b))));
        open.push(text!("Beklemenin ne kadarının takastan, ne kadarının bu trafikten geldiği ölçülemedi.", "How much of the waiting came from swap and how much from this traffic could not be measured."));
    }
    r.findings.push(Finding {
        id: "disk-wait",
        places: busiest.map(|d| Place::Disk(d.name.clone())).into_iter().collect(),
        severity: if wait.full >= 0.3 { Severity::Serious } else { Severity::Warning },
        problem: text!("Programlar diski bekliyor", "Programs are waiting for the disk"),
        cause: match (&main, slow) {
            (Some(_), _) if !most => text!("Süreçlere bağlanabilen disk trafiğinin en büyük payı onun. Diskteki trafiğin geri kalanı, örneğin dosya sisteminin kendi kayıtları, bir sürece bağlanamadı.", "It has the largest share of the disk traffic that can be charged to a process. The rest, such as the file system's own records, could not be charged to one."),
            (Some(_), _) => text!("Disk trafiğinin çoğunu tek bir süreç ya da hizmet üretiyor.", "One process or service causes most of the disk traffic."),
            (None, Some(_)) => text!("Disk isteklere geç yanıt veriyor.", "The disk answers requests late."),
            _ => text!("Disk isteği yapan süreç belirlenemedi.", "The process behind the requests could not be identified."),
        },
        certainty: match (&main, slow) {
            (Some(_), _) if most && swap.is_none() => Certainty::Strong,
            (Some(_), _) => Certainty::Likely,
            (None, Some(_)) => Certainty::Likely,
            _ => Certainty::Unknown,
        },
        responsible: main.map(|(who, _)| who),
        evidence,
        impact: text!("Dosya açma, kaydetme ve program başlatma gecikir.", "Opening, saving and starting programs take longer."),
        open,
        remedies: vec![text!("Bu işi boş bir saate alın ya da disk önceliğini düşürün (ionice -c3).", "Run this work at a quiet time or lower its disk priority (ionice -c3).")],
    });
}
