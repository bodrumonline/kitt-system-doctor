//! An event of the graphics as a chain: what ran out of time, what was reset,
//! how it ended and which programs crashed beside it. Every step says what
//! ties it to the event. The order alone is never told as a cause.

use ksd_olcum::faults::gpu::{Act, Deed};
use ksd_olcum::faults::{Bond, Fault, Link};
use ksd_olcum::schedule::local_time;

use crate::text::{Lang, Text, text};

/// Steps shown of one event; the rest is counted.
const MOST: usize = 24;

pub fn bond(b: Bond) -> Text {
    match b {
        Bond::Confirmed => text!(
            "Kesinleşmiş: aynı süreç; ekran kartı takılmadan önce başlamış, sonra çökmüş",
            "Confirmed: the same process; it began before the card hung and crashed after it"
        ),
        Bond::Likely => text!(
            "Muhtemel: aynı süreç numarası ve program; sürecin ne zaman başladığı kayıtlı değil",
            "Likely: the same process number and program; when the process began is not recorded"
        ),
        Bond::Near => text!(
            "Doğrulanamadı: yalnızca zamanca yakın",
            "Not verified: only close in time"
        ),
    }
}

fn no_cause() -> Text {
    text!(
        "Bağ, hangi sürecin çöktüğünü gösterir; çökmenin nedeninin ekran kartı olduğunu kanıtlamaz.",
        "A tie shows which process crashed; it does not prove that the graphics card was the cause."
    )
}

fn clock(at: f64) -> String {
    local_time(at).map_or(String::new(), |(.., h, m, s)| {
        format!("{h:02}:{m:02}:{s:02}")
    })
}

fn deed(a: &Act) -> Text {
    let ended = |tr: &str, en: &str, e: Option<bool>| match e {
        Some(true) => text!(l => format!("{tr} başarılı"), format!("{en} worked")),
        Some(false) => text!(l => format!("{tr} başarısız"), format!("{en} failed")),
        None => text!(l =>
            format!("{tr} başladı, sonucu yazmıyor"),
            format!("{en} began, its result is not recorded")),
    };
    match a.deed {
        Deed::Timeout => text!("Zaman aşımı", "Timeout"),
        Deed::Late => text!(
            "Zaman aşımı, iş gecikerek bitti",
            "Timeout, the work ended late"
        ),
        Deed::Lost => text!("Karta erişilemiyor", "The card cannot be reached"),
        Deed::Engine(e) => ended("motor reseti", "engine reset", e),
        Deed::Full(e) => ended("tam reset", "full reset", e),
        Deed::Stated(true) => text!(
            "sürücü kurtarıldığını yazdı",
            "the driver wrote that it recovered"
        ),
        Deed::Stated(false) => text!(
            "sürücü kartın kurtarılması gerektiğini yazdı",
            "the driver wrote that the card needs recovery"
        ),
    }
}

/// A hang with the steps the driver took after it, on one line.
fn step(acts: &[&Act], named: bool) -> Text {
    let first = acts[0];
    let hang = first.deed.hangs();
    let head = |l: Lang| {
        let who = match &first.program {
            Some((n, _)) => format!(" ({n})"),
            None => String::new(),
        };
        let all: Vec<String> = (acts.iter().enumerate())
            .map(|(i, a)| {
                let d = deed(a);
                if i == 0 {
                    format!("{}{who}", capital(d.get(l), l))
                } else {
                    d.get(l).to_string()
                }
            })
            .collect();
        all.join(" → ")
    };
    // An engine that did not hang is no answer to the one that did.
    let foreign =
        |a: &&&Act| matches!(a.deed, Deed::Engine(_)) && !a.unit.is_empty() && a.unit != first.unit;
    let tie = if acts.len() < 2 {
        Text::default()
    } else if !named {
        text!(
            " · Muhtemel: sürücü kartın adresini yazmadı",
            " · Likely: the driver did not write the address of the card"
        )
    } else if hang && acts.iter().any(|a| foreign(&a)) {
        text!(
            " · Muhtemel: aynı kart, ama başka bir motor",
            " · Likely: the same card, but another engine"
        )
    } else {
        text!(
            " · Kesinleşmiş: aynı kartın sürücü kayıtları",
            " · Confirmed: records of the driver about the same card"
        )
    };
    let at = clock(first.at);
    text!(l => format!("{at} · {}{}", head(l), tie.get(l)), format!("{at} · {}{}", head(l), tie.get(l)))
}

