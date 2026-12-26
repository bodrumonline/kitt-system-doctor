//! Words for the faults of devices and drivers. Diagnosis, system errors,
//! crash analysis and reports all take them from here.

use ksd_olcum::faults::{Certainty, Class, Fault, Hardware, Level, Match, Outcome, Pattern};

use crate::text::{Lang, Text, text};

pub struct About {
    pub title: Text,
    pub meaning: Text,
    /// What can cause it; none of them is proven by the record.
    pub causes: Vec<Text>,
    pub remedies: Vec<Text>,
}

fn update() -> Text {
    text!(
        "Çekirdek, sürücü ve firmware güncellemelerini yükleyin.",
        "Install updates of the kernel, driver and firmware."
    )
}

fn bios() -> Text {
    text!(
        "Anakart üreticisinin sayfasında daha yeni bir BIOS olup olmadığına bakın.",
        "See whether the maker of the mainboard offers a newer BIOS."
    )
}

fn overclock() -> Text {
    text!(
        "Hız aşırtma ve bellek profili (EXPO/XMP) açıksa kapatıp gözleyin.",
        "Turn off overclocking and memory profiles (EXPO/XMP) and watch."
    )
}

fn driver() -> Text {
    text!(
        "Sürücü ya da firmware hatası",
        "A bug of the driver or firmware"
    )
}

fn power() -> Text {
    text!("Güç yönetimi ayarı", "A power management setting")
}

fn hardware() -> Text {
    text!(
        "Donanımın kendisi, ısı ya da güç",
        "The hardware itself, heat or power"
    )
}

fn about_gpu(title: Text, meaning: Text) -> About {
    About {
        title,
        meaning,
        causes: vec![
            driver(),
            text!(
                "Programın kartta yaptığı iş",
                "The work a program does on the card"
            ),
            hardware(),
        ],
        remedies: vec![
            text!(
                "Aynı programla yineleniyor mu, bakın.",
                "See whether it repeats with the same program."
            ),
            update(),
        ],
    }
}

fn about_pcie(title: Text, meaning: Text) -> About {
    About {
        title,
        meaning,
        causes: vec![
            power(),
            text!(
                "BIOS ya da aygıt firmware'i",
                "BIOS or firmware of the device"
            ),
            text!(
                "Kartın takılışı, kablo ya da yuva",
                "Seating of the card, a cable or the slot"
            ),
            hardware(),
        ],
        remedies: vec![
            bios(),
            text!(
                "Aygıta bağlı bir şey varsa çıkarıp gözleyin.",
                "If something is connected to the device, unplug it and watch."
            ),
        ],
    }
}

