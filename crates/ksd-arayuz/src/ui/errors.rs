//! What went wrong in the system according to its own log, and services that
//! failed.

use std::rc::Rc;
use std::time::Duration;

use ksd_olcum::journal::{self, Event, Kind};
use ksd_olcum::reading::Why;
use ksd_olcum::schedule::local_time;
use ksd_olcum::services::{self, ServiceInfo, ServiceScope};
use slint::{ModelRc, VecModel};

use crate::lang::{self, t};
use crate::ui::model::sync;
use crate::ui::task::Task;
use crate::{MainWindow, TableRow};

const PERIODS: [Duration; 3] = [
    Duration::from_secs(3600),
    Duration::from_secs(86_400),
    Duration::from_secs(7 * 86_400),
];
const ROWS: usize = 60;

struct Data {
    events: Result<Vec<Event>, Why>,
    failed: Vec<ServiceInfo>,
}

pub struct State {
    /// Index into `PERIODS`.
    pub period: i32,
    data: Option<Data>,
    task: Option<Task<Data>>,
    rows: Rc<VecModel<TableRow>>,
    units: Rc<VecModel<TableRow>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            period: 1,
            data: None,
            task: None,
            rows: Rc::default(),
            units: Rc::default(),
        }
    }
}

impl State {
    pub fn reload(&mut self) {
        let period = PERIODS[(self.period.max(0) as usize).min(PERIODS.len() - 1)];
        self.task = Some(Task::run(move || {
            let now = journal::now();
            Data {
                events: journal::events(now - period.as_secs_f64(), now),
                failed: services::list()
                    .into_iter()
                    .filter(|s| s.active == "failed")
                    .collect(),
            }
        }));
    }

    pub fn poll(&mut self) -> bool {
        if self.data.is_none() && self.task.is_none() {
            self.reload();
        }
        match Task::take(&mut self.task) {
            Some(d) => {
                self.data = Some(d);
                true
            }
            None => false,
        }
    }

    pub fn unit(&self, index: usize) -> Option<(String, ServiceScope)> {
        let s = self.data.as_ref()?.failed.get(index)?;
        Some((s.name.clone(), s.scope.clone()))
    }
}

/// "25.12. 14:03" in local time.
pub fn when(at: f64) -> String {
    local_time(at).map_or(String::new(), |(_, month, day, h, m, _)| {
        format!("{day:02}.{month:02}. {h:02}:{m:02}")
    })
}

/// Name of the event and how much it matters; `None` for ordinary ones.
fn meaning(e: &Event) -> Option<(&'static str, i32)> {
    Some(match &e.kind {
        Kind::HardwareError => (t("Donanım hatası bildirimi", "Hardware error report"), 2),
        Kind::DiskError => (t("Disk hatası", "Disk error"), 2),
        Kind::FilesystemError => (t("Dosya sistemi hatası", "File system error"), 2),
        Kind::GpuFault => (t("Ekran kartı takıldı", "Graphics card hang"), 2),
        Kind::Lockup => (t("Çekirdek takılması", "Kernel lockup"), 2),
        // The machine had memory left; a service or container reached its own limit.
        Kind::OutOfMemory if e.text.contains("cgroup") => (
            t(
                "Program kendi bellek sınırını aştı",
                "Program exceeded its own memory limit",
            ),
            2,
        ),
        Kind::OutOfMemory => (
            t(
                "Bellek bitti, süreç sonlandırıldı",
                "Out of memory, process ended",
            ),
            2,
        ),
        Kind::Overheated => (t("Aşırı ısınma", "Overheating"), 2),
        Kind::UsbError => (t("USB bağlantı hatası", "USB connection error"), 2),
        Kind::WifiDropped(_) => (t("Wi-Fi bağlantısı kesildi", "Wi-Fi connection ended"), 0),
        Kind::Boot | Kind::ShutdownBegun | Kind::UsbGone | Kind::UsbFound | Kind::MouseFound => {
            return None;
        }
    })
}

/// Newest first; the same record again only raises its count.
fn rows(events: &[Event]) -> Vec<TableRow> {
    let mut seen: Vec<(&Event, usize)> = Vec::new();
    for e in events.iter().rev().filter(|e| meaning(e).is_some()) {
        match seen
            .iter_mut()
            .find(|(s, _)| s.kind == e.kind && s.device == e.device && same_text(&s.text, &e.text))
        {
            Some((_, n)) => *n += 1,
            None => seen.push((e, 1)),
        }
    }
    seen.into_iter()
        .take(ROWS)
        .filter_map(|(e, n)| {
            let (name, level) = meaning(e)?;
            Some(TableRow {
                a: when(e.at).into(),
                b: name.into(),
                c: match e.kind {
                    // The log names no device here.
                    Kind::OutOfMemory => Default::default(),
                    _ => e.device.as_str().into(),
                },
                d: e.text.as_str().into(),
                e: if n > 1 {
                    format!("{n} {}", t("kez", "times")).into()
                } else {
                    Default::default()
                },
                level,
                ..Default::default()
            })
        })
        .collect()
}

/// Records differ in addresses and counters although they say the same.
fn same_text(a: &str, b: &str) -> bool {
    let words = |s: &str| {
        s.split_whitespace()
            .filter(|w| !w.contains(|c: char| c.is_ascii_digit()))
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    words(a) == words(b)
}

pub fn apply(window: &MainWindow, state: &State) {
    window.set_error_period(state.period);
    window.set_error_loading(state.task.is_some());
    let Some(data) = &state.data else {
        return;
    };
    let (list, note) = match &data.events {
        Err(w) => (vec![], w.text(lang::current()).to_string()),
        Ok(e) => {
            let list = rows(e);
            let note = if list.is_empty() {
                t(
                    "Bu sürede çekirdek günlüğünde bilinen bir hata kaydı yok.",
                    "The kernel log has no known error in this period.",
                )
            } else {
                t(
                    "Kayıtlar geçmişe aittir. Ne olduğunu söylerler, hangi parçanın bozuk olduğunu değil.",
                    "Records are about the past. They say what happened, not which part is broken.",
                )
            };
            (list, note.to_string())
        }
    };
    sync(&state.rows, list);
    window.set_error_rows(ModelRc::from(state.rows.clone()));
    window.set_error_note(note.into());
    sync(
        &state.units,
        data.failed
            .iter()
            .enumerate()
            .map(|(i, s)| TableRow {
                id: i as i32,
                a: s.name.as_str().into(),
                b: match s.scope {
                    ServiceScope::System => t("sistem", "system"),
                    ServiceScope::User => t("kullanıcı", "user"),
                }
                .into(),
                c: s.description.as_str().into(),
                level: 2,
                ..Default::default()
            })
            .collect(),
    );
    window.set_error_units(ModelRc::from(state.units.clone()));
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod tests;
