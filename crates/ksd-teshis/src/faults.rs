//! Words for the faults of devices and drivers. Diagnosis, system errors,
//! crash analysis and reports all take them from here.

use ksd_olcum::crashes::Gap;
use ksd_olcum::faults::gpu::{self, Means, Resets};
use ksd_olcum::faults::{
    Boot, Bus, Certainty, Class, Fault, Hardware, Harm, Level, Match, Outcome, Pattern,
};
use ksd_olcum::schedule::local_time;

use crate::remedy::{self, Remedy, bios, memory_test, overclock, update};
use crate::text::{Lang, Text, text};

pub struct About {
    pub title: Text,
    pub meaning: Text,
    /// What can cause it; none of them is proven by the record.
    pub causes: Vec<Text>,
    /// The safest first.
    pub remedies: Vec<Remedy>,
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
            Remedy::free(text!(
                "Aynı programla yineleniyor mu, bakın.",
                "See whether it repeats with the same program."
            )),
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
            remedy::swap(text!(
                "Aygıta bağlı bir şey varsa çıkarıp gözleyin.",
                "If something is connected to the device, unplug it and watch."
            )),
        ],
    }
}

pub fn about(class: Class) -> About {
    let about = words(class);
    About {
        remedies: remedy::ordered(about.remedies),
        ..about
    }
}

fn words(class: Class) -> About {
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
            remedies: vec![update(), memory_test()],
        },
        Class::Oops => About {
            title: text!("Çekirdekte iç hata", "Internal error of the kernel"),
            meaning: text!(
                "Çekirdeğin bir bölümü hatalı bir işlem yaptı. Sistem çalışmayı sürdürebilir, ama güvenilir değildir.",
                "A part of the kernel did something invalid. The system may keep running, but is not reliable."
            ),
            causes: vec![driver(), text!("Bellek hatası", "A memory error")],
            remedies: vec![
                Remedy::free(text!(
                    "Bilgisayarı yeniden başlatın.",
                    "Restart the computer."
                )),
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
            remedies: vec![Remedy::free(text!(
                "O anda ne yaptığınızı ve ekranda ne olduğunu not edin; tekrarında karşılaştırın.",
                "Note what you were doing and what the screen showed, and compare if it happens again."
            ))],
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
                Remedy::free(text!(
                    "Aynı andaki disk ve PCIe olaylarına bakın.",
                    "Look for disk and PCIe events at the same time."
                )),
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
            remedies: vec![overclock(), memory_test()],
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
            remedies: vec![memory_test(), overclock()],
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
                Remedy::free(text!(
                    "Aynı andaki PCIe olaylarına bakın.",
                    "Look for PCIe events at the same time."
                )),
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
            remedies: vec![Remedy::free(text!(
                "Görüntüde sorun yoksa bir şey yapmanız gerekmez; varsa başka kablo ve çıkış deneyin.",
                "Nothing needs doing while the picture is fine; otherwise try another cable and port."
            ))],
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
            remedies: vec![remedy::backup(), remedy::smart()],
        },
        Class::NvmeIdentity => About {
            title: text!(
                "NVMe diski kendini eksik tanıttı",
                "An NVMe disk describes itself incompletely"
            ),
            meaning: text!(
                "Disk, kimlik bilgilerinden birini boş ya da standarda uymayan biçimde verdi. Çekirdek bunun yerine başka bir bilgi kullanır.",
                "The disk left one of its identity fields empty or filled it in a way the standard does not allow. The kernel uses another one instead."
            ),
            causes: vec![text!("Disk firmware'i", "Firmware of the disk")],
            remedies: vec![remedy::smart()],
        },
        Class::UsbSetup => About {
            title: text!(
                "USB aygıtıyla iletişim kurulamadı",
                "No communication with a USB device"
            ),
            meaning: text!(
                "Bir aygıt takıldı, ama bilgisayarın ilk sorularına düzgün yanıt vermedi.",
                "A device was plugged in but did not answer the computer's first questions properly."
            ),
            causes: vec![
                text!(
                    "Kablo, çoklayıcı ya da yetersiz güç",
                    "Cable, hub or too little power"
                ),
                text!(
                    "Aygıtın kendisi ya da yuva",
                    "The device itself or the socket"
                ),
            ],
            remedies: vec![
                remedy::swap(text!(
                    "Aygıtı başka kabloyla ve doğrudan bilgisayara takarak deneyin.",
                    "Try another cable and a socket directly on the computer."
                )),
                remedy::swap(text!(
                    "Aynı yuvada başka bir aygıt deneyin.",
                    "Try another device at the same socket."
                )),
            ],
        },
        Class::Hid => About {
            title: text!(
                "Giriş aygıtı işlevlerini hatalı tanıttı (HID)",
                "An input device describes its functions wrongly (HID)"
            ),
            meaning: text!(
                "Klavye, fare ya da benzeri bir aygıt, hangi tuş ve işlevleri olduğunu anlatan tanımı hatalı gönderdi. Çekirdek o bölümü kullanmayabilir.",
                "A keyboard, mouse or similar device sent a faulty description of its keys and functions. The kernel may leave that part unused."
            ),
            causes: vec![
                text!("Aygıtın kendi yazılımı", "The software inside the device"),
                text!(
                    "Kablo ya da çoklayıcıdaki aktarım hatası",
                    "A transfer error of the cable or hub"
                ),
            ],
            remedies: vec![
                Remedy::free(text!(
                    "Aygıtın bütün tuşlarını deneyin; hepsi çalışıyorsa bir şey yapmanız gerekmez.",
                    "Try every key of the device; if all work, nothing needs doing."
                )),
                remedy::swap(text!(
                    "Çalışmayan tuş varsa aygıtı doğrudan bilgisayardaki başka bir yuvaya takıp deneyin.",
                    "If a key does not work, try the device at another socket directly on the computer."
                )),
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
            remedies: vec![Remedy::free(text!(
                "Aynı andaki PCIe ve ekran kartı olaylarına bakın.",
                "Look for PCIe and graphics events at the same time."
            ))],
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
            remedies: vec![Remedy::free(text!(
                "Bir kez olduysa bir şey yapmanız gerekmez.",
                "Nothing needs doing if it happened once."
            ))],
        },
    }
}

