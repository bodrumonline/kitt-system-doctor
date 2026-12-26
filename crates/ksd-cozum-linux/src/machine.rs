//! What each action means here, looked up anew every time it is asked for.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ksd_cozum::Say;
use ksd_cozum::catalog::{Action, Priority, Risk};
use ksd_cozum::engine::{Did, Effect, Machine, Preview, Reversal, Trouble, Undo};
use ksd_cozum::json::{Value, map};
use ksd_cozum::plan::{Step, same_name};
use ksd_cozum::seal::{Origin, Secrets};
use ksd_eylem::admin::{self, Failure};
use ksd_eylem::priority;
use ksd_eylem::service::{self, Property, Request, Settings};
use ksd_eylem::sleep;
use ksd_eylem::startup::{Change, desktop_change, swap};
use ksd_olcum::lineage::{cgroup_of, unit_of};
use ksd_olcum::processes::{ProcId, start_ticks};
use ksd_olcum::reading::{Lang, Why};
use ksd_olcum::services::{self, ServiceScope, critical, protective};
use ksd_olcum::startup::{self, StartupEntry, StartupSource};
use ksd_olcum::unit_state::{self, UnitState};
use ksd_olcum::{disks, links, wifi::WifiCollector};
use ksd_rapor::read::Old;
use ksd_rapor::targets::{Real, iw, sleepers, user_of, weighable};

use crate::{inspect, undo};

/// Programs of an application that are named one by one.
const NAMED: usize = 6;

pub struct Linux {
    pub(crate) lang: Lang,
    /// Everything a plan could mean, under the marks of its report.
    known: HashMap<String, Real>,
    /// Measured before the first step.
    pub(crate) baseline: Option<Old>,
    pub(crate) gpu: bool,
}

pub(crate) fn effect(level: u8, tr: impl Into<String>, en: impl Into<String>) -> Effect {
    Effect {
        level,
        text: Say::new(tr, en),
    }
}

fn say(tr: impl Into<String>, en: impl Into<String>) -> Say {
    Say::new(tr, en)
}

pub(crate) fn trouble(f: Failure) -> (Trouble, Say) {
    match f {
        Failure::Declined => (
            Trouble::Declined,
            say(
                "Yönetici yetkisi verilmedi; hiçbir şey değiştirilmedi.",
                "Administrator permission was not given; nothing was changed.",
            ),
        ),
        Failure::Late => (
            Trouble::Declined,
            say(
                "Yönetici parolası zamanında girilmedi; systemd yaklaşık 25 saniye bekler.",
                "The administrator's password did not come in time; systemd waits about 25 seconds.",
            ),
        ),
        Failure::Cancelled => (
            Trouble::Cancelled,
            say("Kullanıcı durdurdu.", "Stopped by the user."),
        ),
        Failure::Missing => (
            Trouble::Failed,
            say(
                "Gereken program bu bilgisayarda kurulu değil.",
                "A program it needs is not installed on this computer.",
            ),
        ),
        Failure::Other(why) => (
            Trouble::Failed,
            say(
                format!("Komut başarısız oldu: {why}"),
                format!("The command failed: {why}"),
            ),
        ),
    }
}

/// The desktop turns down a question for the password that comes while the
/// window of the last one is still closing.
const CLOSING: Duration = Duration::from_millis(1500);

static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

/// Runs `f`, which asks for the password if `admin`.
pub(crate) fn asking<T>(admin: bool, stop: &AtomicBool, f: impl FnOnce() -> T) -> T {
    if !admin {
        return f();
    }
    let last = ASKED.lock().ok().and_then(|a| *a);
    while last.is_some_and(|l| l.elapsed() < CLOSING) && !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(50));
    }
    let out = f();
    if let Ok(mut a) = ASKED.lock() {
        *a = Some(Instant::now());
    }
    out
}

fn failed(e: std::io::Error) -> (Trouble, Say) {
    trouble(Failure::Other(e.to_string()))
}

fn not_taken() -> (Trouble, Say) {
    (
        Trouble::Failed,
        say(
            "Komut hata vermedi ama değişiklik geçerli olmadı.",
            "The command gave no error, but the change did not take effect.",
        ),
    )
}

pub(crate) fn unknown(w: Why) -> (Trouble, Say) {
    (
        Trouble::Failed,
        say(
            format!(
                "Değişikliğin geçerli olup olmadığı okunamadı: {}",
                w.text(Lang::Tr)
            ),
            format!(
                "Whether the change took effect could not be read: {}",
                w.text(Lang::En)
            ),
        ),
    )
}

/// Whether a unit is as `want` says.
fn reached(want: &str, before: &UnitState, now: &UnitState) -> bool {
    match want {
        // A job that is done at once is not active any more.
        "active" => now.runs() || now.active == "inactive" && now.invocation != before.invocation,
        // A service may count its own end as a failure.
        "inactive" => matches!(now.active.as_str(), "inactive" | "failed"),
        _ => now.file == want,
    }
}

/// The user stopped the command, but systemd may have taken the order already.
fn cancelled(name: &str, scope: &ServiceScope) -> (Trouble, Say) {
    let waits = || unit_state::read(name, scope).map(|s| s.job);
    let stopped = trouble(Failure::Cancelled);
    match waits() {
        Ok(job) if job.is_empty() => return stopped,
        Ok(job) => service::cancel(&job, scope),
        Err(_) => {}
    }
    if waits().is_ok_and(|job| job.is_empty()) {
        return stopped;
    }
    (
        Trouble::Failed,
        say(
            "Kullanıcı durdurdu, ama sistem isteği almıştı; değişiklik yine de gerçekleşebilir.",
            "Stopped by the user, but the system had taken the order; the change may still happen.",
        ),
    )
}

