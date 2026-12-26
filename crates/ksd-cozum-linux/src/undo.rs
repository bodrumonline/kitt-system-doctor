//! Puts back what a step changed. The notes are this program's own, but they
//! come from a file, so what they say is checked like anything else that was
//! read: only known settings, only units a plan may touch, only the user's own
//! autostart files, and only if nobody changed the same thing since.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ksd_cozum::Say;
use ksd_cozum::engine::{Did, Trouble, Undo};
use ksd_cozum::json::Value;
use ksd_cozum::sha::{hex, sha256};
use ksd_eylem::admin::{self, Failure};
use ksd_eylem::priority;
use ksd_eylem::service::{Action, Property, Request, Settings};
use ksd_eylem::sleep;
use ksd_eylem::startup::swap;
use ksd_olcum::devices;
use ksd_olcum::faults::pci;
use ksd_olcum::processes::ProcId;
use ksd_olcum::reading::Reading;
use ksd_olcum::services::{ServiceScope, critical, protective};
use ksd_olcum::startup::{self, StartupEntry};
use ksd_olcum::unit_state::{self, UnitState};
use ksd_olcum::units;
use ksd_olcum::wifi::WifiCollector;
use ksd_rapor::targets::{Real, device_name, iw};

use crate::machine::{asking, present, trouble, unknown};

/// Tells one start of the computer from another without keeping its id.
pub(crate) fn boot() -> String {
    let id = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    hex(&sha256(id.trim().as_bytes())[..8])
}

pub(crate) fn comm(pid: u32) -> Option<String> {
    let text = fs::read(format!("/proc/{pid}/comm")).ok()?;
    Some(String::from_utf8_lossy(&text).trim_end().to_string())
}

/// What the target is called here; empty when it is gone.
pub(crate) fn name(real: &Real) -> String {
    match real {
        Real::Process(p) => {
            let same = ksd_olcum::processes::start_ticks(p.pid) == Some(p.start_ticks);
            comm(p.pid).filter(|_| same).unwrap_or_default()
        }
        Real::Service { name, .. } | Real::Wifi(name) => name.clone(),
        Real::Startup(path) => application(path).map(|e| e.name).unwrap_or_default(),
        Real::Pci { .. } => present_device(real).map_or(String::new(), |mut d| {
            d.name = pci::names(&[d.id]).remove(&d.id).unwrap_or_default();
            device_name(&d)
        }),
    }
}

pub(crate) fn application(path: &Path) -> Option<StartupEntry> {
    startup::applications().into_iter().find(|e| e.path == path)
}

/// Processes of a unit.
pub(crate) fn members(unit: &str, user: bool) -> Vec<u32> {
    (units::scan().into_iter())
        .filter(|u| u.name == unit && u.is_user() == user)
        .flat_map(|u| u.pids)
        .collect()
}

/// Units that are switched on and off along with `unit`, each with its state;
/// empty for one that is not known.
pub(crate) fn also(unit: &str, s: &UnitState, scope: &ServiceScope) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut next = named_along(s);
    while let Some(name) = next.pop() {
        if name == unit || out.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let now = unit_state::read(&name, scope).unwrap_or_default();
        next.extend(named_along(&now));
        out.push((name, now.file));
    }
    out.sort();
    out
}

fn named_along(s: &UnitState) -> Vec<String> {
    let files = std::iter::once(&s.path).chain(&s.drop_ins);
    files
        .flat_map(|f| also_in(&fs::read_to_string(f).unwrap_or_default()))
        .collect()
}

fn also_in(text: &str) -> Vec<String> {
    (text.lines())
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| k.trim() == "Also")
        .flat_map(|(_, v)| v.split_whitespace().map(String::from))
        .collect()
}

/// Whether switching a unit in state `file` changes one in state `other` in the
/// same way, or not at all.
pub(crate) fn goes_with(other: &str, file: &str) -> bool {
    other == file || other == "static"
}

pub(crate) fn io_text(v: priority::Value) -> Say {
    match (v >> 13, v & 7) {
        (0, _) => Say::new("disk önceliği: normal", "disk priority: normal"),
        (3, _) => Say::new("disk önceliği: en düşük", "disk priority: lowest"),
        (2, 7) => Say::new("disk önceliği: düşük", "disk priority: low"),
        (class, n) => Say::new(
            format!("disk önceliği: sınıf {class}, düzey {n}"),
            format!("disk priority: class {class}, level {n}"),
        ),
    }
}

pub(crate) fn power_save(w: &mut WifiCollector, card: &str) -> Option<bool> {
    match w.collect().get(card)?.power_save {
        Reading::Value { value, .. } => Some(value),
        Reading::Unmeasured(_) => None,
    }
}

