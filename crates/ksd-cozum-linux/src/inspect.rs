//! Steps that only look: measurements, one process, one service.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ksd_cozum::Say;
use ksd_cozum::engine::{Did, Trouble};
use ksd_cozum::result::{Fate, Measured};
use ksd_eylem::priority;
use ksd_olcum::processes::{ProcId, ProcessScanner};
use ksd_olcum::reading::{Lang, Why};
use ksd_olcum::service_detail;
use ksd_olcum::services::ServiceScope;
use ksd_olcum::unit_state;
use ksd_rapor::build::{self, Area, Choice};
use ksd_rapor::doc::{Kind, Unit};
use ksd_rapor::gather::{self, Plan, Progress, Raw, Stop, gather};
use ksd_rapor::read::{self, Old};
use ksd_rapor::words::moment;
use ksd_rapor::write::{self, Format};
use ksd_teshis::text::ms;

use crate::machine::{Linux, mib, present};
use crate::undo;

/// Values a list of results shows; the file has all of them.
const LINES: usize = 16;

/// Measures, unless `stop` is set meanwhile.
pub(crate) fn gathered(plan: Plan, stop: &AtomicBool, progress: &Progress) -> Result<Raw, Stop> {
    thread::scope(|s| {
        let run = s.spawn(|| gather(plan, progress));
        while !run.is_finished() {
            if stop.load(Ordering::Relaxed) {
                progress.cancel();
            }
            thread::sleep(Duration::from_millis(50));
        }
        run.join().unwrap_or(Err(Stop::Cancelled))
    })
}

pub(crate) fn plan(seconds: u32, latency: bool, gpu: bool) -> Plan {
    Plan {
        seconds: Some(seconds),
        latency,
        // Only so that errors of the log that go on now are found.
        log_secs: 3600.0,
        gpu,
        window: None,
    }
}

/// The measurement in the form that can be compared with another one.
pub(crate) fn kept(raw: &Raw, lang: Lang, anonymous: bool) -> Option<Old> {
    let choice = Choice {
        kind: Kind::Custom,
        areas: vec![Area::Problems, Area::Load, Area::Network, Area::Errors],
        lang,
        anonymous,
    };
    let json = write::write(&build::build(raw, &choice), Format::Json);
    read::report(std::str::from_utf8(&json).ok()?).ok()
}

fn stopped(s: Stop) -> (Trouble, Say) {
    match s {
        Stop::Cancelled => (
            Trouble::Cancelled,
            Say::new("Kullanıcı durdurdu.", "Stopped by the user."),
        ),
        Stop::Slept => (
            Trouble::Failed,
            Say::new(
                "Bilgisayar ölçüm sırasında uyudu.",
                "The computer slept during the measurement.",
            ),
        ),
    }
}

fn unreadable() -> (Trouble, Say) {
    (
        Trouble::Failed,
        Say::new("Ölçüm okunamadı.", "The measurement could not be read."),
    )
}

fn going_on(o: &Old) -> impl Iterator<Item = &str> {
    (o.items.iter())
        .filter(|i| i.state == "now" || i.state == "at-limit")
        .map(|i| i.title.as_str())
}

/// The differences of two measurements, the plainest first.
pub fn differences(m: &Measured, l: Lang) -> Vec<Say> {
    let mut out = Vec::new();
    for x in &m.metrics {
        let (Some(a), Some(b), Some(u)) = (x.before, x.after, Unit::from_id(&x.unit)) else {
            continue;
        };
        out.push(Say::same(format!(
            "{}: {} → {}",
            x.label,
            u.text(l, a),
            u.text(l, b)
        )));
    }
    out.truncate(LINES);
    for p in &m.problems {
        let (tr, en) = match p.fate {
            Fate::Gone => (
                "İkinci ölçümde görülmedi",
                "Not seen in the second measurement",
            ),
            Fate::Continuing => ("Sürüyor", "Continues"),
            Fate::New => ("Yeni", "New"),
            Fate::Undecided => ("Karar verilemedi", "Undecided"),
        };
        out.push(Say::new(
            format!("{tr}: {}", p.title),
            format!("{en}: {}", p.title),
        ));
    }
    out
}

