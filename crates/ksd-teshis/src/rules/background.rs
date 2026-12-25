//! Services nobody uses, backups at work, and programs left behind.

use ksd_olcum::reading::Why;

use super::{GIB, HEAVY_BPS, unmeasured};
use crate::evidence::{Evidence, Source, UnitUse};
use crate::finding::{Certainty, Finding, Leftover, Place, Report, Severity};
use crate::text::{bytes, duration, mbit, megabytes_per_sec, pct, text};

const MODEL_SERVERS: [&str; 16] = [
    "ollama",
    "llama-server",
    "llama.cpp",
    "llamafile",
    "vllm",
    "comfyui",
    "koboldcpp",
    "lmstudio",
    "lm-studio",
    "localai",
    "open-webui",
    "text-generation",
    "whisper",
    "chatterbox",
    "xtts",
    "stable-diffusion",
];
const COPIERS: [&str; 16] = [
    "restic",
    "borg",
    "rclone",
    "rsync",
    "duplicity",
    "duplicati",
    "kopia",
    "rsnapshot",
    "syncthing",
    "dropbox",
    "nextcloud",
    "insync",
    "timeshift",
    "onedrive",
    "megasync",
    "deja-dup",
];
/// Nobody works with something that did this little in its whole life.
const IDLE_LIFETIME: f64 = 0.01;
const IDLE_NOW_PCT: f64 = 1.0;
const MIN_LIFE_SECS: f64 = 300.0;

pub fn check(e: &Evidence, r: &mut Report) {
    let before = r.findings.len();
    unused(e, r);
    if r.findings.len() == before {
        r.fine.push(text!(
            "Çok bellek tutup boş duran hizmet yok.",
            "No idle service holds a lot of memory."
        ));
    }
    copying(e, r);
    left_behind(e, r);
}

fn matches(e: &Evidence, u: &UnitUse, names: &[&str]) -> bool {
    let is = |s: &str| {
        let s = s.to_lowercase();
        names.iter().any(|n| s.contains(n))
    };
    is(&u.unit.name)
        || u.unit
            .pids
            .iter()
            .filter_map(|p| e.programs.get(p))
            .any(|p| is(&p.name) || is(&p.label()))
}

/// Memory a unit holds in RAM, in swap and on graphics cards.
fn held(e: &Evidence, u: &UnitUse) -> (f64, f64) {
    let gpu: u64 = e
        .gpu_memory
        .iter()
        .filter(|(pid, ..)| u.unit.pids.contains(pid))
        .map(|(.., b)| b)
        .sum();
    (
        (u.unit.memory.unwrap_or(0) + u.unit.swap.unwrap_or(0)) as f64,
        gpu as f64,
    )
}