/// The same for faults of this class that were found. Not every driver has a
/// kind of its own for a card that did not answer.
pub fn about_found<'a>(class: Class, mut all: impl Iterator<Item = &'a Fault>) -> About {
    if class != Class::GpuDriver || !all.any(hung) {
        return about(class);
    }
    About {
        meaning: text!(
            "Karta verilen bir iş zamanında bitmedi ya da karta erişilemez oldu.",
            "Work given to the card did not finish in time, or the card could no longer be reached."
        ),
        ..about(Class::GpuRing)
    }
}

/// A graphics card that did not answer, whoever made it.
pub fn hung(f: &Fault) -> bool {
    f.gpu.as_ref().is_some_and(|g| g.events > 0)
}

/// How often. A card that hung can have run out of time more than once within
/// one event, so the two are told apart.
pub fn counted(all: &[&Fault]) -> Text {
    let gpu = || all.iter().filter_map(|f| f.gpu.as_ref());
    let events = events(all);
    let timeouts: usize = gpu().map(|g| g.timeouts).sum();
    if events == 0 {
        let n: usize = all.iter().map(|f| f.times).sum();
        return number(n, "kez", "time");
    }
    if timeouts == 0 {
        return text!(l => format!("{events} olay"), format!("{events} {}", plural(events, "event")));
    }
    text!(l =>
        format!("{events} olay, {timeouts} zaman aşımı"),
        format!("{events} {}, {timeouts} {}", plural(events, "event"), plural(timeouts, "timeout")))
}

/// Hangs of a card, each with all that followed from it.
pub fn events(all: &[&Fault]) -> usize {
    let gpu = all.iter().filter_map(|f| f.gpu.as_ref());
    gpu.map(|g| g.events).sum()
}

/// A number with its word; English needs another form for more than one.
pub fn number(n: usize, tr: &str, en: &str) -> Text {
    text!(l => format!("{n} {tr}"), format!("{n} {}", plural(n, en)))
}

fn plural(n: usize, word: &str) -> String {
    format!("{word}{}", if n == 1 { "" } else { "s" })
}