impl Linux {
    pub(crate) fn measure(&self, seconds: u32, stop: &AtomicBool) -> Did {
        let raw = gathered(plan(seconds, false, self.gpu), stop, &Progress::default());
        let raw = raw.map_err(stopped)?;
        let old = kept(&raw, self.lang, false).ok_or_else(unreadable)?;
        let mut out: Vec<Say> = (old.metrics.iter())
            .filter_map(|m| {
                let (mean, _) = m.mean.as_ref().ok()?;
                Some(Say::same(format!(
                    "{}: {}",
                    m.label,
                    m.unit.text(self.lang, *mean)
                )))
            })
            .take(LINES)
            .collect();
        let problems: Vec<Say> = going_on(&old)
            .map(|p| Say::new(format!("Şu anda: {p}"), format!("Now: {p}")))
            .collect();
        if problems.is_empty() {
            out.push(Say::new(
                "Şu anda süren bir sorun bulunmadı.",
                "No problem was found to be going on now.",
            ));
        }
        out.extend(problems);
        Ok(out)
    }

    pub(crate) fn compare(&self, stop: &AtomicBool) -> Did {
        let before = self.baseline.as_ref().ok_or_else(unreadable)?;
        let seconds = before.secs.round() as u32;
        let raw = gathered(plan(seconds, false, self.gpu), stop, &Progress::default());
        let after = kept(&raw.map_err(stopped)?, self.lang, false).ok_or_else(unreadable)?;
        Ok(differences(
            &ksd_rapor::compare::measured(before, &after),
            self.lang,
        ))
    }

    pub(crate) fn network(&self, stop: &AtomicBool) -> Did {
        let raw = gathered(plan(gather::BRIEF, true, false), stop, &Progress::default());
        let raw = raw.map_err(stopped)?;
        let l = self.lang;
        let mut out = Vec::new();
        let missing = |w: Why| (w.text(Lang::Tr), w.text(Lang::En));
        let a = &raw.answers;
        for (tr, en, r) in [
            ("Yönlendirici", "Router", &a.gateway),
            ("İnternet", "Internet", &a.internet),
        ] {
            out.push(match r {
                Some(Ok(x)) if x.received > 0 => {
                    let v = format!("{} ({}/{})", ms(l, x.median_ms), x.received, x.sent);
                    Say::new(format!("{tr}: {v}"), format!("{en}: {v}"))
                }
                Some(Ok(x)) => Say::new(
                    format!("{tr}: yanıt yok (0/{})", x.sent),
                    format!("{en}: no answer (0/{})", x.sent),
                ),
                Some(Err(w)) => {
                    let (a, b) = missing(*w);
                    Say::new(
                        format!("{tr}: ölçülemedi ({a})"),
                        format!("{en}: not measured ({b})"),
                    )
                }
                None => Say::new(format!("{tr}: ölçülemedi"), format!("{en}: not measured")),
            });
        }
        for d in &a.dns {
            out.push(match d {
                Ok(d) => {
                    let time = d.median_ms.map_or("—".into(), |v| ms(l, v));
                    let v = format!("{}: {time} ({}/{})", d.address, d.answered, d.sent);
                    Say::new(format!("DNS sunucusu {v}"), format!("Name server {v}"))
                }
                Err(w) => {
                    let (a, b) = missing(*w);
                    Say::new(
                        format!("DNS ölçülemedi ({a})"),
                        format!("DNS not measured ({b})"),
                    )
                }
            });
        }
        if let Some(old) = kept(&raw, l, false) {
            let net = |k: &&str| k.starts_with("net") || k.starts_with("dns");
            let titles = (old.items.iter()).filter(|i| i.state == "now" && net(&i.key.as_str()));
            out.extend(
                titles.map(|i| {
                    Say::new(format!("Şu anda: {}", i.title), format!("Now: {}", i.title))
                }),
            );
        }
        Ok(out)
    }
}

