//! Two reports of different times side by side. A difference is only worked out
//! between measurements made the same way over the same time, and what one of
//! the reports did not look for is never called solved.

use ksd_cozum::result::{Fate, Measured, Metric, Problem};
use ksd_teshis::text::{Lang, num};

use crate::doc::{Block, Cell, Column, Doc, Fact, Kind, Meta, Method, Section, Table, Unit};
use crate::privacy::{Identity, Scrub};
use crate::read::{Old, OldItem, OldMetric};
use crate::words::{moment, t};

/// Averages over 30 and 33 seconds are still alike, over 10 and 60 not.
const ALIKE: f64 = 0.1;

/// Why the values of two reports may not be set against each other.
fn hindrances(a: &Old, b: &Old, l: Lang) -> Vec<String> {
    let mut out = Vec::new();
    if a.method != b.method {
        out.push(
            t(
                l,
                "Ölçümler farklı yöntemlerle alındı: biri açık pencerenin geçmişinden, diğeri rapor için yapılan ölçümden.",
                "The measurements were made in different ways: one is the history of the open window, the other a measurement made for the report.",
            )
            .to_string(),
        );
    }
    let longest = a.secs.max(b.secs);
    if longest <= 0.0 || (a.secs - b.secs).abs() > longest * ALIKE {
        out.push(format!(
            "{} {} {} / {} {}.",
            t(
                l,
                "Ölçüm süreleri farklı:",
                "The measurements took different times:"
            ),
            num(l, a.secs, 0),
            t(l, "sn", "s"),
            num(l, b.secs, 0),
            t(l, "sn", "s"),
        ));
    }
    out
}

type Judged<'a> = (Fate, &'a OldItem, [&'static str; 2]);

/// What became of the problems going on in either of the reports, and why it
/// is judged so. `a` is the earlier one.
fn fates<'a>(a: &'a Old, b: &'a Old) -> Vec<Judged<'a>> {
    let present = |i: &&OldItem| i.state == "now" || i.state == "at-limit";
    let checked = |o: &Old, i: &OldItem| {
        let what = if i.key.starts_with("log|") {
            "log"
        } else {
            "diagnosis"
        };
        o.checked.iter().any(|c| c == what)
    };
    let mut out: Vec<Judged> = Vec::new();
    for i in a.items.iter().filter(present) {
        let later: Vec<&OldItem> = b.items.iter().filter(|o| o.key == i.key).collect();
        out.push(if let Some(o) = later.iter().find(|i| present(i)) {
            let why = ["İki raporda da var", "In both reports"];
            (Fate::Continuing, *o, why)
        } else if !checked(b, i) {
            let why = [
                "Birinci raporda vardı; ikinci rapor buna bakmadı",
                "Was in the first report; the second one did not look for it",
            ];
            (Fate::Undecided, i, why)
        } else if !later.is_empty() {
            let why = [
                "Birinci raporda sürüyordu; ikinci raporda yalnızca geçmiş kayıt olarak var",
                "Was going on in the first report; the second one only has it as an earlier record",
            ];
            (Fate::Undecided, i, why)
        } else {
            let why = [
                "İkinci ölçümde görülmedi",
                "Not seen in the second measurement",
            ];
            (Fate::Gone, i, why)
        });
    }
    for i in b.items.iter().filter(present) {
        if a.items.iter().filter(present).any(|o| o.key == i.key) {
            continue;
        }
        out.push(if checked(a, i) {
            let why = [
                "Yalnızca ikinci raporda sürüyor",
                "Going on in the second report only",
            ];
            (Fate::New, i, why)
        } else {
            let why = [
                "İkinci raporda var; birinci rapor buna bakmadı",
                "In the second report; the first one did not look for it",
            ];
            (Fate::Undecided, i, why)
        });
    }
    out
}

/// The same for the result of a repair plan: two measurements made alike.
pub fn measured(a: &Old, b: &Old) -> Measured {
    let mean = |m: &OldMetric| m.mean.as_ref().ok().map(|m| m.0);
    let metrics = a.metrics.iter().filter_map(|m| {
        let same = |o: &&OldMetric| o.key == m.key && o.unit == m.unit;
        let later = b.metrics.iter().find(same)?;
        Some(Metric {
            key: m.key.clone(),
            label: m.label.clone(),
            unit: m.unit.id().into(),
            before: mean(m),
            after: mean(later),
        })
    });
    let all = fates(a, b);
    let problems = all.iter().map(|(fate, i, _)| {
        let twins = all.iter().filter(|(_, o, _)| o.title == i.title).count();
        // The same kind of problem with another program; its key says which.
        let whose = i.key.split_once('|').map(|(_, w)| w.replace(',', ", "));
        let title = match whose {
            Some(w) if twins > 1 && !w.is_empty() => format!("{} ({w})", i.title),
            _ => i.title.clone(),
        };
        Problem {
            key: i.key.clone(),
            title,
            fate: *fate,
        }
    });
    Measured {
        seconds: b.secs.round() as u32,
        metrics: metrics.collect(),
        problems: problems.collect(),
    }
}

struct Side<'a> {
    a: &'a Old,
    b: &'a Old,
    l: Lang,
}