fn none_set() -> Say {
    say("sınır yok", "no limit")
}

pub(crate) fn mib(bytes: u64) -> String {
    format!("{} MiB", bytes / (1 << 20))
}

/// What a value of a setting reads like; "" is the default of systemd.
fn value_text(p: Property, v: &str) -> Say {
    match (p, v) {
        (Property::CpuWeight, "") => say("öncelik: normal", "priority: normal"),
        (Property::CpuWeight, v) => say(
            format!("öncelik ağırlığı: {v}"),
            format!("priority weight: {v}"),
        ),
        (Property::CpuQuota, "") => {
            let n = none_set();
            say(format!("işlemci: {}", n.tr), format!("processor: {}", n.en))
        }
        (Property::CpuQuota, v) => {
            let v = v.trim_end_matches('%');
            let v = v.strip_suffix(".00").unwrap_or(v);
            say(
                format!("işlemci: bir çekirdeğin %{v} kadarı"),
                format!("processor: {v}% of one core"),
            )
        }
        (Property::MemoryHigh, "infinity") => {
            let n = none_set();
            say(format!("bellek: {}", n.tr), format!("memory: {}", n.en))
        }
        (Property::MemoryHigh, v) => {
            let v = v.parse().map_or_else(|_| v.to_string(), mib);
            say(format!("bellek: {v}"), format!("memory: {v}"))
        }
    }
}

fn values_text(all: &[(Property, String)]) -> Say {
    let mut out = Say::default();
    for (p, v) in all {
        let s = value_text(*p, v);
        for (o, s) in [(&mut out.tr, s.tr), (&mut out.en, s.en)] {
            if !o.is_empty() {
                *o += ", ";
            }
            *o += &s;
        }
    }
    out
}

/// As `systemctl set-property` takes the value back.
pub(crate) fn present(s: &UnitState, p: Property) -> String {
    match p {
        Property::CpuWeight => s.cpu_weight.map(|v| v.to_string()).unwrap_or_default(),
        Property::CpuQuota => (s.cpu_quota)
            .map(|v| format!("{:.2}%", v as f64 / 10_000.0))
            .unwrap_or_default(),
        Property::MemoryHigh => (s.memory_high).map_or("infinity".into(), |v| v.to_string()),
    }
}

fn scope_id(s: &ServiceScope) -> &'static str {
    match s {
        ServiceScope::System => "system",
        ServiceScope::User => "user",
    }
}

fn state_text(s: &UnitState) -> Say {
    match s.active.as_str() {
        "active" => say("çalışıyor", "running"),
        "inactive" => say("çalışmıyor", "not running"),
        "failed" => say("başarısız durumda", "failed"),
        "activating" => say("başlıyor", "starting"),
        other => Say::same(other),
    }
}

fn on_text(on: bool) -> Say {
    if on {
        say("açık", "on")
    } else {
        say("kapalı", "off")
    }
}

/// A preview that is only looked at.
fn look(target: String, command: &str, effects: Vec<Effect>) -> Preview {
    Preview {
        target,
        before: Say::default(),
        after: Say::default(),
        command: command.into(),
        risk: Risk::None,
        effects,
        admin: false,
        reversal: Reversal::NotNeeded,
        blocked: None,
        state: String::new(),
        restore: None,
    }
}

impl Linux {
    pub fn new(origin: &Origin, secrets: &Secrets, lang: Lang, gpu: bool) -> Self {
        let mut known = HashMap::new();
        let mut add = |r: Real| {
            known.insert(r.id(origin, secrets), r);
        };
        let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        for pid in pids.filter_map(|e| e.file_name().to_str()?.parse().ok()) {
            if let Some(start_ticks) = start_ticks(pid) {
                add(Real::Process(ProcId { pid, start_ticks }));
            }
        }
        for s in services::list() {
            add(Real::Service {
                name: s.name,
                scope: s.scope,
            });
        }
        for scope in [ServiceScope::System, ServiceScope::User] {
            for name in services::file_states(&scope).into_keys() {
                let scope = scope.clone();
                add(Real::Service { name, scope });
            }
        }
        for e in startup::applications() {
            add(Real::Startup(e.path));
        }
        for l in links::Links::default().collect() {
            if l.kind == links::Kind::Wifi {
                add(Real::Wifi(l.name));
            }
        }
        for d in sleepers() {
            add((&d).into());
        }
        Self {
            lang,
            known,
            baseline: None,
            gpu,
        }
    }

    fn real(&self, step: &Step) -> Result<Real, Box<Preview>> {
        let gone = |tr, en| Err(Box::new(Preview::blocked(&step.target_name, say(tr, en))));
        let Some((kind, id)) = &step.target else {
            return gone("Hedef yok.", "There is no target.");
        };
        match self.known.get(id) {
            Some(r) if r.kind() == *kind => Ok(r.clone()),
            _ if matches!(kind, ksd_cozum::seal::Kind::Process) => gone(
                "Bu süreç artık çalışmıyor. Aynı numara başka bir sürece verilmiş olsa bile ona dokunulmaz.",
                "This process no longer runs. Even if its number was given to another process, that one is not touched.",
            ),
            _ => gone(
                "Rapordaki bu hedef bilgisayarda artık bulunamıyor.",
                "This target of the report is no longer found on the computer.",
            ),
        }
    }