pub(crate) fn power_save_args(card: &str, on: bool) -> Vec<String> {
    let on = if on { "on" } else { "off" };
    ["dev", card, "set", "power_save", on]
        .map(String::from)
        .into()
}

pub(crate) fn set_power_save(
    card: &str,
    on: bool,
    stop: &AtomicBool,
) -> Result<(), (Trouble, Say)> {
    let program = iw().ok_or_else(|| trouble(Failure::Missing))?;
    admin::run(program, &power_save_args(card, on), stop).map_err(trouble)?;
    if power_save(&mut WifiCollector::new(), card) == Some(on) {
        return Ok(());
    }
    Err((
        Trouble::Failed,
        Say::new(
            "Kart ayarı kabul etmedi.",
            "The card did not take the setting.",
        ),
    ))
}

/// What is at the address now, if it still is the same model.
fn present_device(real: &Real) -> Option<devices::Device> {
    let Real::Pci {
        bdf,
        vendor,
        device,
    } = real
    else {
        return None;
    };
    devices::at(bdf).filter(|d| (d.id.vendor, d.id.device) == (*vendor, *device))
}

pub(crate) fn may_sleep(real: &Real) -> Option<bool> {
    match present_device(real)?.power.control?.as_str() {
        "auto" => Some(true),
        "on" => Some(false),
        _ => None,
    }
}

pub(crate) fn sleep_request(real: &Real, may: bool) -> Option<sleep::Request> {
    let Real::Pci {
        bdf,
        vendor,
        device,
    } = real
    else {
        return None;
    };
    sleep::Request::new(bdf, *vendor, *device, may)
}

pub(crate) fn set_sleep(real: &Real, may: bool, stop: &AtomicBool) -> Result<(), (Trouble, Say)> {
    let request = sleep_request(real, may).ok_or_else(|| trouble(Failure::Missing))?;
    request.run(stop).map_err(trouble)?;
    if may_sleep(real) == Some(may) {
        return Ok(());
    }
    Err((
        Trouble::Failed,
        Say::new(
            "Aygıt ayarı kabul etmedi.",
            "The device did not take the setting.",
        ),
    ))
}

/// Whether two values mean the same: `150%` and `150.00%`.
pub(crate) fn equal(p: Property, a: &str, b: &str) -> bool {
    let number = |s: &str| s.trim_end_matches('%').parse::<f64>().ok();
    a == b || p == Property::CpuQuota && number(a).is_some() && number(a) == number(b)
}

pub(crate) fn holds(s: &Settings) -> bool {
    unit_state::read(&s.name, &s.scope)
        .is_ok_and(|now| (s.values.iter()).all(|(p, v)| equal(*p, &present(&now, *p), v)))
}

fn unit(r: &Value) -> Option<(String, ServiceScope)> {
    let name = r.get("unit").text().to_string();
    let scope = match r.get("scope").text() {
        "user" => ServiceScope::User,
        "system" => ServiceScope::System,
        _ => return None,
    };
    let sane = !name.is_empty() && !name.contains(['/', '\n']) && !name.starts_with('-');
    (sane && !critical(&name) && !protective(&name)).then_some((name, scope))
}

/// The settings of a note; `which` is `before` or `after`.
pub(crate) fn settings(r: &Value, which: &str) -> Option<Settings> {
    let (name, scope) = unit(r)?;
    let values = r.get("values").list().iter().map(|v| {
        let p = Property::ALL
            .into_iter()
            .find(|p| p.id() == v.get("name").text())?;
        let to = v.get(which).text();
        let plain = |c: char| c.is_ascii_digit() || c == '.' || c == '%';
        (to == "infinity" || to.chars().all(plain)).then(|| (p, to.to_string()))
    });
    let values: Vec<_> = values.collect::<Option<_>>()?;
    (!values.is_empty()).then_some(Settings {
        name,
        scope,
        values,
    })
}

enum Way {
    Settings {
        from: Settings,
        to: Settings,
    },
    Request {
        request: Request,
        from: String,
        /// The very run the step began.
        invocation: Option<String>,
    },
    Disk {
        process: ProcId,
        from: i32,
        threads: BTreeMap<i32, i32>,
    },
    File {
        path: PathBuf,
        from: String,
        to: Option<String>,
    },
    Wifi {
        card: String,
        to: bool,
    },
    Sleep {
        real: Real,
        to: bool,
    },
}