pub fn about(class: Class) -> About {
    match class {
        Class::Panic => About {
            title: text!(
                "Çekirdek çöktü (kernel panic)",
                "The kernel crashed (kernel panic)"
            ),
            meaning: text!(
                "Çekirdek devam edemeyeceğini kendisi yazdı ve sistemi durdurdu.",
                "The kernel itself recorded that it could not go on and stopped the system."
            ),
            causes: vec![
                driver(),
                text!("Bellek hatası", "A memory error"),
                hardware(),
            ],
            remedies: vec![update(), text!("Bellek testi yapın.", "Run a memory test.")],
        },
        Class::Oops => About {
            title: text!("Çekirdekte iç hata", "Internal error of the kernel"),
            meaning: text!(
                "Çekirdeğin bir bölümü hatalı bir işlem yaptı. Sistem çalışmayı sürdürebilir, ama güvenilir değildir.",
                "A part of the kernel did something invalid. The system may keep running, but is not reliable."
            ),
            causes: vec![driver(), text!("Bellek hatası", "A memory error")],
            remedies: vec![
                text!("Bilgisayarı yeniden başlatın.", "Restart the computer."),
                update(),
            ],
        },
        Class::UncleanEnd => About {
            title: text!(
                "Sistem düzgün kapanmadan yeniden başladı",
                "The system restarted without shutting down"
            ),
            meaning: text!(
                "Günlük, kapanış başlamadan kesiliyor.",
                "The log ends before a shutdown began."
            ),
            causes: vec![text!(
                "Elektrik kesintisi, güç tuşu, donma ya da ani çökme; günlükte hepsi aynı görünür",
                "A power cut, the power button, a freeze or a sudden crash; all look the same in the log"
            )],
            remedies: vec![text!(
                "O anda ne yaptığınızı ve ekranda ne olduğunu not edin; tekrarında karşılaştırın.",
                "Note what you were doing and what the screen showed, and compare if it happens again."
            )],
        },
        Class::Lockup => About {
            title: text!(
                "Çekirdekte ilerlemeyen iş",
                "Work in the kernel made no progress"
            ),
            meaning: text!(
                "Bir iş ya da işlemci çekirdeği uzun süre ilerlemedi. Sistem o sırada kısmen donmuş olabilir.",
                "A task or processor core made no progress for long. The system may have been partly frozen."
            ),
            causes: vec![
                text!(
                    "Yanıt vermeyen bir aygıtı bekleyen iş",
                    "Work waiting for a device that does not answer"
                ),
                driver(),
                text!("Bellek darlığı", "Shortage of memory"),
            ],
            remedies: vec![
                text!(
                    "Aynı andaki disk ve PCIe olaylarına bakın.",
                    "Look for disk and PCIe events at the same time."
                ),
                update(),
            ],
        },
        Class::Machine => About {
            title: text!(
                "İşlemcinin donanım hatası bildirimi",
                "Hardware error reported by the processor"
            ),
            meaning: text!(
                "İşlemci kendi hata bildirimini gönderdi. Düzeltilenler yalnız yavaşlatır, düzeltilemeyenler sistemi durdurur.",
                "The processor sent an error report of its own. Corrected ones only cost time, uncorrected ones stop the system."
            ),
            causes: vec![
                text!(
                    "Hız aşırtma ya da bellek profili (EXPO/XMP)",
                    "Overclocking or a memory profile (EXPO/XMP)"
                ),
                hardware(),
            ],
            remedies: vec![
                overclock(),
                text!("Bellek testi yapın.", "Run a memory test."),
            ],
        },
        Class::MemoryError => About {
            title: text!("Bellek hatası bildirimi", "Memory error reported"),
            meaning: text!(
                "Bellek denetleyicisi hatalı bir okuma bildirdi (EDAC).",
                "The memory controller reported a faulty read (EDAC)."
            ),
            causes: vec![
                text!(
                    "Bellek modülü ya da takılışı",
                    "A memory module or its seating"
                ),
                text!("Bellek hızı ve gerilimi", "Speed and voltage of the memory"),
            ],
            remedies: vec![
                text!("Bellek testi yapın.", "Run a memory test."),
                overclock(),
            ],
        },
        Class::PcieResume => About {
            title: text!(
                "PCIe aygıtı uykudan dönmedi",
                "A PCIe device did not come back from sleep"
            ),
            meaning: text!(
                "Çekirdek aygıtı uyandırdı ve yanıt bekledi. Beklerken ona bağlı işler ve bazen bütün sistem durabilir.",
                "The kernel woke the device and waited for an answer. Meanwhile work that depends on it, and sometimes the whole system, can stand still."
            ),
            ..about_pcie(Text::default(), Text::default())
        },
        Class::PcieLink => about_pcie(
            text!(
                "PCIe bağlantısı kurulamadı",
                "A PCIe link could not be set up"
            ),
            text!(
                "Aygıtla bağlantı kurulamadı ya da beklenen hızda çalışmadı.",
                "The link to the device failed or did not run as expected."
            ),
        ),
        Class::PcieError => about_pcie(
            text!("PCIe aktarım hatası (AER)", "PCIe transfer error (AER)"),
            text!(
                "Bir PCIe bağlantısı hata bildirdi. Düzeltilenlerde veri kaybı olmaz; düzeltilemeyenler aygıtı durdurabilir.",
                "A PCIe link reported an error. Corrected ones lose no data; uncorrected ones can stop the device."
            ),
        ),
        Class::GpuReset => about_gpu(
            text!(
                "Ekran kartı yeniden başlatıldı",
                "The graphics card was reset"
            ),
            text!(
                "Sürücü yanıt vermeyen kartı yeniden başlattı. Ekran donar ya da kararır, kartı kullanan programlar kapanabilir.",
                "The driver reset a card that did not answer. The screen freezes or goes dark, programs that use the card may close."
            ),
        ),
        Class::GpuRing => about_gpu(
            text!(
                "Ekran kartı yanıt vermedi",
                "The graphics card did not answer"
            ),
            text!(
                "Karta verilen bir iş zamanında bitmedi (ring timeout).",
                "Work given to the card did not finish in time (ring timeout)."
            ),
        ),
        Class::GpuFence => About {
            causes: vec![
                text!(
                    "Kesmenin (interrupt) kaybolması ya da geç gelmesi",
                    "An interrupt that got lost or came late"
                ),
                text!(
                    "Aynı anda takılan başka bir aygıt ya da çekirdek işi",
                    "Another device or job of the kernel that hung at the time"
                ),
                driver(),
                power(),
            ],
            remedies: vec![
                text!(
                    "Aynı andaki PCIe olaylarına bakın.",
                    "Look for PCIe events at the same time."
                ),
                update(),
                bios(),
            ],
            ..about_gpu(
                text!(
                    "Ekran kartının bitti bildirimi gelmedi (fence)",
                    "The graphics chip's completion signal did not arrive (fence)"
                ),
                text!(
                    "Kart işini bitirdi, ama bildirimi gelmedi; sürücü bunu yedek zamanlayıcıyla fark etti. Tek başına çökme değildir, yinelenmesi iletişimin bozulduğunu gösterir.",
                    "The chip had done its work, but its signal did not arrive; the driver noticed through a fallback timer. Not a crash by itself; repeated, it shows disturbed communication."
                ),
            )
        },
        Class::GpuPageFault => about_gpu(
            text!(
                "Ekran kartında geçersiz bellek erişimi",
                "Invalid memory access on the graphics card"
            ),
            text!(
                "Kartta çalışan bir iş kendisine ait olmayan bir adrese erişti.",
                "Work on the card touched an address that was not its own."
            ),
        ),
        Class::GpuFirmware => about_gpu(
            text!(
                "Ekran kartı firmware'i yanıt vermedi ya da yüklenemedi",
                "Firmware of the graphics card did not answer or load"
            ),
            text!(
                "Kartın kendi denetleyicisi beklenen yanıtı vermedi.",
                "The card's own controller did not answer as expected."
            ),
        ),
        Class::GpuDriver => about_gpu(
            text!(
                "Ekran kartı sürücüsü hata bildirdi",
                "The graphics driver reported an error"
            ),
            text!(
                "Sürücü kartta bir hata kaydetti; kodu varsa aşağıdadır.",
                "The driver recorded an error of the card; its code is below if there is one."
            ),
        ),
        Class::Display => About {
            title: text!(
                "Görüntü denetleyicisi zamanında yanıt vermedi",
                "The display controller did not answer in time"
            ),
            meaning: text!(
                "Ekrana görüntü veren bölüm bir adımı zamanında bitirmedi. Açılışta bir kez olması sık görülür ve genellikle etkisizdir.",
                "The part that feeds the screen did not finish a step in time. Once during start is common and usually without effect."
            ),
            causes: vec![driver(), text!("Ekran ya da kablo", "The screen or cable")],
            remedies: vec![update()],
        },
        Class::DisplayLink => About {
            title: text!(
                "Ekran bağlantısı uyarısı",
                "Warning about a screen connection"
            ),
            meaning: text!(
                "HDMI ya da DisplayPort üzerinden ekranla yapılan bir görüşme başarısız oldu.",
                "An exchange with the screen over HDMI or DisplayPort failed."
            ),
            causes: vec![
                text!("Kablo, çevirici ya da ekran", "Cable, adapter or screen"),
                driver(),
            ],
            remedies: vec![text!(
                "Görüntüde sorun yoksa bir şey yapmanız gerekmez; varsa başka kablo ve çıkış deneyin.",
                "Nothing needs doing while the picture is fine; otherwise try another cable and port."
            )],
        },
        Class::Usb4 => about_pcie(
            text!(
                "USB4/Thunderbolt denetleyicisi hatası",
                "USB4/Thunderbolt controller error"
            ),
            text!(
                "USB4 denetleyicisi bir isteği yerine getirmedi.",
                "The USB4 controller did not carry out a request."
            ),
        ),
        Class::Nvme => About {
            title: text!("NVMe diski yanıt vermedi", "An NVMe disk did not answer"),
            meaning: text!(
                "Diskin denetleyicisi bir işi zamanında bitirmedi ya da yeniden başlatıldı. O sırada programlar donabilir.",
                "The disk's controller did not finish work in time or was reset. Programs may freeze meanwhile."
            ),
            causes: vec![
                power(),
                text!("Disk firmware'i", "Firmware of the disk"),
                hardware(),
            ],
            remedies: vec![
                text!("Önce yedek alın.", "Back up first."),
                text!(
                    "Disk sayfasında SMART değerlerine bakın.",
                    "Look at the SMART values on the disk's page."
                ),
            ],
        },
        Class::RuntimePm => About {
            title: text!(
                "Aygıt güç durumunu değiştiremedi",
                "A device could not change its power state"
            ),
            meaning: text!(
                "Uyuma ya da uyanma adımı hata verdi.",
                "A step of going to sleep or waking failed."
            ),
            causes: vec![driver(), power(), text!("BIOS", "BIOS")],
            remedies: vec![update(), bios()],
        },
        Class::Acpi => About {
            title: text!(
                "BIOS tablosu uyarısı (ACPI)",
                "Warning about a BIOS table (ACPI)"
            ),
            meaning: text!(
                "BIOS'un verdiği bir tanım eksik ya da hatalı. Çoğu bilgisayarda bulunur ve genellikle etkisizdir.",
                "A description given by the BIOS is missing or wrong. Many computers have these, usually without effect."
            ),
            causes: vec![text!("BIOS", "BIOS")],
            remedies: vec![bios()],
        },
        Class::Worker => About {
            title: text!(
                "Çekirdek işi işlemciyi uzun tuttu",
                "A job of the kernel kept the processor for long"
            ),
            meaning: text!(
                "Bir çekirdek işi beklenenden uzun sürdü. Tek başına arıza değildir; takılan bir aygıtın yanında sık görülür.",
                "A job inside the kernel took longer than expected. Not a fault by itself; common next to a device that hangs."
            ),
            causes: vec![
                text!("Yavaş yanıt veren aygıt", "A device that answers slowly"),
                driver(),
            ],
            remedies: vec![text!(
                "Aynı andaki PCIe ve ekran kartı olaylarına bakın.",
                "Look for PCIe and graphics events at the same time."
            )],
        },
        Class::Journal => About {
            title: text!(
                "Günlük dosyası düzgün kapanmamış",
                "The log file was not closed"
            ),
            meaning: text!(
                "Kapanış başlamıştı, ama günlük dosyası tamamlanamadı. Son kayıtlar eksik olabilir.",
                "The shutdown had begun, but the log file was not completed. Its last records may be missing."
            ),
            causes: vec![text!(
                "Kapanışın sonunda kesilen güç",
                "Power that went away at the end of the shutdown"
            )],
            remedies: vec![text!(
                "Bir kez olduysa bir şey yapmanız gerekmez.",
                "Nothing needs doing if it happened once."
            )],
        },
    }
}