    fn try_preview(&mut self, step: &Step) -> Result<Preview, Box<Preview>> {
        match step.action {
            Action::Measure { seconds } => {
                return Ok(look(
                    String::new(),
                    "",
                    vec![effect(
                        0,
                        format!("{seconds} saniye ölçer; hiçbir şeyi değiştirmez."),
                        format!("Measures for {seconds} seconds; changes nothing."),
                    )],
                ));
            }
            Action::Compare => {
                return Ok(look(
                    String::new(),
                    "",
                    vec![effect(
                        0,
                        "Baştaki ölçümü aynı sürede yineler ve farkı gösterir.",
                        "Repeats the measurement of the start for the same time and shows the difference.",
                    )],
                ));
            }
            Action::Network => {
                return Ok(look(
                    String::new(),
                    "",
                    vec![effect(
                        0,
                        "Yönlendiriciye, DNS sunucularına ve kullanılan bir sunucuya birkaç küçük paket gönderir. Hız testi yapmaz.",
                        "Sends a few small packets to the router, the name servers and a server in use. Not a speed test.",
                    )],
                ));
            }
            _ => {}
        }
        let real = self.real(step)?;
        let name = undo::name(&real);
        let block = |why: Say| Err(Box::new(Preview::blocked(&name, why)));
        if name.is_empty() {
            return block(say("Hedef artık yok.", "The target is gone."));
        }
        if !same_name(&step.target_name, &name) {
            return block(say(
                format!(
                    "Plandaki ad ({}) hedefin gerçek adıyla uyuşmuyor.",
                    step.target_name
                ),
                format!(
                    "The name in the plan ({}) is not the one the target has.",
                    step.target_name
                ),
            ));
        }
        match (&real, step.action) {
            (Real::Process(_), Action::InspectProcess)
            | (Real::Service { .. }, Action::InspectService) => Ok(look(name, "", vec![])),
            (Real::Process(p), Action::IoPriority(level)) => self.io_priority(*p, name, level),
            (Real::Process(p), Action::CpuPriority(level)) => {
                let Some((unit, user)) = unit_of(p.pid) else {
                    return block(say(
                        "Sürecin hangi hizmete veya uygulamaya ait olduğu okunamadı.",
                        "The service or application of the process could not be read.",
                    ));
                };
                if start_ticks(p.pid) != Some(p.start_ticks) {
                    return block(say("Süreç sona erdi.", "The process has ended."));
                }
                let scope = if user {
                    ServiceScope::User
                } else {
                    ServiceScope::System
                };
                self.weight(&unit, &scope, name, Some(*p), level)
            }
            (Real::Service { name, scope }, action) => self.service(name, scope, action),
            (Real::Startup(path), Action::EnableStart | Action::DisableStart) => {
                self.application(path, name, step.action == Action::EnableStart)
            }
            (Real::Wifi(card), Action::WifiPowerSave(on)) => self.wifi(card, on),
            (Real::Pci { bdf, .. }, Action::PciSleep(may)) => {
                pci_sleep(&real, format!("{name} ({bdf})"), may)
            }
            _ => block(say(
                "Bu işlem bu hedefe uygulanamaz.",
                "This action does not go with this target.",
            )),
        }
    }

    fn io_priority(
        &self,
        p: ProcId,
        name: String,
        level: Priority,
    ) -> Result<Preview, Box<Preview>> {
        let block = |why: Say| Err(Box::new(Preview::blocked(&name, why)));
        if user_of(p.pid) != user_of("self") {
            return block(say(
                "Süreç başka bir kullanıcıya ait; yalnızca kendi süreçlerinizin disk önceliği değiştirilebilir.",
                "The process belongs to another user; the disk priority can only be changed for your own processes.",
            ));
        }
        let disks = disks::priorities();
        let count = match level {
            Priority::Low => disks.all.clone(),
            _ => [disks.all.clone(), disks.classes.clone()].concat(),
        };
        if count.is_empty() {
            return block(say(
                "Bu bilgisayardaki disklerin zamanlayıcısı bu önceliği dikkate almıyor; değişikliğin etkisi olmazdı.",
                "The schedulers of the disks in this computer do not look at this priority; the change would have no effect.",
            ));
        }
        let now = match priority::read(p) {
            Ok(v) => v,
            Err(e) => {
                return block(say(
                    format!("Şimdiki öncelik okunamadı: {e}"),
                    format!("The present priority could not be read: {e}"),
                ));
            }
        };
        if now.values().any(|v| priority::is_realtime(*v)) {
            return block(say(
                "Süreç gerçek zamanlı disk önceliği kullanıyor; geri verilemeyeceği için değiştirilmez.",
                "The process uses a real-time disk priority, which could not be given back, so it is not changed.",
            ));
        }
        let to = match level {
            Priority::Normal => priority::NORMAL,
            Priority::Low => priority::LOW,
            Priority::Lowest => priority::IDLE,
        };
        if now.values().all(|v| *v == to) {
            return block(already());
        }
        let first = now.get(&(p.pid as i32)).copied().unwrap_or_default();
        let threads = now
            .iter()
            .map(|(t, v)| (t.to_string(), f64::from(*v).into()));
        let list = count.join(", ");
        let mut effects = vec![
            effect(
                0,
                format!("Etkili olduğu diskler: {list}"),
                format!("Disks where it counts: {list}"),
            ),
            effect(
                0,
                "Çekirdeğin sonradan topluca yazdığı veriler bu öncelikten etkilenmez.",
                "Data the kernel writes later on its own is not affected by this priority.",
            ),
        ];
        if level != Priority::Normal {
            effects.push(effect(
                1,
                "Disk yoğunken bu program belirgin biçimde yavaşlayabilir.",
                "While the disk is busy this program may become clearly slower.",
            ));
        }
        let l = level.text();
        Ok(Preview {
            before: undo::io_text(first),
            after: say(
                format!("disk önceliği: {}", l.tr),
                format!("disk priority: {}", l.en),
            ),
            command: format!("ioprio_set(PID {}, {})", p.pid, undo::io_text(to).en),
            risk: Risk::Low,
            effects,
            admin: false,
            reversal: Reversal::Possible(say(
                "Önceki disk önceliği geri verilir. Süreç sona erince değişiklik de biter.",
                "The former disk priority is given back. The change ends with the process.",
            )),
            blocked: None,
            // Threads come and go, so only which values there are counts.
            state: format!(
                "{} {:?}",
                p.start_ticks,
                now.values().collect::<BTreeSet<_>>()
            ),
            restore: Some(map([
                ("kind", "disk-priority".into()),
                ("pid", f64::from(p.pid).into()),
                ("start_ticks", (p.start_ticks as f64).into()),
                ("boot", undo::boot().as_str().into()),
                ("after", f64::from(to).into()),
                ("threads", Value::Map(threads.collect())),
            ])),
            target: name,
        })
    }

