//! Makes a report in one language out of what was gathered.

mod crash;
mod items;
mod load;
mod machine;
mod net;
mod recording;
mod software;

use ksd_teshis::text::{Lang, duration, num};

use crate::doc::{Block, Cell, Column, Doc, Fact, Item, Kind, Meta, Method, Section, Table, When};
use crate::gather::Raw;
use crate::privacy::Scrub;
use crate::targets;
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Problems,
    Load,
    Hardware,
    Processes,
    Services,
    Network,
    Errors,
    Crash,
}

impl Area {
    pub const ALL: [Area; 8] = [
        Area::Problems,
        Area::Load,
        Area::Hardware,
        Area::Processes,
        Area::Services,
        Area::Network,
        Area::Errors,
        Area::Crash,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Area::Problems => "problems",
            Area::Load => "load",
            Area::Hardware => "hardware",
            Area::Processes => "processes",
            Area::Services => "services",
            Area::Network => "network",
            Area::Errors => "errors",
            Area::Crash => "crash",
        }
    }

    pub fn text(self, l: Lang) -> &'static str {
        let t = |tr, en| t(l, tr, en);
        match self {
            Area::Problems => t(
                "Şu anki sorunlar ve darboğazlar",
                "Present problems and bottlenecks",
            ),
            Area::Load => t("Kaynak tüketimi", "Resource use"),
            Area::Hardware => t("Donanım ve sıcaklıklar", "Hardware and temperatures"),
            Area::Processes => t("Süreçler", "Processes"),
            Area::Services => t("Hizmetler", "Services"),
            Area::Network => t("Ağ ve internet", "Network and internet"),
            Area::Errors => t(
                "Geçmiş olaylar ve günlük kayıtları",
                "Past events and log records",
            ),
            Area::Crash => t("Çöküş analizi", "Crash analysis"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub kind: Kind,
    /// For [`Kind::Custom`] only.
    pub areas: Vec<Area>,
    pub lang: Lang,
    pub anonymous: bool,
}

impl Kind {
    pub fn title(self, l: Lang) -> &'static str {
        let t = |tr, en| t(l, tr, en);
        match self {
            Kind::Full => t("Tam sistem raporu", "Full system report"),
            Kind::Problems => t("Sorun raporu", "Problem report"),
            Kind::Network => t("Ağ ve internet raporu", "Network and internet report"),
            Kind::Hardware => t("Donanım raporu", "Hardware report"),
            Kind::Errors => t("Sistem hataları raporu", "System error report"),
            Kind::Crash => t("Çöküş raporu", "Crash report"),
            Kind::Software => t("Süreç ve hizmet raporu", "Process and service report"),
            Kind::Single(_) => t("Tek teşhis raporu", "Report on one finding"),
            Kind::Custom => t("Özel rapor", "Custom report"),
            Kind::Comparison => t("Karşılaştırma raporu", "Comparison report"),
        }
    }

    fn areas(self, chosen: &[Area]) -> Vec<Area> {
        match self {
            Kind::Full => Area::ALL.to_vec(),
            Kind::Problems => vec![Area::Problems, Area::Errors],
            Kind::Network => vec![Area::Problems, Area::Network, Area::Errors],
            Kind::Hardware => vec![Area::Problems, Area::Load, Area::Hardware, Area::Errors],
            Kind::Errors => vec![Area::Errors],
            Kind::Crash => vec![Area::Crash, Area::Hardware],
            Kind::Software => vec![Area::Problems, Area::Load, Area::Processes, Area::Services],
            Kind::Custom => Area::ALL
                .into_iter()
                .filter(|a| chosen.contains(a))
                .collect(),
            Kind::Single(_) | Kind::Comparison => vec![],
        }
    }
}

/// What every part of the report needs.
struct Build<'a> {
    raw: &'a Raw,
    l: Lang,
    kind: Kind,
}