/// `anonymous`: also clean what the two files still hold.
pub fn compare(one: &Old, two: &Old, l: Lang, anonymous: bool, identity: &Identity) -> Doc {
    let (a, b) = if one.created <= two.created {
        (one, two)
    } else {
        (two, one)
    };
    let s = Side { a, b, l };
    let hindrances = hindrances(a, b, l);
    let mut doc = Doc {
        lang: l,
        kind: Kind::Comparison,
        title: Kind::Comparison.title(l).into(),
        meta: Meta {
            version: env!("CARGO_PKG_VERSION").into(),
            created: ksd_olcum::journal::now(),
            method: if b.method == Method::Timed.id() {
                Method::Timed
            } else {
                Method::Window
            },
            from: a.created,
            secs: b.created - a.created,
            log: None,
            anonymous: anonymous || a.anonymous && b.anonymous,
            checked: vec![],
        },
        head: vec![
            s.fact(
                "before",
                "Birinci rapor (önce)",
                "First report (before)",
                Cell::Time(a.created),
            ),
            s.fact(
                "after",
                "İkinci rapor (sonra)",
                "Second report (after)",
                Cell::Time(b.created),
            ),
            s.fact(
                "apart",
                "Aradaki süre",
                "Time between them",
                Cell::Number(
                    b.created - a.created,
                    ksd_teshis::text::duration(l, b.created - a.created),
                ),
            ),
        ],
        metrics: vec![],
        sections: vec![s.basis(&hindrances)],
        origin: None,
        targets: vec![],
    };
    doc.sections.extend(s.problems());
    doc.sections.extend(s.events());
    doc.sections.extend(s.values(hindrances.is_empty()));
    let mut scrub = Scrub::new(anonymous, identity);
    scrub.doc(&mut doc);
    doc
}

