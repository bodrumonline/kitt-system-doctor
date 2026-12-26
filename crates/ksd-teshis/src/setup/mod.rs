//! What changed in the setup of the computer, and what the log shows before and
//! after it. A quiet time after a change is no proof that it helped, and of
//! several changes at once none can be singled out; both are said.

mod words;

use std::collections::BTreeMap;

use ksd_olcum::faults::{Class, Moment};
use ksd_olcum::setup::{Item, Key, Kind, Setup};

use crate::crash::{Analysis, Past, span};
use crate::text::{Lang, Text, num, text};

pub use words::{label, reason, value};

const DAY: f64 = 86_400.0;
/// Below this share a quiet time would have been unusual without the change.
const UNUSUAL: f64 = 0.05;

/// A change the user reported; nobody measured it.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub at: f64,
    pub key: Key,
    /// Vendor and model of the device it was made at, and its name.
    pub device: Option<((u16, u16), String)>,
    pub before: String,
    pub after: String,
}

/// What is known beside the log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    /// Setups the user or the black box saved, oldest first.
    pub saved: Vec<Setup>,
    pub told: Vec<Told>,
}

/// What can be reported: settings an ordinary user cannot look up later.
pub const REPORTABLE: [Key; 6] = [
    Key::Bios,
    Key::Agesa,
    Key::MemorySpeed,
    Key::RuntimeControl,
    Key::Kernel,
    Key::Mesa,
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Basis {
    /// The kernel log names both values.
    pub log: bool,
    /// Two saved setups differ.
    pub saved: bool,
    pub told: bool,
}

/// The new value against the one of this moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    Same,
    Other(String),
    /// Not measurable here.
    Open,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub key: Key,
    pub device: Option<String>,
    pub before: String,
    pub after: String,
    /// It was made between these two times.
    pub between: (f64, f64),
    pub basis: Basis,
    pub check: Check,
}

impl Change {
    /// Only two saved setups tell of it.
    fn vague(&self) -> bool {
        !self.basis.log && !self.basis.told
    }
}

/// One side of a change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    pub from: f64,
    pub to: f64,
    /// Seconds the computer ran, without the time asleep.
    pub ran: f64,
    pub starts: usize,
    pub crashes: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub title: Text,
    pub subject: String,
    /// Separate times it happened.
    pub before: usize,
    pub after: usize,
}

/// A counter over the whole life of a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Counter {
    pub key: Key,
    pub device: String,
    pub now: u64,
    /// The last value saved before the change, and when.
    pub earlier: Option<(f64, u64)>,
}

/// Changes that lie together, and the time on both sides of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub changes: Vec<Change>,
    pub before: Side,
    pub after: Side,
    pub rows: Vec<Row>,
    pub counters: Vec<Counter>,
    pub verdict: Vec<Text>,
}

/// Newest first.
pub fn compare(a: &Analysis, notes: &Notes, now: f64) -> Vec<Group> {
    let mut all = from_log(a);
    from_saved(&mut all, a, notes);
    from_user(&mut all, a, notes);
    all.sort_by(|x, y| x.between.1.total_cmp(&y.between.1));
    let mut groups: Vec<Vec<Change>> = Vec::new();
    for c in all {
        match groups.last_mut() {
            Some(g) if g.iter().any(|o| c.between.0 - o.between.1 < DAY) => g.push(c),
            _ => groups.push(vec![c]),
        }
    }
    let first = a.sessions.last().map_or(now, |s| s.first);
    let bounds: Vec<(f64, f64)> = (groups.iter())
        .map(|g| {
            // Two saved setups may lie weeks apart; a time known better from
            // the log or the user draws the line.
            let known = g.iter().any(|c| !c.vague());
            let of = || g.iter().filter(|c| !known || !c.vague());
            let from = of().map(|c| c.between.0).fold(f64::MAX, f64::min);
            let to = of().map(|c| c.between.1).fold(0.0, f64::max);
            (from, to)
        })
        .collect();
    let mut out: Vec<Group> = (groups.into_iter().enumerate())
        .map(|(i, changes)| {
            let start = if i == 0 { first } else { bounds[i - 1].1 };
            let end = bounds.get(i + 1).map_or(now, |b| b.0);
            let (from, to) = bounds[i];
            group(a, notes, changes, (start, from), (to, end))
        })
        .collect();
    out.reverse();
    out
}