pub fn level(v: Level) -> Text {
    match v {
        Level::Note => text!("Bilgi", "Note"),
        Level::Warning => text!("Uyarı", "Warning"),
        Level::Serious => text!("Ciddi", "Serious"),
        Level::Critical => text!("Kritik", "Critical"),
    }
}

pub fn pattern(v: Pattern) -> Text {
    match v {
        Pattern::Once => text!("Tekil olay", "Single event"),
        Pattern::Repeated => text!("Tekrarlayan hata", "Repeated error"),
        Pattern::FailedRecovery => text!("Başarısız kurtarma", "Failed recovery"),
        Pattern::Crash => text!("Doğrulanmış çöküş", "Confirmed crash"),
    }
}

pub fn outcome(v: Outcome) -> Text {
    match v {
        Outcome::Unknown => text!(
            "Günlükte sonucu yazmıyor",
            "The log does not say how it ended"
        ),
        Outcome::Waiting => text!(
            "Son kayıtta çekirdek hâlâ bekliyordu",
            "The kernel was still waiting at its last record"
        ),
        Outcome::Recovered => text!("Kurtarıldı", "Recovered"),
        Outcome::Failed => text!("Kurtarma başarısız", "Recovery failed"),
    }
}

pub fn certainty(v: Certainty) -> Text {
    match v {
        Certainty::Stated => text!(
            "Kesin: olayı çekirdek kendisi yazdı",
            "Certain: the kernel recorded the event itself"
        ),
        Certainty::Unnamed => text!(
            "Olay kesin; hangi aygıt olduğu yazmıyor",
            "The event is certain; no device is named"
        ),
        Certainty::Concluded => text!(
            "Çıkarım: eksik kapanış kaydından",
            "Concluded from the missing shutdown record"
        ),
    }
}

