//! What the black box kept of sessions that did not end in order.

use ksd_teshis::crash::recording::{Curve, named, sleep_word};
use ksd_teshis::crash::{Analysis, Ended, Past, Recording, span};

use super::Build;
use super::items::boot;
use crate::doc::{Block, Cell, Column, Table};

/// The stretch before the last measurement that is written out, in seconds.
const LATE: f64 = 300.0;
/// Points of a curve that become one value of the course.
const JOINED: usize = 5;

impl Build<'_> {
    pub(super) fn recordings(&self, a: &Analysis) -> Vec<Block> {
        let open = |p: &&Past| !matches!(p.ended, Ended::Orderly | Ended::Running);
        let all: Vec<(&Past, &Recording)> = (a.sessions.iter())
            .filter(open)
            .filter_map(|p| Some((p, p.recording.as_deref()?)))
            .collect();
        vec![
            self.stretches(&all),
            self.values(&all),
            self.sleeps(&all),
            self.unlogged(&all),
        ]
    }

    fn stretches(&self, all: &[(&Past, &Recording)]) -> Block {
        let l = self.l;
        Block::Table(Table {
            id: "crash-recordings",
            title: self.t("Kara kutu kayıtları", "Recordings of the black box").into(),
            note: self
                .t(
                    "Kara kutu yalnızca kullanıcı başlattıysa ölçer. Kaydı olmayan oturum için buradan sonuç çıkarılamaz.",
                    "The black box measures only when the user started it. Nothing can be concluded here about sessions without a recording.",
                )
                .into(),
            short: 10,
            columns: vec![
                self.boot_column(),
                self.column("last_measurement", "Son ölçüm", "Last measurement"),
                self.number("covered_seconds", "Kapsadığı süre", "Covers"),
                self.number("measurements", "Ölçüm", "Measurements"),
                self.number("interval_seconds", "Aralık", "Interval"),
                self.column("reaches_end", "Bitişi görüyor mu", "Reaches the end"),
                self.number("damaged", "Bozuk satır", "Damaged lines"),
            ],
            rows: (all.iter())
                .map(|(p, r)| {
                    let n = r.tape.samples.len();
                    let step = r.tape.head.interval as f64;
                    let last = r.tape.samples.last().map(|s| Cell::Time(s.at));
                    vec![
                        Cell::plain(boot(&p.boot)),
                        last.unwrap_or(Cell::Empty),
                        Cell::Number(r.length(), span(l, r.length())),
                        Cell::Number(n as f64, n.to_string()),
                        Cell::Number(step, span(l, step)),
                        Cell::plain(match r.at_end {
                            true => self.t("evet", "yes"),
                            false => self.t("hayır", "no"),
                        }),
                        Cell::Number(r.tape.damaged as f64, r.tape.damaged.to_string()),
                    ]
                })
                .collect(),
        })
    }

    fn values(&self, all: &[(&Past, &Recording)]) -> Block {
        let l = self.l;
        let cell = |c: &Curve, v| match v {
            Ok(n) => Cell::Number(f64::from(n), c.shown(v, l)),
            Err(_) => Cell::Missing(c.shown(v, l)),
        };
        let mut rows = Vec::new();
        for (p, r) in all {
            let whole = r.curves(r.length() + 1.0);
            for (c, w) in r.curves(LATE).iter().zip(&whole) {
                rows.push(vec![
                    Cell::plain(boot(&p.boot)),
                    Cell::plain(c.title.get(l)),
                    Cell::plain(&c.subject),
                    cell(c, c.last),
                    cell(c, c.peak),
                    cell(w, w.peak),
                    Cell::plain(&course(c)),
                    Cell::plain(c.unit),
                    Cell::plain(&c.id),
                ]);
            }
        }
        Block::Table(Table {
            id: "crash-recording-values",
            title: self
                .t(
                    "Kara kutu: son beş dakikanın ölçümleri",
                    "Black box: measurements of the last five minutes",
                )
                .into(),
            note: self
                .t(
                    "Gidiş, her 25 saniyenin en yüksek değeridir; eskiden yeniye, son ölçümde biter. \"–\" o arada ölçüm olmadığını gösterir. Yüksek bir değer tek başına neden değildir.",
                    "The course is the highest value of each 25 seconds, from old to new, ending with the last measurement. \"–\" means nothing was measured then. A high value alone is no cause.",
                )
                .into(),
            short: 60,
            columns: vec![
                self.boot_column(),
                self.column("quantity", "Büyüklük", "Quantity"),
                self.column("device", "Aygıt", "Device"),
                self.number("last", "Son", "Last"),
                self.number("highest_300_seconds", "En yüksek, 5 dk", "Highest, 5 min"),
                self.number("highest", "En yüksek, bütün kayıt", "Highest, whole recording"),
                Column {
                    below: true,
                    ..self.column("course", "Gidiş", "Course")
                },
                Column {
                    data: true,
                    ..self.column("unit", "Birim", "Unit")
                },
                Column {
                    data: true,
                    ..self.column("key", "Anahtar", "Key")
                },
            ],
            rows,
        })
    }

    fn sleeps(&self, all: &[(&Past, &Recording)]) -> Block {
        let l = self.l;
        let mut rows = Vec::new();
        for (p, r) in all {
            for (before, part, from, to) in r.sleeps().into_iter().rev() {
                rows.push(vec![
                    Cell::plain(boot(&p.boot)),
                    Cell::Number(-before, format!("-{}", span(l, before))),
                    Cell::plain(&named(part)),
                    Cell::plain(sleep_word(from).get(l)),
                    Cell::plain(sleep_word(to).get(l)),
                ]);
            }
        }
        Block::Table(Table {
            id: "crash-recording-sleep",
            title: self
                .t("Kara kutu: uyuyan ve uyanan aygıtlar", "Black box: devices falling asleep and waking up")
                .into(),
            note: self
                .t(
                    "Son ölçümden geriye doğru; en yeni değişiklik üstte. Ölçüm aralığından kısa süren değişiklikler görünmez.",
                    "Counted back from the last measurement, newest first. Changes shorter than the interval are not seen.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.boot_column(),
                self.number("before_seconds", "Son ölçüme göre", "From the last measurement"),
                self.column("device", "Aygıt", "Device"),
                self.column("from", "Önce", "Before"),
                self.column("to", "Sonra", "After"),
            ],
            rows,
        })
    }

    fn unlogged(&self, all: &[(&Past, &Recording)]) -> Block {
        let rows = (all.iter())
            .flat_map(|(p, r)| r.extra.iter().map(move |e| (p, e)))
            .map(|(p, e)| {
                vec![
                    Cell::plain(boot(&p.boot)),
                    Cell::Time(e.at),
                    Cell::plain(&e.text),
                ]
            })
            .collect();
        Block::Table(Table {
            id: "crash-recording-events",
            title: self
                .t(
                    "Yalnızca kara kutuda bulunan çekirdek iletileri",
                    "Messages of the kernel found only in the black box",
                )
                .into(),
            note: self
                .t(
                    "Bunlar sistem günlüğünün son kaydından sonra yazılmış ve günlüğe ulaşmamış.",
                    "These came after the last record of the system log and did not reach it.",
                )
                .into(),
            short: 20,
            columns: vec![
                self.boot_column(),
                self.column("time", "Zaman", "Time"),
                self.column("text", "Ham kayıt", "Raw record"),
            ],
            rows,
        })
    }
}

/// The highest of each stretch, oldest first.
fn course(c: &Curve) -> String {
    let one = |some: &[ksd_olcum::tape::Value]| {
        let known = some.iter().filter_map(|v| v.ok());
        known.reduce(f32::max).map_or("–".into(), |v| match c.unit {
            "MiB" => format!("{v:.0}"),
            _ => format!("{v:.1}"),
        })
    };
    if c.empty() {
        return String::new();
    }
    let all: Vec<String> = c.points.chunks(JOINED).map(one).collect();
    all.join(" ")
}