fn text_of(items: &[Item], key: Key) -> Option<&str> {
    let i = items.iter().find(|i| i.key == key && i.part.is_none())?;
    i.value.as_deref().ok()
}

fn from_log(a: &Analysis) -> Vec<Change> {
    let mut out = Vec::new();
    let oldest_first: Vec<&Past> = a.sessions.iter().rev().collect();
    for key in [Key::Bios, Key::BiosDate, Key::Microcode, Key::Kernel] {
        // A start without a readable value is passed over.
        let known = oldest_first.iter().filter_map(|s| {
            let v = a.setups.get(&s.boot).and_then(|i| text_of(i, key))?;
            Some((*s, v))
        });
        let known: Vec<(&Past, &str)> = known.collect();
        for w in known.windows(2) {
            let ((old, before), (new, after)) = (w[0], w[1]);
            if before != after {
                out.push(Change {
                    key,
                    device: None,
                    before: before.into(),
                    after: after.into(),
                    between: (old.last, new.first),
                    basis: Basis {
                        log: true,
                        ..Basis::default()
                    },
                    check: check(a, key, None, after),
                });
            }
        }
    }
    out
}

/// The same setting of the same part in another setup. Addresses may move, so
/// parts are matched by model and their order among equals.
fn twin<'a>(i: &Item, own: &[Item], other: &'a [Item]) -> Option<&'a Item> {
    let same = |x: &&Item| {
        x.key == i.key && x.part.as_ref().map(|p| p.id) == i.part.as_ref().map(|p| p.id)
    };
    let nth = own.iter().filter(same).position(|x| x == i)?;
    let equal = |v: &[Item]| v.iter().filter(same).count();
    // One of two equal cards is gone: which one is not known.
    if equal(own) != equal(other) {
        return None;
    }
    other.iter().filter(same).nth(nth)
}

fn from_saved(all: &mut Vec<Change>, a: &Analysis, notes: &Notes) {
    let mut steps: Vec<&Setup> = notes.saved.iter().filter(|s| s.at <= a.setup.at).collect();
    steps.push(&a.setup);
    for w in steps.windows(2) {
        for i in w[1].items.iter().filter(|i| i.key.kind() == Kind::Setting) {
            let Ok(after) = &i.value else { continue };
            let old = twin(i, &w[1].items, &w[0].items);
            let Some(Ok(before)) = old.map(|o| &o.value) else {
                continue;
            };
            if before == after {
                continue;
            }
            let device = i.part.as_ref().map(|p| name(&p.name, &p.bdf));
            let known = all.iter_mut().find(|c| {
                c.key == i.key
                    && c.device == device
                    && c.after == *after
                    && c.between.0 <= w[1].at
                    && c.between.1 >= w[0].at
            });
            if let Some(c) = known {
                c.basis.saved = true;
                continue;
            }
            all.push(Change {
                key: i.key,
                check: check(
                    a,
                    i.key,
                    i.part.as_ref().map(|p| (p.id.vendor, p.id.device)),
                    after,
                ),
                device,
                before: before.clone(),
                after: after.clone(),
                between: (w[0].at, w[1].at),
                basis: Basis {
                    saved: true,
                    ..Basis::default()
                },
            });
        }
    }
}

fn name(name: &str, bdf: &str) -> String {
    if name.is_empty() { bdf } else { name }.into()
}

fn from_user(all: &mut Vec<Change>, a: &Analysis, notes: &Notes) {
    for t in &notes.told {
        let device = t.device.as_ref().map(|(_, n)| n.clone());
        // Measured as well: the exact time and both values are known then.
        let known = all.iter_mut().find(|c| {
            c.key == t.key
                && c.device == device
                && same(t.key, &c.after, &t.after)
                && (c.between.0 - DAY..=c.between.1 + DAY).contains(&t.at)
        });
        if let Some(c) = known {
            c.basis.told = true;
            continue;
        }
        all.push(Change {
            key: t.key,
            check: check(a, t.key, t.device.as_ref().map(|d| d.0), &t.after),
            device,
            before: t.before.clone(),
            after: t.after.clone(),
            between: (t.at, t.at),
            basis: Basis {
                told: true,
                ..Basis::default()
            },
        });
    }
}