/// What a note asks for, if it is one this program could have written.
fn way(r: &Value) -> Option<Way> {
    Some(match r.get("kind").text() {
        "settings" => Way::Settings {
            from: settings(r, "after")?,
            to: settings(r, "before")?,
        },
        "automatic-start" => {
            let (name, scope) = unit(r)?;
            let (action, from) = match r.get("before").text() {
                "enabled" => (Action::Enable, "disabled"),
                "disabled" => (Action::Disable, "enabled"),
                _ => return None,
            };
            Way::Request {
                request: Request {
                    name,
                    scope,
                    action,
                },
                from: from.into(),
                invocation: None,
            }
        }
        "running" => {
            let (name, scope) = unit(r)?;
            let ran = r.get("before").flag()?;
            Way::Request {
                request: Request {
                    name,
                    scope,
                    action: if ran { Action::Start } else { Action::Stop },
                },
                from: if ran { "inactive" } else { "active" }.into(),
                invocation: Some(r.get("invocation").text().to_string()).filter(|i| !i.is_empty()),
            }
        }
        "disk-priority" => {
            let Value::Map(all) = r.get("threads") else {
                return None;
            };
            let one = |(t, v): &(String, Value)| Some((t.parse().ok()?, v.number()? as i32));
            Way::Disk {
                process: ProcId {
                    pid: r.get("pid").number()? as u32,
                    start_ticks: r.get("start_ticks").number()? as u64,
                },
                from: r.get("after").number()? as i32,
                threads: all.iter().map(one).collect::<Option<_>>()?,
            }
        }
        "autostart-file" => {
            let path = PathBuf::from(r.get("path").text());
            let own = PathBuf::from(std::env::var_os("HOME")?).join(".config/autostart");
            let desktop = path.extension().is_some_and(|e| e == "desktop");
            if path.parent() != Some(&own) || !desktop {
                return None;
            }
            let before = r.get("before");
            Way::File {
                path,
                from: r.get("after").text().into(),
                to: (*before != Value::Null).then(|| before.text().into()),
            }
        }
        "wifi-power-save" => {
            let card = r.get("card").text().to_string();
            let sane = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
            if card.is_empty() || card.starts_with('-') || !card.chars().all(sane) {
                return None;
            }
            Way::Wifi {
                card,
                to: r.get("before").flag()?,
            }
        }
        "pci-runtime-pm" => {
            let id = |k| {
                let n = r.get(k).number()?;
                (n.fract() == 0.0 && (0.0..=65535.0).contains(&n)).then_some(n as u16)
            };
            let real = Real::Pci {
                bdf: r.get("address").text().into(),
                vendor: id("vendor")?,
                device: id("device")?,
            };
            let to = match (r.get("before").text(), r.get("after").text()) {
                ("auto", "on") => true,
                ("on", "auto") => false,
                _ => return None,
            };
            sleep_request(&real, to)?;
            Way::Sleep { real, to }
        }
        _ => return None,
    })
}

/// What undoing would run, and whether it needs the administrator.
pub fn describe(note: &Undo) -> Option<(String, bool)> {
    Some(match way(&note.restore)? {
        Way::Settings { to, .. } => (to.command_line(), to.scope == ServiceScope::System),
        Way::Request { request, .. } => (
            request.command_line(),
            request.scope == ServiceScope::System,
        ),
        Way::Disk {
            process, threads, ..
        } => {
            let to = threads.get(&(process.pid as i32)).copied().unwrap_or(0);
            let to = io_text(to).en;
            (format!("ioprio_set(PID {}, {to})", process.pid), false)
        }
        Way::File { path, to, .. } => {
            let what = if to.is_some() { "restore" } else { "remove" };
            (format!("{what} {}", path.display()), false)
        }
        Way::Wifi { card, to } => {
            let args = power_save_args(&card, to);
            (format!("pkexec {}", admin::shown(iw()?, &args)), true)
        }
        Way::Sleep { real, to } => (sleep_request(&real, to)?.command_line(), true),
    })
}

/// Undoing touches one unit. If others would stop with it by now, that is not
/// what the user agreed to.
fn alone(r: &Request) -> Result<(), (Trouble, Say)> {
    let others = match r.action {
        Action::Stop => unit_state::stopped_along(std::slice::from_ref(&r.name), &r.scope),
        _ => unit_state::stopped_for(&r.name, &r.scope),
    };
    let others = others.map_err(unknown)?;
    if others.is_empty() {
        return Ok(());
    }
    let list = others.join(", ");
    Err((
        Trouble::Failed,
        Say::new(
            format!("Geri almak artık şunları da durdururdu: {list}. Hiçbir şey değiştirilmedi."),
            format!("Undoing would now stop these too: {list}. Nothing was changed."),
        ),
    ))
}

fn no(tr: &str, en: &str) -> (Trouble, Say) {
    (Trouble::Failed, Say::new(tr, en))
}