/// Resets that were tried in all of `faults`, by what was reset; `None` when
/// there were none.
pub fn resets(faults: &[&Fault]) -> Option<Text> {
    let sum = |of: fn(&gpu::Course) -> Resets| {
        let all = faults.iter().filter_map(|f| f.gpu.as_ref()).map(of);
        all.fold(Resets::default(), |a, b| Resets {
            worked: a.worked + b.worked,
            failed: a.failed + b.failed,
            open: a.open + b.open,
        })
    };
    let one = |r: Resets, tr: &str, en: &str| {
        let some = [
            (r.worked, "başarılı", "worked"),
            (r.failed, "başarısız", "failed"),
            (r.open, "sonucu yazmıyor", "without a recorded result"),
        ];
        let list = |l: Lang| {
            let shown = some.iter().filter(|(n, ..)| *n > 0);
            let all =
                shown.map(|(n, tr, en)| format!("{n} {}", if l == Lang::Tr { tr } else { en }));
            all.collect::<Vec<_>>().join(", ")
        };
        (r.all() > 0)
            .then(|| text!(l => format!("{tr}: {}", list(l)), format!("{en}: {}", list(l))))
    };
    let all = [
        one(sum(|g| g.engine), "Motor reseti", "Engine resets"),
        one(sum(|g| g.full), "Tam reset", "Full resets"),
    ];
    let all: Vec<Text> = all.into_iter().flatten().collect();
    let join = |l: Lang| all.iter().map(|t| t.get(l)).collect::<Vec<_>>().join(" · ");
    (!all.is_empty()).then(|| text!(l => join(l), join(l)))
}

/// How the newest of several events ended, said to be that of the newest.
pub fn last_ended(all: &[&Fault]) -> Option<Text> {
    let how = ended(all.last()?);
    if events(all) < 2 {
        return Some(how);
    }
    Some(text!(l => format!("Son olay: {}", how.get(l)), format!("The last event: {}", how.get(l))))
}

/// Whether the log tells of an attempt to recover the device. Only then may a
/// heading speak of one.
pub fn recovering(f: &Fault) -> bool {
    hung(f) || matches!(f.outcome, Outcome::Recovered | Outcome::Failed)
}

/// How it ended, and by what means where the log tells.
pub fn ended(f: &Fault) -> Text {
    let Some(g) = &f.gpu else {
        return outcome(f.outcome);
    };
    match (f.outcome, g.means) {
        (Outcome::Recovered, Some(Means::Full)) if g.engine_first => text!(
            "Motor reseti başarısız oldu, tam reset kartı kurtardı",
            "The engine reset failed, the full reset recovered the card"
        ),
        (Outcome::Recovered, Some(Means::Full)) => text!(
            "Tam reset kartı kurtardı",
            "The full reset recovered the card"
        ),
        (Outcome::Recovered, Some(Means::Engine)) => text!(
            "Motor reseti kartı kurtardı",
            "The engine reset recovered the card"
        ),
        (Outcome::Recovered, Some(Means::Itself)) => text!(
            "İş gecikerek bitti, reset gerekmedi",
            "The work finished late, no reset was needed"
        ),
        (Outcome::Failed, Some(Means::Full)) => {
            text!("Tam reset başarısız oldu", "The full reset failed")
        }
        (Outcome::Failed, Some(Means::Engine)) => text!(
            "Motor reseti başarısız oldu; tam reset kaydı yok",
            "The engine reset failed; no full reset is recorded"
        ),
        (Outcome::Failed, Some(Means::Stated)) => text!(
            "Sürücü, kartın yeniden başlatılmadan düzelmeyeceğini bildirdi",
            "The driver reported that the card will not come back without a restart"
        ),
        (o, _) => outcome(o),
    }
}

