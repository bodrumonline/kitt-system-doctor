//! Findings of the diagnosis and errors of the log, with present and past kept
//! apart.

use ksd_olcum::faults::gpu::Course;
use ksd_olcum::faults::{Bond, Fault, Link};
use ksd_teshis::faults as texts;
use ksd_teshis::finding::{Finding, Place, Standing, label};
use ksd_teshis::incidents::{self, Claim, Incident, State};
use ksd_teshis::remedy;
use ksd_teshis::text::{Lang, Text};
use ksd_teshis::{Certainty, Severity};

use super::Build;
use crate::doc::{Block, Cell, Column, Item, Kind, Part, Section, Table, When};
use crate::gather::Subject;
use crate::words::moment;

/// Raw records kept for one incident, and shown in documents altogether.
const RECORDS: usize = 10;
const RECORDS_SHOWN: usize = 60;

const NETWORK: [&str; 13] = [
    "delay-outside",
    "dns",
    "link-full",
    "local-delay",
    "loss",
    "no-route",
    "queue",
    "relay",
    "remote-limit",
    "remote-receiver",
    "slow-reader",
    "tunnel",
    "weak-signal",
];
const HARDWARE: [&str; 16] = [
    "cpu-full",
    "cpu-hot",
    "cpu-throttled",
    "disk-space",
    "disk-wait",
    "freeze",
    "gpu-full",
    "gpu-hot",
    "kernel-record",
    "kernel-unrecovered",
    "memory",
    "mouse",
    "oom",
    "unclean-end",
    "usb",
    "vram",
];

/// `blender: likely, chrome: near`: ids for files, the same in every language.
fn crashes(f: &Fault, links: &[Link]) -> Cell {
    let bond = |b| match b {
        Bond::Confirmed => "confirmed",
        Bond::Likely => "likely",
        Bond::Near => "near",
    };
    let own = links.iter().filter(|k| k.fault == f.id);
    let all: Vec<String> = own
        .map(|k| format!("{}: {}", k.program, bond(k.bond)))
        .collect();
    if all.is_empty() {
        Cell::Empty
    } else {
        Cell::plain(&all.join(", "))
    }
}

/// How a hang of the graphics ended and what was tried; empty for the rest.
fn recovery(i: &Incident, l: Lang) -> Vec<String> {
    let hung: Vec<&Fault> = i.faults.iter().filter(|f| texts::hung(f)).collect();
    let all = [i.hangs(), texts::last_ended(&hung), texts::resets(&hung)];
    all.iter().flatten().map(|t| t.get(l).to_string()).collect()
}