pub(crate) fn run(note: &Undo, stop: &AtomicBool) -> Did {
    let admin = describe(note).is_some_and(|(_, admin)| admin);
    asking(admin, stop, || put_back(note, stop))
}

fn put_back(note: &Undo, stop: &AtomicBool) -> Did {
    let r = &note.restore;
    let way = way(r).ok_or_else(|| {
        no(
            "Geri alma kaydı geçersiz; hiçbir şey değiştirilmedi.",
            "The note for undoing is not valid; nothing was changed.",
        )
    })?;
    if *r.get("boot") != Value::Null && r.get("boot").text() != boot() {
        return Err(no(
            "Bilgisayar o zamandan beri yeniden başladı; bu değişiklik zaten geçerli değil.",
            "The computer was restarted since; this change is no longer in force anyway.",
        ));
    }
    let changed = || {
        no(
            "Ayar o zamandan beri başka biri tarafından değiştirilmiş; üzerine yazılmadı.",
            "The setting was changed by somebody else since; it was not overwritten.",
        )
    };
    let failed = |e: std::io::Error| trouble(Failure::Other(e.to_string()));
    let missed = || {
        no(
            "Komut hata vermedi ama önceki durum geri gelmedi.",
            "The command gave no error, but the former state did not come back.",
        )
    };
    // The former state may already be back, or the change was never made because
    // the program ended before it. Then there is nothing left to do.
    match way {
        Way::Settings { from, to } => {
            if !holds(&from) {
                return if holds(&to) {
                    Ok(vec![])
                } else {
                    Err(changed())
                };
            }
            to.run_until(stop).map_err(trouble)?;
            if !holds(&to) {
                return Err(missed());
            }
        }
        Way::Request {
            request,
            from,
            invocation,
        } => {
            let files = matches!(request.action, Action::Enable | Action::Disable);
            let read = || unit_state::read(&request.name, &request.scope).map_err(unknown);
            let state = |s: &UnitState| match s.active.as_str() {
                _ if files => s.file.clone(),
                "failed" | "inactive" => "inactive".into(),
                "activating" | "reloading" => "active".into(),
                other => other.to_string(),
            };
            let goal = match request.action {
                Action::Start => "active",
                Action::Stop => "inactive",
                Action::Enable => "enabled",
                Action::Disable => "disabled",
                _ => "",
            };
            let now = read()?;
            if state(&now) != from && state(&now) == goal {
                return Ok(vec![]);
            }
            if state(&now) != from || invocation.is_some_and(|i| i != now.invocation) {
                return Err(changed());
            }
            if files {
                let also = also(&request.name, &now, &request.scope);
                if also.iter().any(|(_, s)| !goes_with(s, &from)) {
                    return Err(changed());
                }
            } else {
                alone(&request)?;
            }
            request.run_until(stop).map_err(trouble)?;
            if state(&read()?) == from {
                return Err(missed());
            }
        }
        Way::Disk {
            process,
            from,
            threads,
        } => {
            let now = priority::read(process).map_err(|_| {
                no(
                    "Süreç sona erdi; değişiklik onunla birlikte bitti.",
                    "The process has ended, and the change with it.",
                )
            })?;
            // Threads that are new since take the value of the first one.
            let first = threads.get(&(process.pid as i32)).copied().unwrap_or(0);
            let before = |t: &i32| threads.get(t).copied().unwrap_or(first);
            if now.iter().all(|(t, v)| *v == before(t)) {
                return Ok(vec![]);
            }
            if now.values().any(|v| *v != from) {
                return Err(changed());
            }
            priority::change(process, |t| before(&t)).map_err(failed)?;
        }
        Way::File { path, from, to } => {
            let back = match (fs::read(&path), &to) {
                (Ok(now), Some(to)) => now == to.as_bytes(),
                (Err(e), None) => e.kind() == std::io::ErrorKind::NotFound,
                _ => false,
            };
            if back {
                return Ok(vec![]);
            }
            swap(&path, Some(&from), to.as_deref()).map_err(|_| changed())?;
        }
        Way::Wifi { card, to } => {
            match power_save(&mut WifiCollector::new(), &card) {
                Some(now) if now == to => return Ok(vec![]),
                Some(_) => {}
                None => return Err(changed()),
            }
            set_power_save(&card, to, stop)?;
        }
        Way::Sleep { real, to } => match may_sleep(&real) {
            Some(now) if now == to => return Ok(vec![]),
            Some(_) => set_sleep(&real, to, stop)?,
            None => {
                return Err(no(
                    "Aygıt artık bu adreste değil; hiçbir şey değiştirilmedi.",
                    "The device is not at this address any more; nothing was changed.",
                ));
            }
        },
    }
    Ok(vec![])
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
