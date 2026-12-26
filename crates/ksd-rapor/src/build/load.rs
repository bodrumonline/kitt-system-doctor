//! What the computer used during the measurement, and what is missing.

use super::{Area, Build};
use crate::doc::{Block, Cell, Metric, Section, Table, Unit};
use crate::words::{bytes, percent};

impl Build<'_> {
    pub(super) fn metrics(&self, areas: &[Area]) -> Vec<Metric> {
        let all = areas.contains(&Area::Load);
        let net = areas.contains(&Area::Network);
        (self.raw.series.iter())
            .filter(|s| all || net && s.key.starts_with("net."))
            .map(|s| Metric {
                key: s.key.clone(),
                label: self.label(&s.key),
                unit: s.unit,
                stat: s.stat.map_err(|w| w.text(self.l).to_string()),
            })
            .collect()
    }

    fn label(&self, key: &str) -> String {
        let t = |tr, en| self.t(tr, en);
        let known = match key {
            "cpu.load" => t("İşlemci yükü", "Processor load"),
            "cpu.temperature" => t("İşlemci sıcaklığı", "Processor temperature"),
            "memory.used" => t("Kullanılan bellek", "Memory in use"),
            "swap.used" => t("Kullanılan takas", "Swap in use"),
            "wait.cpu" => t(
                "İşlemci beklenen süre",
                "Time spent waiting for the processor",
            ),
            "wait.memory" => t("Bellek beklenen süre", "Time spent waiting for memory"),
            "wait.disk" => t("Disk beklenen süre", "Time spent waiting for a disk"),
            _ => "",
        };
        if !known.is_empty() {
            return known.into();
        }
        // The name in the middle can hold dots itself.
        let (Some((kind, rest)), Some((_, what))) = (key.split_once('.'), key.rsplit_once('.'))
        else {
            return key.into();
        };
        let name = rest
            .strip_suffix(what)
            .unwrap_or(rest)
            .trim_end_matches('.');
        let what = match (kind, what) {
            ("disk", "read") => t("okuma", "read"),
            ("disk", "write") => t("yazma", "written"),
            ("disk", "busy") => t("meşgul olduğu süre", "busy time"),
            ("disk", "latency") => t("yanıt süresi", "response time"),
            ("net", "received") => t("alınan", "received"),
            ("net", "sent") => t("gönderilen", "sent"),
            ("gpu", "load") => t("yük", "load"),
            ("gpu", "memory") => t("bellek", "memory"),
            _ => what,
        };
        match kind {
            "net" => format!("{} {name}: {what}", t("Ağ", "Network")),
            "gpu" => match self.raw.gpus.iter().find(|g| g.address == name) {
                Some(g) if !g.name.is_empty() => format!("{}: {what}", g.name),
                _ => format!("GPU {name}: {what}"),
            },
            _ => format!("Disk {name}: {what}"),
        }
    }

    pub(super) fn load(&self) -> Section {
        let (l, s) = (self.l, &self.raw.system);
        let share = |used: u64, total: u64| {
            let pct = used as f64 / total.max(1) as f64 * 100.0;
            let text = format!(
                "{} / {} ({})",
                bytes(l, used as f64),
                bytes(l, total as f64),
                percent(l, pct)
            );
            Cell::Number(used as f64, text)
        };
        let swap = if s.swap_total > 0 {
            share(s.swap_used, s.swap_total)
        } else {
            Cell::Text(self.t("takas alanı yok", "no swap space").into())
        };
        let mut facts = vec![
            self.fact(
                "cpu",
                "İşlemci yükü",
                "Processor load",
                Cell::Number(f64::from(s.cpu_total), percent(l, f64::from(s.cpu_total))),
            ),
            self.fact("memory", "Bellek", "Memory", share(s.ram_used, s.ram_total)),
            self.fact("swap", "Takas", "Swap", swap),
        ];
        let busiest = s
            .per_core
            .iter()
            .copied()
            .fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| m.max(v))));
        if let Some(v) = busiest {
            facts.push(self.fact(
                "busiest_core",
                "En yüklü çekirdek",
                "Busiest core",
                Cell::Number(f64::from(v), percent(l, f64::from(v))),
            ));
        }
        let metrics = self.metrics(&[Area::Load]);
        // Containers and virtual machines bring a row of silent links along.
        let silent =
            |m: &Metric| m.key.starts_with("net.") && m.stat.as_ref().is_ok_and(|s| s.max == 0.0);
        let hidden = metrics.iter().any(silent);
        let rows = (metrics.iter())
            .filter(|m| !silent(m))
            .map(|m| {
                let mut row = vec![Cell::Text(m.label.clone())];
                match &m.stat {
                    Ok(s) => {
                        let of = |v| Cell::Number(v, m.unit.text(l, v));
                        row.extend([of(s.mean), of(s.min), of(s.max), of(s.last)]);
                        row.push(Cell::Number(s.samples as f64, s.samples.to_string()));
                    }
                    Err(why) => {
                        row.push(Cell::Missing(format!(
                            "{} ({why})",
                            self.t("ölçülemedi", "not measured")
                        )));
                        row.extend([Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty]);
                    }
                }
                row.push(Cell::Text(unit(m.unit).into()));
                row
            })
            .collect();
        let mut note = self
            .t(
                "Bir değer tek örneğe dayanıyorsa ortalama değildir; örnek sayısına bakın.",
                "A value that rests on a single sample is no average; see the number of samples.",
            )
            .to_string();
        if hidden {
            note.push(' ');
            note.push_str(self.t(
                "Hiç trafiği olmayan ağ arayüzleri yazılmadı.",
                "Network interfaces without any traffic are left out.",
            ));
        }
        Section {
            id: "load",
            title: Area::Load.text(l).into(),
            intro: vec![super::measured(
                l,
                self.raw.method,
                self.raw.from,
                self.raw.secs,
            )],
            blocks: vec![
                Block::Facts {
                    id: "current",
                    title: self.t("En son değerler", "Latest values").into(),
                    facts,
                },
                Block::Table(Table {
                    id: "averages",
                    title: self
                        .t("Ölçüm ortalamaları", "Averages of the measurement")
                        .into(),
                    note,
                    short: 40,
                    columns: vec![
                        self.column("quantity", "Büyüklük", "Quantity"),
                        self.number("mean", "Ortalama", "Average"),
                        self.number("min", "En az", "Lowest"),
                        self.number("max", "En çok", "Highest"),
                        self.number("last", "Son", "Latest"),
                        self.number("samples", "Örnek", "Samples"),
                        crate::doc::Column {
                            data: true,
                            ..self.column("unit", "Ham birim", "Raw unit")
                        },
                    ],
                    rows,
                }),
            ],
        }
    }

    /// Everything a reader could otherwise take for "no problem there".
    pub(super) fn unmeasured(&self, areas: &[Area]) -> Section {
        let (r, l) = (self.raw, self.l);
        let has = |a: Area| areas.contains(&a);
        let mut lines: Vec<String> = Vec::new();
        if has(Area::Problems) {
            match &r.report {
                Some(report) => lines.extend(report.unmeasured.iter().map(|t| t.get(l).into())),
                None => lines.push(
                    self.t(
                        "Teşhis yapılamadı; hiçbir sorun aranmadı.",
                        "The diagnosis could not be made; no problem was looked for.",
                    )
                    .into(),
                ),
            }
        }
        for m in self.metrics(areas) {
            if let Err(why) = m.stat {
                // The diagnosis names the load of a card in its own words.
                let card = m.label.split(": ").next().unwrap_or_default();
                let load = m.key.starts_with("gpu") && m.key.ends_with(".load");
                if load && lines.iter().any(|l| l.starts_with(card)) {
                    continue;
                }
                lines.push(format!("{}: {why}", m.label));
            }
        }
        if has(Area::Hardware) {
            if let Some(w) = r.cpu.throttled.why() {
                lines.push(format!(
                    "{}: {}",
                    self.t(
                        "İşlemcinin ısı yüzünden yavaşlatılıp yavaşlatılmadığı",
                        "Whether heat slowed the processor down"
                    ),
                    w.text(l)
                ));
            }
            for (disk, h) in &r.health {
                if let Err(w) = h {
                    lines.push(format!(
                        "{} {disk}: {}",
                        self.t("Disk sağlığı", "Health of disk"),
                        w.text(l)
                    ));
                }
            }
        }
        if has(Area::Network) || has(Area::Processes) {
            if let Some(w) = r.network.status.why() {
                lines.push(format!(
                    "{}: {}",
                    self.t(
                        "Bağlantı ve süreç başına ağ trafiği",
                        "Network traffic per connection and process"
                    ),
                    w.text(l)
                ));
            }
            lines.push(
                self.t(
                    "Süreç başına UDP/QUIC trafiği: çekirdek bunu saymaz. Yönetici yetkisi isteyen sayaç rapor için başlatılmaz.",
                    "UDP/QUIC traffic per process: the kernel does not count it. The counter that needs administrator rights is never started for a report.",
                )
                .into(),
            );
        }
        if has(Area::Network) {
            if r.answers.gateway.is_none() {
                lines.push(
                    self.t(
                        "Yönlendiriciye ve internete gecikme: istenmediği için ölçülmedi.",
                        "Delay to the router and the internet: not measured because it was not asked for.",
                    )
                    .into(),
                );
            }
            lines.push(
                self.t(
                    "İnternet hızı: rapor için hız testi başlatılmaz.",
                    "Internet speed: no speed test is started for a report.",
                )
                .into(),
            );
        }
        if has(Area::Errors) {
            for (why, tr, en) in [
                (r.log, "Sistem günlüğü", "System log"),
                (r.kernel_log, "Çekirdek günlüğü", "Kernel log"),
            ] {
                if let Some(w) = why {
                    lines.push(format!("{}: {}", self.t(tr, en), w.text(l)));
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        lines.retain(|l| seen.insert(l.clone()));
        if lines.is_empty() {
            lines.push(
                self.t(
                    "Bu raporun kapsamında ölçülemeyen bir değer yok.",
                    "Nothing within this report could not be measured.",
                )
                .into(),
            );
        }
        Section {
            id: "unmeasured",
            title: self
                .t(
                    "Ölçülemeyen veya doğrulanamayan bilgiler",
                    "What could not be measured or confirmed",
                )
                .into(),
            intro: vec![
                self.t(
                    "Bunlar hakkında sonuç çıkarılmamalı; eksik ölçüm “sorun yok” demek değildir.",
                    "Draw no conclusion about these; a missing measurement does not mean that all is well.",
                )
                .into(),
            ],
            blocks: vec![Block::Lines {
                id: "unmeasured",
                title: String::new(),
                lines,
            }],
        }
    }
}

fn unit(u: Unit) -> &'static str {
    match u {
        Unit::Percent => "%",
        Unit::Celsius => "°C",
        Unit::Bytes => "B",
        Unit::BytesPerSec => "B/s",
        Unit::Ms => "ms",
    }
}