    fn weight(
        &self,
        unit: &str,
        scope: &ServiceScope,
        name: String,
        process: Option<ProcId>,
        level: Priority,
    ) -> Result<Preview, Box<Preview>> {
        let block = |why: Say| Err(Box::new(Preview::blocked(&name, why)));
        if !weighable(unit) {
            return block(say(
                format!(
                    "Süreç {unit} birimine ait; oturumun, korumanın veya bir terminalin parçası olduğu için önceliği değiştirilmez."
                ),
                format!(
                    "The process belongs to {unit}, which is part of the session, the protection or a terminal, so its priority is not changed."
                ),
            ));
        }
        let weight = match level {
            Priority::Normal => "100",
            Priority::Low => "25",
            Priority::Lowest => "1",
        };
        let mut effects = Vec::new();
        if let Some(p) = process {
            let s = unit_state::read(unit, scope).unwrap_or_default();
            if !cgroup_of(p.pid).is_some_and(|c| s.holds(&c)) {
                return block(say(
                    format!(
                        "Süreç, bu bilgisayardaki {unit} biriminin içinde değil; bir konteynere veya başka bir kullanıcının oturumuna ait olabilir."
                    ),
                    format!(
                        "The process is not inside the {unit} of this computer; it may belong to a container or to the session of another user."
                    ),
                ));
            }
            let others: Vec<String> = undo::members(unit, *scope == ServiceScope::User)
                .into_iter()
                .filter(|o| *o != p.pid)
                .filter_map(undo::comm)
                .collect();
            if !others.is_empty() {
                let n = others.len();
                let mut names = others;
                names.sort();
                names.dedup();
                let more = if names.len() > NAMED { ", …" } else { "" };
                let list = names[..names.len().min(NAMED)].join(", ") + more;
                effects.push(effect(
                    1,
                    format!("Aynı uygulamanın bütün süreçlerini etkiler; {n} süreç daha: {list}"),
                    format!("Affects all processes of the same application; {n} more: {list}"),
                ));
            }
        }
        effects.push(effect(
            0,
            "Yalnızca işlemci yetmediğinde ve aynı gruptaki programlara göre etkili olur; işlemci boşken fark etmez.",
            "Only counts when the processor is short, and against programs of the same group; no difference while there is time left.",
        ));
        self.set(
            unit,
            scope,
            name,
            vec![(Property::CpuWeight, weight.into())],
            effects,
        )
    }

    fn set(
        &self,
        unit: &str,
        scope: &ServiceScope,
        name: String,
        to: Vec<(Property, String)>,
        mut effects: Vec<Effect>,
    ) -> Result<Preview, Box<Preview>> {
        let block = |why: Say| Err(Box::new(Preview::blocked(&name, why)));
        let s = match unit_state::read(unit, scope) {
            Ok(s) if s.load == "loaded" => s,
            Ok(_) => return block(say("Birim artık yok.", "The unit is gone.")),
            Err(w) => {
                return block(say(
                    format!("Birim okunamadı: {}", w.text(Lang::Tr)),
                    format!("The unit could not be read: {}", w.text(Lang::En)),
                ));
            }
        };
        if s.active != "active" && s.active != "activating" {
            return block(say(
                "Şu anda çalışmıyor; sınırlar yalnızca çalışan hizmetlere konur.",
                "It does not run now; limits are only set on what runs.",
            ));
        }
        let from: Vec<(Property, String)> = to.iter().map(|(p, _)| (*p, present(&s, *p))).collect();
        let same =
            |(a, b): (&(Property, String), &(Property, String))| undo::equal(a.0, &a.1, &b.1);
        if from.iter().zip(&to).all(same) {
            return block(already());
        }
        effects.push(effect(
            0,
            "Bilgisayar yeniden başlayınca kendiliğinden kalkar.",
            "Goes away by itself when the computer restarts.",
        ));
        let admin = *scope == ServiceScope::System;
        let settings = Settings {
            name: unit.into(),
            scope: scope.clone(),
            values: to.clone(),
        };
        let values = from.iter().zip(&to).map(|((p, before), (_, after))| {
            map([
                ("name", p.id().into()),
                ("before", before.as_str().into()),
                ("after", after.as_str().into()),
            ])
        });
        Ok(Preview {
            before: values_text(&from),
            after: values_text(&to),
            command: settings.command_line(),
            risk: if admin { Risk::Medium } else { Risk::Low },
            effects,
            admin,
            reversal: Reversal::Possible(say(
                "Önceki değerler geri verilir.",
                "The former values are given back.",
            )),
            blocked: None,
            state: format!("{from:?}"),
            restore: Some(map([
                ("kind", "settings".into()),
                ("unit", unit.into()),
                ("scope", scope_id(scope).into()),
                ("boot", undo::boot().as_str().into()),
                ("values", Value::List(values.collect())),
            ])),
            target: name,
        })
    }

