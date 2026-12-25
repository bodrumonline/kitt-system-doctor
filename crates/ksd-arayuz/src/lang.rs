//! Language of the window. Every text is written in both languages where it is
//! used, so none can be missing: `t("Türkçe", "English")` here and
//! `Lang.tr ? "Türkçe" : "English"` in the markup.

use std::sync::atomic::{AtomicBool, Ordering};

pub use ksd_olcum::reading::Lang;

static TURKISH: AtomicBool = AtomicBool::new(false);

/// 0 follows the system, 1 is Turkish, 2 is English.
pub fn resolve(choice: u8) -> Lang {
    match choice {
        1 => Lang::Tr,
        2 => Lang::En,
        _ => Lang::from_env(),
    }
}

pub fn set(l: Lang) {
    TURKISH.store(l == Lang::Tr, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if TURKISH.load(Ordering::Relaxed) {
        Lang::Tr
    } else {
        Lang::En
    }
}

pub fn t(tr: &'static str, en: &'static str) -> &'static str {
    match current() {
        Lang::Tr => tr,
        Lang::En => en,
    }
}

/// A formatted number with the decimal separator of the language.
pub fn num(s: String) -> String {
    match current() {
        Lang::Tr => s.replace('.', ","),
        Lang::En => s,
    }
}

pub fn pct(v: f64, decimals: usize) -> String {
    let v = num(format!("{v:.decimals$}"));
    match current() {
        Lang::Tr => format!("%{v}"),
        Lang::En => format!("{v}%"),
    }
}

/// Names the measurements use for the state of a process, unit or battery.
/// Anything rarer stays as the system calls it.
pub fn state(s: &str) -> &str {
    if current() == Lang::En {
        return s;
    }
    match s {
        "Running" => "Çalışıyor",
        "Sleeping" => "Uykuda",
        "Idle" => "Boşta",
        "Waiting" => "Bekliyor",
        "Stopped" => "Durduruldu",
        "Zombie" => "Zombi",
        "Unknown" => "Bilinmiyor",
        "Charging" => "Şarj oluyor",
        "Discharging" => "Pilden çalışıyor",
        "Full" => "Dolu",
        "Not charging" => "Şarj olmuyor",
        "active" => "etkin",
        "inactive" => "etkin değil",
        "failed" => "başarısız",
        "activating" => "başlıyor",
        "deactivating" => "duruyor",
        "running" => "çalışıyor",
        "exited" => "tamamlandı",
        "dead" => "kapalı",
        "loaded" => "yüklü",
        "enabled" => "açılışta başlar",
        "disabled" => "açılışta başlamaz",
        "static" => "bağımlılıkla başlar",
        "masked" => "engellenmiş",
        "not-found" => "bulunamadı",
        _ => s,
    }
}

#[cfg(test)]
#[path = "lang_tests.rs"]
mod tests;
