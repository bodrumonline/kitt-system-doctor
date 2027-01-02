//! How much an incident matters, by what it did: lost data, a session that
//! ended, a device that did not recover, repetition, or no effect at all.
//! Every level comes with its reasons.

use std::collections::HashMap;

use ksd_olcum::faults::limits::OFTEN;
use ksd_olcum::faults::{Class, Fault, Outcome};
use ksd_olcum::journal::Kind;
use ksd_olcum::records::Record;

use super::sort::Topic;
use super::{Context, Group, desktop};
use crate::faults as texts;
use crate::text::{Text, text};

pub(super) const NOTE: u8 = 0;
pub(super) const WARNING: u8 = 1;
pub(super) const SERIOUS: u8 = 2;

/// Most occurrences within one start, counted as for the whole incident.
fn often(g: &Group, own: &[Fault]) -> usize {
    let mut by_boot: HashMap<&str, usize> = HashMap::new();
    for f in own {
        *by_boot.entry(f.boot.as_str()).or_default() += f.times;
    }
    if own.is_empty() {
        let mut hits: HashMap<&str, Vec<&Record>> = HashMap::new();
        for r in &g.hits {
            hits.entry(r.boot.as_str()).or_default().push(r);
        }
        for (boot, hits) in hits {
            by_boot.insert(boot, super::times(&g.topic, &hits));
        }
    }
    by_boot.into_values().max().unwrap_or(0)
}

/// Level and reasons; `base` is what this kind of event weighs by itself.
pub(super) fn of(
    g: &Group,
    c: &Context,
    base: u8,
    own: &[Fault],
    unrecovered: bool,
) -> (u8, Vec<Text>) {
    let refs: Vec<&Fault> = own.iter().collect();
    if texts::harmless(&refs) {
        return (
            NOTE,
            vec![text!(
                "Görünen bir etkisi yok: aygıt çalıştı, ardından hata yazılmadı.",
                "It has no visible effect: the device worked, and no error followed."
            )],
        );
    }
    let mut level = base;
    let mut why = Vec::new();
    match &g.topic {
        Topic::Kernel(Kind::DiskError | Kind::FilesystemError)
        | Topic::Fault(Class::Nvme | Class::MemoryError) => why.push(text!(
            "Veri kaybına yol açabilen bir hata türü. Kaybın olduğu ölçülmedi.",
            "A kind of error that can cost data. That any was lost was not measured."
        )),
        Topic::UncleanEnd => why.push(text!(
            "Sistem düzgün kapanmadı; o anda kaydedilmemiş iş kaybolmuş olabilir.",
            "The system was not shut down in order; work that was not saved may be lost."
        )),
        _ => {}
    }
    let sessions = (g.hits.iter()).filter(|r| desktop::ended_session(r, c));
    let sessions = sessions.count();
    if sessions > 0 {
        level = SERIOUS;
        let s = if sessions == 1 { "" } else { "s" };
        why.push(text!(l =>
            format!("Oturum kapandı ({sessions} kez); açık programlardaki kaydedilmemiş iş kaybolmuş olabilir."),
            format!("The session ended ({sessions} time{s}); work not saved in open programs may be lost.")));
    }
    if unrecovered {
        level = SERIOUS;
        why.push(text!(
            "Aygıt bu açılışta kurtarılamadı.",
            "The device was not recovered in this start."
        ));
    } else if base == SERIOUS && own.last().is_some_and(|f| f.outcome == Outcome::Recovered) {
        why.push(text!(
            "Aygıt yanıt vermedi; sonradan kurtarıldı.",
            "The device did not answer; it was recovered later."
        ));
    } else if base == SERIOUS && !own.is_empty() {
        why.push(text!(
            "Aygıt ya da çekirdek işini sürdüremedi.",
            "The device or the kernel could not go on with its work."
        ));
    }
    let most = often(g, own);
    if most >= OFTEN {
        // What was weighed by its signs has its level from there.
        if level == NOTE && own.iter().all(|f| f.harm.is_none()) {
            level = WARNING;
        }
        why.push(text!(l =>
            format!("Tek açılışta {most} kez yinelendi."),
            format!("It repeated {most} times within one start.")));
    }
    if sessions == 0 {
        match &g.topic {
            Topic::Crash(_) => why.push(text!(
                "Program sonlandı; içindeki kaydedilmemiş iş kaybolmuş olabilir.",
                "The program ended; work in it that was not saved may be lost."
            )),
            Topic::Unit | Topic::Dependent | Topic::Temporary => why.push(text!(
                "Bir hizmet işini yapamadı; etkisi o hizmetle sınırlı görünüyor.",
                "A service could not do its work; the effect seems limited to it."
            )),
            _ => {}
        }
    }
    if why.is_empty() {
        why.push(match level {
            NOTE => text!(
                "Kayıtta belirgin bir etki yok. Zararsız olduğu da gösterilmedi.",
                "The records show no clear effect. That it is harmless is not shown either."
            ),
            _ => text!(
                "Aygıtın, sürücünün ya da programın işini etkileyebilen bir hata.",
                "An error that can affect the work of the device, driver or program."
            ),
        });
    }
    (level, why)
}