    fn service(
        &self,
        unit: &str,
        scope: &ServiceScope,
        action: Action,
    ) -> Result<Preview, Box<Preview>> {
        let block = |why: Say| Err(Box::new(Preview::blocked(unit, why)));
        if critical(unit) {
            return block(say(
                "Oturum, ağ veya giriş bu hizmete bağlı; çözüm planları ona dokunamaz.",
                "The session, the network or the login depends on this service; repair plans cannot touch it.",
            ));
        }
        if protective(unit) {
            return block(say(
                "Bu hizmet bilgisayarı veya bağlantıyı koruyor; çözüm planları onu zayıflatamaz.",
                "This service protects the computer or the connection; repair plans cannot weaken it.",
            ));
        }
        match action {
            Action::CpuPriority(level) => {
                return self.weight(unit, scope, unit.into(), None, level);
            }
            Action::Limits {
                cpu_percent,
                memory_mib,
            } => {
                let mut to = Vec::new();
                to.extend(cpu_percent.map(|p| (Property::CpuQuota, format!("{p}%"))));
                let bytes = memory_mib.map(|m| (Property::MemoryHigh, (m << 20).to_string()));
                to.extend(bytes);
                let mut effects = vec![effect(
                    1,
                    "Hizmet sınıra dayanınca yavaşlar; sonlandırılmaz.",
                    "The service becomes slower at the limit; it is not ended.",
                )];
                let now = unit_state::read(unit, scope).ok().and_then(|s| s.memory);
                if let Some((m, now)) = memory_mib.zip(now)
                    && now > m << 20
                {
                    effects.push(effect(
                        2,
                        format!("Şu anda {} kullanıyor. Sınır bunun altında olduğu için hemen belirgin biçimde yavaşlayabilir.", mib(now)),
                        format!("It uses {} now. The limit is below that, so it may become clearly slower at once.", mib(now)),
                    ));
                }
                let mut p = self.set(unit, scope, unit.into(), to, effects)?;
                if p.dangerous() {
                    p.risk = Risk::High;
                }
                return Ok(p);
            }
            _ => {}
        }
        let s = match unit_state::read(unit, scope) {
            Ok(s) if s.load == "loaded" => s,
            Ok(s) if s.load == "masked" => {
                return block(say("Hizmet maskelenmiş.", "The service is masked."));
            }
            Ok(_) => return block(say("Hizmet artık yok.", "The service is gone.")),
            Err(w) => {
                return block(say(
                    format!("Hizmet okunamadı: {}", w.text(Lang::Tr)),
                    format!("The service could not be read: {}", w.text(Lang::En)),
                ));
            }
        };
        if !s.job.is_empty() {
            return block(say(
                "Hizmet şu anda başlatılıyor veya durduruluyor; bitince yeniden denetleyin.",
                "The service is being started or stopped right now; check again when that is done.",
            ));
        }
        let running = matches!(s.active.as_str(), "active" | "activating" | "reloading");
        let admin = *scope == ServiceScope::System;
        let request = |action| Request {
            name: unit.into(),
            scope: scope.clone(),
            action,
        };
        let base = |to: service::Action, before: Say, after: Say, reversal: Reversal| Preview {
            target: unit.into(),
            before,
            after,
            command: request(to).command_line(),
            risk: action
                .risk()
                .max(if admin { Risk::Medium } else { Risk::Low }),
            effects: vec![],
            admin,
            reversal,
            blocked: None,
            state: String::new(),
            restore: None,
        };
        if matches!(action, Action::EnableStart | Action::DisableStart) {
            let on = action == Action::EnableStart;
            if !matches!(s.file.as_str(), "enabled" | "disabled") {
                return block(say(
                    format!(
                        "Otomatik başlatması buradan değiştirilemez (durumu: {}).",
                        s.file
                    ),
                    format!(
                        "Its automatic start cannot be changed here (state: {}).",
                        s.file
                    ),
                ));
            }
            if on == (s.file == "enabled") {
                return block(already());
            }
            let to = if on {
                service::Action::Enable
            } else {
                service::Action::Disable
            };
            let mut p = base(
                to,
                on_text(!on),
                on_text(on),
                Reversal::Possible(say(
                    "Otomatik başlatma eski durumuna getirilir.",
                    "The automatic start is put back as it was.",
                )),
            );
            p.effects.push(effect(
                0,
                "Şu anda hiçbir şeyi başlatmaz veya durdurmaz; sonraki açılışta geçerli olur.",
                "Starts or stops nothing now; it counts from the next start on.",
            ));
            let also = undo::also(unit, &s, scope);
            if let Some((other, _)) = also.iter().find(|(n, _)| critical(n) || protective(n)) {
                return block(say(
                    format!("{other} de değişirdi; oturum, ağ veya koruma ona bağlı."),
                    format!(
                        "{other} would change too; the session, the network or the protection depends on it."
                    ),
                ));
            }
            if let Some((other, now)) = also.iter().find(|(_, now)| !undo::goes_with(now, &s.file))
            {
                return block(say(
                    format!(
                        "{other} de değişirdi ama şimdiki durumu farklı ({now}); eski hâline tam olarak getirilemezdi."
                    ),
                    format!(
                        "{other} would change too, but its present state differs ({now}); it could not be put back exactly."
                    ),
                ));
            }
            if !also.is_empty() {
                let list = also.iter().map(|(n, _)| n.as_str());
                let list = list.collect::<Vec<_>>().join(", ");
                p.effects.push(effect(
                    1,
                    format!("Bunları da değiştirir: {list}"),
                    format!("Also changes: {list}"),
                ));
            }
            p.state = format!("{} {also:?}", s.file);
            p.restore = Some(map([
                ("kind", "automatic-start".into()),
                ("unit", unit.into()),
                ("scope", scope_id(scope).into()),
                ("before", s.file.as_str().into()),
            ]));
            return Ok(p);
        }
        let refused = say(
            "Hizmet bunun elle yapılmasına izin vermiyor.",
            "The service does not allow this by hand.",
        );
        let stops = matches!(action, Action::Stop | Action::Restart);
        if stops && !s.may_stop || action != Action::Stop && !s.may_start {
            return block(refused);
        }
        if stops != running {
            return block(if action == Action::Restart {
                say("Şu anda çalışmıyor.", "It does not run now.")
            } else {
                already()
            });
        }
        let mut p = match action {
            Action::Start => base(
                service::Action::Start,
                state_text(&s),
                say("çalışıyor", "running"),
                Reversal::Possible(say(
                    "Hizmet yeniden durdurulur.",
                    "The service is stopped again.",
                )),
            ),
            Action::Stop => base(
                service::Action::Stop,
                state_text(&s),
                say("çalışmıyor", "not running"),
                Reversal::Possible(say(
                    "Hizmet yeniden başlatılır; yarıda kalan işi geri gelmez.",
                    "The service is started again; the work that was cut short does not come back.",
                )),
            ),
            _ => base(
                service::Action::Restart,
                state_text(&s),
                say("yeniden başlatılmış", "started anew"),
                Reversal::Impossible(say(
                    "Yeniden başlatma geri alınamaz; yarıda kalan iş geri gelmez.",
                    "A restart cannot be undone; the work that was cut short does not come back.",
                )),
            ),
        };
        if stops {
            p.effects.push(effect(
                1,
                "O anda yaptığı iş yarıda kesilir.",
                "What it is doing at that moment is cut short.",
            ));
        }
        let others = if stops {
            unit_state::stopped_along(&[unit.to_string()], scope)
        } else {
            unit_state::stopped_for(unit, scope)
        };
        let others = match others {
            Ok(o) => o,
            Err(w) => {
                return block(say(
                    format!(
                        "Başka hangi hizmetlerin duracağı okunamadı: {}",
                        w.text(Lang::Tr)
                    ),
                    format!(
                        "Which other services would stop could not be read: {}",
                        w.text(Lang::En)
                    ),
                ));
            }
        };
        if let Some(other) = others.iter().find(|o| critical(o) || protective(o)) {
            return block(say(
                format!("{other} de dururdu; oturum, ağ veya koruma ona bağlı."),
                format!(
                    "{other} would stop too; the session, the network or the protection depends on it."
                ),
            ));
        }
        if !others.is_empty() {
            let list = others.join(", ");
            p.effects.push(if stops {
                effect(
                    2,
                    format!("Buna bağlı olanlar da durur: {list}. Geri alma yalnızca bu hizmeti başlatır."),
                    format!("Those that depend on it stop too: {list}. Undoing only starts this service."),
                )
            } else {
                effect(
                    2,
                    format!("Onunla birlikte çalışamayanlar durur: {list}. Geri alma onları yeniden başlatmaz."),
                    format!("Those that cannot run beside it stop: {list}. Undoing does not start them again."),
                )
            });
            p.risk = Risk::High;
        }
        if action == Action::Stop {
            let by = ksd_olcum::service_detail::active(&s.triggered_by, scope);
            if !by.is_empty() {
                let list = by.join(", ");
                p.effects.push(effect(
                    1,
                    format!("Şunlar onu yeniden başlatabilir: {list}"),
                    format!("These may start it again: {list}"),
                ));
            }
        }
        if action != Action::Restart {
            p.restore = Some(map([
                ("kind", "running".into()),
                ("unit", unit.into()),
                ("scope", scope_id(scope).into()),
                ("boot", undo::boot().as_str().into()),
                ("before", running.into()),
            ]));
        }
        p.state = format!("{} {} {others:?}", s.active, s.invocation);
        Ok(p)
    }