pub fn build(raw: &Raw, choice: &Choice) -> Doc {
    let l = choice.lang;
    let b = Build {
        raw,
        l,
        kind: choice.kind,
    };
    let areas = choice.kind.areas(&choice.areas);
    let has = |a| areas.contains(&a);
    let mut sections = Vec::new();
    if let Kind::Single(i) = choice.kind {
        sections.extend(raw.subjects().nth(i).map(|s| b.single(s)));
    }
    let items = b.items();
    if has(Area::Problems) || has(Area::Errors) {
        sections.push(b.summary(&items, has(Area::Problems), has(Area::Errors)));
    }
    for area in &areas {
        sections.push(match area {
            Area::Problems => b.problems(&items),
            Area::Load => b.load(),
            Area::Hardware => b.hardware(),
            Area::Processes => b.processes(),
            Area::Services => b.services(),
            Area::Network => b.network(),
            Area::Errors => b.errors(&items, !has(Area::Problems)),
            Area::Crash => b.crash(),
        });
    }
    if !matches!(choice.kind, Kind::Single(_)) {
        sections.push(b.unmeasured(&areas));
    }
    let mut checked = Vec::new();
    if has(Area::Problems) && raw.report.is_some() {
        checked.push("diagnosis");
    }
    if has(Area::Errors) && raw.log.is_none() {
        checked.push("log");
    }
    if has(Area::Crash) && raw.crash.is_some() {
        checked.push("sessions");
    }
    let mut doc = Doc {
        lang: l,
        kind: choice.kind,
        title: choice.kind.title(l).to_string(),
        meta: Meta {
            version: env!("CARGO_PKG_VERSION").into(),
            created: raw.created,
            method: raw.method,
            from: raw.from,
            secs: raw.secs,
            log: has(Area::Errors).then_some((raw.log_from, raw.created)),
            anonymous: choice.anonymous,
            checked,
        },
        head: b.head(has(Area::Errors)),
        metrics: b.metrics(&areas),
        sections,
        origin: raw.handles.origin.clone(),
        targets: targets::list(
            raw,
            choice.kind,
            has(Area::Processes) || has(Area::Services) || choice.kind == Kind::Problems,
            has(Area::Network) || choice.kind == Kind::Problems,
        ),
    };
    let mut scrub = Scrub::new(choice.anonymous, &raw.identity);
    for (_, text) in raw.incidents.iter().flat_map(|i| &i.raw) {
        scrub.learn(text);
    }
    let tails = raw.crash.iter().flat_map(|c| &c.sessions);
    for (_, text) in tails.flat_map(|s| &s.tail) {
        scrub.learn(text);
    }
    scrub.doc(&mut doc);
    doc.sections.push(b.about(&scrub, choice.anonymous));
    doc
}

