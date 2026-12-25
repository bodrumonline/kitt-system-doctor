//! Every temperature and fan sensor of the machine on one page.

use std::time::{Duration, Instant};

use ksd_olcum::sensors::{self, Chip, Part, Temp};
use slint::SharedString;

use crate::MainWindow;
use crate::lang::t;
use crate::monitor::Snapshot;
use crate::ui::groups::{Group, Groups};
use crate::ui::task::Task;

/// Each NVMe or memory sensor takes the device one to three milliseconds.
const EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct State {
    chips: Option<Vec<Chip>>,
    task: Option<Task<Vec<Chip>>>,
    asked: Option<Instant>,
    groups: Groups,
}

impl State {
    /// Call while the page is on screen; tells whether new values came in.
    pub fn poll(&mut self) -> bool {
        if self.task.is_none() && self.asked.is_none_or(|t| t.elapsed() >= EVERY) {
            self.asked = Some(Instant::now());
            self.task = Some(Task::run(sensors::read));
        }
        match Task::take(&mut self.task) {
            Some(chips) => {
                self.chips = Some(chips);
                true
            }
            None => false,
        }
    }
}

fn celsius(v: f32) -> String {
    format!("{v:.0} °C")
}

fn title(c: &Chip) -> String {
    let part = match c.part {
        Part::Processor => t("İşlemci", "Processor"),
        Part::Disk => t("Disk", "Disk"),
        Part::Memory => t("Bellek modülü", "Memory module"),
        Part::Network => t("Ağ kartı", "Network card"),
        Part::Board => t("Anakart", "Mainboard"),
        Part::Other => t("Başka", "Other"),
    };
    if c.device.is_empty() {
        format!("{part} · {}", c.driver)
    } else {
        format!("{part} · {}", c.device)
    }
}

fn label(chip: &Chip, i: usize, temp: &Temp) -> String {
    match temp.label.as_str() {
        "Composite" => t("Genel", "Overall").into(),
        // AMD: the value fans are controlled by, and the dies.
        "Tctl" => t("Denetim sıcaklığı (Tctl)", "Control temperature (Tctl)").into(),
        "" if chip.temps.len() == 1 => t("Sıcaklık", "Temperature").into(),
        "" => format!("{} {}", t("Sıcaklık", "Temperature"), i + 1),
        l => l.to_string(),
    }
}

fn temps(mut g: Group, c: &Chip) -> Group {
    for (i, x) in c.temps.iter().enumerate() {
        let limit = x.critical.or(x.warm);
        let bad = x
            .celsius
            .get()
            .zip(x.warm.or(x.critical))
            .is_some_and(|(v, l)| v >= l);
        g = g
            .reading(&label(c, i, x), &x.celsius, |v| match limit {
                Some(l) => format!("{} / {} {}", celsius(v), t("sınır", "limit"), celsius(l)),
                None => celsius(v),
            })
            .warn_if(bad);
    }
    g
}

fn rpm(v: u32) -> String {
    match v {
        0 => t("duruyor (0 devir/dk)", "stopped (0 rpm)").into(),
        v => format!("{v} {}", t("devir/dk", "rpm")),
    }
}

fn groups(chips: &[Chip], snap: &Snapshot) -> Vec<Group> {
    let mut out = Vec::new();
    // Memory modules are alike; one group is enough for all of them.
    let mut modules = Group::new(t("Bellek modülleri", "Memory modules"));
    let mut n = 0;
    let mut fans = Group::new(t("Fanlar", "Fans"));
    for c in chips {
        for (i, f) in c.fans.iter().enumerate() {
            let name = if f.label.is_empty() {
                format!("{} {} ({})", t("Fan", "Fan"), i + 1, c.driver)
            } else {
                f.label.clone()
            };
            fans = fans.reading(&name, &f.rpm, rpm);
        }
        if c.part == Part::Memory {
            for x in &c.temps {
                n += 1;
                modules = modules
                    .reading(
                        &format!("{} {n}", t("Modül", "Module")),
                        &x.celsius,
                        celsius,
                    )
                    .warn_if(x.celsius.get().zip(x.warm).is_some_and(|(v, l)| v >= l));
            }
        } else if !c.temps.is_empty() {
            out.push(temps(Group::new(title(c)), c));
        }
    }
    for g in &snap.gpus {
        out.push(
            Group::new(format!(
                "{} · {}",
                t("Ekran kartı", "Graphics card"),
                g.name
            ))
            .reading(t("Çip", "Chip"), &g.temp_c, celsius)
            .reading(t("En sıcak nokta", "Hot spot"), &g.hotspot_c, celsius)
            .reading(t("Bellek", "Memory"), &g.mem_temp_c, celsius),
        );
        if g.fan_rpm.get().is_some() {
            fans = fans.reading(&g.name, &g.fan_rpm, rpm);
        }
    }
    out.push(modules);
    let board_fans = chips.iter().any(|c| !c.fans.is_empty());
    if !board_fans {
        fans = fans.note(t(
            "Kasa ve işlemci fanları görünmüyor: anakartın sensör yongası için yüklü bir çekirdek sürücüsü yok ya da kart bu bilgiyi vermiyor.",
            "Case and processor fans are not visible: no kernel driver for the mainboard's sensor chip is loaded, or the board does not report them.",
        ));
    }
    out.push(fans);
    out
}

pub fn apply(window: &MainWindow, state: &mut State, snap: &Snapshot) {
    let Some(chips) = &state.chips else {
        return;
    };
    let (left, right) = state.groups.show(groups(chips, snap));
    window.set_sensor_left(left);
    window.set_sensor_right(right);
    window.set_sensor_note(SharedString::from(t(
        "5 saniyede bir okunur. Sınırlar aygıtın kendi bildirdikleridir; uyuyan ekran kartı uyandırılmaz.",
        "Read every 5 seconds. Limits are those the devices name themselves; a sleeping graphics card is not woken.",
    )));
}

#[cfg(test)]
#[path = "sensors_tests.rs"]
mod tests;