fn unused(e: &Evidence, r: &mut Report) {
    let mut found: Vec<(&UnitUse, f64, f64, f64, f64)> = e
        .units
        .iter()
        .filter(|u| u.unit.is_service())
        .filter_map(|u| {
            let (ram, gpu) = held(e, u);
            let life = e.uptime_secs - u.details.active_since_us? as f64 / 1e6;
            let used = u.unit.cpu_us? as f64 / 1e6 / life.max(1.0);
            let quiet = u.cpu_pct? < IDLE_NOW_PCT && u.net_bps < 1000.0 && used < IDLE_LIFETIME;
            (ram + gpu >= GIB && quiet && life >= MIN_LIFE_SECS)
                .then_some((u, ram, gpu, life, used))
        })
        .collect();
    found.sort_by(|a, b| (b.1 + b.2).total_cmp(&(a.1 + a.2)));
    let scarce = e
        .memory
        .as_ref()
        .is_ok_and(|m| (m.now.available as f64) < 0.2 * m.now.total as f64);
    for (u, ram, gpu, life, used) in found.into_iter().take(5) {
        let model = matches(e, u, &MODEL_SERVERS);
        let name = &u.unit.name;
        let mut evidence = vec![
            text!(l => format!("Geri alınamayan bellek: {}.", bytes(l, ram)), format!("Memory it does not give back: {}.", bytes(l, ram))),
        ];
        if gpu > 0.0 {
            evidence.push(text!(l => format!("Ekran kartı belleği: {}.", bytes(l, gpu)), format!("Graphics memory: {}.", bytes(l, gpu))));
        }
        evidence.push(text!(l =>
            format!("{} boyunca işlemciyi ortalama {} kullandı.", duration(l, life), pct(l, used)),
            format!("It used {} of one core on average over {}.", pct(l, used), duration(l, life))));
        let n = u.connections;
        evidence.push(text!(l =>
            format!("Gözlem sırasında {n} bağlantısı vardı, veri aktarmadı."),
            format!("During the observation it had {n} connections and moved no data.")));
        let user = if u.unit.is_user() { "--user " } else { "" };
        let mut remedies = vec![text!(l =>
            format!("Kullanmıyorsanız durdurun: systemctl {user}stop {name}"),
            format!("If you do not use it, stop it: systemctl {user}stop {name}"))];
        if u.details.enabled {
            remedies.push(text!(l =>
                format!("Açılışta başlamasın: systemctl {user}disable {name}"),
                format!("Keep it from starting by itself: systemctl {user}disable {name}")));
        }
        if model {
            remedies.push(text!("Yalnız gerektiğinde başlatın ya da modeli boştayken bellekten atan ayarı kullanın (Ollama: OLLAMA_KEEP_ALIVE).", "Start it only when needed, or let it unload idle models (Ollama: OLLAMA_KEEP_ALIVE)."));
        }
        r.findings.push(Finding {
            id: "unused-service",
            places: vec![],
            // Memory nobody else needs is not missing anywhere.
            severity: if scarce { Severity::Warning } else { Severity::Note },
            problem: if model {
                text!("Boşta duran bir yapay zekâ hizmeti bellek tutuyor", "An idle AI service holds memory")
            } else {
                text!("Boşta duran bir hizmet çok bellek tutuyor", "An idle service holds a lot of memory")
            },
            responsible: Some(e.who_unit(u)),
            cause: text!("Hizmet çalışıyor ama ölçülen sürede ve ömrü boyunca neredeyse hiç iş yapmamış; kullanılmıyor görünüyor.", "The service runs but did almost nothing, now or in its lifetime; it seems unused."),
            certainty: Certainty::Likely,
            evidence,
            impact: text!(l =>
                format!("{} diğer programlara kapalı.", bytes(l, ram + gpu)),
                format!("{} are not available to other programs.", bytes(l, ram + gpu))),
            open: vec![text!("Hizmete gerek olup olmadığını ölçüm bilemez; başka bir program onu bekliyor olabilir.", "Measurements cannot tell whether you need the service; another program may rely on it.")],
            remedies,
        });
    }
}

fn copying(e: &Evidence, r: &mut Report) {
    for u in e.units.iter().filter(|u| matches(e, u, &COPIERS)) {
        let disk: f64 = u
            .unit
            .pids
            .iter()
            .filter_map(|p| e.programs.get(p)?.disk_bps)
            .sum();
        let cpu = u.cpu_pct.unwrap_or(0.0);
        if u.net_bps < HEAVY_BPS && disk < 5e6 && cpu < 50.0 {
            continue;
        }
        let who = e.who_unit(u);
        // Already named as the cause of something: no second finding.
        let name = u.unit.app_id().unwrap_or_else(|| u.unit.name.clone());
        if r.findings
            .iter()
            .any(|f| f.responsible.as_ref().is_some_and(|t| t.tr.contains(&name)))
        {
            continue;
        }
        r.findings.push(Finding {
            id: "copying",
            places: vec![],
            severity: Severity::Note,
            problem: text!("Yedekleme ya da eşitleme şu anda çalışıyor", "A backup or sync is running right now"),
            responsible: Some(who),
            cause: if u.details.triggered_by.is_empty() {
                text!("İşi başlatan bir zamanlayıcı görünmüyor; elle ya da başka bir programca başlatılmış olabilir.", "No timer starts it; it may have been started by hand or by another program.")
            } else {
                let t = u.details.triggered_by.join(", ");
                text!(l => format!("Zamanlayıcı tarafından başlatılıyor: {t}."), format!("Started by a timer: {t}."))
            },
            certainty: if u.details.triggered_by.is_empty() { Certainty::Likely } else { Certainty::Strong },
            evidence: vec![text!(l =>
                format!("Ağ {}, disk {}, işlemci {}.", mbit(l, u.net_bps), megabytes_per_sec(l, disk), pct(l, cpu / 100.0)),
                format!("Network {}, disk {}, processor {}.", mbit(l, u.net_bps), megabytes_per_sec(l, disk), pct(l, cpu / 100.0)))],
            impact: text!("Bitene kadar ağı, diski ya da işlemciyi paylaşır.", "It shares the network, disk or processor until it is done."),
            open: vec![],
            remedies: vec![text!("Rahatsız ediyorsa saatini değiştirin ya da hız sınırı verin; yedeği tümden kapatmayın.", "If it disturbs you, change its time or limit its speed; do not turn the backup off for good.")],
        });
    }
}