/// What is missing among the crashes of programs.
pub fn gap(g: Gap) -> Text {
    match g {
        Gap::NoCollector => text!(
            "Program çökmelerini kaydeden bir hizmet şu anda etkin değil; çökmeler görünmeyebilir.",
            "No service that records crashes of programs is active now; crashes may be missing."
        ),
        Gap::LogClosed => text!(
            "Apport günlüğü okunamadı; program çökmeleri eksik olabilir.",
            "Apport's log could not be read; crashes of programs may be missing."
        ),
        Gap::LogBegins(at) => {
            let day = local_time(at).map_or(String::new(), |(y, mo, d, h, m, _)| {
                format!("{d:02}.{mo:02}.{y} {h:02}:{m:02}")
            });
            text!(l =>
                format!("Apport günlüğü {day} tarihinde başlıyor; daha önceki çökmeler eksik olabilir."),
                format!("Apport's log begins on {day}; earlier crashes may be missing."))
        }
        Gap::ReportsClosed(n) => text!(l =>
            format!("{n} Apport raporu okunamadı: başka bir kullanıcıya ait ya da okumak onu görülmüş sayardı."),
            format!("{n} of Apport's reports could not be read: they belong to another user, or reading would mark them as seen.")),
        Gap::FolderClosed => text!(
            "/var/crash klasörü açılamadı; içindeki çökme raporları sayılamadı, program çökmeleri eksik olabilir.",
            "The folder /var/crash could not be opened; crash reports in it were not counted, and crashes of programs may be missing."
        ),
        Gap::Unnamed(n) => text!(l =>
            format!("{n} çökmenin programı kayıtlı değil, örneğin kapsayıcı içinde olduğu için."),
            format!("The program of {n} crashes is not recorded, for example because it ran in a container.")),
    }
}

