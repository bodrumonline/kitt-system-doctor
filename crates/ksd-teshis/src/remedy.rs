//! Advice: what to do, what that changes, how risky it is and how to take it
//! back. Nothing here is carried out by the program.

use crate::text::{Text, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// Only looks, or asks for nothing at all.
    Free,
    /// Changes something that can be set back as it was.
    Undoable,
    /// Cannot be taken back for certain.
    Lasting,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Remedy {
    pub step: Text,
    pub risk: Risk,
    /// What it changes and how to take that back; nothing for a free step.
    pub changes: Option<(Text, Text)>,
}

impl Remedy {
    pub fn free(step: Text) -> Self {
        Self {
            step,
            risk: Risk::Free,
            changes: None,
        }
    }

    pub fn undoable(step: Text, changes: Text, undo: Text) -> Self {
        Self {
            step,
            risk: Risk::Undoable,
            changes: Some((changes, undo)),
        }
    }

    pub fn lasting(step: Text, changes: Text, undo: Text) -> Self {
        Self {
            risk: Risk::Lasting,
            ..Self::undoable(step, changes, undo)
        }
    }

    /// For a warning that was weighed and found harmless.
    pub fn nothing() -> Self {
        Self::free(text!("İşlem gerekmez.", "Nothing needs doing."))
    }

    /// One line that holds all of it.
    pub fn text(&self) -> Text {
        let step = &self.step;
        let Some((changes, undo)) = &self.changes else {
            return text!(l =>
                format!("Risksiz: {}", step.get(l)),
                format!("Without risk: {}", step.get(l)));
        };
        let risk = match self.risk {
            Risk::Lasting => text!("Geri alınamayabilir", "May not be reversible"),
            _ => text!("Geri alınabilir", "Reversible"),
        };
        text!(l =>
            format!("{}: {} Değiştirdiği: {} Geri alma: {}", risk.get(l), step.get(l), changes.get(l), undo.get(l)),
            format!("{}: {} It changes: {} To undo: {}", risk.get(l), step.get(l), changes.get(l), undo.get(l)))
    }
}

/// The safest first, each once.
pub fn ordered(mut all: Vec<Remedy>) -> Vec<Remedy> {
    all.sort_by_key(|r| r.risk);
    let mut out: Vec<Remedy> = Vec::new();
    for r in all {
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

pub fn texts(all: &[Remedy]) -> Vec<Text> {
    all.iter().map(Remedy::text).collect()
}

/// Advice that several rules share.
pub fn update() -> Remedy {
    Remedy::undoable(
        text!(
            "Çekirdek, sürücü ve firmware güncellemelerini yükleyin.",
            "Install updates of the kernel, driver and firmware."
        ),
        text!("Kurulu sürümler.", "The installed versions."),
        text!(
            "Açılış menüsünden önceki çekirdeği seçin; firmware güncellemesi geri alınamayabilir.",
            "Choose the former kernel in the boot menu; an update of firmware may not be reversible."
        ),
    )
}

/// Looking is free; the update itself is not, and says so.
pub fn bios() -> Remedy {
    Remedy::lasting(
        text!(
            "Anakart üreticisinin sayfasında daha yeni bir BIOS olup olmadığına bakın ve yalnızca sorun sürüyorsa yükleyin.",
            "See whether the maker of the mainboard offers a newer BIOS, and install it only if the trouble goes on."
        ),
        text!(
            "Anakartın yazılımı; BIOS ayarları sıfırlanabilir.",
            "The software of the mainboard; its settings may be reset."
        ),
        text!(
            "Her anakart eski sürüme dönmeye izin vermez. Elektrik kesilirse anakart açılmayabilir.",
            "Not every mainboard allows the older version again. A power cut meanwhile can leave it unable to start."
        ),
    )
}

pub fn overclock() -> Remedy {
    Remedy::undoable(
        text!(
            "Hız aşırtma ve bellek profili (EXPO/XMP) açıksa kapatıp gözleyin.",
            "Turn off overclocking and memory profiles (EXPO/XMP) and watch."
        ),
        text!("BIOS'taki hız ayarları.", "The speed settings in the BIOS."),
        text!(
            "Aynı ayarı BIOS'ta yeniden açın; önce eski değerleri not edin.",
            "Turn the same setting on again in the BIOS; note the former values first."
        ),
    )
}

pub fn memory_test() -> Remedy {
    Remedy::free(text!(
        "Bellek testi yapın (bilgisayar bu sürede kullanılamaz).",
        "Run a memory test (the computer cannot be used meanwhile)."
    ))
}

pub fn backup() -> Remedy {
    Remedy::free(text!("Önce yedek alın.", "Back up first."))
}

pub fn smart() -> Remedy {
    Remedy::free(text!(
        "Disk sayfasında SMART değerlerine bakın.",
        "Look at the SMART values on the disk's page."
    ))
}

/// Trying another cable, socket or device.
pub fn swap(step: Text) -> Remedy {
    Remedy::undoable(
        step,
        text!("Yalnızca bağlantı.", "The connection only."),
        text!("Eski yerine takın.", "Plug it in where it was."),
    )
}

#[cfg(test)]
#[path = "remedy_tests.rs"]
mod tests;