/// The program a desktop scope was started for has ended, and what it left
/// behind cannot have a window.
fn left_behind(e: &Evidence, r: &mut Report) {
    if e.units.iter().any(|u| u.unit.hidden) {
        r.unmeasured.push(unmeasured(
            text!(
                "Bu programın çalıştığı korumalı alanın dışındaki süreçler",
                "Processes outside the sandbox this program runs in"
            ),
            Why::PermissionDenied,
        ));
    }
    for u in e
        .units
        .iter()
        .filter(|u| u.on_display == Some(false) && !u.unit.hidden)
    {
        let ram = u.unit.memory.unwrap_or(0) as f64;
        let cpu = u.cpu_pct.unwrap_or(0.0);
        let n = u.unit.pids.len();
        if n == 0 {
            // Only its name is left in systemd; nothing of it runs.
            continue;
        }
        let facts = text!(l =>
            format!("{n} süreç, {} bellek, işlemci {}, ağ {}.", bytes(l, ram), pct(l, cpu / 100.0), mbit(l, u.net_bps)),
            format!("{n} processes, {} of memory, processor {}, network {}.", bytes(l, ram), pct(l, cpu / 100.0), mbit(l, u.net_bps)));
        r.leftovers.push(Leftover {
            who: e.who_unit(u),
            place: Place::Unit {
                name: u.unit.name.clone(),
                user: u.unit.is_user(),
            },
            facts: facts.clone(),
        });
        if ram < 0.3 * GIB && cpu < 5.0 && u.net_bps < HEAVY_BPS {
            continue;
        }
        let main = u
            .unit
            .pids
            .iter()
            .max_by_key(|p| e.programs.get(p).map_or(0, |p| p.memory))
            .copied();
        r.findings.push(Finding {
            id: "left-behind",
            places: vec![],
            severity: Severity::Warning,
            problem: text!("Kapanmış bir uygulama kaynak tüketmeyi sürdürüyor", "A closed application keeps using resources"),
            responsible: Some(e.who(&Source { pid: main, cgroup: Some(u.unit.path.clone()) })),
            cause: text!("Uygulamayı başlatan süreç bitmiş; geride kalanların masaüstüyle bağlantısı yok, yani pencereleri olamaz.", "The process that was started has ended, and the rest has no connection to the desktop, so it cannot have a window."),
            certainty: Certainty::Strong,
            evidence: vec![facts],
            impact: text!(l => format!("{} bellek dolu kalıyor.", bytes(l, ram)), format!("{} of memory stay in use.", bytes(l, ram))),
            open: vec![text!("Bilerek arka planda bırakılmış bir iş (sunucu, uzun aktarım) de böyle görünür.", "Work left running on purpose (a server, a long transfer) looks the same.")],
            remedies: vec![text!("Gerekli değilse Süreçler sayfasından kapatın.", "If it is not needed, end it on the Processes page.")],
        });
    }
}