/// People write "4800 MT/s" where the firmware has "4800".
fn same(key: Key, a: &str, b: &str) -> bool {
    let plain = |s: &str| match key {
        Key::MemorySpeed => s.chars().take_while(char::is_ascii_digit).collect(),
        _ => s.trim().to_lowercase(),
    };
    plain(a) == plain(b)
}

fn check(a: &Analysis, key: Key, id: Option<(u16, u16)>, after: &str) -> Check {
    let mut now = (a.setup.items.iter())
        .filter(|i| i.key == key)
        .filter(|i| i.part.as_ref().map(|p| (p.id.vendor, p.id.device)) == id)
        .filter_map(|i| i.value.as_deref().ok())
        .peekable();
    let Some(first) = now.peek().map(|v| v.to_string()) else {
        return Check::Open;
    };
    match now.any(|v| same(key, v, after)) {
        true => Check::Same,
        false => Check::Other(first),
    }
}

fn side(a: &Analysis, (from, to): (f64, f64)) -> Side {
    let mut s = Side {
        from,
        to,
        ..Side::default()
    };
    for p in &a.sessions {
        let (inside, whole) = (p.last.min(to) - p.first.max(from), p.last - p.first);
        s.ran += match whole {
            ..=1.0 if inside >= 0.0 => p.ran,
            _ => p.ran * inside.max(0.0) / whole.max(1.0),
        };
        s.starts += usize::from(p.first >= from && p.first < to);
        s.crashes += usize::from(p.ended.is_crash() && p.last >= from && p.last <= to);
    }
    s
}

fn rows(a: &Analysis, before: Side, after: Side) -> Vec<Row> {
    let mut all: BTreeMap<(Class, String), Row> = BTreeMap::new();
    // How sessions ended is counted by itself.
    let own = |c: Class| !matches!(c, Class::UncleanEnd | Class::Journal);
    for f in a.faults.grave().filter(|f| own(f.class)) {
        let within = |s: Side| {
            let inside = |m: &&Moment| m.at > s.from && m.at <= s.to;
            f.moments.iter().filter(inside).count()
        };
        let (b, n) = (within(before), within(after));
        if b + n == 0 {
            continue;
        }
        let row = all.entry((f.class, f.subject())).or_insert_with(|| Row {
            title: crate::faults::about(f.class).title,
            subject: f.subject(),
            before: 0,
            after: 0,
        });
        row.before += b;
        row.after += n;
    }
    let mut out: Vec<Row> = all.into_values().collect();
    out.sort_by_key(|r| std::cmp::Reverse((r.after, r.before)));
    out
}

/// For a computer whose setup did not change.
pub fn counters_now(a: &Analysis, notes: &Notes) -> Vec<Counter> {
    counters(a, notes, f64::MAX)
}

fn counters(a: &Analysis, notes: &Notes, changed: f64) -> Vec<Counter> {
    let earlier = notes.saved.iter().rev().find(|s| s.at <= changed);
    let counts = a
        .setup
        .items
        .iter()
        .filter(|i| i.key.kind() == Kind::Counter);
    counts
        .filter_map(|i| {
            let now = i.value.as_ref().ok()?.parse().ok()?;
            let old = earlier.and_then(|s| {
                let v = twin(i, &a.setup.items, &s.items)?.value.as_ref().ok()?;
                // A smaller one is of another part.
                let v = v.parse().ok().filter(|v| *v <= now)?;
                Some((s.at, v))
            });
            let p = i.part.as_ref()?;
            Some(Counter {
                key: i.key,
                device: format!("{} ({})", name(&p.name, "NVMe"), p.bdf),
                now,
                earlier: old,
            })
        })
        .collect()
}

fn group(
    a: &Analysis,
    notes: &Notes,
    changes: Vec<Change>,
    before: (f64, f64),
    after: (f64, f64),
) -> Group {
    let changed = before.1;
    let (before, after) = (side(a, before), side(a, after));
    let rows = rows(a, before, after);
    Group {
        verdict: verdict(&changes, before, after, &rows),
        counters: counters(a, notes, changed),
        changes,
        before,
        after,
        rows,
    }
}

