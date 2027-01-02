//! Processor, memory and graphics card.

use std::collections::HashMap;

use ksd_olcum::cpu_temp::is_near;
use ksd_olcum::journal::Kind;

use super::unmeasured;
use crate::evidence::{Evidence, Program, Source, UnitUse};
use crate::finding::{Certainty, Finding, Place, Report, Severity, Who};
use crate::text::{Text, bytes, duration, num, pct, text};

pub fn check(e: &Evidence, r: &mut Report) {
    cpu(e, r);
    memory(e, r);
    out_of_memory(e, r);
    graphics(e, r);
}

pub fn who_pid(e: &Evidence, pid: u32) -> Who {
    e.who(&Source {
        pid: Some(pid),
        cgroup: None,
    })
}

fn top(e: &Evidence, key: impl Fn(&Program) -> f64) -> Option<(u32, &Program)> {
    e.programs
        .iter()
        .max_by(|a, b| key(a.1).total_cmp(&key(b.1)))
        .map(|(pid, p)| (*pid, p))
}

fn cpu(e: &Evidence, r: &mut Report) {
    if e.cpu.cores.is_empty() {
        return r.unmeasured.push(text!(
            "İşlemci yükü okunamadı",
            "Processor load could not be read"
        ));
    }
    let load = e.cpu.load();
    let waiting = e.pressure.as_ref().ok().map(|p| p.cpu.some);
    let cores = e.cpu.cores.len() as f64;
    let queued = waiting.is_some_and(|w| w >= 0.4);
    // The kernel also counts work that waits because of its own limit or
    // because it is bound to one core, however idle the others are.
    let full = load >= 0.9 || (load >= 0.7 && queued);
    if full {
        let mut evidence = vec![text!(l =>
            format!("Bütün çekirdeklerin ortalama yükü {}.", pct(l, load)),
            format!("Average load of all cores {}.", pct(l, load)))];
        if let Some(w) = waiting {
            evidence.push(text!(l =>
                format!("Sürenin {} kadarında en az bir iş çekirdek bekledi.", pct(l, w)),
                format!("At least one task waited for a core {} of the time.", pct(l, w))));
        }
        let main = busiest(e, load * cores * 100.0);
        if let Some((_, used, _)) = main {
            let c = used / 100.0;
            evidence.push(text!(l =>
                format!("Sorumlu {} çekirdeklik iş yapıyor.", num(l, c, 1)),
                format!("The responsible one does the work of {} cores.", num(l, c, 1))));
        }
        if let Some((_, _, Some(unit))) = &main {
            evidence.extend(at_work(e, unit));
        }
        r.findings.push(Finding {
            id: "cpu-full",
            places: vec![Place::Cpu],
            // Full use is what a processor is for; it is a problem when work
            // has to wait, or when nobody could tell.
            severity: match waiting {
                Some(w) if w >= 0.4 => Severity::Serious,
                Some(w) if w < 0.1 => Severity::Note,
                _ => Severity::Warning,
            },
            problem: text!("İşlemci tamamen dolu", "The processor is fully loaded"),
            cause: match &main {
                Some(_) => text!(
                    "Yükün en büyük payı bu işten geliyor.",
                    "Most of the load comes from this work."
                ),
                None => text!(
                    "Yük birçok sürece dağılmış; tek bir sorumlu yok.",
                    "The load is spread over many processes; none stands out."
                ),
            },
            responsible: main.map(|(who, ..)| who),
            certainty: Certainty::Proven,
            evidence,
            impact: if waiting.is_some_and(|w| w < 0.1) {
                text!(
                    "Şu an bekleyen iş yok; yeni işler aynı çekirdekleri paylaşır.",
                    "Nothing has to wait right now; new work shares the same cores."
                )
            } else {
                text!(
                    "İşler sıra bekler; pencereler ve ses takılabilir.",
                    "Work has to queue; windows and sound may stutter."
                )
            },
            open: vec![],
            remedies: vec![text!(
                "Acil değilse bu işi bekletin ya da önceliğini düşürün (nice).",
                "If it is not urgent, postpone this work or lower its priority (nice)."
            )],
        });
    } else {
        r.fine.push(text!(l => format!("İşlemci yükü {}.", pct(l, load)), format!("Processor load {}.", pct(l, load))));
        if let Some(w) = waiting.filter(|_| queued) {
            r.fine.push(text!(l =>
                format!("Bir iş sürenin {} kadarında çekirdek bekledi, oysa boş çekirdek vardı; bu genellikle o işe konmuş bir işlemci sınırından veya tek çekirdeğe bağlanmış olmasından gelir.", pct(l, w)),
                format!("Some work waited for a core {} of the time although cores were free; mostly that work has a processor limit or is bound to one core.", pct(l, w))));
        }
        single_core(e, r);
    }
    heat(e, load, r);
}

