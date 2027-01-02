//! Processes, how they belong together, and services.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use ksd_olcum::lineage;
use ksd_olcum::processes::ProcInfo;
use ksd_olcum::services::ServiceScope;
use ksd_teshis::finding::Place;

use super::{Area, Build};
use crate::doc::{Block, Cell, Column, Node, Section, Table, Unit};
use crate::words::{bytes, cell, percent};

/// Of the busiest by each measure, so the tree stays readable.
const IN_TREE: usize = 6;

fn cpu(p: &ProcInfo) -> f64 {
    f64::from(p.cpu_pct.get().unwrap_or_default())
}

fn disk(p: &ProcInfo) -> f64 {
    p.disk_read_bps.get().unwrap_or_default() + p.disk_write_bps.get().unwrap_or_default()
}

fn net(p: &ProcInfo) -> f64 {
    p.net_rx_bps.get().unwrap_or_default() + p.net_tx_bps.get().unwrap_or_default()
}

impl Build<'_> {
    fn unit_names(&self) -> HashMap<u32, &str> {
        (self.raw.units.iter())
            .flat_map(|u| u.unit.pids.iter().map(|p| (*p, u.unit.name.as_str())))
            .collect()
    }

    pub(super) fn processes(&self) -> Section {
        let l = self.l;
        let units = self.unit_names();
        let mut all: Vec<&ProcInfo> = self.raw.processes.iter().collect();
        all.sort_by(|a, b| (cpu(b).total_cmp(&cpu(a))).then_with(|| b.mem_bytes.cmp(&a.mem_bytes)));
        let rows = (all.iter())
            .map(|p| {
                let rate = |r| cell(l, r, |l, v| Unit::BytesPerSec.text(l, v));
                vec![
                    Cell::plain(&p.name),
                    Cell::Number(f64::from(p.pid), p.pid.to_string()),
                    p.parent
                        .map_or(Cell::Empty, |v| Cell::Number(f64::from(v), v.to_string())),
                    Cell::plain(&p.user),
                    cell(l, &p.cpu_pct, percent),
                    Cell::Number(p.mem_bytes as f64, bytes(l, p.mem_bytes as f64)),
                    rate(&p.disk_read_bps),
                    rate(&p.disk_write_bps),
                    rate(&p.net_rx_bps),
                    rate(&p.net_tx_bps),
                    Cell::plain(units.get(&p.pid).copied().unwrap_or_default()),
                    Cell::Time(p.start_time as f64),
                    Cell::plain(&p.cmd),
                ]
            })
            .collect();
        let data = |c: Column| Column { data: true, ..c };
        let table = Table {
            id: "processes",
            title: self.t("Süreçler", "Processes").into(),
            note: self
                .t(
                    "İşlemciyi en çok kullanan önce; yüzde bütün işlemciye göredir. UDP trafiği süreç başına sayılamadığı için ağ hızları alt sınırdır.",
                    "Busiest on the processor first; the percentage is of the whole processor. Network rates are a lower bound because UDP cannot be counted per process.",
                )
                .into(),
            short: 25,
            columns: vec![
                self.column("name", "Süreç", "Process"),
                self.number("pid", "PID", "PID"),
                data(self.number("parent_pid", "Üst süreç PID", "Parent PID")),
                self.column("user", "Kullanıcı", "User"),
                self.number("cpu_percent", "İşlemci", "Processor"),
                self.number("memory_bytes", "Bellek", "Memory"),
                self.number("disk_read_bytes_per_second", "Okuma", "Read"),
                self.number("disk_write_bytes_per_second", "Yazma", "Written"),
                self.number("received_bytes_per_second", "Alınan", "Received"),
                self.number("sent_bytes_per_second", "Gönderilen", "Sent"),
                data(self.column("unit", "Hizmet veya uygulama birimi", "Service or application unit")),
                data(self.column("started", "Başlangıç", "Started")),
                data(self.column("command", "Komut", "Command")),
            ],
            rows,
        };
        Section {
            id: "processes",
            title: Area::Processes.text(l).into(),
            intro: vec![],
            blocks: vec![Block::Table(table), self.tree(&units)],
        }
    }

    /// The busiest processes and those findings name, with all that started
    /// them.
    fn tree(&self, units: &HashMap<u32, &str>) -> Block {
        let l = self.l;
        let all = &self.raw.processes;
        let mut wanted: HashSet<u32> = HashSet::new();
        let mem = |p: &ProcInfo| p.mem_bytes as f64;
        for measure in [cpu, mem, disk, net] {
            let mut busy: Vec<&ProcInfo> = all.iter().filter(|p| measure(p) > 0.0).collect();
            busy.sort_by(|a, b| measure(b).total_cmp(&measure(a)));
            wanted.extend(busy.iter().take(IN_TREE).map(|p| p.pid));
        }
        let findings = self.raw.report.iter().flat_map(|r| &r.findings);
        wanted.extend(findings.flat_map(|f| &f.places).filter_map(|p| match p {
            Place::Process(pid) => Some(*pid),
            _ => None,
        }));
        let shown: HashSet<u32> = (wanted.iter())
            .flat_map(|pid| lineage::ancestors(all, *pid))
            .map(|p| p.pid)
            .collect();
        let part: Vec<ProcInfo> = (all.iter())
            .filter(|p| shown.contains(&p.pid))
            .cloned()
            .collect();
        let order = |a: &ProcInfo, b: &ProcInfo| -> Ordering {
            cpu(b).total_cmp(&cpu(a)).then(a.pid.cmp(&b.pid))
        };
        let nodes = (lineage::tree(&part, order).into_iter())
            .map(|(i, depth)| {
                let p = &part[i];
                let note = if wanted.contains(&p.pid) {
                    let load = match p.cpu_pct.get() {
                        Some(v) => percent(l, f64::from(v)),
                        None => self.t("ölçülemedi", "not measured").into(),
                    };
                    format!(
                        "{} {load}, {} {}",
                        self.t("işlemci", "processor"),
                        self.t("bellek", "memory"),
                        bytes(l, p.mem_bytes as f64)
                    )
                } else {
                    String::new()
                };
                Node {
                    depth,
                    pid: p.pid,
                    parent: p.parent,
                    name: p.name.clone(),
                    unit: units.get(&p.pid).copied().unwrap_or_default().into(),
                    note,
                }
            })
            .collect();
        Block::Tree {
            id: "tree",
            title: self
                .t(
                    "Süreç ağacı: en yoğunlar ve onları başlatanlar",
                    "Process tree: the busiest and what started them",
                )
                .into(),
            nodes,
        }
    }

    pub(super) fn services(&self) -> Section {
        let l = self.l;
        let scope = |s: &ServiceScope| match s {
            ServiceScope::System => self.t("sistem", "system"),
            ServiceScope::User => self.t("kullanıcı", "user"),
        };
        let columns = || {
            vec![
                self.column("name", "Hizmet", "Service"),
                self.column("state", "Durum", "State"),
                self.column("scope", "Kapsam", "Scope"),
                self.column("description", "Açıklama", "Description"),
            ]
        };
        let row = |s: &ksd_olcum::services::ServiceInfo| {
            vec![
                Cell::plain(&s.name),
                Cell::Text(format!("{} ({})", s.active, s.sub)),
                Cell::plain(scope(&s.scope)),
                Cell::plain(&s.description),
            ]
        };
        let services = &self.raw.services;
        let failed: Vec<_> = (services.iter())
            .filter(|s| s.active == "failed")
            .map(row)
            .collect();
        let mut blocks = vec![if failed.is_empty() {
            Block::Lines {
                id: "failed",
                title: self.t("Başarısız hizmetler", "Failed services").into(),
                lines: vec![if services.is_empty() {
                    self.t("Hizmetler okunamadı.", "The services could not be read.")
                        .into()
                } else {
                    self.t(
                        "Şu anda başarısız durumda hizmet yok.",
                        "No service is in a failed state now.",
                    )
                    .into()
                }],
            }
        } else {
            Block::Table(Table {
                id: "failed",
                title: self.t("Başarısız hizmetler", "Failed services").into(),
                note: String::new(),
                short: usize::MAX,
                columns: columns(),
                rows: failed,
            })
        }];
        blocks.push(self.units());
        blocks.push(Block::Table(Table {
            id: "services",
            title: self.t("Bütün hizmetler", "All services").into(),
            note: String::new(),
            short: 0,
            columns: columns(),
            rows: services.iter().map(row).collect(),
        }));
        Section {
            id: "services",
            title: Area::Services.text(l).into(),
            intro: vec![],
            blocks,
        }
    }

    fn units(&self) -> Block {
        let l = self.l;
        let mut units: Vec<_> = (self.raw.units.iter())
            .filter(|u| !u.unit.pids.is_empty() || u.unit.hidden)
            .collect();
        units.sort_by(|a, b| {
            let cpu = |u: &ksd_teshis::evidence::UnitUse| u.cpu_pct.unwrap_or_default();
            (cpu(b).total_cmp(&cpu(a))).then_with(|| b.unit.memory.cmp(&a.unit.memory))
        });
        let missing = || Cell::Missing(self.t("ölçülemedi", "not measured").into());
        let size =
            |v: Option<u64>| v.map_or_else(missing, |v| Cell::Number(v as f64, bytes(l, v as f64)));
        let rows = (units.iter())
            .map(|u| {
                vec![
                    Cell::plain(&u.unit.name),
                    Cell::plain(&u.details.description),
                    u.cpu_pct
                        .map_or_else(missing, |v| Cell::Number(v, percent(l, v))),
                    size(u.unit.memory),
                    match u.unit.limit {
                        Some(v) => Cell::Number(v as f64, bytes(l, v as f64)),
                        None => Cell::Empty,
                    },
                    Cell::Number(u.unit.pids.len() as f64, u.unit.pids.len().to_string()),
                    Cell::plain(&u.details.triggered_by.join(", ")),
                ]
            })
            .collect();
        Block::Table(Table {
            id: "units",
            title: self
                .t(
                    "Çalışan hizmet ve uygulama birimleri",
                    "Running service and application units",
                )
                .into(),
            note: self
                .t(
                    "İşlemci yüzdesi tek çekirdeğe göredir ve yalnızca rapor için ölçüm yapıldıysa vardır.",
                    "The processor percentage is of one core and exists only when a measurement was made for the report.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.column("unit", "Birim", "Unit"),
                self.column("description", "Açıklama", "Description"),
                self.number("cpu_percent_of_one_core", "İşlemci (tek çekirdek)", "Processor (one core)"),
                self.number("memory_bytes", "Bellek", "Memory"),
                self.number("memory_limit_bytes", "Bellek sınırı", "Memory limit"),
                self.number("processes", "Süreç", "Processes"),
                self.column("started_by", "Başlatan", "Started by"),
            ],
            rows,
        })
    }
}