/// The chance to see no crash in this time if they came as often as before.
fn chance(before: Side, after: Side) -> Option<f64> {
    (before.ran > 0.0 && before.crashes > 0)
        .then(|| (-(before.crashes as f64) / before.ran * after.ran).exp())
}

fn verdict(changes: &[Change], before: Side, after: Side, rows: &[Row]) -> Vec<Text> {
    let mut out = Vec::new();
    let hours = |l: Lang, secs: f64| span(l, secs);
    match chance(before, after) {
        _ if after.crashes > 0 => {
            let n = after.crashes;
            out.push(text!(l =>
                format!("Değişiklikten sonra da {n} beklenmeyen bitiş var: sorun sürüyor."),
                format!("Unexpected ends after the change as well ({n}): the problem goes on.")));
        }
        None => out.push(text!(
            "Değişiklikten önceki dönemde beklenmeyen bitiş yok; karşılaştıracak bir şey yok.",
            "There is no unexpected end in the time before the change, so there is nothing to compare."
        )),
        Some(p) => {
            let each = before.ran / before.crashes as f64;
            out.push(text!(l =>
                format!("Değişiklikten sonra {} çalışmada beklenmeyen bitiş yok. Önce ortalama {} çalışmada bir oluyordu.", hours(l, after.ran), hours(l, each)),
                format!("No unexpected end in {} of running after the change. Before, there was one every {} of running on average.", hours(l, after.ran), hours(l, each))));
            let share = |l: Lang| num(l, p * 100.0, if p < 0.1 { 1 } else { 0 });
            out.push(if p > UNUSUAL {
                text!(l =>
                    format!("Sonuç için erken: hiçbir şey değişmeseydi bile bu kadar süre sorunsuz geçme olasılığı yaklaşık %{} (eşit dağıldıkları varsayımıyla kaba tahmin).", share(l)),
                    format!("Too early to tell: even if nothing had changed, the chance of a quiet time this long is about {}% (a rough estimate that assumes they come evenly).", share(l)))
            } else {
                text!(l =>
                    format!("Hiçbir şey değişmeseydi bu kadar uzun sorunsuz süre beklenmezdi (yaklaşık %{}, kaba tahmin). Bu düzelmeye işaret eder, kesin çözüm kanıtı değildir.", share(l)),
                    format!("A quiet time this long would not be expected if nothing had changed (about {}%, a rough estimate). That points to an improvement; it is no proof of a solution.", share(l)))
            });
        }
    }
    let gone = rows.iter().filter(|r| r.before > 0 && r.after == 0).count();
    if gone > 0 && after.crashes == 0 {
        out.push(text!(l =>
            format!("Önce görülen {gone} arıza türü henüz yeniden yazılmadı. Henüz görülmemesi, giderildiğini kanıtlamaz."),
            format!("Kinds of fault seen before and not recorded again so far: {gone}. That does not prove they are gone.")));
    }
    let vague = changes.iter().filter(|c| c.vague()).count();
    if vague > 0 && vague < changes.len() {
        out.push(text!(l =>
            format!("{vague} değişikliğin zamanı yalnızca iki kayıtlı yapılandırmanın arası olarak biliniyor; karşılaştırma, zamanı bilinen değişikliğe göre yapıldı."),
            format!("Of {vague} changes only two saved setups tell that they lie between them; the comparison goes by the change whose time is known.")));
    }
    // Date and microcode come with the firmware they belong to.
    let bios = changes.iter().any(|c| c.key == Key::Bios);
    let follows = |k: Key| bios && matches!(k, Key::BiosDate | Key::Microcode | Key::Agesa);
    let n = changes.iter().filter(|c| !follows(c.key)).count();
    if n > 1 {
        out.push(text!(l =>
            format!("{n} değişiklik birbirine yakın yapıldı. Bir fark görülürse hangisinden geldiği buradan anlaşılamaz."),
            format!("{n} changes were made close together. If there is a difference, this cannot tell which of them it comes from.")));
    }
    out
}

#[cfg(test)]
#[path = "../setup_tests.rs"]
mod tests;