/// Who does at least a quarter of the work, how much of it in percent of one
/// core, and the unit if it is spread over several processes. The kernel
/// charges a unit also for processes that have ended meanwhile, which a
/// compiler starts by the hundred.
fn busiest(e: &Evidence, all: f64) -> Option<(Who, f64, Option<&UnitUse>)> {
    let enough = |v: &f64| *v > 0.0 && *v >= all * 0.25;
    let living = |u: &UnitUse| -> f64 {
        (u.unit.pids.iter())
            .filter_map(|p| Some(e.programs.get(p)?.cpu_pct))
            .sum()
    };
    let one = top(e, |p| p.cpu_pct).map(|(pid, p)| (pid, p.cpu_pct));
    let unit = (e.units.iter())
        .map(|u| (u, u.cpu_pct.unwrap_or(0.0).max(living(u))))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, v)| enough(v));
    match (one.filter(|(_, v)| enough(v)), unit) {
        (Some((pid, v)), Some((_, whole))) if v >= whole * 0.7 => Some((who_pid(e, pid), v, None)),
        (_, Some((u, whole))) => Some((e.who_unit(u), whole, Some(u))),
        (Some((pid, v)), None) => Some((who_pid(e, pid), v, None)),
        (None, None) => None,
    }
}

/// The program of the unit that worked most among those still running.
fn at_work(e: &Evidence, u: &UnitUse) -> Option<Text> {
    let mut by_name: HashMap<String, (f64, usize)> = HashMap::new();
    for p in u.unit.pids.iter().filter_map(|p| e.programs.get(p)) {
        let sum = by_name.entry(p.label()).or_default();
        *sum = (sum.0 + p.cpu_pct, sum.1 + 1);
    }
    let (name, (used, n)) = by_name.into_iter().max_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
    let cores = used / 100.0;
    (cores >= 0.5).then(|| {
        text!(l =>
            format!("Şu an en çok çalışan: {name}, {n} süreç, {} çekirdek. Bu arada biten süreçler yalnız toplamda sayılır.", num(l, cores, 1)),
            format!("Working most right now: {name}, {n} processes, {} cores. Processes that ended meanwhile count only in the total.", num(l, cores, 1)))
    })
}