    fn application(
        &self,
        path: &std::path::Path,
        name: String,
        on: bool,
    ) -> Result<Preview, Box<Preview>> {
        let block = |why: Say| Err(Box::new(Preview::blocked(&name, why)));
        let Some(entry) = undo::application(path) else {
            return block(say("Bu kayıt artık yok.", "This entry is gone."));
        };
        if protective(&entry.name) || protective(&entry.exec) {
            return block(say(
                "Bu uygulama bilgisayarı koruyor; çözüm planları onu zayıflatamaz.",
                "This application protects the computer; repair plans cannot weaken it.",
            ));
        }
        if entry.enabled == on {
            return block(already());
        }
        let change = match self.change(&entry, on) {
            Ok(c) => c,
            Err(e) => {
                return block(say(
                    format!("Dosya değiştirilemez: {e}"),
                    format!("The file cannot be changed: {e}"),
                ));
            }
        };
        let file = change.path.display().to_string();
        let mut effects = vec![effect(
            0,
            "Sonraki girişte geçerli olur; şu anda çalışan uygulama etkilenmez.",
            "Counts from the next login on; what runs now is not affected.",
        )];
        if entry.source == StartupSource::SystemAutostart {
            effects.push(effect(
                0,
                "Yalnızca sizin hesabınız için geçerlidir.",
                "Only counts for your account.",
            ));
        }
        Ok(Preview {
            target: name,
            before: on_text(!on),
            after: on_text(on),
            command: format!("{file}: Hidden={}", !on),
            risk: if on { Risk::Low } else { Risk::Medium },
            effects,
            admin: false,
            reversal: Reversal::Possible(say(
                "Dosya önceki hâline getirilir.",
                "The file is put back as it was.",
            )),
            blocked: None,
            state: format!("{:?}", change.before),
            restore: Some(map([
                ("kind", "autostart-file".into()),
                ("path", file.as_str().into()),
                ("before", change.before.as_deref().into()),
                ("after", change.after.as_str().into()),
            ])),
        })
    }

