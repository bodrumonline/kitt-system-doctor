//! Names and values of a setup in both languages.

use ksd_olcum::reading::Why;
use ksd_olcum::setup::Key;

use super::{Basis, Check};
use crate::crash::span;
use crate::text::{Lang, Text, bytes, text};

pub fn label(k: Key) -> Text {
    match k {
        Key::Board => text!("Anakart", "Mainboard"),
        Key::Bios => text!("BIOS sürümü", "BIOS version"),
        Key::BiosDate => text!("BIOS tarihi (ay/gün/yıl)", "BIOS date (month/day/year)"),
        Key::Agesa => Text::name("AGESA"),
        Key::Microcode => text!("İşlemci mikrokodu", "Processor microcode"),
        Key::Kernel => text!("Çekirdek", "Kernel"),
        Key::KernelOptions => text!(
            "Aygıtlarla ilgili çekirdek seçenekleri",
            "Kernel options about devices"
        ),
        Key::Aspm => text!(
            "PCIe bağlantı güç tasarrufu (ASPM)",
            "PCIe link power saving (ASPM)"
        ),
        Key::Mesa => Text::name("Mesa"),
        Key::MemorySize => text!("RAM kapasitesi", "Size of memory"),
        Key::MemorySpeed => text!("RAM çalışma hızı", "Configured speed of memory"),
        Key::MemoryRated => text!(
            "RAM'in firmware'e göre azami hızı",
            "Highest speed of memory as the firmware has it"
        ),
        Key::MemoryModules => text!("Bellek modülleri", "Memory modules"),
        Key::Driver => text!("Sürücü", "Driver"),
        Key::DriverOptions => text!("Sürücü seçenekleri", "Driver options"),
        Key::Vbios => Text::name("VBIOS"),
        Key::Firmware => Text::name("Firmware"),
        Key::PowerLevel => text!("GPU güç yönetimi", "Power management of the GPU"),
        Key::Screens => text!("Bağlı ekranlar", "Screens connected"),
        Key::RuntimeControl => text!(
            "Çalışırken uyku izni (runtime PM)",
            "Sleep while running (runtime PM)"
        ),
        Key::RuntimeStatus => text!("Güç durumu", "Power state"),
        Key::RuntimeActive => text!("Açılıştan beri uyanık", "Awake since the start"),
        Key::RuntimeAsleep => text!("Açılıştan beri uykuda", "Asleep since the start"),
        Key::LinkWidth => text!("PCIe hattı (şimdi/en çok)", "PCIe lanes (now/at best)"),
        Key::LinkSpeed => text!("PCIe hızı (şimdi/en çok)", "PCIe speed (now/at best)"),
        Key::UnsafeStops => text!(
            "Habersiz güç kesintisi sayacı",
            "Counter of power lost without notice"
        ),
        Key::MediaErrors => text!("Ortam hatası sayacı", "Counter of media errors"),
        Key::LifeUsed => text!("Kullanılan ömür", "Life used"),
    }
}

pub fn value(k: Key, v: &str, l: Lang) -> String {
    let t = |tr: &'static str, en: &'static str| if l == Lang::Tr { tr } else { en };
    let number = v.parse::<f64>().ok();
    match (k, number) {
        (Key::MemorySize, Some(n)) => bytes(l, n),
        (Key::MemorySpeed | Key::MemoryRated, Some(_)) => format!("{v} MT/s"),
        (Key::RuntimeActive | Key::RuntimeAsleep, Some(n)) => span(l, n),
        (Key::LifeUsed, _) if l == Lang::Tr => format!("%{v}"),
        (Key::LifeUsed, _) => format!("{v}%"),
        (Key::LinkWidth, _) => format!("x{}", v.replace('/', "/x")),
        (Key::LinkSpeed, _) => format!("{v} GT/s"),
        (Key::RuntimeControl, _) if v == "auto" => {
            format!("auto ({})", t("uyuyabilir", "may sleep"))
        }
        (Key::RuntimeControl, _) if v == "on" => {
            format!("on ({})", t("uyanık tutulur", "kept awake"))
        }
        (Key::KernelOptions, _) if v.is_empty() => t("yok", "none").into(),
        (Key::Screens, _) if v.is_empty() => t("yok", "none").into(),
        _ => v.into(),
    }
}

/// Why a value is missing, with what would help.
pub fn reason(k: Key, why: Why, l: Lang) -> String {
    match (k, why) {
        (Key::Agesa, Why::PermissionDenied) => text!(
            "yalnızca yönetici okuyabilir; BIOS ekranında yazar",
            "only an administrator may read it; the BIOS screen shows it"
        )
        .get(l)
        .into(),
        _ => why.text(l).into(),
    }
}

impl Basis {
    pub fn text(&self) -> Text {
        match (self.log, self.saved, self.told) {
            (true, _, true) => text!(
                "sizin bildiriminiz, sistem günlüğü de doğruluyor",
                "reported by you, confirmed by the system log"
            ),
            (true, ..) => text!("sistem günlüğünden", "from the system log"),
            (_, true, true) => text!(
                "sizin bildiriminiz, kayıtlı yapılandırma da doğruluyor",
                "reported by you, confirmed by a saved setup"
            ),
            (_, true, _) => text!("kayıtlı yapılandırmadan", "from a saved setup"),
            _ => text!(
                "yalnızca sizin bildiriminiz; önceki değer ölçülmedi",
                "only reported by you; the former value was not measured"
            ),
        }
    }

    pub fn id(&self) -> &'static str {
        match (self.log || self.saved, self.told) {
            (true, true) => "measured-and-reported",
            (true, false) => "measured",
            _ => "reported",
        }
    }
}

impl Check {
    pub fn text(&self, k: Key) -> Text {
        match self {
            Check::Same => text!("bugünkü değer aynı", "the value of today is the same"),
            Check::Other(v) => text!(l =>
                format!("bugünkü değer farklı: {}", value(k, v, l)),
                format!("the value of today differs: {}", value(k, v, l))),
            Check::Open => text!(
                "bugünkü değer burada ölçülemiyor",
                "the value of today cannot be measured here"
            ),
        }
    }
}