/// A high temperature and a processor slowed down by it are two things: the
/// first is measured everywhere, the second only where the processor counts it.
fn heat(e: &Evidence, load: f64, r: &mut Report) {
    let c = &e.cpu;
    let held_back = c.throttled.get();
    let temp = c.temp_c.get();
    let limit = c.limit;
    let throttled = held_back.is_some_and(|n| n > 0);
    let Some(t) = temp.filter(|t| throttled || is_near(*t, limit)) else {
        match (temp, throttled) {
            (_, true) => {}
            (None, _) => {
                let why = c.temp_c.why().unwrap_or_default();
                r.unmeasured.push(unmeasured(
                    text!("İşlemci sıcaklığı", "Processor temperature"),
                    why,
                ));
                return;
            }
            (Some(t), _) => {
                r.fine.push(match limit {
                    Some(m) => text!(l =>
                        format!("İşlemci sıcaklığı {t:.0} °C, sınırı {:.0} °C.", m.celsius),
                        format!("Processor temperature {t:.0} °C, its limit is {:.0} °C.", m.celsius)),
                    None => text!(l =>
                        format!("İşlemci sıcaklığı {t:.0} °C."),
                        format!("Processor temperature {t:.0} °C.")),
                });
                return;
            }
        }
        return r
            .findings
            .push(slowed(e, load, None, held_back.unwrap_or(0)));
    };
    if let Some(n) = held_back.filter(|n| *n > 0) {
        return r.findings.push(slowed(e, load, Some(t), n));
    }
    let below_base = c
        .fastest_mhz
        .zip(c.base_mhz)
        .filter(|(now, base)| *now < f64::from(*base) * 0.97);
    let working = load >= 0.3;
    let mut open = vec![];
    let mut evidence = temperatures(e, Some(t), load);
    if held_back.is_some() {
        evidence.push(text!(
            "Çekirdek bu sürede ısı yüzünden yavaşlatma saymadı.",
            "The kernel counted no slowdown by heat meanwhile."
        ));
    } else {
        open.push(text!("Bu işlemci ısıl kısıtlamayı işletim sistemine bildirmiyor; yaşanıp yaşanmadığı doğrulanamaz.", "This processor does not report thermal throttling to the system; whether it happens cannot be confirmed."));
    }
    if limit.is_none() {
        open.push(text!("Bu modelin sıcaklık sınırı bilinmiyor; 90 °C her işlemci için yüksek sayıldı.", "The temperature limit of this model is not known; 90 °C was taken as high for any processor."));
    }
    if below_base.is_some() {
        open.push(text!(
            "Taban hızın altına düşmenin nedeni ısı da olabilir, güç sınırı da.",
            "Heat may be why it runs below its base clock, and so may a power limit."
        ));
    }
    r.findings.push(Finding {
        id: "cpu-hot",
        places: vec![Place::Cpu],
        severity: Severity::Warning,
        problem: match limit {
            Some(_) => text!(
                "İşlemci sıcaklık sınırına yakın",
                "The processor is close to its temperature limit"
            ),
            None => text!("İşlemci sıcaklığı yüksek", "The processor is hot"),
        },
        responsible: busiest(e, load * c.cores.len() as f64 * 100.0)
            .filter(|_| working)
            .map(|(who, ..)| who),
        cause: if working {
            text!(
                "Soğutma, bu yükün ısısını ancak bu sıcaklıkta dengeliyor.",
                "The cooling balances the heat of this load only at this temperature."
            )
        } else {
            text!(
                "Yük düşükken bu sıcaklık beklenmez; ısı yeterince uzaklaştırılmıyor.",
                "This is not expected at a low load; the heat is not carried away well enough."
            )
        },
        certainty: if limit.is_some() {
            Certainty::Strong
        } else {
            Certainty::Likely
        },
        evidence,
        impact: if below_base.is_some() {
            text!(
                "İşlemci taban hızının altında çalışıyor; uzun işler yavaşlar.",
                "The processor runs below its base clock; long jobs take longer."
            )
        } else {
            text!(
                "Ölçülen bir yavaşlama yok. Sınıra ulaşırsa işlemci kendini yavaşlatır.",
                "No slowdown was measured. At the limit the processor slows itself down."
            )
        },
        open,
        remedies: cooling(),
    });
}

fn slowed(e: &Evidence, load: f64, t: Option<f32>, times: u64) -> Finding {
    let mut evidence = vec![text!(l =>
        format!("Çekirdek bu sürede {times} kez ısı yüzünden yavaşlatma saydı."),
        format!("The kernel counted {times} slowdowns by heat meanwhile."))];
    evidence.extend(temperatures(e, t, load));
    Finding {
        id: "cpu-throttled",
        places: vec![Place::Cpu],
        severity: Severity::Warning,
        problem: text!(
            "İşlemci ısı yüzünden yavaşlatılıyor",
            "Heat is slowing the processor down"
        ),
        responsible: busiest(e, load * e.cpu.cores.len() as f64 * 100.0).map(|(who, ..)| who),
        cause: text!(
            "İşlemcinin kendi sayacı ısıl kısıtlamayı kaydetti.",
            "The processor's own counter recorded thermal throttling."
        ),
        certainty: Certainty::Proven,
        evidence,
        impact: text!(
            "Ağır işler olması gerekenden yavaş ilerler.",
            "Heavy work runs slower than it could."
        ),
        open: vec![],
        remedies: cooling(),
    }
}