pub(crate) fn process(id: ProcId) -> Did {
    let gone = || {
        (
            Trouble::Failed,
            Say::new("Süreç sona erdi.", "The process has ended."),
        )
    };
    let mut scanner = ProcessScanner::new();
    scanner.scan(true);
    thread::sleep(Duration::from_secs(1));
    let all = scanner.scan(true);
    let p = all.iter().find(|p| p.id() == id).ok_or_else(gone)?;
    let mut out = vec![Say::new(
        format!("{} (PID {}), kullanıcı {}", p.name, p.pid, p.user),
        format!("{} (PID {}), user {}", p.name, p.pid, p.user),
    )];
    let cpu = p.cpu_pct.get();
    let number = |v: Option<f32>, l| match v {
        Some(v) => ksd_rapor::words::percent(l, f64::from(v)),
        None if l == Lang::Tr => "ölçülemedi".into(),
        None => "not measured".into(),
    };
    out.push(Say::new(
        format!("İşlemci (bütün işlemciye göre): {}", number(cpu, Lang::Tr)),
        format!("Processor (of the whole): {}", number(cpu, Lang::En)),
    ));
    out.push(Say::new(
        format!("Bellek: {}, iş parçacığı: {}", mib(p.mem_bytes), p.threads),
        format!("Memory: {}, threads: {}", mib(p.mem_bytes), p.threads),
    ));
    if let Some(parent) = p.parent.and_then(|x| all.iter().find(|q| q.pid == x)) {
        let who = format!("{} (PID {})", parent.name, parent.pid);
        out.push(Say::new(
            format!("Başlatan: {who}"),
            format!("Started by: {who}"),
        ));
    }
    if let Some((unit, _)) = ksd_olcum::lineage::unit_of(p.pid) {
        out.push(Say::new(format!("Birim: {unit}"), format!("Unit: {unit}")));
    }
    out.push(Say::new(
        format!("Başlangıç: {}", moment(p.start_time as f64)),
        format!("Started: {}", moment(p.start_time as f64)),
    ));
    if let Some(v) = priority::read(id)
        .ok()
        .and_then(|t| t.get(&(id.pid as i32)).copied())
    {
        out.push(undo::io_text(v));
    }
    Ok(out)
}

pub(crate) fn service(name: &str, scope: &ServiceScope) -> Did {
    use ksd_eylem::service::Property;
    let s = unit_state::read(name, scope).map_err(|w| {
        (
            Trouble::Failed,
            Say::new(
                format!("Hizmet okunamadı: {}", w.text(Lang::Tr)),
                format!("The service could not be read: {}", w.text(Lang::En)),
            ),
        )
    })?;
    let mut out = vec![Say::new(
        format!(
            "Durum: {} ({}), otomatik başlatma: {}",
            s.active, s.sub, s.file
        ),
        format!(
            "State: {} ({}), automatic start: {}",
            s.active, s.sub, s.file
        ),
    )];
    if let Some(m) = s.memory {
        out.push(Say::new(
            format!("Bellek: {}", mib(m)),
            format!("Memory: {}", mib(m)),
        ));
    }
    let limits: Vec<String> = Property::ALL
        .iter()
        .map(|p| (p.id(), present(&s, *p)))
        .filter(|(_, v)| !v.is_empty() && v != "infinity")
        .map(|(p, v)| format!("{p}={v}"))
        .collect();
    out.push(if limits.is_empty() {
        Say::new("Sınır: yok", "Limits: none")
    } else {
        let all = limits.join(", ");
        Say::new(format!("Sınır: {all}"), format!("Limits: {all}"))
    });
    if !s.needed_by.is_empty() {
        let all = s.needed_by.join(", ");
        out.push(Say::new(
            format!("Buna bağlı: {all}"),
            format!("Needed by: {all}"),
        ));
    }
    if !s.triggered_by.is_empty() {
        let all = s.triggered_by.join(", ");
        out.push(Say::new(
            format!("Onu başlatan: {all}"),
            format!("Started by: {all}"),
        ));
    }
    match service_detail::errors(name, scope) {
        Ok(e) if e.is_empty() => out.push(Say::new(
            "Son yedi günde uyarı veya hata kaydı yok.",
            "No warning or error in the log of the last seven days.",
        )),
        Ok(e) => out.extend(
            e.iter()
                .take(3)
                .map(|r| Say::same(format!("{}: {}", moment(r.at), r.text))),
        ),
        Err(w) => out.push(Say::new(
            format!("Günlük okunamadı: {}", w.text(Lang::Tr)),
            format!("The log could not be read: {}", w.text(Lang::En)),
        )),
    }
    Ok(out)
}