impl Side<'_> {
    fn t(&self, tr: &'static str, en: &'static str) -> &'static str {
        t(self.l, tr, en)
    }

    fn fact(&self, key: &str, tr: &'static str, en: &'static str, value: Cell) -> Fact {
        Fact {
            key: key.into(),
            label: self.t(tr, en).into(),
            value,
        }
    }

    fn column(
        &self,
        key: &'static str,
        tr: &'static str,
        en: &'static str,
        number: bool,
    ) -> Column {
        Column {
            key,
            title: self.t(tr, en).into(),
            number,
            below: false,
            data: false,
        }
    }

    fn basis(&self, hindrances: &[String]) -> Section {
        let l = self.l;
        let mut lines = hindrances.to_vec();
        if lines.is_empty() {
            lines.push(
                self.t(
                    "Ölçümler aynı yöntemle ve benzer sürede alındı; ortalamalar karşılaştırılabilir. Fark, o sırada bilgisayarda yapılan işten de gelebilir.",
                    "The measurements were made the same way and took about the same time, so their averages can be compared. A difference may still come from what the computer was doing.",
                )
                .into(),
            );
        } else {
            lines.push(
                self.t(
                    "Bu yüzden değerler yalnızca yan yana yazıldı; fark hesaplanmadı.",
                    "The values are therefore only shown side by side; no difference was worked out.",
                )
                .into(),
            );
        }
        let other = |key: &str| {
            let of = |o: &Old| (o.computer.iter().find(|c| c.0 == key)).map(|c| c.1.clone());
            of(self.a).zip(of(self.b)).is_some_and(|(x, y)| x != y)
        };
        let names = other("computer") && !self.a.anonymous && !self.b.anonymous;
        if names || other("processor") || other("memory") {
            lines.push(
                self.t(
                    "Raporlar farklı bilgisayarlardan geliyor olabilir: bilgisayar adı, işlemci veya bellek miktarı uyuşmuyor.",
                    "The reports may come from different computers: the name, the processor or the amount of memory does not match.",
                )
                .into(),
            );
        }
        let method = |o: &Old| match o.method.as_str() {
            "timed" => self.t("rapor için ölçüm", "measured for the report"),
            "window-history" => self.t("açık pencerenin geçmişi", "history of the open window"),
            _ => self.t("bilinmiyor", "unknown"),
        };
        let row = |tr, en, of: &dyn Fn(&Old) -> Cell| {
            vec![Cell::plain(self.t(tr, en)), of(self.a), of(self.b)]
        };
        let rows = vec![
            row("Oluşturulma", "Made", &|o| Cell::Time(o.created)),
            row("Tür", "Kind", &|o| Cell::plain(&o.title)),
            row("Yöntem", "Method", &|o| Cell::plain(method(o))),
            row("Süre", "Duration", &|o| {
                Cell::Text(format!("{} {}", num(l, o.secs, 0), self.t("sn", "s")))
            }),
            row("Günlük başlangıcı", "Log from", &|o| match o.log_from {
                Some(at) => Cell::Time(at),
                None => Cell::Missing(self.t("okunmadı", "not read").into()),
            }),
            row("Program sürümü", "Version of the program", &|o| {
                Cell::plain(&o.version)
            }),
        ];
        Section {
            id: "comparison",
            title: self
                .t("Karşılaştırmanın dayanağı", "What is compared")
                .into(),
            intro: vec![],
            blocks: vec![
                Block::Table(Table {
                    id: "reports",
                    title: String::new(),
                    note: String::new(),
                    short: usize::MAX,
                    columns: vec![
                        self.column("property", "Özellik", "Property", false),
                        self.column("before", "Önce", "Before", false),
                        self.column("after", "Sonra", "After", false),
                    ],
                    rows,
                }),
                Block::Lines {
                    id: "comparable",
                    title: self
                        .t("Karşılaştırılabilir mi?", "Can they be compared?")
                        .into(),
                    lines,
                },
            ],
        }
    }

    fn list(&self, id: &'static str, title: &str, rows: Vec<Vec<Cell>>) -> Block {
        Block::Table(Table {
            id,
            title: title.into(),
            note: String::new(),
            short: usize::MAX,
            columns: vec![
                self.column("problem", "Sorun", "Problem", false),
                self.column("severity", "Önem", "Severity", false),
                self.column("explanation", "Açıklama", "Explanation", false),
            ],
            rows,
        })
    }

    fn row(&self, i: &OldItem, tr: &'static str, en: &'static str) -> Vec<Cell> {
        let severity = match i.severity.as_str() {
            "serious" => self.t("Ciddi", "Serious"),
            "warning" => self.t("Uyarı", "Warning"),
            _ => self.t("Bilgi", "Note"),
        };
        vec![
            Cell::plain(&i.title),
            Cell::plain(severity),
            Cell::plain(self.t(tr, en)),
        ]
    }

    /// What was going on at the time of each report.
    fn problems(&self) -> Option<Section> {
        if self.a.checked.is_empty() && self.b.checked.is_empty() {
            return None;
        }
        let all = fates(self.a, self.b);
        let rows = |fate| -> Vec<Vec<Cell>> {
            let of = all.iter().filter(|f| f.0 == fate);
            of.map(|(_, i, [tr, en])| self.row(i, tr, en)).collect()
        };
        let [gone, stays, new, unclear] = Fate::ALL.map(rows);
        let count = |v: &Vec<Vec<Cell>>| Cell::Number(v.len() as f64, v.len().to_string());
        let mut blocks = vec![Block::Facts {
            id: "counts",
            title: String::new(),
            facts: vec![
                self.fact("gone", "Ortadan kalkan", "Gone", count(&gone)),
                self.fact("continuing", "Devam eden", "Continuing", count(&stays)),
                self.fact("new", "Yeni ortaya çıkan", "New", count(&new)),
                self.fact("unclear", "Karar verilemeyen", "Undecided", count(&unclear)),
            ],
        }];
        for (id, tr, en, rows) in [
            (
                "gone",
                "Ortadan kalkan sorunlar",
                "Problems that are gone",
                gone,
            ),
            (
                "continuing",
                "Devam eden sorunlar",
                "Problems that continue",
                stays,
            ),
            ("new", "Yeni ortaya çıkan sorunlar", "New problems", new),
            (
                "unclear",
                "Karar verilemeyenler",
                "Those that cannot be decided",
                unclear,
            ),
        ] {
            if !rows.is_empty() {
                blocks.push(self.list(id, self.t(tr, en), rows));
            }
        }
        Some(Section {
            id: "comparison-problems",
            title: self
                .t("Raporlar sırasında süren sorunlar", "Problems at the time of the reports")
                .into(),
            intro: vec![
                self.t(
                    "İkinci ölçümde görülmeyen bir sorun kesin olarak çözülmüş sayılmaz: o sırada koşulları oluşmamış da olabilir.",
                    "A problem not seen in the second measurement is not proven to be solved: the conditions for it may have been missing.",
                )
                .into(),
            ],
            blocks,
        })
    }

    /// Errors of the log: only records after the first report are news.
    fn events(&self) -> Option<Section> {
        let from = self.b.log_from?;
        let first = self.a.created;
        let past = |i: &&OldItem| i.key.starts_with("log|") && i.state != "now";
        let had_log = self.a.checked.iter().any(|c| c == "log");
        let (mut again, mut quiet) = (vec![], vec![]);
        for i in self.b.items.iter().filter(past) {
            let known = self.a.items.iter().any(|o| o.key == i.key);
            match i.last {
                Some(at) if at > first && known => again.push(self.row(
                    i,
                    "Birinci rapordan sonra yeniden kaydedildi",
                    "Recorded again after the first report",
                )),
                Some(at) if at > first && had_log => again.push(self.row(
                    i,
                    "İlk kez birinci rapordan sonra kaydedildi",
                    "Recorded for the first time after the first report",
                )),
                Some(at) if at > first => again.push(self.row(
                    i,
                    "Birinci rapordan sonra kaydedildi; birinci rapor günlüğü okumadı",
                    "Recorded after the first report, which did not read the log",
                )),
                Some(_) => quiet.push(i),
                None => {}
            }
        }
        // Those the second report no longer has are older than its log.
        let later = |i: &&OldItem| !self.b.items.iter().any(|o| o.key == i.key);
        quiet.extend(self.a.items.iter().filter(past).filter(later));
        let whole = from <= first;
        let quiet: Vec<_> = (quiet.into_iter())
            .map(|i| {
                if whole {
                    self.row(
                        i,
                        "Birinci rapordan sonra yeni kaydı yok",
                        "No new record since the first report",
                    )
                } else {
                    self.row(
                        i,
                        "İkinci raporun günlüğünde yok; iki rapor arasının tamamı okunmadı",
                        "Not in the log of the second report, which does not cover all the time since the first",
                    )
                }
            })
            .collect();
        if again.is_empty() && quiet.is_empty() {
            return None;
        }
        let mut blocks = Vec::new();
        for (id, tr, en, rows) in [
            (
                "recorded",
                "Birinci rapordan sonra kaydedilenler",
                "Recorded after the first report",
                again,
            ),
            (
                "quiet",
                "Yeni kaydı olmayanlar",
                "Without a new record",
                quiet,
            ),
        ] {
            if !rows.is_empty() {
                blocks.push(self.list(id, self.t(tr, en), rows));
            }
        }
        Some(Section {
            id: "comparison-events",
            title: self.t("Günlükteki hatalar", "Errors of the log").into(),
            intro: vec![format!(
                "{} {}",
                self.t(
                    "Ayrım noktası birinci raporun oluşturulduğu an:",
                    "The dividing line is the moment of the first report:"
                ),
                moment(first)
            )],
            blocks,
        })
    }

    fn values(&self, alike: bool) -> Option<Section> {
        let mut rows = Vec::new();
        for m in &self.a.metrics {
            let later = self
                .b
                .metrics
                .iter()
                .find(|o| o.key == m.key && o.unit == m.unit);
            rows.push(self.value(m, Some(m), later, alike));
        }
        for m in &self.b.metrics {
            if !(self.a.metrics.iter()).any(|o| o.key == m.key && o.unit == m.unit) {
                rows.push(self.value(m, None, Some(m), alike));
            }
        }
        // Both silent: nothing to compare.
        rows.retain(|r| !r.is_empty());
        (!rows.is_empty()).then(|| Section {
            id: "comparison-load",
            title: self
                .t("Kaynak tüketimindeki farklar", "Differences in resource use")
                .into(),
            intro: vec![],
            blocks: vec![Block::Table(Table {
                id: "values",
                title: String::new(),
                note: self
                    .t(
                        "Değerler ölçüm ortalamalarıdır. İki raporda da trafiği olmayan ağ arayüzleri yazılmadı.",
                        "The values are averages of the measurements. Network interfaces without traffic in both reports are left out.",
                    )
                    .into(),
                short: usize::MAX,
                columns: vec![
                    self.column("quantity", "Büyüklük", "Quantity", false),
                    self.column("before", "Önce", "Before", true),
                    self.column("after", "Sonra", "After", true),
                    self.column("difference", "Fark", "Difference", true),
                ],
                rows,
            })],
        })
    }

    fn value(
        &self,
        name: &OldMetric,
        a: Option<&OldMetric>,
        b: Option<&OldMetric>,
        alike: bool,
    ) -> Vec<Cell> {
        let l = self.l;
        let unit = name.unit;
        let cell = |m: Option<&OldMetric>| match m.map(|m| &m.mean) {
            Some(Ok((v, _))) => Cell::Number(*v, unit.text(l, *v)),
            Some(Err(why)) => {
                Cell::Missing(format!("{} ({why})", self.t("ölçülemedi", "not measured")))
            }
            None => Cell::Missing(self.t("raporda yok", "not in the report").into()),
        };
        let mean = |m: Option<&OldMetric>| m.and_then(|m| m.mean.clone().ok());
        let difference = match (mean(a), mean(b)) {
            (Some((x, _)), Some((y, _)))
                if name.key.starts_with("net.") && x == 0.0 && y == 0.0 =>
            {
                return vec![];
            }
            (Some((x, n)), Some((y, k))) if alike => {
                if n.min(k) < 2 {
                    Cell::Missing(
                        self.t("tek örnek, ortalama değil", "single sample, no average")
                            .into(),
                    )
                } else {
                    Cell::Number(y - x, signed(l, unit, y - x))
                }
            }
            (Some(_), Some(_)) => Cell::Missing(
                self.t("doğrudan karşılaştırılamaz", "not directly comparable")
                    .into(),
            ),
            _ => Cell::Empty,
        };
        vec![Cell::plain(&name.label), cell(a), cell(b), difference]
    }
}

fn signed(l: Lang, unit: Unit, v: f64) -> String {
    let text = match unit {
        // A difference of shares is one of points, not of percent.
        Unit::Percent => format!("{} {}", num(l, v.abs(), 1), t(l, "puan", "points")),
        u => u.text(l, v.abs()),
    };
    let zero = !text.contains(|c: char| ('1'..='9').contains(&c));
    match v {
        _ if zero => text,
        v if v > 0.0 => format!("+{text}"),
        _ => format!("-{text}"),
    }
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
