//! USB devices and other peripherals, and when they came and went.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ksd_olcum::journal::{self, Event, Kind};
use ksd_olcum::reading::Why;
use ksd_olcum::usb::{self, Class, Controller, Device, DeviceBattery};
use ksd_olcum::{gpu, input};
use slint::{ModelRc, VecModel};

use crate::lang::{self, num, pct, t};
use crate::ui::errors::when;
use crate::ui::groups::{Group, Groups};
use crate::ui::model::sync;
use crate::ui::task::Task;
use crate::{MainWindow, TableRow};

const EVERY: Duration = Duration::from_secs(5);
const DAY: f64 = 86_400.0;
const ROWS: usize = 30;

struct Now {
    devices: Result<(Vec<Controller>, Vec<Device>), Why>,
    batteries: Vec<DeviceBattery>,
    wireless: Vec<String>,
    names: HashMap<String, String>,
}

#[derive(Default)]
pub struct State {
    now: Option<Now>,
    task: Option<Task<Now>>,
    asked: Option<Instant>,
    events: Option<Result<Vec<Event>, Why>>,
    events_task: Option<Task<Result<Vec<Event>, Why>>>,
    groups: Groups,
    rows: Rc<VecModel<TableRow>>,
    past: Rc<VecModel<TableRow>>,
}

impl State {
    /// Call while the page is on screen; tells whether something new came in.
    pub fn poll(&mut self) -> bool {
        if self.task.is_none() && self.asked.is_none_or(|t| t.elapsed() >= EVERY) {
            if self.asked.is_none() {
                self.events_task = Some(Task::run(|| {
                    let now = journal::now();
                    journal::events(now - DAY, now)
                }));
            }
            self.asked = Some(Instant::now());
            // Names come from a large file and never change.
            let names = self.now.take_names();
            self.task = Some(Task::run(move || load(names)));
        }
        let mut changed = false;
        if let Some(now) = Task::take(&mut self.task) {
            self.now = Some(now);
            changed = true;
        }
        if let Some(e) = Task::take(&mut self.events_task) {
            self.events = Some(e);
            changed = true;
        }
        changed
    }

    pub fn reload(&mut self) {
        self.asked = None;
    }
}

trait Names {
    fn take_names(&self) -> HashMap<String, String>;
}

impl Names for Option<Now> {
    fn take_names(&self) -> HashMap<String, String> {
        self.as_ref().map(|n| n.names.clone()).unwrap_or_default()
    }
}

fn load(mut names: HashMap<String, String>) -> Now {
    let devices = usb::devices();
    if let Ok((controllers, _)) = &devices {
        for c in controllers {
            if !names.contains_key(&c.address) {
                names.insert(c.address.clone(), gpu::pci_name(&c.address));
            }
        }
    }
    Now {
        devices,
        batteries: usb::batteries(),
        wireless: input::bluetooth().unwrap_or_default(),
        names,
    }
}

fn class(c: Class) -> &'static str {
    match c {
        Class::Keyboard => t("klavye", "keyboard"),
        Class::Mouse => t("fare", "mouse"),
        Class::OtherInput => t("başka giriş aygıtı", "other input"),
        Class::Audio => t("ses", "sound"),
        Class::Video => t("kamera", "camera"),
        Class::Storage => t("depolama", "storage"),
        Class::Network => t("ağ / seri bağlantı", "network / serial"),
        Class::Bluetooth => "Bluetooth",
        Class::Printer => t("yazıcı", "printer"),
        Class::Phone => t("telefon / kamera", "phone / camera"),
        Class::Hub => t("çoklayıcı", "hub"),
        Class::Other => t("başka", "other"),
    }
}

fn speed(mbps: f32) -> String {
    if mbps >= 1000.0 {
        format!("{} Gbit/s", num(format!("{}", mbps / 1000.0)))
    } else {
        format!("{} Mbit/s", num(format!("{mbps}")))
    }
}

fn device_row(i: usize, d: &Device) -> TableRow {
    let functions: Vec<&str> = d.classes.iter().map(|c| class(*c)).collect();
    let name = match (d.maker.trim(), d.name.trim()) {
        ("", "") => t("Adını bildirmeyen aygıt", "Device without a name").to_string(),
        (m, "") => m.to_string(),
        ("", n) => n.to_string(),
        (m, n) if n.starts_with(m) => n.to_string(),
        (m, n) => format!("{m} {n}"),
    };
    TableRow {
        id: i as i32,
        a: name.into(),
        b: functions.join(", ").into(),
        c: d.mbps
            .map_or(t("bilinmiyor", "unknown").into(), speed)
            .into(),
        d: d.port.as_str().into(),
        e: if d.asleep {
            t("uykuda", "asleep").into()
        } else {
            t("etkin", "active").into()
        },
        f: d.max_ma.map_or("—".into(), |v| format!("{v} mA")).into(),
        level: i32::from(d.classes == [Class::Hub]),
        ..TableRow::default()
    }
}

