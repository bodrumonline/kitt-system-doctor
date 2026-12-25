//! Every sentence exists in both languages from the start.

pub use ksd_olcum::reading::Lang;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub tr: String,
    pub en: String,
}

impl Text {
    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::Tr => &self.tr,
            Lang::En => &self.en,
        }
    }

    /// A name that is the same in every language.
    pub fn name(s: &str) -> Self {
        Self {
            tr: s.into(),
            en: s.into(),
        }
    }
}

/// `text!("…", "…")`, or `text!(l => format!(…), format!(…))` when numbers
/// need the language `l`. Turkish first.
macro_rules! text {
    ($tr:literal, $en:literal $(,)?) => {
        $crate::text::Text {
            tr: $tr.to_string(),
            en: $en.to_string(),
        }
    };
    ($l:ident => $tr:expr, $en:expr $(,)?) => {
        $crate::text::Text {
            tr: {
                #[allow(unused_variables)]
                let $l = $crate::text::Lang::Tr;
                $tr
            },
            en: {
                #[allow(unused_variables)]
                let $l = $crate::text::Lang::En;
                $en
            },
        }
    };
}
pub(crate) use text;

pub fn num(l: Lang, v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    match l {
        Lang::Tr => s.replace('.', ","),
        Lang::En => s,
    }
}

pub fn ms(l: Lang, v: f64) -> String {
    format!("{} ms", num(l, v, if v < 10.0 { 1 } else { 0 }))
}

/// Network speed from bytes per second, in the unit providers advertise.
pub fn mbit(l: Lang, bytes_per_sec: f64) -> String {
    let v = bytes_per_sec * 8.0 / 1e6;
    let unit = match l {
        Lang::Tr => "Mbit/sn",
        Lang::En => "Mbit/s",
    };
    format!("{} {unit}", num(l, v, if v < 100.0 { 2 } else { 0 }))
}

pub fn bytes(l: Lang, v: f64) -> String {
    const GIB: f64 = 1_073_741_824.0;
    if v >= GIB {
        format!("{} GiB", num(l, v / GIB, 1))
    } else {
        format!("{} MiB", num(l, v / 1_048_576.0, 0))
    }
}

pub fn megabytes_per_sec(l: Lang, v: f64) -> String {
    let unit = match l {
        Lang::Tr => "MB/sn",
        Lang::En => "MB/s",
    };
    format!("{} {unit}", num(l, v / 1e6, 1))
}

/// From a share of 0..1.
pub fn pct(l: Lang, share: f64) -> String {
    let v = share * 100.0;
    let v = num(l, v, if v > 0.0 && v < 10.0 { 1 } else { 0 });
    match l {
        Lang::Tr => format!("%{v}"),
        Lang::En => format!("{v}%"),
    }
}

pub fn duration(l: Lang, secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let (h, m) = (s / 3600, s % 3600 / 60);
    match (l, h, m) {
        (Lang::Tr, 0, 0) if s == 0 => "1 sn'den kısa".into(),
        (Lang::En, 0, 0) if s == 0 => "under 1 s".into(),
        (Lang::Tr, 0, 0) => format!("{s} sn"),
        (Lang::Tr, 0, _) => format!("{m} dk"),
        (Lang::Tr, ..) => format!("{h} sa {m} dk"),
        (Lang::En, 0, 0) => format!("{s} s"),
        (Lang::En, 0, _) => format!("{m} min"),
        (Lang::En, ..) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
