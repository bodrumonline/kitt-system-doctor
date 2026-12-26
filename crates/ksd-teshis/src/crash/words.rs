//! Words the page and the reports share.

use ksd_olcum::devices::Role;

use super::Ended;
use crate::text::{Lang, Text, duration, num, text};

impl Ended {
    pub fn text(self) -> Text {
        match self {
            Ended::Running => text!("Çalışıyor", "Running"),
            Ended::Orderly => text!("Düzgün kapandı", "Shut down in order"),
            Ended::Unexpected => text!("Beklenmeyen bitiş", "Unexpected end"),
            Ended::Crashed => text!("Doğrulanmış çöküş", "Confirmed crash"),
            Ended::Unknown => text!("Bilinmiyor", "Unknown"),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Ended::Running => "running",
            Ended::Orderly => "orderly",
            Ended::Unexpected => "unexpected",
            Ended::Crashed => "crashed",
            Ended::Unknown => "unknown",
        }
    }
}

pub fn role(r: Role) -> Text {
    match r {
        Role::Card => text!("Harici ekran kartı", "Separate graphics card"),
        Role::BuiltIn => text!("İşlemcinin içindeki GPU", "Graphics inside the processor"),
        Role::Graphics => text!("Ekran kartı", "Graphics device"),
        Role::Usb4 => text!(
            "USB4/Thunderbolt denetleyicisi",
            "USB4/Thunderbolt controller"
        ),
        Role::Bridge => text!("PCIe köprüsü", "PCIe bridge"),
        Role::Nvme => text!("NVMe diski", "NVMe disk"),
        Role::Usb => text!("USB denetleyicisi", "USB controller"),
        Role::Network => text!("Ağ aygıtı", "Network device"),
        Role::Other => text!("Diğer aygıt", "Other device"),
    }
}

/// A time apart to the second as long as that matters: "2 dk 6 sn".
pub fn span(l: Lang, secs: f64) -> String {
    let (m, s) = (secs as u64 / 60, secs as u64 % 60);
    match (l, m) {
        (_, 0) if (0.05..10.0).contains(&secs) => {
            format!(
                "{} {}",
                num(l, secs, 1),
                if l == Lang::Tr { "sn" } else { "s" }
            )
        }
        (_, 0) | (_, 60..) => duration(l, secs),
        (Lang::Tr, _) => format!("{m} dk {s} sn"),
        (Lang::En, _) => format!("{m} min {s} s"),
    }
}
