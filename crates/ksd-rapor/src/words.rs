//! Texts and numbers in the language of the report.

use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::schedule::local_time;
use ksd_teshis::text::{Lang, num};

use crate::doc::Cell;

pub fn t(l: Lang, tr: &'static str, en: &'static str) -> &'static str {
    if l == Lang::Tr { tr } else { en }
}

/// Sizes and speeds with the unit people know from other programs.
pub fn bytes(l: Lang, v: f64) -> String {
    const STEPS: [(f64, &str, usize); 4] = [
        (1_099_511_627_776.0, "TiB", 1),
        (1_073_741_824.0, "GiB", 1),
        (1_048_576.0, "MiB", 1),
        (1024.0, "KiB", 0),
    ];
    match STEPS.iter().find(|s| v >= s.0) {
        Some((size, unit, decimals)) => format!("{} {unit}", num(l, v / size, *decimals)),
        None => format!("{v:.0} B"),
    }
}

pub fn rate(l: Lang, v: f64) -> String {
    let (v, unit, decimals) = match v {
        v if v >= 1e9 => (v / 1e9, "GB", 2),
        v if v >= 1e6 => (v / 1e6, "MB", 1),
        v if v >= 1e3 => (v / 1e3, "KB", 0),
        v => (v, "B", 0),
    };
    format!("{} {unit}/{}", num(l, v, decimals), t(l, "sn", "s"))
}

/// A share of 100.
pub fn percent(l: Lang, v: f64) -> String {
    let v = num(l, v, if v > 0.0 && v < 10.0 { 1 } else { 0 });
    match l {
        Lang::Tr => format!("%{v}"),
        Lang::En => format!("{v}%"),
    }
}

/// Local time without a doubt about day and month.
pub fn moment(at: f64) -> String {
    local_time(at).map_or(String::new(), |(y, mo, d, h, m, s)| {
        format!("{y}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}")
    })
}

/// What a clock on the wall counts since 1970.
pub fn local_seconds(at: f64) -> Option<i64> {
    let (y, mo, d, h, m, s) = local_time(at)?;
    Some(days_since_1970(y, mo, d) * 86_400 + i64::from(h * 3600 + m * 60 + s))
}

/// The same with the distance to UTC, as programs read it.
pub fn iso(at: f64) -> String {
    let (Some((y, mo, d, h, m, s)), Some(local)) = (local_time(at), local_seconds(at)) else {
        return String::new();
    };
    let off = (local - at.floor() as i64) / 60;
    let sign = if off < 0 { '-' } else { '+' };
    let off = off.abs();
    format!(
        "{y}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}{sign}{:02}:{:02}",
        off / 60,
        off % 60
    )
}

fn days_since_1970(y: i32, m: u32, d: u32) -> i64 {
    // The year begins in March, so that the leap day is its last one.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let y = i64::from(y);
    let before = y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
    before + i64::from((153 * m + 2) / 5 + d - 1) - 719_468
}

pub fn unmeasured(l: Lang, why: Why) -> Cell {
    Cell::Missing(format!(
        "{} ({})",
        t(l, "ölçülemedi", "not measured"),
        why.text(l)
    ))
}

/// A cell of a value that may be missing; `text` words it.
pub fn cell<T: Copy + Into<f64>>(
    l: Lang,
    r: &Reading<T>,
    text: impl Fn(Lang, f64) -> String,
) -> Cell {
    match r {
        Reading::Value { value, .. } => {
            let v: f64 = (*value).into();
            Cell::Number(v, text(l, v))
        }
        Reading::Unmeasured(w) => unmeasured(l, *w),
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