/// Programs whose work hung. Who was affected is no answer to who caused it.
pub fn affected<'a>(all: impl Iterator<Item = &'a Fault>) -> Option<Text> {
    let mut names: Vec<&str> = Vec::new();
    for g in all.filter(|f| hung(f)).filter_map(|f| f.gpu.as_ref()) {
        for n in g.names() {
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    let list = names.join(", ");
    (!names.is_empty()).then(|| {
        text!(l =>
            format!("{list} (sürücünün o anda çalışan iş olarak yazdığı; neden olduğunu göstermez)"),
            format!("{list} (named by the driver as running at that time; this does not show the cause)"))
    })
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
        Outcome::Undone => text!(
            "Sürücünün ya da çekirdeğin bir adımı başarısız oldu",
            "A step of the driver or the kernel failed"
        ),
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

/// "NAME · 0000:a3:00.0 · 1234:abcd · … (…)"
pub fn device(h: &Hardware) -> Text {
    let how = matched(h.matched);
    let id = h.id.map(|i| format!("{:04x}:{:04x}", i.vendor, i.device));
    let all = |l: Lang| {
        let address = match (h.bus, h.address.as_str()) {
            (_, "") => String::new(),
            (Bus::Usb, port) if l == Lang::Tr => format!("USB yuvası {port}"),
            (Bus::Usb, port) => format!("USB port {port}"),
            (_, bdf) => bdf.to_string(),
        };
        let board = h.board.map(|(v, d)| match l {
            Lang::Tr => format!("kart {v:04x}:{d:04x}"),
            Lang::En => format!("board {v:04x}:{d:04x}"),
        });
        let known = [
            h.name.clone(),
            address,
            id.clone().unwrap_or_default(),
            board.unwrap_or_default(),
        ];
        let known: Vec<String> = known.into_iter().filter(|s| !s.is_empty()).collect();
        format!("{} ({})", known.join(" · "), how.get(l))
    };
    text!(l => all(l), all(l))
}

/// What was looked at to tell a harmless warning from a fault, and what came
/// out. Never more than the records of those starts show.
pub fn harm(all: &[&Fault]) -> Vec<Text> {
    let weighed: Vec<Harm> = all.iter().filter_map(|f| f.harm).collect();
    if weighed.is_empty() {
        return vec![];
    }
    let every = |ok: fn(&Harm) -> bool| weighed.iter().all(ok);
    let mut out = vec![if harmless(all) {
        text!(
            "Zararsız: bakılan ölçütlerin hiçbiri bir etki göstermiyor.",
            "Harmless: none of the signs that were looked at shows an effect."
        )
    } else {
        text!(
            "Zararsız olduğu söylenemez: ölçütlerin en az biri karşılanmıyor ya da bilinmiyor.",
            "Cannot be called harmless: at least one of the signs is not met or not known."
        )
    }];
    out.push(if every(|h| h.worked) {
        text!(
            "Aygıt aynı açılışta kuruldu; bunu kendi kaydı gösteriyor.",
            "The device was set up in the same start; its own record shows it."
        )
    } else {
        text!(
            "Aygıtın aynı açılışta çalışmaya başladığını gösteren kayıt yok ya da her seferinde yok.",
            "No record shows that the device took up its work in the same start, or not every time."
        )
    });
    if weighed.iter().any(|h| h.partly) {
        out.push(text!(
            "Aygıtın bir bölümü sürücüsüz kaldı; ek tuş ya da işlevleri çalışmıyor olabilir.",
            "One part of the device was left without a driver; extra keys or functions may not work."
        ));
    }
    if !all.iter().all(|f| f.class == Class::UsbSetup) {
        out.push(if every(|h| h.at_setup) {
            text!(
                "Yalnızca aygıt kurulurken yazıldı.",
                "It was written only while the device was being set up."
            )
        } else {
            text!(
                "Aygıt kurulduktan sonra da yazıldı.",
                "It was written after the device had been set up as well."
            )
        });
    }
    out.push(if weighed.iter().any(|h| h.trouble) {
        text!(
            "Hemen ardından aynı aygıtta başka bir hata kaydı var; neden olduğu kanıtlanmadı.",
            "Another error of the same device was recorded right after it; that it was the cause is not proven."
        )
    } else {
        text!(
            "Ardından aynı aygıtta sıfırlama, zaman aşımı ya da kopma kaydı yok.",
            "No reset, timeout or loss of the same device was recorded after it."
        )
    });
    match weighed.iter().filter_map(|h| h.counter).max() {
        Some(0) => out.push(text!(
            "Çekirdeğin bu aygıt için tuttuğu PCIe hata sayacı bu açılışta sıfır.",
            "The kernel's counter of PCIe errors of this device is zero in this start."
        )),
        Some(n) => out.push(text!(l =>
            format!("Çekirdek bu açılışta aygıtın bağlantısında düzeltilemeyen {n} PCIe hatası saydı."),
            format!("The kernel counted {n} uncorrected PCIe errors on the link of the device in this start."))),
        None => {}
    }
    out
}

/// Every one of them was weighed and nothing speaks against any.
pub fn harmless(all: &[&Fault]) -> bool {
    !all.is_empty() && all.iter().all(|f| f.harm.is_some_and(|h| h.none()))
}

/// One line for a list: what, where and how it went on.
pub fn line(f: &Fault) -> Text {
    let title = about_found(f.class, std::iter::once(f)).title;
    let subject = match f.subject() {
        s if s.is_empty() => s,
        s => format!(": {s}"),
    };
    let (pattern, times) = (pattern(f.pattern), counted(&[f]));
    let how = match f.outcome {
        Outcome::Unknown => Text::default(),
        _ => {
            let o = ended(f);
            text!(l => format!(" · {}", o.get(l)), format!(" · {}", o.get(l)))
        }
    };
    // The pattern "failed recovery" already says it.
    let how = if f.pattern == Pattern::FailedRecovery && f.gpu.is_none() {
        Text::default()
    } else {
        how
    };
    let tail = |l: Lang| format!("{}{}", pattern.get(l), how.get(l));
    text!(l =>
        format!("{}{subject} · {} · {}", title.get(l), tail(l), times.get(l)),
        format!("{}{subject} · {} · {}", title.get(l), tail(l), times.get(l)))
}

#[cfg(test)]
#[path = "faults_tests.rs"]
mod tests;

/// The newest event of a device ended with a failed recovery, and the start it
/// happened in still runs. Once is enough. Whether the device works now was
/// not measured, so nothing may call this ongoing.
pub fn unrecovered<'a>(events: impl Iterator<Item = &'a Fault>, boots: &[Boot]) -> bool {
    let newest = events.max_by(|a, b| a.last.total_cmp(&b.last));
    newest.is_some_and(|f| {
        f.outcome == Outcome::Failed
            && !f.healed
            && f.peak >= Level::Serious
            && f.pattern != Pattern::Crash
            && boots.last().is_some_and(|b| b.id == f.boot)
    })
}