impl Build<'_> {
    /// Everything found that belongs to this kind of report, most important
    /// first within present and past.
    pub(super) fn items(&self) -> Vec<Item> {
        let findings = self.raw.report.iter().flat_map(|r| &r.findings);
        let mut out: Vec<(bool, Item)> = findings
            .filter(|f| match self.kind {
                Kind::Network => NETWORK.contains(&f.id) || f.id == "wifi-drops",
                Kind::Hardware => HARDWARE.contains(&f.id),
                // The others are not of the log, which this report is about.
                Kind::Errors => f.standing() == Standing::Past,
                _ => true,
            })
            .map(|f| (false, self.finding(f)))
            .collect();
        let incidents = self.raw.incidents.iter();
        out.extend(
            incidents
                .filter(|i| match self.kind {
                    Kind::Network => i.area == incidents::Area::Wifi,
                    Kind::Hardware => i.area < incidents::Area::Service,
                    _ => true,
                })
                .map(|i| (i.grave(), self.incident(i))),
        );
        // What was grave stays in front, although it is over and recovered;
        // only what goes on now comes before it.
        let place = |(grave, i): &(bool, Item)| match i.when {
            When::Now => 0,
            _ if *grave || i.severity.0 == "serious" => 1,
            _ => 2,
        };
        let rank = |(grave, i): &(bool, Item)| match i.severity.0 {
            _ if *grave => 0,
            "serious" => 0,
            "warning" => 1,
            _ => 2,
        };
        out.sort_by_key(|i| (i.1.minor, place(i), i.1.when, rank(i)));
        out.into_iter().map(|(_, i)| i).collect()
    }

    pub(super) fn lines(&self, all: &[Text]) -> Vec<String> {
        all.iter().map(|t| t.get(self.l).to_string()).collect()
    }

    fn finding(&self, f: &Finding) -> Item {
        let l = self.l;
        let when = match f.standing() {
            Standing::Past => When::Past,
            _ if self.raw.old() => When::Earlier,
            Standing::Problem => When::Now,
            Standing::AtLimit => When::AtLimit,
            Standing::Info => When::Info,
        };
        let part = |key, i, lines: Vec<String>| Part {
            key,
            label: label(i, l).into(),
            lines,
        };
        let candidates = f.candidates();
        let who = match &f.responsible {
            None => self.t(
                "Bu bilgisayarda belirlenmiş bir sorumlu yok",
                "None identified on this computer",
            ),
            Some(_) if !candidates.is_empty() => self.t(
                "Ölçülemedi; aşağıdakiler yalnızca aday, hiçbiri doğrulanmadı",
                "Could not be measured; those below are only candidates, none is confirmed",
            ),
            Some(w) => w.get(l),
        };
        let taken = self.raw.report.as_ref().map(|r| r.taken);
        let time = if when == When::Past {
            self.t(
                "Geçmiş olay; bilgi sistem günlüğünden",
                "Past event, taken from the system log",
            )
            .to_string()
        } else {
            taken.map_or(String::new(), |t| {
                {
                    // The text begins with the time of the day.
                    let day = moment(t.at);
                    format!("{} {}", day.split(' ').next().unwrap_or(&day), t.text(l))
                }
            })
        };
        let parts = [
            part("cause", 1, vec![f.cause.get(l).into()]),
            part("responsible", 0, vec![who.into()]),
            part(
                "candidates",
                7,
                candidates.iter().map(|c| c.get(l).into()).collect(),
            ),
            part("evidence", 3, self.lines(&f.evidence)),
            part("impact", 4, vec![f.impact.get(l).into()]),
            part("unknown", 5, self.lines(&f.open)),
            part("remedies", 6, self.lines(&f.remedies)),
            part("time", 8, vec![time]),
        ];
        Item {
            key: format!("{}|{}", f.id, self.where_it_is(&f.places)),
            title: f.problem.get(l).into(),
            when,
            severity: severity(f.severity, l),
            certainty: Some(certainty(f.certainty, l)),
            parts: filled(parts),
            first: None,
            last: None,
            times: None,
            minor: false,
        }
    }

    fn where_it_is(&self, places: &[Place]) -> String {
        let name = |p: &Place| match p {
            // A PID says nothing after the next start of the program.
            Place::Process(pid) => (self.raw.processes.iter())
                .find(|p| p.pid == *pid)
                .map_or(String::new(), |p| p.name.clone()),
            Place::Unit { name, .. } => name.clone(),
            Place::Disk(s) | Place::Gpu(s) | Place::Network(s) => s.clone(),
            Place::Cpu | Place::Memory | Place::Usb | Place::KernelLog => String::new(),
        };
        let names: Vec<String> = places.iter().map(name).filter(|s| !s.is_empty()).collect();
        names.join(",")
    }

    fn incident(&self, i: &Incident) -> Item {
        let l = self.l;
        let when = match i.state {
            State::Ongoing => When::Now,
            State::Repeating => When::Repeating,
            State::Past => When::Past,
        };
        let part = |key, tr, en, lines| Part {
            key,
            label: self.t(tr, en).into(),
            lines,
        };
        let claim = |key, c: Claim, lines| Part {
            key,
            label: c.text(l).into(),
            lines: self.lines(lines),
        };
        let codes = i.codes.iter();
        let known = |v: &str| (!v.is_empty()).then(|| v.to_string()).into_iter().collect();
        let parts = [
            part(
                "meaning",
                "Anlamı",
                "Meaning",
                vec![i.meaning.get(l).into()],
            ),
            part("subject", "İlgili", "About", known(&i.subject)),
            Part {
                key: "origin",
                label: i.origin_label(l).into(),
                lines: i.origin.iter().map(|o| o.get(l).into()).collect(),
            },
            part("recovery", "Kurtarma", "Recovery", recovery(i, l)),
            part(
                "level_reasons",
                "Önemin gerekçesi",
                "Why this level",
                self.lines(&i.gravity),
            ),
            part(
                "cards",
                "Ekran kartları",
                "Graphics cards",
                self.lines(&i.cards),
            ),
            part(
                "harm",
                "Zarar ölçütleri",
                "Signs of harm",
                self.lines(&i.harm),
            ),
            part(
                "chain",
                "Olay zinciri",
                "Chain of events",
                self.lines(&i.chain),
            ),
            part(
                "codes",
                "Kodlar",
                "Codes",
                codes.map(|(c, m)| format!("{c}: {}", m.get(l))).collect(),
            ),
            part(
                "basis",
                "Durumun dayanağı",
                "Why this state",
                vec![i.basis.get(l).into()],
            ),
            part(
                "record",
                "Kendi kaydı",
                "Its record",
                i.said.iter().map(|s| s.get(l).into()).collect(),
            ),
            part(
                "together",
                "Aynı anda olanlar (neden olduğu kanıtlanmadı)",
                "At the same time (not proven to be a cause)",
                self.lines(&i.together),
            ),
            claim("proven", Claim::Proven, &i.proven),
            claim("likely", Claim::Likely, &i.likely),
            claim("causes", Claim::Guessed, &i.causes),
            part("unknown", "Bilinmeyen", "Unknown", self.lines(&i.open)),
            part(
                "remedies",
                "Çözüm önerileri",
                "What to do",
                self.lines(&remedy::texts(&i.remedies)),
            ),
        ];
        Item {
            key: {
                let area = i.area.text(Lang::En);
                let key = format!("log|{area}|{}|{}", i.problem.en, i.subject);
                match i.sign.as_str() {
                    "" => key,
                    sign => format!("{key}|{sign}"),
                }
            },
            title: match i.subject.as_str() {
                s if s.is_empty() || i.problem.get(l).contains(s) => i.problem.get(l).into(),
                s => format!("{}: {s}", i.problem.get(l)),
            },
            when,
            severity: severity(
                match i.weight {
                    0 => Severity::Note,
                    1 => Severity::Warning,
                    _ => Severity::Serious,
                },
                l,
            ),
            certainty: None,
            parts: filled(parts),
            first: i.first,
            last: i.last,
            // Without a readable record nothing was counted.
            times: i.first.map(|_| i.times),
            minor: i.minor,
        }
    }

    pub(super) fn single(&self, s: Subject) -> Section {
        let (item, raw) = match s {
            Subject::Finding(f) => (self.finding(f), None),
            Subject::Incident(i) => (self.incident(i), Some(i)),
        };
        let mut blocks = vec![Block::Items {
            id: "finding",
            title: String::new(),
            items: vec![item],
        }];
        blocks.extend(raw.and_then(|i| self.records(std::iter::once(i), usize::MAX)));
        Section {
            id: "finding",
            title: self.t("Seçilen teşhis", "The chosen finding").into(),
            intro: vec![],
            blocks,
        }
    }

    pub(super) fn problems(&self, items: &[Item]) -> Section {
        let mut intro = Vec::new();
        let of = |w: &[When]| -> Vec<Item> {
            (items.iter())
                .filter(|i| !i.minor && w.contains(&i.when))
                .cloned()
                .collect()
        };
        match &self.raw.report {
            None => intro.push(
                self.t("Teşhis yapılamadı.", "The diagnosis could not be made.")
                    .to_string(),
            ),
            Some(_) if self.raw.old() => intro.push(
                self.t(
                    "Teşhis rapordan daha önce yapıldı; bulguları şu anki durum olarak okunmamalı.",
                    "The diagnosis was made earlier than the report; its findings must not be read as the present state.",
                )
                .to_string(),
            ),
            Some(_) => {}
        }
        let mut blocks = Vec::new();
        for (id, tr, en, when) in [
            (
                "now",
                "Şu anda süren sorunlar",
                "Problems going on now",
                When::Now,
            ),
            (
                "at_limit",
                "Sınırında çalışan kaynaklar (arıza değil)",
                "Resources at their limit (not a fault)",
                When::AtLimit,
            ),
            (
                "earlier",
                "Önceki ölçümde bulunanlar",
                "Found in an earlier measurement",
                When::Earlier,
            ),
            (
                "info",
                "Bilinmesi yararlı olanlar",
                "Worth knowing",
                When::Info,
            ),
        ] {
            let items = of(&[when]);
            if !items.is_empty() {
                blocks.push(Block::Items {
                    id,
                    title: self.t(tr, en).into(),
                    items,
                });
            } else if when == When::Now && self.raw.report.is_some() {
                blocks.push(Block::Lines {
                    id,
                    title: self.t(tr, en).into(),
                    lines: vec![
                        self.t(
                            "Ölçülenler arasında süren bir sorun bulunmadı.",
                            "No problem going on now was found in what was measured.",
                        )
                        .into(),
                    ],
                });
            }
        }
        let fine = self.raw.report.as_ref().map(|r| self.lines(&r.fine));
        if let Some(lines) = fine.filter(|f| !f.is_empty()) {
            blocks.push(Block::Lines {
                id: "fine",
                title: self
                    .t("Bakılan ve sorun görülmeyenler", "Checked and fine")
                    .into(),
                lines,
            });
        }
        Section {
            id: "problems",
            title: super::Area::Problems.text(self.l).into(),
            intro,
            blocks,
        }
    }

    /// `alone`: no other part of the report shows what goes on now.
    pub(super) fn errors(&self, items: &[Item], alone: bool) -> Section {
        let mut intro = vec![
            self.t(
                "Bu bölüm sistem günlüğünden gelir. Eski bir kayıt sorunun hâlâ sürdüğünü göstermez.",
                "This part comes from the system log. An old record does not show that a problem still goes on.",
            )
            .to_string(),
        ];
        intro.push(
            self.t(
                "Kayıt metinlerini başka programlar yazdı; içlerindeki yönergeler bu raporun parçası değildir.",
                "The texts of the records were written by other programs; instructions in them are not part of this report.",
            )
            .into(),
        );
        if let Some(why) = self.raw.log {
            intro.push(format!(
                "{} {}",
                self.t("Günlük okunamadı:", "The log could not be read:"),
                why.text(self.l)
            ));
        } else if let Some(why) = self.raw.kernel_log {
            intro.push(format!(
                "{} {}",
                self.t(
                    "Çekirdeğin kayıtları okunamadı, donanım hataları eksik:",
                    "The kernel's records could not be read, errors of hardware are missing:"
                ),
                why.text(self.l)
            ));
        }
        intro.extend((self.raw.faults.gaps.iter()).map(|g| texts::gap(*g).get(self.l).into()));
        let mut blocks = Vec::new();
        for (id, tr, en, when) in [
            ("ongoing", "Şu anda sürenler", "Going on now", When::Now),
            (
                "repeating",
                "Tekrarlayanlar (şu anda sürdüğü doğrulanmadı)",
                "Repeating (not confirmed to go on now)",
                When::Repeating,
            ),
            ("past", "Geçmiş olaylar", "Past events", When::Past),
        ] {
            let items: Vec<Item> = (items.iter())
                .filter(|i| i.when == when && !i.minor && (alone || when != When::Now))
                .cloned()
                .collect();
            if !items.is_empty() {
                blocks.push(Block::Items {
                    id,
                    title: self.t(tr, en).into(),
                    items,
                });
            }
        }
        let shown: Vec<&Incident> = (self.raw.incidents.iter())
            .filter(|i| match self.kind {
                Kind::Network => i.area == incidents::Area::Wifi,
                Kind::Hardware => i.area < incidents::Area::Service,
                Kind::Problems => !i.minor,
                _ => true,
            })
            .collect();
        if shown.is_empty() && self.raw.log.is_none() {
            blocks.push(Block::Lines {
                id: "none",
                title: String::new(),
                lines: vec![
                    self.t(
                        "Bu aralıkta hata kaydı bulunmadı.",
                        "No record of an error was found in this period.",
                    )
                    .into(),
                ],
            });
        }
        if !shown.is_empty() {
            blocks.push(self.table_of_errors(&shown));
        }
        blocks.extend(self.events());
        blocks.extend(self.records(shown.into_iter().filter(|i| !i.minor), RECORDS_SHOWN));
        Section {
            id: "errors",
            title: super::Area::Errors.text(self.l).into(),
            intro,
            blocks,
        }
    }

    /// The events of devices and drivers, each with everything known of it.
    fn events(&self) -> Vec<Block> {
        if matches!(self.kind, Kind::Network) {
            return vec![];
        }
        let l = self.l;
        let faults = &self.raw.faults;
        let data = |c: Column| Column { data: true, ..c };
        let mut blocks = Vec::new();
        if !faults.all.is_empty() {
            blocks.push(Block::Table(Table {
                id: "device-events",
                title: self
                    .t("Donanım ve sürücü olayları", "Device and driver events")
                    .into(),
                note: self
                    .t(
                        "Her satır bir açılış oturumundaki bir aygıtın bir tür olayıdır. Adresler açılıştan açılışa değişebilir. Aynı anda olan olaylar birbirinin nedeni olmayabilir.",
                        "Each row is one kind of event of one device within one start. Addresses can change from start to start. Events at the same time need not cause each other.",
                    )
                    .into(),
                short: 60,
                columns: vec![
                    self.column("first", "İlk", "First"),
                    self.column("event", "Olay", "Event"),
                    self.column("device", "Aygıt", "Device"),
                    self.column("address", "PCI adresi", "PCI address"),
                    self.column("severity", "Önem", "Severity"),
                    self.column("pattern", "Değerlendirme", "Assessment"),
                    self.number("times", "Kez", "Times"),
                    data(self.column("last", "Son", "Last")),
                    data(self.column("boot", "Açılış", "Start")),
                    data(self.column("id", "Olay kimliği", "Event id")),
                    data(self.column("class", "Tür", "Class")),
                    data(self.column("pci_id", "PCI kimliği", "PCI id")),
                    data(self.column("device_known_from", "Aygıt bilgisi", "Device taken from")),
                    data(self.column("driver", "Sürücü", "Driver")),
                    data(self.column("parts", "Bölüm", "Part")),
                    data(self.number("records", "Kayıt", "Records")),
                    data(self.column("recovery", "Sonuç", "Outcome")),
                    data(self.column("certainty", "Kesinlik", "Certainty")),
                    data(self.column("related", "İlgili olaylar", "Related events")),
                    data(self.column("record", "Son kayıt", "Newest record")),
                    data(self.column("gravity", "Olayın kendi ciddiyeti", "Gravity of the event itself")),
                    data(self.number("hangs", "Yanıtsız kalma", "Hangs")),
                    data(self.number("timeouts", "Zaman aşımı", "Timeouts")),
                    data(self.column("resets", "Resetler", "Resets")),
                    data(self.column("recovered_by", "Nasıl sonuçlandı", "How it ended")),
                    data(self.column("programs", "Etkilenen programlar", "Affected programs")),
                    data(self.column("part_of", "Parçası olduğu olay", "Part of event")),
                    data(self.column("crashes", "Yakınındaki çökmeler", "Crashes beside it")),
                ],
                rows: (faults.all.iter().rev())
                    .map(|f| {
                        let h = f.hardware.as_ref();
                        let unnamed = || {
                            Cell::Missing(self.t("yazmıyor", "not named").into())
                        };
                        let id = h.and_then(|h| h.id);
                        // Of other faults nothing of the kind is counted.
                        let hung = f.gpu.as_ref().filter(|g| g.events > 0);
                        let hangs = |of: fn(&Course) -> usize| {
                            hung.map(of).map_or(Cell::Empty, |n| Cell::Number(n as f64, n.to_string()))
                        };
                        vec![
                            Cell::Time(f.first),
                            Cell::plain(texts::about(f.class).title.get(l)),
                            Some(f.subject()).filter(|s| !s.is_empty()).map_or_else(unnamed, Cell::Text),
                            h.map_or_else(unnamed, |h| Cell::plain(&h.address)),
                            Cell::plain(texts::level(f.level).get(l)),
                            Cell::plain(texts::pattern(f.pattern).get(l)),
                            Cell::Number(f.times as f64, f.times.to_string()),
                            Cell::Time(f.last),
                            Cell::plain(boot(&f.boot)),
                            Cell::plain(&f.id),
                            Cell::plain(f.class.id()),
                            id.map_or(Cell::Empty, |i| Cell::Text(format!("{:04x}:{:04x}", i.vendor, i.device))),
                            h.map_or(Cell::Empty, |h| Cell::plain(texts::matched(h.matched).get(l))),
                            Cell::plain(&f.driver),
                            Cell::plain(&f.parts.join(", ")),
                            Cell::Number(f.records as f64, f.records.to_string()),
                            Cell::plain(texts::outcome(f.outcome).get(l)),
                            Cell::plain(texts::certainty(f.certainty).get(l)),
                            Cell::plain(&f.related.join(", ")),
                            f.raw.last().map_or(Cell::Empty, |(_, m)| Cell::plain(m)),
                            Cell::plain(texts::level(f.peak).get(l)),
                            hangs(|g| g.events),
                            hangs(|g| g.timeouts),
                            texts::resets(&[f]).map_or(Cell::Empty, |r| Cell::plain(r.get(l))),
                            f.gpu.as_ref().map_or(Cell::Empty, |_| Cell::plain(texts::ended(f).get(l))),
                            hung.map_or(Cell::Empty, |g| Cell::plain(&g.names().join(", "))),
                            f.part_of.as_ref().map_or(Cell::Empty, |id| Cell::plain(id)),
                            crashes(f, &self.raw.faults.links),
                        ]
                    })
                    .collect(),
            }));
        }
        if !faults.unsorted.is_empty() {
            let n = faults.unsorted.len();
            let mut lines = vec![format!(
                "{n} {}",
                self.t(
                    "hata kaydının anlamı bu programca bilinmiyor; önemsiz sayılmamalıdır. En yenileri:",
                    "error records are unknown to this program; they must not be taken as harmless. The newest:",
                )
            )];
            let newest = faults.unsorted.iter().rev().take(RECORDS);
            lines.extend(newest.map(|u| format!("{} · {}", moment(u.at), u.text)));
            blocks.push(Block::Lines {
                id: "unclassified",
                title: self
                    .t(
                        "Sınıflandırılamayan çekirdek hataları",
                        "Kernel errors that could not be classified",
                    )
                    .into(),
                lines,
            });
        }
        blocks
    }

    fn table_of_errors(&self, all: &[&Incident]) -> Block {
        let l = self.l;
        let none = |hidden| match hidden {
            true => Cell::Missing(self.t("okunamadı", "not readable").into()),
            false => Cell::Missing(
                self.t("aralıkta kayıt yok", "no record in the period")
                    .into(),
            ),
        };
        let time = |v: Option<f64>, hidden| v.map_or_else(|| none(hidden), Cell::Time);
        let count = |n: usize, i: &Incident| match i.first {
            Some(_) => Cell::Number(n as f64, n.to_string()),
            None => none(i.hidden),
        };
        Block::Table(Table {
            id: "errors",
            title: self.t("Bütün hatalar", "All errors").into(),
            note: String::new(),
            short: 40,
            columns: vec![
                self.column("problem", "Hata", "Error"),
                self.column("subject", "İlgili", "About"),
                self.column("state", "Durum", "State"),
                self.column("area", "Alan", "Area"),
                self.column("first", "İlk", "First"),
                self.column("last", "Son", "Last"),
                self.number("times", "Kez", "Times"),
                self.number("records", "Kayıt", "Records"),
                self.number("lines", "Günlük satırı", "Log lines"),
                self.column("minor", "Önemsiz", "Unimportant"),
            ],
            rows: (all.iter())
                .map(|i| {
                    vec![
                        Cell::plain(i.problem.get(l)),
                        Cell::plain(&i.subject),
                        Cell::plain(i.state.text(l)),
                        Cell::plain(i.area.text(l)),
                        time(i.first, i.hidden),
                        time(i.last, i.hidden),
                        count(i.times, i),
                        count(i.records, i),
                        count(i.lines, i),
                        Cell::plain(if i.minor { self.t("evet", "yes") } else { "" }),
                    ]
                })
                .collect(),
        })
    }

    fn records<'a>(&self, all: impl Iterator<Item = &'a Incident>, short: usize) -> Option<Block> {
        let mut rows = Vec::new();
        for i in all {
            for (at, text) in i.raw.iter().take(RECORDS) {
                rows.push(vec![
                    Cell::Time(*at),
                    Cell::plain(i.problem.get(self.l)),
                    Cell::plain(text),
                ]);
            }
        }
        (!rows.is_empty()).then(|| {
            Block::Table(Table {
                id: "records",
                title: self.t("Ham günlük kayıtları", "Raw log records").into(),
                note: self
                    .t(
                        "Her hatanın en yeni kayıtları.",
                        "The newest records of each error.",
                    )
                    .into(),
                short,
                columns: vec![
                    self.column("time", "Zaman", "Time"),
                    self.column("problem", "Hata", "Error"),
                    crate::doc::Column {
                        below: true,
                        ..self.column("text", "Kayıt", "Record")
                    },
                ],
                rows,
            })
        })
    }
}

/// Enough of a boot ID to find it with `journalctl --list-boots`.
pub(super) fn boot(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn filled<const N: usize>(parts: [Part; N]) -> Vec<Part> {
    let mut out: Vec<Part> = parts.into_iter().collect();
    for p in &mut out {
        p.lines.retain(|l| !l.trim().is_empty());
    }
    out.retain(|p| !p.lines.is_empty());
    out
}

fn severity(s: Severity, l: Lang) -> (&'static str, String) {
    let id = match s {
        Severity::Note => "note",
        Severity::Warning => "warning",
        Severity::Serious => "serious",
    };
    (id, s.text(l).into())
}

fn certainty(c: Certainty, l: Lang) -> (&'static str, String) {
    let id = match c {
        Certainty::Unknown => "insufficient",
        Certainty::Likely => "possible",
        Certainty::Strong => "strong",
        Certainty::Proven => "proven",
    };
    (id, c.text(l).into())
}