    fn change(&self, entry: &StartupEntry, on: bool) -> std::io::Result<Change> {
        let c = desktop_change(entry, on)?;
        match std::fs::symlink_metadata(&c.path) {
            Ok(m) if !m.is_file() => Err(std::io::Error::other("not a plain file")),
            _ => Ok(c),
        }
    }

    fn wifi(&self, card: &str, on: bool) -> Result<Preview, Box<Preview>> {
        let block = |why: Say| Err(Box::new(Preview::blocked(card, why)));
        let Some(program) = iw() else {
            return block(say(
                "Bunun için gereken \"iw\" programı kurulu değil.",
                "The program \"iw\", which this needs, is not installed.",
            ));
        };
        let Some(now) = undo::power_save(&mut WifiCollector::new(), card) else {
            return block(say(
                "Wi-Fi kartının güç tasarrufu durumu okunamadı.",
                "The power saving state of the Wi-Fi card could not be read.",
            ));
        };
        if now == on {
            return block(already());
        }
        let args = undo::power_save_args(card, on);
        let mut effects = vec![effect(
            0,
            "Bağlantı yeniden kurulduğunda veya bilgisayar yeniden başladığında eski ayara dönebilir.",
            "May return to the old setting when the connection is made anew or the computer restarts.",
        )];
        effects.push(if on {
            effect(1, "Gecikme artabilir.", "Delays may grow.")
        } else {
            effect(
                1,
                "Pil biraz daha hızlı tükenir.",
                "The battery is used up a little faster.",
            )
        });
        Ok(Preview {
            target: card.into(),
            before: on_text(now),
            after: on_text(on),
            command: format!("pkexec {}", admin::shown(program, &args)),
            risk: Risk::Medium,
            effects,
            admin: true,
            reversal: Reversal::Possible(say(
                "Önceki ayar geri verilir; yeniden yönetici yetkisi ister.",
                "The former setting is given back; that asks for administrator permission again.",
            )),
            blocked: None,
            state: now.to_string(),
            restore: Some(map([
                ("kind", "wifi-power-save".into()),
                ("card", card.into()),
                ("boot", undo::boot().as_str().into()),
                ("before", now.into()),
            ])),
        })
    }
}

fn pci_sleep(real: &Real, target: String, may: bool) -> Result<Preview, Box<Preview>> {
    let block = |why: Say| Err(Box::new(Preview::blocked(&target, why)));
    let (Some(now), Some(request)) = (undo::may_sleep(real), undo::sleep_request(real, may)) else {
        return block(say(
            "Aygıtın uyku izni okunamadı ya da bu adreste artık başka bir aygıt var.",
            "Whether the device may sleep could not be read, or another device is at this address now.",
        ));
    };
    if now == may {
        return block(already());
    }
    let mut effects = vec![
        effect(
            0,
            "Yalnızca bu aygıt için ve bilgisayar yeniden başlayana kadar geçerlidir.",
            "Only for this device and until the computer restarts.",
        ),
        effect(
            0,
            "Sorunun çözüldüğünü göstermez; bunu yalnızca sonraki günlerin kayıtları gösterebilir.",
            "Does not show that the problem is solved; only the records of the next days can.",
        ),
    ];
    if may {
        effects.push(effect(
            2,
            "Aygıt boşta kaldığında uyur. Uyanamayan bir aygıt bilgisayarı kilitleyebilir.",
            "The device sleeps when idle. One that fails to wake up can hang the computer.",
        ));
    } else {
        effects.push(effect(
            1,
            "Aygıt ve bağlı olduğu köprüler uyumaz: güç tüketimi ve ısı artar. Ne kadar arttığı ölçülmedi.",
            "The device and the bridges it hangs on do not sleep: more power and heat. How much was not measured.",
        ));
        effects.push(effect(
            2,
            "O anda uyuyorsa hemen uyandırılır. Uyanamayan bir aygıtta bu uzun sürebilir veya bilgisayarı kilitleyebilir; açık işlerinizi önce kaydedin.",
            "If it sleeps at that moment, it is woken at once. With a device that fails to wake up this may take long or hang the computer; save open work first.",
        ));
    }
    let Real::Pci {
        bdf,
        vendor,
        device,
    } = real
    else {
        return block(already());
    };
    Ok(Preview {
        target: target.clone(),
        before: sleep_text(now),
        after: sleep_text(may),
        command: request.command_line(),
        risk: Risk::Medium,
        effects,
        admin: true,
        reversal: Reversal::Possible(say(
            "Önceki ayar geri verilir; yeniden yönetici yetkisi ister.",
            "The former setting is given back; that asks for administrator permission again.",
        )),
        blocked: None,
        state: sleep::word(now).into(),
        restore: Some(map([
            ("kind", "pci-runtime-pm".into()),
            ("address", bdf.as_str().into()),
            ("vendor", f64::from(*vendor).into()),
            ("device", f64::from(*device).into()),
            ("boot", undo::boot().as_str().into()),
            ("before", sleep::word(now).into()),
            ("after", sleep::word(may).into()),
        ])),
    })
}