fn temperatures(e: &Evidence, t: Option<f32>, load: f64) -> Vec<Text> {
    let c = &e.cpu;
    let mut out = Vec::new();
    if let Some(t) = t {
        let peak = c.peak_c.unwrap_or(t);
        out.push(text!(l =>
            format!("Ortalama {t:.0} °C, en yüksek {peak:.0} °C; ortalama yük {}.", pct(l, load)),
            format!("{t:.0} °C on average, {peak:.0} °C at most; average load {}.", pct(l, load))));
    }
    if let Some(m) = c.limit {
        let c = m.celsius;
        out.push(if m.reported {
            text!(l => format!("Bu işlemcinin bildirdiği sınır {c:.0} °C."), format!("The limit this processor reports is {c:.0} °C."))
        } else {
            text!(l => format!("Üreticinin bu model için yayımladığı sınır {c:.0} °C."), format!("The limit the manufacturer publishes for this model is {c:.0} °C."))
        });
    }
    if let Some((now, base)) = c.fastest_mhz.zip(c.base_mhz) {
        let base = f64::from(base) / 1000.0;
        out.push(text!(l =>
            format!("En hızlı çekirdek ortalama {} GHz; taban hız {} GHz.", num(l, now / 1000.0, 2), num(l, base, 2)),
            format!("Fastest core {} GHz on average; base clock {} GHz.", num(l, now / 1000.0, 2), num(l, base, 2))));
    }
    out
}

fn cooling() -> Vec<Text> {
    vec![
        text!(
            "Soğutucuyu, fanları ve kasanın hava akışını kontrol edin.",
            "Check the cooler, the fans and the airflow of the case."
        ),
        text!(
            "Acil değilse ağır işi daha az çekirdekle çalıştırın.",
            "If it is not urgent, run the heavy work on fewer cores."
        ),
    ]
}

fn single_core(e: &Evidence, r: &mut Report) {
    let Some((pid, p)) = top(e, |p| p.thread_pct.unwrap_or(0.0)) else {
        return;
    };
    let Some(t) = p.thread_pct.filter(|t| *t >= 90.0) else {
        return;
    };
    let (load, all, n) = (e.cpu.load(), p.cpu_pct, e.cpu.cores.len());
    r.findings.push(Finding {
        id: "single-core",
        places: vec![Place::Cpu],
        severity: Severity::Note,
        problem: text!("Bir program tek çekirdeğin hızıyla sınırlı", "A program is limited by the speed of a single core"),
        responsible: Some(who_pid(e, pid)),
        cause: text!("İşin bir parçası tek bir iş parçacığında yürüyor ve o çekirdek dolu; boş çekirdekler yardım edemiyor.", "Part of the work runs in one thread whose core is full; idle cores cannot help."),
        certainty: Certainty::Strong,
        evidence: vec![
            text!(l =>
                format!("En yoğun iş parçacığı bir çekirdeğin {} kadarını kullanıyor.", pct(l, t / 100.0)),
                format!("Its busiest thread uses {} of one core.", pct(l, t / 100.0))),
            text!(l =>
                format!("Süreç toplam {} çekirdek kullanıyor; {n} çekirdeğin ortalama yükü {}.", num(l, all / 100.0, 1), pct(l, load)),
                format!("The process uses {} cores in total; the average load of {n} cores is {}.", num(l, all / 100.0, 1), pct(l, load))),
        ],
        impact: text!("Yalnız bu program sınırlı; sistemin geri kalanında yer var.", "Only this program is limited; the rest of the system has room."),
        open: vec![text!("Programın bu hızda çalışması olağan olabilir; bekleyen bir iş yoksa sorun değildir.", "This may be normal for the program; it only matters if someone waits for it.")],
        remedies: vec![text!("Programın çok çekirdek kullanan bir ayarı varsa açın.", "Turn on multi-core processing if the program has it.")],
    });
}