impl Build<'_> {
    fn t(&self, tr: &'static str, en: &'static str) -> &'static str {
        t(self.l, tr, en)
    }

    fn column(&self, key: &'static str, tr: &'static str, en: &'static str) -> Column {
        Column {
            key,
            title: self.t(tr, en).into(),
            number: false,
            below: false,
            data: false,
        }
    }

    fn number(&self, key: &'static str, tr: &'static str, en: &'static str) -> Column {
        Column {
            number: true,
            ..self.column(key, tr, en)
        }
    }

    fn fact(&self, key: &str, tr: &'static str, en: &'static str, value: Cell) -> Fact {
        Fact {
            key: key.into(),
            label: self.t(tr, en).into(),
            value,
        }
    }

    fn head(&self, log: bool) -> Vec<Fact> {
        let (r, l) = (self.raw, self.l);
        let mut out = vec![
            self.fact(
                "created",
                "Rapor tarihi",
                "Report made",
                Cell::Time(r.created),
            ),
            self.fact(
                "measured",
                "Ölçüm",
                "Measurement",
                Cell::Text(measured(l, r.method, r.from, r.secs)),
            ),
        ];
        if log {
            let days = (r.created - r.log_from) / 86_400.0;
            let span = if days >= 1.5 {
                format!("{} {}", num(l, days, 0), self.t("gün", "days"))
            } else {
                let hours = duration(l, r.created - r.log_from);
                let even = hours.trim_end_matches(self.t(" 0 dk", " 0 min"));
                even.to_string()
            };
            out.push(self.fact(
                "log",
                "Günlük aralığı",
                "Log period",
                Cell::Text(format!(
                    "{} ({} {})",
                    span,
                    crate::words::moment(r.log_from),
                    self.t("tarihinden beri", "until now")
                )),
            ));
        }
        out.extend([
            self.fact(
                "program",
                "Program",
                "Program",
                Cell::Text(format!("KITT System Doctor {}", env!("CARGO_PKG_VERSION"))),
            ),
            self.fact(
                "os",
                "İşletim sistemi",
                "Operating system",
                Cell::plain(&r.system.os_name),
            ),
            self.fact(
                "kernel",
                "Çekirdek",
                "Kernel",
                Cell::plain(&r.system.kernel),
            ),
            self.fact(
                "computer",
                "Bilgisayar",
                "Computer",
                Cell::plain(&r.system.host_name),
            ),
            self.fact(
                "uptime",
                "Açık kalma süresi",
                "Running for",
                Cell::Number(
                    r.system.uptime_secs as f64,
                    duration(l, r.system.uptime_secs as f64),
                ),
            ),
        ]);
        out
    }

    fn summary(&self, items: &[Item], present: bool, log: bool) -> Section {
        // Diagnosis and log may both tell of one event; here it counts once.
        let logged = |i: &Item| i.key.starts_with("log|") && !i.minor;
        let twice = |i: &Item| {
            i.when == When::Past
                && !logged(i)
                && items.iter().any(|x| logged(x) && x.title == i.title)
        };
        let items: Vec<&Item> = items.iter().filter(|i| !twice(i)).collect();
        let count = |w: When| (items.iter()).filter(|i| i.when == w && !i.minor).count();
        let known = |on: bool, w: When| {
            if on {
                let n = count(w);
                Cell::Number(n as f64, n.to_string())
            } else {
                Cell::Missing(self.t("bakılmadı", "not looked for").into())
            }
        };
        let partly = |c: Cell| match (c, self.raw.kernel_log) {
            (Cell::Number(n, s), Some(_)) if log => {
                let lacking = self.t("çekirdek günlüğü okunamadı", "kernel log not readable");
                Cell::Number(n, format!("{s} ({lacking})"))
            }
            (c, _) => c,
        };
        let diagnosed = present && self.raw.report.is_some();
        let read = log && self.raw.log.is_none();
        let facts = vec![
            self.fact(
                "now",
                "Şu anda süren sorunlar",
                "Problems going on now",
                known(diagnosed || read, When::Now),
            ),
            self.fact(
                "at_limit",
                "Sınırında çalışan kaynaklar",
                "Resources at their limit",
                known(diagnosed, When::AtLimit),
            ),
            self.fact(
                "earlier",
                "Önceki ölçümde görülenler",
                "Seen in an earlier measurement",
                known(diagnosed, When::Earlier),
            ),
            self.fact(
                "repeating",
                "Tekrarlayan hatalar (sürdüğü doğrulanmadı)",
                "Repeating errors (not confirmed to go on)",
                partly(known(read, When::Repeating)),
            ),
            self.fact(
                "past",
                "Geçmiş olaylar",
                "Past events",
                partly(known(read || diagnosed, When::Past)),
            ),
        ];
        let list = (items.iter())
            .filter(|i| !i.minor && i.when != When::Info)
            .take(20)
            .map(|i| {
                let certainty = i.certainty.as_ref().map(|(_, c)| format!(" · {c}"));
                format!(
                    "[{} · {}{}] {}",
                    i.when.text(self.l),
                    i.severity.1,
                    certainty.unwrap_or_default(),
                    i.title
                )
            })
            .collect::<Vec<_>>();
        let mut blocks = vec![Block::Facts {
            id: "counts",
            title: String::new(),
            facts,
        }];
        if !list.is_empty() {
            blocks.push(Block::Lines {
                id: "list",
                title: self.t("Önem sırasıyla", "In order of importance").into(),
                lines: list,
            });
        }
        Section {
            id: "summary",
            title: self.t("Özet", "Summary").into(),
            intro: vec![],
            blocks,
        }
    }

    /// What the reader must know to judge the report.
    fn about(&self, scrub: &Scrub, anonymous: bool) -> Section {
        let mut blocks = vec![Block::Lines {
            id: "certainty",
            title: self.t("Kesinlik dereceleri", "Degrees of certainty").into(),
            lines: vec![
                self.t("Kesin kanıt: çekirdek veya aygıt bunu doğrudan bildiriyor.", "Proven: the kernel or the device states it directly.").into(),
                self.t("Güçlü kanıt: birbirinden bağımsız ölçümler uyuşuyor, olağan diğer nedenler elendi.", "Strong evidence: independent measurements agree and the usual alternatives are ruled out.").into(),
                self.t("Olası neden: ölçümlere uyuyor, ama başka nedenler de uyar.", "Possible cause: fits the measurements, but so would other causes.").into(),
                self.t("Kanıt yetersiz: ölçümler tek bir nedeni göstermiyor.", "Not enough evidence: the measurements do not single out a cause.").into(),
                self.t("Günlükteki hataların nedenleri birer olasılıktır; günlük yalnızca olanı yazar.", "Causes given for errors of the log are possibilities; the log only records what happened.").into(),
                self.t("Aday süreçler sorumlu olduğu doğrulanmamış süreçlerdir.", "Candidate processes are not confirmed to be responsible.").into(),
            ],
        }];
        let mut lines = vec![
            self.t(
                "Bu rapor bu bilgisayarda, internet bağlantısı kullanılmadan oluşturuldu ve hiçbir yere gönderilmedi.",
                "This report was made on this computer without an internet connection and was sent nowhere.",
            )
            .to_string(),
        ];
        if scrub.secrets() > 0 {
            lines.push(format!(
                "{} {}",
                scrub.secrets(),
                self.t(
                    "yerde parola veya erişim anahtarı olabilecek metin çıkarıldı.",
                    "pieces of text that may be a password or access key were removed."
                )
            ));
        }
        lines.push(
            if anonymous {
                self.t(
                    "Kişisel bilgiler yer tutucularla değiştirildi; aynı yer tutucu bu rapor içinde hep aynı şeyi gösterir. Diğer programların serbest metinlerinde tanınamayan kişisel sözcükler kalmış olabilir.",
                    "Personal details were replaced by placeholders; within this report the same placeholder always means the same thing. Free text of other programs may still hold personal words that could not be recognised.",
                )
            } else {
                self.t(
                    "Anonimleştirme kullanıcı tarafından kapatıldı: rapor adlar, adresler ve dosya yolları içerir. Parola ve anahtar gibi görünenler yine de çıkarılır.",
                    "The user switched anonymisation off: the report holds names, addresses and file paths. What looks like a password or key is removed all the same.",
                )
            }
            .into(),
        );
        blocks.push(Block::Lines {
            id: "privacy",
            title: self.t("Mahremiyet", "Privacy").into(),
            lines,
        });
        let replaced = scrub.replaced(self.l);
        if !replaced.is_empty() {
            blocks.push(Block::Table(Table {
                id: "placeholders",
                title: self.t("Yer tutucular", "Placeholders").into(),
                note: String::new(),
                short: usize::MAX,
                columns: vec![
                    self.column("placeholder", "Yer tutucu", "Placeholder"),
                    self.column("meaning", "Anlamı", "Meaning"),
                    self.number("count", "Kaç farklı", "How many"),
                ],
                rows: (replaced.into_iter())
                    .map(|(p, m, n)| {
                        vec![
                            Cell::Text(p),
                            Cell::Text(m.into()),
                            Cell::Number(n as f64, n.to_string()),
                        ]
                    })
                    .collect(),
            }));
        }
        Section {
            id: "about",
            title: self.t("Bu rapor hakkında", "About this report").into(),
            intro: vec![],
            blocks,
        }
    }
}

/// "2026-12-25 14:03:09, averages of 30 s"
pub(crate) fn measured(l: Lang, method: Method, from: f64, secs: f64) -> String {
    let (at, span) = (crate::words::moment(from), num(l, secs, 0));
    match (method, l) {
        (Method::Timed, Lang::Tr) => {
            format!("{at} başlangıçlı, rapor için yapılmış {span} saniyelik ölçüm")
        }
        (Method::Timed, Lang::En) => {
            format!("measured for this report over {span} seconds from {at}")
        }
        (Method::Window, Lang::Tr) => {
            format!("{at} başlangıçlı, açık pencerenin son {span} saniyede topladığı değerler")
        }
        (Method::Window, Lang::En) => {
            format!("what the open window collected in the last {span} seconds, from {at}")
        }
    }
}

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;