fn capital(s: &str, l: Lang) -> String {
    let mut c = s.chars();
    match c.next() {
        Some('i') if l == Lang::Tr => format!("İ{}", c.as_str()),
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// `blender çöktü (SIGABRT), 2,3 sn sonra`.
fn crashed(k: &Link) -> Text {
    let sign = match k.signal.as_str() {
        "" => String::new(),
        s => format!(" ({s})"),
    };
    let secs = format!("{:.1}", k.after.abs());
    let (tr, en) = if k.after < 0.0 {
        ("önce", "before")
    } else {
        ("sonra", "after")
    };
    let (name, comma) = (&k.program, secs.replace('.', ","));
    text!(l =>
        format!("{name} çöktü{sign}, zaman aşımından {comma} sn {tr}"),
        format!("{name} crashed{sign}, {secs} s {en} the timeout"))
}

/// `30.12.2026`, and `30.12.` in lists.
fn day(at: f64, year: bool) -> String {
    local_time(at).map_or(String::new(), |(y, m, d, ..)| {
        let y = if year { y.to_string() } else { String::new() };
        format!("{d:02}.{m:02}.{y}")
    })
}

/// The last event of `f`, step by step; `events` is how many there were in all.
pub fn of(f: &Fault, events: usize, links: &[Link]) -> Vec<Text> {
    let Some(g) = &f.gpu else {
        return vec![];
    };
    let Some(last) = g.acts.last().map(|a| a.event) else {
        return vec![];
    };
    let named = f.hardware.is_some();
    let mut steps: Vec<Vec<&Act>> = Vec::new();
    for a in g.acts.iter().filter(|a| a.event == last) {
        // An engine answers its own hang, whichever hung last.
        let own = |s: &Vec<&Act>| match a.deed {
            Deed::Engine(_) => s[0].deed.hangs() && s[0].unit == a.unit,
            _ => false,
        };
        let at = steps.iter().rposition(own).or(steps.len().checked_sub(1));
        match at.filter(|_| !a.deed.hangs()) {
            Some(i) => steps[i].push(a),
            None => steps.push(vec![a]),
        }
    }
    let mut lines: Vec<(f64, Text)> = (steps.iter()).map(|s| (s[0].up, step(s, named))).collect();
    let own = |k: &&Link| k.fault == f.id;
    let near: Vec<&Link> = (links.iter().filter(own))
        .filter(|k| k.event == last)
        .collect();
    lines.extend(near.iter().map(|k| {
        let (at, what, tie) = (clock(k.at), crashed(k), bond(k.bond));
        let line = text!(l =>
            format!("{at} · {} · {}", what.get(l), tie.get(l)),
            format!("{at} · {} · {}", what.get(l), tie.get(l)));
        (k.up, line)
    }));
    // Nothing but the hang itself is no chain.
    if lines.len() < 2 && steps.iter().all(|s| s.len() < 2) {
        return vec![];
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let more = lines.len().saturating_sub(MOST);
    let mut out: Vec<Text> = lines.into_iter().take(MOST).map(|(_, t)| t).collect();
    if more > 0 {
        out.push(text!(l => format!("… {more} adım daha"), format!("… {more} more steps")));
    }
    let on = day(steps[0][0].at, true);
    let head = match events {
        0 | 1 => text!(l => on.clone(), on.clone()),
        n => {
            text!(l => format!("{on}, {n} olaydan sonuncusu"), format!("{on}, the last of {n} events"))
        }
    };
    out.insert(0, head);
    if !near.is_empty() {
        out.push(no_cause());
    }
    out
}

/// The crashes beside `faults` in short, the strongest bond first.
pub fn crashes(faults: &[&Fault], links: &[Link]) -> Vec<Text> {
    let own: Vec<&Link> = (links.iter())
        .filter(|k| faults.iter().any(|f| f.id == k.fault))
        .collect();
    let mut out = Vec::new();
    for b in [Bond::Confirmed, Bond::Likely, Bond::Near] {
        let mut names: Vec<(&str, usize)> = Vec::new();
        for k in own.iter().filter(|k| k.bond == b) {
            match names.iter_mut().find(|(n, _)| *n == k.program) {
                Some((_, n)) => *n += 1,
                None => names.push((&k.program, 1)),
            }
        }
        if names.is_empty() {
            continue;
        }
        let list: Vec<String> = names.iter().map(|(n, c)| format!("{n} ×{c}")).collect();
        let (list, tie) = (list.join(", "), bond(b));
        out.push(text!(l =>
            format!("Çöken programlar: {list} · {}", tie.get(l)),
            format!("Programs that crashed: {list} · {}", tie.get(l))));
    }
    if !out.is_empty() {
        out.push(no_cause());
    }
    out
}

/// How the crashes of one program are tied to the graphics.
pub fn of_program(links: &[&Link]) -> Vec<Text> {
    let mut out: Vec<Text> = (links.iter().rev().take(4))
        .map(|k| {
            let (at, what, tie) = (clock(k.at), crashed(k), bond(k.bond));
            let at = format!("{} {at}", day(k.at, false));
            text!(l =>
                format!("{at} · Ekran kartı olayı yakınında: {} · {}", what.get(l), tie.get(l)),
                format!("{at} · Beside an event of the graphics card: {} · {}", what.get(l), tie.get(l)))
        })
        .collect();
    if !out.is_empty() {
        out.push(no_cause());
    }
    out
}