fn memory(e: &Evidence, r: &mut Report) {
    let m = match &e.memory {
        Ok(m) => m,
        Err(w) => return r.unmeasured.push(unmeasured(text!("Bellek", "Memory"), *w)),
    };
    let free = m.now.available as f64 / m.now.total.max(1) as f64;
    let wait = e.pressure.as_ref().ok().map(|p| p.memory);
    let stalled = wait.is_some_and(|w| w.some >= 0.1);
    let swapping = m.swap_in_bps >= 5e6;
    // With room left in the machine, a unit at its own limit explains it.
    if free >= 0.1
        && let Some(u) = e
            .units
            .iter()
            .filter(|u| at_limit(u))
            .max_by_key(|u| u.limit_hits)
    {
        return limited(e, u, m.swap_in_bps, free, r);
    }
    if !(stalled || swapping || free < 0.05) {
        r.fine.push(text!(l =>
            format!("Belleğin {} kadarı kullanılabilir; takastan geri okuma {} MB/sn.", pct(l, free), num(l, m.swap_in_bps / 1e6, 1)),
            format!("{} of memory is available; {} MB/s read back from swap.", pct(l, free), num(l, m.swap_in_bps / 1e6, 1))));
        return;
    }
    let mut evidence = vec![text!(l =>
        format!("Kullanılabilir bellek {} ({}).", bytes(l, m.now.available as f64), pct(l, free)),
        format!("Available memory {} ({}).", bytes(l, m.now.available as f64), pct(l, free)))];
    evidence.push(text!(l =>
        format!("Takasta {} var; saniyede {} geri okunuyor.", bytes(l, m.now.swap_used() as f64), bytes(l, m.swap_in_bps)),
        format!("{} are in swap; {} are read back per second.", bytes(l, m.now.swap_used() as f64), bytes(l, m.swap_in_bps))));
    if let Some(w) = wait {
        evidence.push(text!(l =>
            format!("Sürenin {} kadarında en az bir iş bellek bekledi.", pct(l, w.some)),
            format!("At least one task waited for memory {} of the time.", pct(l, w.some))));
    }
    let roomy = free >= 0.2;
    let main = e
        .units
        .iter()
        .max_by_key(|u| u.unit.memory)
        .filter(|u| u.unit.memory.unwrap_or(0) as f64 >= 0.2 * m.now.total as f64);
    if let Some(u) = main {
        let held = u.unit.memory.unwrap_or(0) as f64;
        evidence.push(text!(l => format!("En çok belleği tutan {}.", bytes(l, held)), format!("The largest holder has {}.", bytes(l, held))));
    }
    r.findings.push(Finding {
        id: "memory",
        places: vec![Place::Memory],
        severity: if stalled { Severity::Serious } else { Severity::Warning },
        problem: if roomy && !swapping {
            text!("Programlar bellek bekliyor", "Programs are waiting for memory")
        } else if roomy {
            text!("Programlar takastan geri okunan belleği bekliyor", "Programs wait for memory read back from swap")
        } else {
            text!("Bellek yetmiyor", "Memory is short")
        },
        responsible: main.map(|u| e.who_unit(u)),
        cause: if !roomy && (stalled || swapping) {
            text!("Programlar belleğe sığmıyor; veri diske taşınıp geri okunuyor.", "Programs do not fit into memory; data is moved to disk and read back.")
        } else if !swapping && roomy {
            text!("Bilgisayarda boş yer var ve takastan veri okunmuyor; bekleten büyük olasılıkla bir programın kendi sınırı. Hangisi olduğu ölçülemedi.", "The computer has free memory and nothing is read back from swap; most likely a program waits at a limit of its own. Which one could not be measured.")
        } else if roomy {
            text!("Şu an yeterli yer var; daha önce diske taşınmış veri geri okunuyor. Taşıyan neden ölçülmedi.", "There is enough room right now; data that was moved to disk earlier is read back. What moved it was not measured.")
        } else {
            text!("Bellek neredeyse dolu ama işler henüz beklemiyor.", "Memory is nearly full, but nothing has to wait yet.")
        },
        certainty: if stalled && (swapping || !roomy) { Certainty::Proven } else if roomy { Certainty::Likely } else { Certainty::Strong },
        evidence,
        impact: if stalled {
            text!("Bütün sistem takılır; pencereler saniyelerce yanıt vermeyebilir.", "The whole system stutters; windows may not respond for seconds.")
        } else {
            text!("Yeni bir büyük program açılırsa sistem yavaşlar.", "Opening another large program will slow the system down.")
        },
        open: vec![],
        remedies: vec![text!("En çok bellek tutan programı kapatın ya da daha küçük bir iş verin.", "Close the program that holds the most memory or give it a smaller job.")],
    });
}