fn sleep_text(may: bool) -> Say {
    if may {
        say("auto (uyuyabilir)", "auto (may sleep)")
    } else {
        say("on (uyanık tutulur)", "on (kept awake)")
    }
}

pub(crate) fn already() -> Say {
    say(
        "Zaten istenen durumda; yapılacak bir şey yok.",
        "It is already as asked; there is nothing to do.",
    )
}

impl Linux {
    fn change_it(&mut self, step: &Step, seen: &Preview, stop: &AtomicBool) -> Did {
        match step.action {
            Action::Measure { seconds } => return self.measure(seconds, stop),
            Action::Compare => return self.compare(stop),
            Action::Network => return self.network(stop),
            _ => {}
        }
        let gone = || {
            (
                Trouble::Failed,
                say("Hedef artık yok.", "The target is gone."),
            )
        };
        let real = self.real(step).map_err(|_| gone())?;
        match (&real, step.action) {
            (Real::Process(p), Action::InspectProcess) => return inspect::process(*p),
            (Real::Service { name, scope }, Action::InspectService) => {
                return inspect::service(name, scope);
            }
            _ => {}
        }
        // The change itself is taken from what was noted for undoing, so that
        // the two can never mean different things.
        let note = seen.restore.as_ref();
        match (&real, step.action, note) {
            (Real::Process(p), Action::IoPriority(_), Some(r)) => {
                let to = r.get("after").number().unwrap_or_default() as i32;
                priority::change(*p, |_| to).map_err(failed)?;
                let now = priority::read(*p).map_err(failed)?;
                if now.values().any(|v| *v != to) {
                    return Err(not_taken());
                }
            }
            (_, Action::CpuPriority(_) | Action::Limits { .. }, Some(r)) => {
                let to = undo::settings(r, "after").ok_or_else(gone)?;
                to.run_until(stop).map_err(trouble)?;
                if !undo::holds(&to) {
                    return Err(not_taken());
                }
            }
            (Real::Service { name, scope }, action, _) => {
                let (to, want) = match action {
                    Action::Start => (service::Action::Start, "active"),
                    Action::Restart => (service::Action::Restart, "active"),
                    Action::Stop => (service::Action::Stop, "inactive"),
                    Action::EnableStart => (service::Action::Enable, "enabled"),
                    Action::DisableStart => (service::Action::Disable, "disabled"),
                    _ => return Err(gone()),
                };
                let before = unit_state::read(name, scope).map_err(unknown)?;
                let request = Request {
                    name: name.clone(),
                    scope: scope.clone(),
                    action: to,
                };
                match request.run_until(stop) {
                    Err(Failure::Cancelled) => return Err(cancelled(name, scope)),
                    done => done.map_err(trouble)?,
                }
                let now = unit_state::read(name, scope).map_err(unknown)?;
                if !reached(want, &before, &now) {
                    return Err(not_taken());
                }
            }
            (Real::Startup(_), _, Some(r)) => {
                let path = std::path::PathBuf::from(r.get("path").text());
                let before = r.get("before");
                let before = (*before != Value::Null).then(|| before.text());
                swap(&path, before, Some(r.get("after").text())).map_err(failed)?;
                let on = step.action == Action::EnableStart;
                if undo::application(&path).is_none_or(|e| e.enabled != on) {
                    return Err(not_taken());
                }
            }
            (Real::Wifi(card), Action::WifiPowerSave(on), _) => {
                undo::set_power_save(card, on, stop)?;
            }
            (Real::Pci { .. }, Action::PciSleep(may), _) => undo::set_sleep(&real, may, stop)?,
            _ => return Err(gone()),
        }
        Ok(vec![])
    }
}

impl Machine for Linux {
    fn preview(&mut self, step: &Step) -> Preview {
        self.try_preview(step).unwrap_or_else(|blocked| *blocked)
    }

    fn apply(&mut self, step: &Step, seen: &Preview, stop: &AtomicBool) -> Did {
        asking(seen.admin, stop, || self.change_it(step, seen, stop))
    }

    fn undo(&mut self, note: &Undo, stop: &AtomicBool) -> Did {
        undo::run(note, stop)
    }

    fn settled(&mut self, step: &Step, seen: &Preview, note: &mut Option<Undo>) -> Say {
        let Ok(Real::Service { name, scope }) = self.real(step) else {
            return seen.after.clone();
        };
        if !matches!(step.action, Action::Start | Action::Stop) {
            return seen.after.clone();
        }
        let Ok(now) = unit_state::read(&name, &scope) else {
            return say("okunamadı", "could not be read");
        };
        if step.action == Action::Start {
            if !now.runs() {
                // It did its work and ended: nothing is left to stop.
                *note = None;
            } else if let Some(Value::Map(all)) = note.as_mut().map(|n| &mut n.restore) {
                all.push(("invocation".into(), now.invocation.as_str().into()));
            }
        }
        state_text(&now)
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