pub fn matched(v: Match) -> Text {
    match v {
        Match::Exact => text!(
            "aygıt o açılışın kendi listesinden",
            "device taken from the list of that very start"
        ),
        Match::Presumed => text!(
            "aygıt bugünkü listeden; o açılışta başka olabilir",
            "device taken from today's list; it may have been another one then"
        ),
        Match::Unknown => text!(
            "bu adresteki aygıt belirlenemedi",
            "the device at this address could not be determined"
        ),
    }
}

/// "AMD/ATI Granite Ridge · 0000:73:00.0 · 1002:13c0 (…)"
pub fn device(h: &Hardware) -> Text {
    let how = matched(h.matched);
    let id = (h.id).map_or(String::new(), |i| {
        format!(" · {:04x}:{:04x}", i.vendor, i.device)
    });
    let name = match h.name.as_str() {
        "" => String::new(),
        n => format!("{n} · "),
    };
    let bdf = &h.bdf;
    text!(l => format!("{name}{bdf}{id} ({})", how.get(l)), format!("{name}{bdf}{id} ({})", how.get(l)))
}

/// One line for a list: what, where and how it went on.
pub fn line(f: &Fault) -> Text {
    let title = about(f.class).title;
    let subject = match f.subject() {
        s if s.is_empty() => s,
        s => format!(": {s}"),
    };
    let (pattern, times) = (pattern(f.pattern), f.times);
    let ended = match f.outcome {
        Outcome::Unknown => Text::default(),
        o => {
            let o = outcome(o);
            text!(l => format!(" · {}", o.get(l)), format!(" · {}", o.get(l)))
        }
    };
    // The pattern "failed recovery" already says it.
    let ended = if f.pattern == Pattern::FailedRecovery {
        Text::default()
    } else {
        ended
    };
    let tail = |l: Lang| format!("{}{}", pattern.get(l), ended.get(l));
    text!(l =>
        format!("{}{subject} · {} · {times} kez", title.get(l), tail(l)),
        format!("{}{subject} · {} · {times}×", title.get(l), tail(l)))
}

#[cfg(test)]
#[path = "faults_tests.rs"]
mod tests;