/// The kernel held the unit back again and again while it was full.
fn at_limit(u: &UnitUse) -> bool {
    let full = u
        .unit
        .charged
        .zip(u.unit.limit)
        .is_some_and(|(used, limit)| used as f64 >= 0.9 * limit as f64);
    full && u.limit_hits >= 10
}

fn limited(e: &Evidence, u: &UnitUse, swap_in: f64, free: f64, r: &mut Report) {
    let (used, limit) = (
        u.unit.charged.unwrap_or(0) as f64,
        u.unit.limit.unwrap_or(0) as f64,
    );
    let hits = u.limit_hits;
    r.findings.push(Finding {
        id: "memory-limit",
        places: vec![Place::Memory],
        severity: Severity::Warning,
        problem: text!("Bir program kendi bellek sınırına dayandı", "A program has reached its own memory limit"),
        responsible: Some(e.who_unit(u)),
        cause: text!("Bilgisayarda boş bellek var, ama bu hizmete konmuş sınır daha fazlasına izin vermiyor; verisi diske taşınıp geri okunuyor.", "The computer has free memory, but the limit set for this service allows no more; its data is moved to disk and read back."),
        certainty: Certainty::Proven,
        evidence: vec![
            text!(l =>
                format!("Sınırı {}, kullandığı {}.", bytes(l, limit), bytes(l, used)),
                format!("Its limit is {}, it uses {}.", bytes(l, limit), bytes(l, used))),
            text!(l =>
                format!("Çekirdek gözlem sırasında onu {hits} kez sınırda durdurdu."),
                format!("The kernel held it back at the limit {hits} times during the observation.")),
            text!(l =>
                format!("Bilgisayarın belleğinin {} kadarı kullanılabilir; saniyede {} takastan geri okunuyor.", pct(l, free), bytes(l, swap_in)),
                format!("{} of the computer's memory is available; {} per second are read back from swap.", pct(l, free), bytes(l, swap_in))),
        ],
        impact: text!("Yavaşlayan bu programdır; takas diski kullandığı için disk bekleyen diğer işler de gecikebilir.", "This program is slowed down; because swap uses the disk, other work that waits for the disk may be delayed too."),
        open: vec![],
        remedies: vec![text!("Sınırı yükseltin (MemoryHigh=, MemoryMax=) ya da programa daha küçük bir iş verin.", "Raise the limit (MemoryHigh=, MemoryMax=) or give the program a smaller job.")],
    });
}

/// How long ago something on record happened, seen from the examined period.
fn when(e: &Evidence, at: f64) -> (bool, Text) {
    let ago = e.period.1 - at;
    let text = text!(l => format!("Son kayıt {} önce:", duration(l, ago)), format!("The latest record is from {} ago:", duration(l, ago)));
    (at >= e.period.0, text)
}