/// Coming and going of devices, newest first; repeats become one line.
fn event_rows(events: &[Event], devices: &[Device]) -> Vec<TableRow> {
    let mut seen: Vec<(&Kind, &str, f64, usize)> = Vec::new();
    for e in events.iter().rev() {
        if !matches!(e.kind, Kind::UsbGone | Kind::UsbFound | Kind::UsbError) {
            continue;
        }
        match seen.iter_mut().find(|s| *s.0 == e.kind && s.1 == e.device) {
            Some(s) => s.3 += 1,
            None => seen.push((&e.kind, &e.device, e.at, 1)),
        }
    }
    seen.into_iter()
        .take(ROWS)
        .map(|(kind, port, at, n)| {
            // The record of a device that left does not name it.
            let name = events
                .iter()
                .rev()
                .find(|e| e.kind == Kind::UsbFound && e.device == port)
                .map(|e| e.text.clone())
                .or_else(|| {
                    let d = devices.iter().find(|d| d.port == port)?;
                    Some(d.name.clone())
                })
                .unwrap_or_default();
            TableRow {
                a: when(at).into(),
                b: match kind {
                    Kind::UsbGone => t("ayrıldı", "left"),
                    Kind::UsbFound => t("bağlandı", "connected"),
                    _ => t("bağlantı hatası", "connection error"),
                }
                .into(),
                c: port.into(),
                d: name.into(),
                e: if n > 1 {
                    format!("{n} {}", t("kez", "times")).into()
                } else {
                    Default::default()
                },
                level: if *kind == Kind::UsbError { 2 } else { 0 },
                ..Default::default()
            }
        })
        .collect()
}

fn groups(now: &Now, controllers: &[Controller]) -> Vec<Group> {
    let mut batteries = Group::new(t("Aygıt pilleri", "Device batteries"));
    for b in &now.batteries {
        let value = match b.percent {
            Some(p) => pct(p.into(), 0),
            None => lang::state(&b.level).to_string(),
        };
        batteries = batteries
            .row(
                &b.name,
                if b.charging {
                    format!("{value} · {}", t("şarj oluyor", "charging"))
                } else {
                    value
                },
            )
            .warn_if(b.percent.is_some_and(|p| p <= 15.0));
    }
    if now.batteries.is_empty() {
        batteries = batteries.note(t(
            "Pil seviyesini sisteme bildiren bir aygıt yok. Kendi alıcısıyla çalışan kablosuz fare ve klavyelerin çoğu bunu bildirmez.",
            "No device reports a battery level. Most wireless mice and keyboards with a receiver of their own do not.",
        ));
    }
    let mut ports = Group::new(t("USB denetleyicileri", "USB controllers"));
    // USB 2 and USB 3 of one controller are two buses to the kernel. Each has its
    // own line, as a line may break behind the stroke of "Gbit/s".
    let mut by_chip: Vec<(&str, Vec<String>)> = Vec::new();
    for c in controllers {
        let bus = format!("{} {}", t("yol", "bus"), c.bus);
        let text = c
            .mbps
            .map_or(bus.clone(), |m| format!("{bus}: {}", speed(m)));
        match by_chip.iter_mut().find(|(a, _)| *a == c.address) {
            Some((_, all)) => all.push(text),
            None => by_chip.push((&c.address, vec![text])),
        }
    }
    for (address, buses) in by_chip {
        let name = now.names.get(address).map_or(address, |n| n.as_str());
        ports = ports.row(&format!("{name} ({address})"), buses.join("\n"));
    }
    ports = ports.note(t(
        "Aygıtın bağlantı noktası, bağlı olduğu yolun numarasıyla başlar: 1-2.4, yol 1 demektir.",
        "A device's port starts with the number of its bus: 1-2.4 is on bus 1.",
    ));
    let mut wireless = Group::new(t("Bluetooth giriş aygıtları", "Bluetooth input devices"));
    for name in &now.wireless {
        wireless = wireless.row(name, t("bağlı", "connected"));
    }
    vec![ports, batteries, wireless]
}

pub fn apply(window: &MainWindow, state: &mut State) {
    let Some(now) = &state.now else {
        return;
    };
    let (controllers, devices) = match &now.devices {
        Ok((c, d)) => (c.as_slice(), d.as_slice()),
        Err(_) => (&[][..], &[][..]),
    };
    sync(
        &state.rows,
        devices
            .iter()
            .enumerate()
            .map(|(i, d)| device_row(i, d))
            .collect(),
    );
    window.set_usb_rows(ModelRc::from(state.rows.clone()));
    let (left, right) = state.groups.show(groups(now, controllers));
    window.set_usb_left(left);
    window.set_usb_right(right);
    window.set_usb_note(
        match &now.devices {
            Err(w) => w.text(lang::current()).to_string(),
            Ok(_) => format!(
                "{} {}",
                devices.len(),
                t(
                    "bağlı aygıt · seri numaraları okunmaz",
                    "devices connected · serial numbers are not read"
                )
            ),
        }
        .into(),
    );
    let (rows, note) = match &state.events {
        None => (
            vec![],
            t("Günlük okunuyor…", "Reading the log…").to_string(),
        ),
        Some(Err(w)) => (vec![], w.text(lang::current()).to_string()),
        Some(Ok(e)) => {
            let rows = event_rows(e, devices);
            let note = if rows.is_empty() {
                t(
                    "Son 24 saatte bağlanan, ayrılan ya da hata veren USB aygıtı yok.",
                    "No USB device came, left or failed in the last 24 hours.",
                )
            } else {
                t(
                    "Kaynak: çekirdek günlüğü. Aygıtı elle çıkarmak, uyku ve yeniden başlatma da \"ayrıldı\" yazar; tek başına arıza değildir. Alıcı ile fare arasındaki telsiz kopması burada görünmez.",
                    "Source: kernel log. Unplugging, sleep and restarts also write \"left\"; that is no fault by itself. A lost radio link between receiver and mouse does not show here.",
                )
            };
            (rows, note.to_string())
        }
    };
    sync(&state.past, rows);
    window.set_usb_events(ModelRc::from(state.past.clone()));
    window.set_usb_events_note(note.into());
}

#[cfg(test)]
#[path = "usb_tests.rs"]
mod tests;
