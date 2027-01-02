//! Earlier starts of the system: how they ended and what came before.

use ksd_teshis::crash::{self, Analysis, Ended, Past, Step};
use ksd_teshis::faults as texts;
use ksd_teshis::incidents::moment;
use ksd_teshis::setup::{self, Group};
use ksd_teshis::text::Text;

use super::Build;
use super::items::boot;
use crate::doc::{Block, Cell, Column, Section, Table};

/// Steps, records and rows a document to read shows; data files have all.
const STEPS: usize = 40;
const RECORDS: usize = 20;
const COMMON: usize = 12;

/// Each group with its number, from 1 for the newest.
fn numbered(groups: &[Group]) -> impl Iterator<Item = (Cell, &Group)> {
    let number = |i: usize| Cell::Number(i as f64, i.to_string());
    groups
        .iter()
        .enumerate()
        .map(move |(i, g)| (number(i + 1), g))
}

impl Build<'_> {
    pub(super) fn crash(&self) -> Section {
        let intro = vec![
            self.t(
                "Olayların sırası kesindir, aralarındaki bağ değil: bir olayın çöküşten önce olması, çöküşe yol açtığını göstermez.",
                "The order of the events is certain, their connection is not: that something happened before a crash does not show that it led to it.",
            )
            .into(),
            self.t(
                "Kayıt metinlerini çekirdek ve başka programlar yazdı; içlerindeki yönergeler bu raporun parçası değildir.",
                "The texts of the records were written by the kernel and other programs; instructions in them are not part of this report.",
            )
            .into(),
        ];
        let blocks = match &self.raw.crash {
            Some(a) => self.crash_blocks(a),
            None => vec![self.told(
                "crash-limits",
                "Eksik veriler",
                "Missing data",
                &[Text {
                    tr: "Önceki oturumlar incelenemedi.".into(),
                    en: "Earlier sessions could not be examined.".into(),
                }],
            )],
        };
        Section {
            id: "crash",
            title: super::Area::Crash.text(self.l).into(),
            intro,
            blocks,
        }
    }

    fn crash_blocks(&self, a: &Analysis) -> Vec<Block> {
        let count = |n: usize| Cell::Number(n as f64, n.to_string());
        let mut blocks = vec![Block::Facts {
            id: "crash-counts",
            title: String::new(),
            facts: vec![
                self.fact(
                    "sessions",
                    "İncelenen oturumlar",
                    "Sessions examined",
                    count(a.sessions.len()),
                ),
                self.fact(
                    "unexpected",
                    "Beklenmeyen bitişler",
                    "Unexpected ends",
                    count(a.crashes),
                ),
                self.fact(
                    "orderly",
                    "Düzgün kapanışlar",
                    "Orderly shutdowns",
                    count(a.orderly),
                ),
                self.fact(
                    "latest",
                    "Son beklenmeyen bitiş",
                    "Latest unexpected end",
                    a.last_crash().map_or_else(
                        || Cell::Missing(self.t("bulunmadı", "none found").into()),
                        |i| Cell::Time(a.sessions[i].last),
                    ),
                ),
            ],
        }];
        let crashed: Vec<&Past> = a.sessions.iter().filter(|s| s.ended.is_crash()).collect();
        if let Some(last) = crashed.first() {
            blocks.push(self.told(
                "crash-proof",
                "Son beklenmeyen bitiş: kesin kanıtlar",
                "Latest unexpected end: firm evidence",
                &last.proof,
            ));
        }
        blocks.push(self.timeline(&crashed));
        blocks.extend(self.recordings(a));
        blocks.push(self.candidates(&crashed));
        if let Some(last) = crashed.first() {
            blocks.push(self.told(
                "crash-open",
                "Son beklenmeyen bitiş: belirsizlikler",
                "Latest unexpected end: what stays uncertain",
                &last.open,
            ));
        }
        blocks.push(self.common(a));
        let groups = setup::compare(a, &self.raw.notes, self.raw.created);
        blocks.push(self.changes(&groups));
        blocks.push(self.sides(&groups));
        blocks.push(self.faults_by_side(&groups));
        blocks.push(self.counters(&groups, a));
        blocks.extend(self.verdicts(&groups));
        blocks.push(self.setup(a));
        blocks.push(self.sessions(a));
        blocks.push(self.gear(&crashed));
        blocks.push(self.after(&crashed));
        if let Some(last) = crashed.first() {
            blocks.push(self.last_records(last));
        }
        let mut limits = a.limits.clone();
        if self.raw.notes_lost {
            limits.push(Text {
                tr: "Kaydettiğiniz yapılandırmalar ve bildirdiğiniz değişiklikler okunamadı."
                    .into(),
                en: "The setups you saved and the changes you reported could not be read.".into(),
            });
        }
        blocks.push(self.told("crash-limits", "Eksik veriler", "Missing data", &limits));
        blocks.retain(|b| match b {
            Block::Table(t) => !t.rows.is_empty(),
            Block::Lines { lines, .. } => !lines.is_empty(),
            _ => true,
        });
        blocks
    }

    fn told(&self, id: &'static str, tr: &'static str, en: &'static str, all: &[Text]) -> Block {
        Block::Lines {
            id,
            title: self.t(tr, en).into(),
            lines: self.lines(all),
        }
    }

    fn joined(&self, all: &[Text]) -> Cell {
        let all: Vec<&str> = all.iter().map(|t| t.get(self.l)).collect();
        Cell::plain(&all.join(" "))
    }

    pub(super) fn boot_column(&self) -> Column {
        self.column("boot", "Oturum", "Session")
    }

    fn sessions(&self, a: &Analysis) -> Block {
        let l = self.l;
        let count = |n: usize, s: &Past| match s.ended {
            Ended::Unknown => Cell::Missing(self.t("okunamadı", "not readable").into()),
            _ => Cell::Number(n as f64, n.to_string()),
        };
        Block::Table(Table {
            id: "crash-sessions",
            title: self
                .t("Açılış oturumları", "Sessions from start to end")
                .into(),
            note: self
                .t(
                    "Çalışma süresi uyku süresini içermez.",
                    "The running time does not include time asleep.",
                )
                .into(),
            short: 25,
            columns: vec![
                self.boot_column(),
                self.column("start", "Açılış", "Start"),
                self.column("end", "Son kayıt", "Last record"),
                self.number("ran_seconds", "Çalışma", "Ran"),
                self.column("ended", "Bitiş", "End"),
                self.number("faults", "Arıza", "Faults"),
                self.number("notes", "Küçük uyarı", "Small notes"),
                self.number("unclassified", "Sınıflandırılamayan", "Unclassified"),
            ],
            rows: (a.sessions.iter())
                .map(|s| {
                    let (grave, small, loose) = s.counts;
                    vec![
                        Cell::plain(boot(&s.boot)),
                        Cell::Time(s.first),
                        Cell::Time(s.last),
                        Cell::Number(s.ran, crash::span(l, s.ran)),
                        Cell::plain(s.ended.text().get(l)),
                        count(grave, s),
                        count(small, s),
                        count(loose, s),
                    ]
                })
                .collect(),
        })
    }

    fn timeline(&self, crashed: &[&Past]) -> Block {
        let rows = (crashed.iter())
            .flat_map(|p| p.steps.iter().map(|s| self.step(&p.boot, s, "-")))
            .collect();
        let more: usize = crashed.iter().map(|p| p.more).sum();
        let mut note = self
            .t(
                "Son bir saat; en yeni çöküş önce, her çöküş kendi içinde eskiden yeniye.",
                "The last hour; the newest crash first, each from old to new.",
            )
            .to_string();
        if more > 0 {
            note += &format!(
                " {more} {}",
                self.t("önemsiz adım yazılmadı.", "minor steps were left out.")
            );
        }
        self.steps(
            "crash-timeline",
            "Çöküş öncesi zaman çizelgesi",
            "Time line before the crash",
            note,
            rows,
        )
    }

    fn after(&self, crashed: &[&Past]) -> Block {
        let rows = (crashed.iter())
            .flat_map(|p| p.after.iter().map(|s| self.step(&p.boot, s, "+")))
            .collect();
        let note = self.t(
            "Bunlar sonraki oturuma aittir; çöken oturumun olayları değildir. Süre sonraki açılıştan itibarendir.",
            "These belong to the next session and are no events of the one that crashed. Times count from the next start.",
        );
        self.steps(
            "crash-after",
            "Yeniden açılıştan sonraki ilk on dakika",
            "First ten minutes after the restart",
            note.into(),
            rows,
        )
    }

    fn steps(
        &self,
        id: &'static str,
        tr: &'static str,
        en: &'static str,
        note: String,
        rows: Vec<Vec<Cell>>,
    ) -> Block {
        Block::Table(Table {
            id,
            title: self.t(tr, en).into(),
            note,
            short: STEPS,
            columns: vec![
                self.column("time", "Zaman", "Time"),
                self.number("apart_seconds", "Bitişe göre", "From the end"),
                self.column("event", "Olay", "Event"),
                self.column("device", "Aygıt", "Device"),
                self.column("severity", "Önem", "Severity"),
                self.column("recovery", "Sonuç", "Outcome"),
                self.number("records", "Kayıt", "Records"),
                Column {
                    below: true,
                    ..self.column("text", "Ham kayıt", "Raw record")
                },
                Column {
                    data: true,
                    ..self.boot_column()
                },
                Column {
                    data: true,
                    ..self.column("address", "PCI adresi", "PCI address")
                },
                Column {
                    data: true,
                    ..self.column("fault", "Olay kimliği", "Event id")
                },
            ],
            rows,
        })
    }

    fn step(&self, id: &str, s: &Step, sign: &str) -> Vec<Cell> {
        let l = self.l;
        let apart = if sign == "-" { -s.apart } else { s.apart };
        vec![
            Cell::Time(s.at),
            Cell::Number(apart, format!("{sign}{}", crash::span(l, s.apart))),
            Cell::plain(s.title.get(l)),
            match s.subject.as_str() {
                "" => Cell::Missing(self.t("yazmıyor", "not named").into()),
                name => Cell::Text(name.into()),
            },
            Cell::plain(texts::level(s.level).get(l)),
            Cell::plain(texts::outcome(s.outcome).get(l)),
            Cell::Number(s.records as f64, s.records.to_string()),
            Cell::plain(&s.text),
            Cell::plain(boot(id)),
            Cell::plain(&s.bdf),
            Cell::plain(&s.fault),
        ]
    }

    fn candidates(&self, crashed: &[&Past]) -> Block {
        let l = self.l;
        let below = |c: Column| Column { below: true, ..c };
        Block::Table(Table {
            id: "crash-candidates",
            title: self.t("Olası kök nedenler", "Possible root causes").into(),
            note: self
                .t(
                    "Adaylar olay türüne, sonucuna ve bitişe yakınlığına göre sıralandı. \"Kesin kanıt\" yalnızca çöküşü çekirdek ya da işlemci kendisi yazdıysa kullanılır.",
                    "Candidates are ordered by kind, outcome and closeness to the end. \"Proven\" is used only where the kernel or the processor recorded the crash itself.",
                )
                .into(),
            short: 12,
            columns: vec![
                self.column("crash", "Çöküş", "Crash"),
                self.column("event", "Olay", "Event"),
                self.column("device", "Aygıt", "Device"),
                self.column("certainty", "Kesinlik", "Certainty"),
                below(self.column("reasons", "Destekleyen", "For it")),
                below(self.column("doubts", "Karşı çıkan", "Against it")),
                below(self.column("causes", "Bu olayın olası nedenleri", "What can cause such an event")),
                Column { data: true, ..self.boot_column() },
                Column { data: true, ..self.column("fault", "Olay kimliği", "Event id") },
            ],
            rows: (crashed.iter())
                .flat_map(|p| p.suspects.iter().map(move |s| (p, s)))
                .map(|(p, s)| {
                    let causes: Vec<&str> = s.causes.iter().map(|c| c.get(l)).collect();
                    vec![
                        Cell::Time(p.last),
                        Cell::plain(s.title.get(l)),
                        Cell::plain(&s.subject),
                        Cell::plain(s.certainty.text(l)),
                        self.joined(&s.reasons),
                        self.joined(&s.doubts),
                        Cell::plain(&causes.join("; ")),
                        Cell::plain(boot(&p.boot)),
                        Cell::plain(&s.fault),
                    ]
                })
                .collect(),
        })
    }

    fn common(&self, a: &Analysis) -> Block {
        let l = self.l;
        let of = |n: usize, all: usize| Cell::Number(n as f64, format!("{n} / {all}"));
        Block::Table(Table {
            id: "crash-common",
            title: self.t("Çöküşlerin ortak olayları", "Events the crashes share").into(),
            note: self
                .t(
                    "Düzgün kapanan oturumlarda da görülen bir olay tek başına çöküşe yol açmıyordur.",
                    "An event that orderly sessions have as well does not lead to a crash by itself.",
                )
                .into(),
            short: COMMON,
            columns: vec![
                self.column("event", "Olay", "Event"),
                self.column("device", "Aygıt", "Device"),
                self.number("last_hour", "Çöküşten önceki son saatte", "In the last hour before a crash"),
                self.number("crashed", "Çöken oturumlarda", "In sessions that crashed"),
                self.number("orderly", "Düzgün kapananlarda", "In orderly sessions"),
            ],
            rows: (a.common.iter())
                .map(|c| {
                    vec![
                        Cell::plain(c.title.get(l)),
                        Cell::plain(&c.subject),
                        of(c.near, a.crashes),
                        of(c.crashes, a.crashes),
                        of(c.orderly, a.orderly),
                    ]
                })
                .collect(),
        })
    }

    fn changes(&self, groups: &[Group]) -> Block {
        let l = self.l;
        Block::Table(Table {
            id: "setup-changes",
            title: self.t("Yapılandırma değişiklikleri", "Changes of the setup").into(),
            note: self
                .t(
                    "Kaynağı \"bildirim\" olanı kimse ölçmedi; bugünkü değer ayrıca karşılaştırıldı.",
                    "What was only reported was never measured; the value of today was compared as well.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.number("group", "Küme", "Group"),
                self.column("from", "En erken", "Not before"),
                self.column("to", "En geç", "Not after"),
                self.column("setting", "Ayar", "Setting"),
                self.column("device", "Aygıt", "Device"),
                self.column("before", "Önce", "Before"),
                self.column("after", "Sonra", "After"),
                Column { below: true, ..self.column("source", "Kaynak", "Known from") },
                Column { below: true, ..self.column("check", "Doğrulama", "Checked") },
                Column { data: true, ..self.column("key", "Anahtar", "Key") },
                Column { data: true, ..self.column("basis", "Dayanak", "Basis") },
            ],
            rows: numbered(groups)
                .flat_map(|(n, g)| g.changes.iter().map(move |c| (n.clone(), c)))
                .map(|(n, c)| {
                    let shown = |v: &str| match v {
                        "" => Cell::Missing(self.t("bilinmiyor", "not known").into()),
                        v => Cell::plain(&setup::value(c.key, v, l)),
                    };
                    vec![
                        n,
                        Cell::Time(c.between.0),
                        Cell::Time(c.between.1),
                        Cell::plain(setup::label(c.key).get(l)),
                        Cell::plain(c.device.as_deref().unwrap_or_default()),
                        shown(&c.before),
                        shown(&c.after),
                        Cell::plain(c.basis.text().get(l)),
                        Cell::plain(c.check.text(c.key).get(l)),
                        Cell::plain(c.key.id()),
                        Cell::plain(c.basis.id()),
                    ]
                })
                .collect(),
        })
    }

    fn sides(&self, groups: &[Group]) -> Block {
        let l = self.l;
        let count = |n: usize| Cell::Number(n as f64, n.to_string());
        Block::Table(Table {
            id: "setup-before-after",
            title: self
                .t(
                    "Değişikliklerden önce ve sonra",
                    "Before and after the changes",
                )
                .into(),
            note: self
                .t(
                    "Her dönem, bir önceki ve bir sonraki değişiklik kümesinin arasıdır.",
                    "Each period reaches from one group of changes to the next.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.number("group", "Küme", "Group"),
                self.column("side", "Dönem", "Period"),
                self.column("from", "Başlangıç", "From"),
                self.column("to", "Bitiş", "To"),
                self.number("ran_seconds", "Çalışma", "Ran"),
                self.number("starts", "Açılış", "Starts"),
                self.number("unexpected", "Beklenmeyen bitiş", "Unexpected ends"),
            ],
            rows: numbered(groups)
                .flat_map(|(n, g)| [(n.clone(), true, g.before), (n, false, g.after)])
                .map(|(n, before, s)| {
                    let name = if before {
                        self.t("önce", "before")
                    } else {
                        self.t("sonra", "after")
                    };
                    vec![
                        n,
                        Cell::plain(name),
                        Cell::Time(s.from),
                        Cell::Time(s.to),
                        Cell::Number(s.ran, crash::span(l, s.ran)),
                        count(s.starts),
                        count(s.crashes),
                    ]
                })
                .collect(),
        })
    }

    fn faults_by_side(&self, groups: &[Group]) -> Block {
        let count = |n: usize| Cell::Number(n as f64, n.to_string());
        Block::Table(Table {
            id: "setup-faults",
            title: self
                .t("Arızalar, değişikliklerden önce ve sonra", "Faults before and after the changes")
                .into(),
            note: self
                .t(
                    "Kaç ayrı zamanda olduğu; dönemlerin uzunluğu farklıdır, sayılar doğrudan kıyaslanamaz.",
                    "At how many separate times; the periods differ in length, so the numbers cannot be compared directly.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.number("group", "Küme", "Group"),
                self.column("event", "Olay", "Event"),
                self.column("device", "Aygıt", "Device"),
                self.number("before", "Önce", "Before"),
                self.number("after", "Sonra", "After"),
            ],
            rows: numbered(groups)
                .flat_map(|(n, g)| g.rows.iter().map(move |r| (n.clone(), r)))
                .map(|(n, r)| {
                    vec![
                        n,
                        Cell::plain(r.title.get(self.l)),
                        Cell::plain(&r.subject),
                        count(r.before),
                        count(r.after),
                    ]
                })
                .collect(),
        })
    }

    /// The newest change only: a counter has one value of today.
    fn counters(&self, groups: &[Group], a: &Analysis) -> Block {
        let l = self.l;
        let missing = || {
            Cell::Missing(
                self.t("önceki değer kaydedilmemiş", "no earlier value saved")
                    .into(),
            )
        };
        let none = setup::counters_now(a, &self.raw.notes);
        let all = groups.first().map_or(&none, |g| &g.counters);
        Block::Table(Table {
            id: "setup-counters",
            title: self.t("Disk sayaçları", "Counters of the disks").into(),
            note: self
                .t(
                    "Sayaç diskin bütün ömrünü sayar; yalnızca artış yeni bir olayı gösterir.",
                    "A counter covers the whole life of the disk; only an increase shows a new event.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.column("counter", "Sayaç", "Counter"),
                self.column("device", "Aygıt", "Device"),
                self.number("now", "Şimdi", "Now"),
                self.column("saved", "Önceki kayıt", "Saved before"),
                self.number("earlier", "O zamanki değer", "Value then"),
                self.number("increase", "Artış", "Increase"),
            ],
            rows: (all.iter())
                .map(|c| {
                    let shown =
                        |v: u64| Cell::Number(v as f64, setup::value(c.key, &v.to_string(), l));
                    let (at, then, more) = match c.earlier {
                        Some((at, v)) => {
                            let more = c.now - v;
                            (Cell::Time(at), shown(v), Cell::Number(more as f64, format!("+{more}")))
                        }
                        None => (missing(), missing(), missing()),
                    };
                    vec![
                        Cell::plain(setup::label(c.key).get(l)),
                        Cell::plain(&c.device),
                        shown(c.now),
                        at,
                        then,
                        more,
                    ]
                })
                .collect(),
        })
    }

    fn verdicts(&self, groups: &[Group]) -> Option<Block> {
        let g = groups.first()?;
        Some(self.told(
            "setup-verdict",
            "Son değişiklik kümesi: ne söylenebilir",
            "Latest group of changes: what can be said",
            &g.verdict,
        ))
    }

    fn setup(&self, a: &Analysis) -> Block {
        let l = self.l;
        Block::Table(Table {
            id: "setup",
            title: format!(
                "{} {}",
                self.t("Yapılandırma, ölçüldüğü an:", "Setup, measured at"),
                moment(a.setup.at)
            ),
            note: self
                .t(
                    "Yalnızca okundu. Uyuyan aygıt uyandırılmadı.",
                    "Only read. No sleeping device was woken.",
                )
                .into(),
            short: 60,
            columns: vec![
                self.column("setting", "Ayar", "Setting"),
                self.column("device", "Aygıt", "Device"),
                self.column("value", "Değer", "Value"),
                self.column("source", "Kaynak", "Source"),
                Column {
                    data: true,
                    ..self.column("address", "PCI adresi", "PCI address")
                },
                Column {
                    data: true,
                    ..self.column("key", "Anahtar", "Key")
                },
            ],
            rows: (a.setup.items.iter())
                .map(|i| {
                    let part = i.part.as_ref();
                    vec![
                        Cell::plain(setup::label(i.key).get(l)),
                        Cell::plain(part.map_or("", |p| match p.name.as_str() {
                            "" => &p.bdf,
                            n => n,
                        })),
                        match &i.value {
                            Ok(v) => Cell::plain(&setup::value(i.key, v, l)),
                            Err(why) => Cell::Missing(setup::reason(i.key, *why, l)),
                        },
                        Cell::plain(i.source),
                        Cell::plain(part.map_or("", |p| &p.bdf)),
                        Cell::plain(i.key.id()),
                    ]
                })
                .collect(),
        })
    }

    fn gear(&self, crashed: &[&Past]) -> Block {
        let l = self.l;
        Block::Table(Table {
            id: "crash-devices",
            title: self.t("Kayıtlarda adı geçen aygıtlar", "Devices named in the records").into(),
            note: self
                .t(
                    "PCI adresleri her açılışta yeniden dağıtılır; bir adres yalnızca kendi oturumunda anlamlıdır.",
                    "PCI addresses are handed out anew at every start; an address means something only within its own session.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.boot_column(),
                self.column("address", "PCI adresi", "PCI address"),
                self.column("pci_id", "PCI kimliği", "PCI id"),
                self.column("device", "Aygıt", "Device"),
                self.column("role", "Görevi", "Role"),
                self.column("today", "Bugünkü adresi", "Address today"),
                Column { below: true, ..self.column("known_from", "Eşleştirme", "Matched") },
                Column { below: true, ..self.column("below", "Bugün ona bağlı olanlar", "Connected to it today") },
            ],
            rows: (crashed.iter())
                .flat_map(|p| p.gear.iter().map(move |g| (p, g)))
                .map(|(p, g)| {
                    let h = &g.hardware;
                    let id = h.id.map(|i| format!("{:04x}:{:04x}", i.vendor, i.device));
                    let unknown = || Cell::Missing(self.t("belirlenemedi", "not determined").into());
                    vec![
                        Cell::plain(boot(&p.boot)),
                        Cell::plain(&h.address),
                        id.map_or_else(unknown, Cell::Text),
                        if h.name.is_empty() { unknown() } else { Cell::plain(&h.name) },
                        Cell::plain(crash::role(g.role).get(l)),
                        if g.today.is_empty() {
                            Cell::Missing(self.t("bugün yok", "not there today").into())
                        } else {
                            Cell::Text(g.today.join(", "))
                        },
                        Cell::plain(texts::matched(h.matched).get(l)),
                        Cell::plain(&g.below.join("; ")),
                    ]
                })
                .collect(),
        })
    }

    fn last_records(&self, p: &Past) -> Block {
        Block::Table(Table {
            id: "crash-last-records",
            title: format!(
                "{} {}",
                self.t(
                    "Son kayıtlar, bütün programlar:",
                    "Last records of all programs:"
                ),
                moment(p.last)
            ),
            note: self.t("En yenisi önce.", "Newest first.").into(),
            short: RECORDS,
            columns: vec![
                self.column("time", "Zaman", "Time"),
                Column {
                    below: true,
                    ..self.column("text", "Kayıt", "Record")
                },
            ],
            rows: (p.tail.iter().rev())
                .map(|(at, text)| vec![Cell::Time(*at), Cell::plain(text)])
                .collect(),
        })
    }
}