fn out_of_memory(e: &Evidence, r: &mut Report) {
    // The kernel says which limit was hit: a group's own, or all memory.
    let (group, system): (Vec<_>, Vec<_>) = e
        .events()
        .iter()
        .filter(|x| x.kind == Kind::OutOfMemory)
        .partition(|x| x.text.starts_with("Memory cgroup"));
    if let Some(last) = group.last() {
        let n = group.len();
        let (recent, latest) = when(e, last.at);
        r.findings.push(Finding {
            id: "oom-limit",
            places: vec![Place::Memory],
            severity: if recent { Severity::Warning } else { Severity::Note },
            problem: text!("Bir program kendi bellek sınırını aştığı için kapatıldı", "A program was ended because it exceeded its own memory limit"),
            responsible: killed(&last.text),
            cause: text!("Çekirdek, hizmete ya da kapsayıcıya konmuş sınırı uyguladı; bilgisayarın belleği bitmedi.", "The kernel enforced the limit set for the service or container; the computer did not run out of memory."),
            certainty: Certainty::Proven,
            evidence: vec![
                text!(l => format!("Bu nedenle kapatılan süreç: {n}."), format!("Processes ended for this reason: {n}.")),
                latest,
                Text::name(&last.text),
            ],
            impact: text!("Yalnız o program kapandı; yarım kalan işi kaybolur.", "Only that program ended; its unfinished work is lost."),
            open: vec![text!("Sınırın mı düşük, programın mı aşırı istekli olduğunu kayıt göstermez.", "The record does not show whether the limit is too low or the program asks for too much.")],
            remedies: vec![text!("Programın işini küçültün ya da sınırını (MemoryMax=, docker --memory) yükseltin.", "Give the program less work or raise its limit (MemoryMax=, docker --memory).")],
        });
    }
    if let Some(last) = system.last() {
        let n = system.len();
        let (recent, latest) = when(e, last.at);
        r.findings.push(Finding {
            id: "oom",
            places: vec![Place::Memory],
            severity: if recent { Severity::Serious } else { Severity::Warning },
            problem: text!("Bilgisayarın belleği bittiği için programlar kapatıldı", "Programs were ended because the computer ran out of memory"),
            responsible: killed(&last.text),
            cause: text!("Çekirdek belleği boşaltmak için süreç sonlandırdı.", "The kernel ended processes to free memory."),
            certainty: Certainty::Proven,
            evidence: vec![
                text!(l => format!("Bu nedenle kapatılan süreç: {n}."), format!("Processes ended for this reason: {n}.")),
                latest,
                Text::name(&last.text),
            ],
            impact: text!("Kapanan programların kaydedilmemiş işi kaybolur; öncesinde sistem takılır.", "Unsaved work of these programs is lost, and the system stutters before it."),
            open: vec![text!("Kapatılan süreç, belleği dolduran süreç olmayabilir.", "The process that was ended is not necessarily the one that filled the memory.")],
            remedies: vec![text!("Aynı anda çalışan büyük işleri azaltın ya da hizmete bellek sınırı koyun (MemoryMax=).", "Run fewer large jobs at once or give the service a memory limit (MemoryMax=).")],
        });
    }
}

/// "… Killed process 12 (php) …"
fn killed(record: &str) -> Option<Who> {
    let (pid, rest) = record.split_once("illed process ")?.1.split_once(" (")?;
    Some(Text::name(&format!("{} (PID {pid})", rest.split_once(')')?.0)).into())
}

