//! Everything a plan can ask for. There is no action that runs a command, a
//! script or a file named by the plan, and none that deletes data, handles
//! passwords, switches protection off or installs anything.

use crate::Say;
use crate::json::Value;
use crate::plan::{Fault, Faults};
use crate::seal::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// Changes nothing.
    None,
    Low,
    Medium,
    High,
}

impl Risk {
    pub fn id(self) -> &'static str {
        match self {
            Risk::None => "none",
            Risk::Low => "low",
            Risk::Medium => "medium",
            Risk::High => "high",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [Risk::None, Risk::Low, Risk::Medium, Risk::High]
            .into_iter()
            .find(|r| r.id() == id)
    }

    pub fn text(self) -> Say {
        match self {
            Risk::None => Say::new("Değişiklik yok", "No change"),
            Risk::Low => Say::new("Düşük", "Low"),
            Risk::Medium => Say::new("Orta", "Medium"),
            Risk::High => Say::new("Yüksek", "High"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Normal,
    Low,
    /// Only what nobody else wants.
    Lowest,
}

impl Priority {
    pub fn id(self) -> &'static str {
        match self {
            Priority::Normal => "normal",
            Priority::Low => "low",
            Priority::Lowest => "lowest",
        }
    }

    pub fn text(self) -> Say {
        match self {
            Priority::Normal => Say::new("normal", "normal"),
            Priority::Low => Say::new("düşük", "low"),
            Priority::Lowest => Say::new("en düşük", "lowest"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Measure {
        seconds: u32,
    },
    Compare,
    Network,
    InspectProcess,
    InspectService,
    CpuPriority(Priority),
    IoPriority(Priority),
    Limits {
        /// Of one processor core.
        cpu_percent: Option<u32>,
        memory_mib: Option<u64>,
    },
    Start,
    Stop,
    Restart,
    EnableStart,
    DisableStart,
    WifiPowerSave(bool),
    /// Whether a PCI device may sleep while the computer runs.
    PciSleep(bool),
}

pub enum Need {
    Whole(u64, u64),
    One(&'static [&'static str]),
    Flag,
}

pub struct Param {
    pub name: &'static str,
    pub need: Need,
    pub required: bool,
    pub what: &'static str,
}

pub struct Spec {
    pub id: &'static str,
    /// Empty: the action needs no target.
    pub kinds: &'static [Kind],
    pub params: &'static [Param],
    /// At least one of the optional parameters has to be there.
    pub any: bool,
    pub title: [&'static str; 2],
    /// For the reader of the catalog, mostly an assistant.
    pub what: &'static str,
    pub undo: &'static str,
}

const LEVELS: &[&str] = &["normal", "low", "lowest"];
const LEVEL: &[Param] = &[Param {
    name: "level",
    need: Need::One(LEVELS),
    required: true,
    what: "normal, low, or lowest: gets only what others leave",
}];
const SLEEP: &[&str] = &["on", "auto"];
const UNTIL_RESTART: &str = "yes, to the value before; ends by itself when the computer restarts";

pub static CATALOG: [Spec; 15] = [
    Spec {
        id: "system.measure",
        kinds: &[],
        params: &[Param {
            name: "seconds",
            need: Need::Whole(10, 60),
            required: true,
            what: "duration of the measurement",
        }],
        any: false,
        title: ["Sistemi yeniden ölç", "Measure the system again"],
        what: "Measures processor, memory, disk and network load and looks for present problems. Changes nothing.",
        undo: "not needed",
    },
    Spec {
        id: "system.compare",
        kinds: &[],
        params: &[],
        any: false,
        title: [
            "Baştaki ölçümle karşılaştır",
            "Compare with the measurement at the start",
        ],
        what: "Measures as at the start of the plan and shows the differences so far. Changes nothing.",
        undo: "not needed",
    },
    Spec {
        id: "network.diagnose",
        kinds: &[],
        params: &[],
        any: false,
        title: ["Ağ ve DNS teşhisi", "Network and DNS diagnosis"],
        what: "Sends a few small packets to the router, the name servers and one server in use and measures the answer times. Never a speed test. Changes nothing.",
        undo: "not needed",
    },
    Spec {
        id: "process.inspect",
        kinds: &[Kind::Process],
        params: &[],
        any: false,
        title: ["Süreci incele", "Inspect the process"],
        what: "Reads load, memory, state, parent, unit and priorities of one process. Changes nothing.",
        undo: "not needed",
    },
    Spec {
        id: "service.inspect",
        kinds: &[Kind::Service],
        params: &[],
        any: false,
        title: ["Hizmeti incele", "Inspect the service"],
        what: "Reads state, limits, dependencies and recent errors of one service. Changes nothing.",
        undo: "not needed",
    },
    Spec {
        id: "application.cpu_priority",
        kinds: &[Kind::Process, Kind::Service],
        params: LEVEL,
        any: false,
        title: [
            "İşlemci önceliğini değiştir",
            "Change the processor priority",
        ],
        what: "Changes how much processor time a service, or the application a process belongs to, gets when others want it too. All processes of that application or service are affected. Makes no difference while the processor has time left.",
        undo: UNTIL_RESTART,
    },
    Spec {
        id: "process.io_priority",
        kinds: &[Kind::Process],
        params: LEVEL,
        any: false,
        title: ["Disk önceliğini değiştir", "Change the disk priority"],
        what: "Changes how soon the disk serves this one process when others want it too. Only for the user's own processes and disks whose scheduler supports it (bfq, mq-deadline); most NVMe drives do not.",
        undo: "yes, to the value before; ends with the process",
    },
    Spec {
        id: "service.limits",
        kinds: &[Kind::Service],
        params: &[
            Param {
                name: "cpu_percent",
                need: Need::Whole(5, 10_000),
                required: false,
                what: "most processor time, in percent of one core (200 = two cores)",
            },
            Param {
                name: "memory_mib",
                need: Need::Whole(64, 4_194_304),
                required: false,
                what: "memory from which on the service is slowed down, in MiB; it is not ended",
            },
        ],
        any: true,
        title: ["İşlemci ve bellek sınırı koy", "Limit processor and memory"],
        what: "Limits processor time, memory or both of a service until the computer restarts. Give at least one of the two.",
        undo: UNTIL_RESTART,
    },
    Spec {
        id: "service.start",
        kinds: &[Kind::Service],
        params: &[],
        any: false,
        title: ["Hizmeti başlat", "Start the service"],
        what: "Starts a service that does not run.",
        undo: "yes, by stopping it",
    },
    Spec {
        id: "service.stop",
        kinds: &[Kind::Service],
        params: &[],
        any: false,
        title: ["Hizmeti durdur", "Stop the service"],
        what: "Stops a service that runs; work in progress is cut short. It may start again by itself at the next start of the computer or by a timer.",
        undo: "yes, by starting it; interrupted work is not brought back",
    },
    Spec {
        id: "service.restart",
        kinds: &[Kind::Service],
        params: &[],
        any: false,
        title: ["Hizmeti yeniden başlat", "Restart the service"],
        what: "Stops a running service and starts it again; work in progress is cut short.",
        undo: "no; interrupted work is not brought back",
    },
    Spec {
        id: "startup.enable",
        kinds: &[Kind::Service, Kind::Startup],
        params: &[],
        any: false,
        title: ["Otomatik başlatmayı aç", "Turn on automatic start"],
        what: "The service or application starts by itself from the next start or login on. Nothing is started now.",
        undo: "yes",
    },
    Spec {
        id: "startup.disable",
        kinds: &[Kind::Service, Kind::Startup],
        params: &[],
        any: false,
        title: ["Otomatik başlatmayı kapat", "Turn off automatic start"],
        what: "The service or application no longer starts by itself. What runs now keeps running.",
        undo: "yes",
    },
    Spec {
        id: "wifi.power_save",
        kinds: &[Kind::Wifi],
        params: &[Param {
            name: "enabled",
            need: Need::Flag,
            required: true,
            what: "true saves power, false can lower delays",
        }],
        any: false,
        title: [
            "Wi-Fi güç tasarrufunu değiştir",
            "Change Wi-Fi power saving",
        ],
        what: "Switches power saving of a Wi-Fi card on or off until the connection is made anew or the computer restarts.",
        undo: "yes, to the value before",
    },
    Spec {
        id: "pci.runtime_pm",
        kinds: &[Kind::Pci],
        params: &[Param {
            name: "control",
            need: Need::One(SLEEP),
            required: true,
            what: "on keeps the device awake, auto lets it sleep when idle",
        }],
        any: false,
        title: [
            "Aygıtın çalışırken uyku iznini değiştir",
            "Change whether the device may sleep while running",
        ],
        what: "Changes runtime power management of one PCI device: graphics, USB4, NVMe or a bridge that leads to one. \"on\" can help when the log shows that this very device did not come back from sleep; it uses more power. Never changes other devices or the setting of the whole system.",
        undo: UNTIL_RESTART,
    },
];

/// Actions that can be asked for on a target of this kind.
pub fn for_kind(kind: Kind) -> impl Iterator<Item = &'static Spec> {
    CATALOG.iter().filter(move |s| s.kinds.contains(&kind))
}

impl Action {
    pub fn id(self) -> &'static str {
        match self {
            Action::Measure { .. } => "system.measure",
            Action::Compare => "system.compare",
            Action::Network => "network.diagnose",
            Action::InspectProcess => "process.inspect",
            Action::InspectService => "service.inspect",
            Action::CpuPriority(_) => "application.cpu_priority",
            Action::IoPriority(_) => "process.io_priority",
            Action::Limits { .. } => "service.limits",
            Action::Start => "service.start",
            Action::Stop => "service.stop",
            Action::Restart => "service.restart",
            Action::EnableStart => "startup.enable",
            Action::DisableStart => "startup.disable",
            Action::WifiPowerSave(_) => "wifi.power_save",
            Action::PciSleep(_) => "pci.runtime_pm",
        }
    }

    pub fn spec(self) -> &'static Spec {
        let found = CATALOG.iter().find(|s| s.id == self.id());
        found.expect("every action is in the catalog")
    }

    pub fn title(self) -> Say {
        let [tr, en] = self.spec().title;
        Say::new(tr, en)
    }

    /// Whether it changes something on the computer.
    pub fn changes(self) -> bool {
        !matches!(
            self,
            Action::Measure { .. }
                | Action::Compare
                | Action::Network
                | Action::InspectProcess
                | Action::InspectService
        )
    }

    /// What the catalog says about the action itself; a target can only make it
    /// worse.
    pub fn risk(self) -> Risk {
        match self {
            a if !a.changes() => Risk::None,
            Action::Stop | Action::Restart | Action::DisableStart | Action::PciSleep(_) => {
                Risk::Medium
            }
            _ => Risk::Low,
        }
    }

    pub fn params(self) -> Value {
        let mut all = Vec::new();
        let mut add = |k: &str, v: Value| all.push((k.to_string(), v));
        match self {
            Action::Measure { seconds } => add("seconds", f64::from(seconds).into()),
            Action::CpuPriority(p) | Action::IoPriority(p) => add("level", p.id().into()),
            Action::Limits {
                cpu_percent,
                memory_mib,
            } => {
                if let Some(p) = cpu_percent {
                    add("cpu_percent", f64::from(p).into());
                }
                if let Some(m) = memory_mib {
                    add("memory_mib", (m as f64).into());
                }
            }
            Action::WifiPowerSave(on) => add("enabled", on.into()),
            Action::PciSleep(may) => add("control", SLEEP[usize::from(may)].into()),
            _ => {}
        }
        Value::Map(all)
    }

    /// Reads action and parameters of a step; everything the catalog does not
    /// name is a fault.
    pub(crate) fn read(id: &str, params: &Value, at: &str, faults: &mut Faults) -> Option<Self> {
        let Some(spec) = CATALOG.iter().find(|s| s.id == id) else {
            faults.add(format!("{at}.action"), Fault::UnknownAction(id.into()));
            return None;
        };
        let at = format!("{at}.parameters");
        let before = faults.len();
        if !matches!(params, Value::Map(_) | Value::Null) {
            faults.add(at, Fault::Type("object"));
            return None;
        }
        for k in params.keys() {
            if !spec.params.iter().any(|p| p.name == k) {
                faults.add(at.clone(), Fault::UnknownKey(k.into()));
            }
        }
        for p in spec.params {
            let (v, at) = (params.get(p.name), format!("{at}.{}", p.name));
            if *v == Value::Null {
                if p.required || params.keys().any(|k| k == p.name) {
                    faults.add(at, Fault::Missing);
                }
                continue;
            }
            match p.need {
                Need::Whole(low, high) => {
                    let fits = v.number().is_some_and(|v| {
                        v.fract() == 0.0 && (low as f64..=high as f64).contains(&v)
                    });
                    if !fits {
                        faults.add(at, Fault::Range(low, high));
                    }
                }
                Need::One(all) if !all.contains(&v.text()) => faults.add(at, Fault::OneOf(all)),
                Need::Flag if v.flag().is_none() => faults.add(at, Fault::Type("boolean")),
                _ => {}
            }
        }
        if spec.any && params.keys().next().is_none() {
            faults.add(at, Fault::Missing);
        }
        if faults.len() > before {
            return None;
        }
        let whole = |k: &str| params.get(k).number().map(|v| v as u64);
        let level = || match params.get("level").text() {
            "low" => Priority::Low,
            "lowest" => Priority::Lowest,
            _ => Priority::Normal,
        };
        Some(match spec.id {
            "system.measure" => Action::Measure {
                seconds: whole("seconds")? as u32,
            },
            "system.compare" => Action::Compare,
            "network.diagnose" => Action::Network,
            "process.inspect" => Action::InspectProcess,
            "service.inspect" => Action::InspectService,
            "application.cpu_priority" => Action::CpuPriority(level()),
            "process.io_priority" => Action::IoPriority(level()),
            "service.limits" => Action::Limits {
                cpu_percent: whole("cpu_percent").map(|v| v as u32),
                memory_mib: whole("memory_mib"),
            },
            "service.start" => Action::Start,
            "service.stop" => Action::Stop,
            "service.restart" => Action::Restart,
            "startup.enable" => Action::EnableStart,
            "startup.disable" => Action::DisableStart,
            "wifi.power_save" => Action::WifiPowerSave(params.get("enabled").flag()?),
            "pci.runtime_pm" => Action::PciSleep(params.get("control").text() == SLEEP[1]),
            _ => return None,
        })
    }
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