fn graphics(e: &Evidence, r: &mut Report) {
    for g in &e.gpus {
        let name = &g.name;
        let holder = e
            .gpu_memory
            .iter()
            .find(|(_, address, _)| !g.address.is_empty() && *address == g.address);
        let who = holder.map(|(pid, ..)| who_pid(e, *pid));
        if g.thermal_limit.get() == Some(true) {
            let t = g.temp_c.get();
            r.findings.push(Finding {
                id: "gpu-hot",
                places: vec![Place::Gpu(g.address.clone())],
                severity: Severity::Warning,
                problem: text!(l => format!("{name} ısındığı için yavaşlıyor"), format!("{name} slows down because of heat")),
                responsible: who.clone(),
                cause: text!("Kartın kendisi sıcaklık sınırının etkin olduğunu bildiriyor.", "The card itself reports that its temperature limit is active."),
                certainty: Certainty::Proven,
                evidence: vec![match t {
                    Some(t) => text!(l => format!("Isı sınırı etkin, sıcaklık {t:.0} °C."), format!("Heat limit active at {t:.0} °C.")),
                    None => text!("Isı sınırı etkin.", "Heat limit active."),
                }],
                impact: text!("Oyun ve hesaplama hızı düşer.", "Games and computations run slower."),
                open: vec![],
                remedies: vec![text!("Kasanın hava akışını ve kartın fanlarını kontrol edin.", "Check the airflow of the case and the fans of the card.")],
            });
        }
        // An integrated card shares system memory, which has its own rule.
        if let (Some(used), Some(total), false) =
            (g.mem_used.get(), g.mem_total.get(), g.mem_shared)
        {
            let share = used as f64 / total.max(1) as f64;
            // Small carve-outs of integrated cards are always nearly full.
            if share >= 0.92 && total >= 3 << 30 {
                let mut evidence = vec![text!(l =>
                    format!("{} / {} dolu ({}).", bytes(l, used as f64), bytes(l, total as f64), pct(l, share)),
                    format!("{} of {} in use ({}).", bytes(l, used as f64), bytes(l, total as f64), pct(l, share)))];
                if let Some((_, _, b)) = holder {
                    evidence.push(text!(l => format!("En çok tutan süreç {}.", bytes(l, *b as f64)), format!("The largest holder has {}.", bytes(l, *b as f64))));
                }
                r.findings.push(Finding {
                    id: "vram",
                    places: vec![Place::Gpu(g.address.clone())],
                    severity: Severity::Note,
                    problem: text!(l => format!("{name} belleği neredeyse dolu"), format!("The memory of {name} is nearly full")),
                    responsible: who.clone(),
                    cause: text!("Yüklü modeller ya da dokular ekran kartı belleğini dolduruyor.", "Loaded models or textures fill the graphics memory."),
                    certainty: Certainty::Proven,
                    evidence,
                    impact: text!("Yeni iş sığmazsa hata verir ya da çok daha yavaş olan sistem belleğine taşar.", "New work fails or spills into the much slower system memory."),
                    open: vec![],
                    remedies: vec![text!("Kullanılmayan modeli bellekten çıkarın ya da daha küçük bir model seçin.", "Unload the model that is not in use or choose a smaller one.")],
                });
            }
        }
        match g.util_pct.get() {
            Some(u) if u >= 90.0 => r.findings.push(Finding {
                id: "gpu-full",
                places: vec![Place::Gpu(g.address.clone())],
                severity: Severity::Note,
                problem: text!(l => format!("{name} tam yükte"), format!("{name} is fully loaded")),
                responsible: who,
                cause: text!("Ekran kartı verebileceğinin tamamını veriyor.", "The graphics card delivers all it can."),
                certainty: Certainty::Strong,
                evidence: vec![text!(l => format!("Kart yükü {}.", pct(l, f64::from(u) / 100.0)), format!("Card load {}.", pct(l, f64::from(u) / 100.0)))],
                impact: text!("Ekran kartı isteyen başka işler yavaşlar.", "Other work that needs the card slows down."),
                open: vec![text!("Ağır bir işte bu olağandır; sorun yalnızca beklemediğiniz bir yükse vardır.", "This is normal for heavy work; it is a problem only if you did not expect the load.")],
                remedies: vec![text!("Beklenmeyen bir işse ilgili programı kapatın.", "If you did not expect it, close the program.")],
            }),
            Some(u) => r.fine.push(text!(l => format!("{name} yükü {}.", pct(l, f64::from(u) / 100.0)), format!("{name} load {}.", pct(l, f64::from(u) / 100.0)))),
            None => {
                if let Some(w) = g.util_pct.why() {
                    r.unmeasured.push(unmeasured(text!(l => format!("{name} yükü"), format!("{name} load")), w));
                }
            }
        }
    }
}
