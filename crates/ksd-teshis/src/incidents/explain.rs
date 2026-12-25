//! What an incident means, what may be behind it and what to try. Nothing
//! here names a broken part: the log does not show one.

use ksd_olcum::journal::Kind;
use ksd_olcum::records::{Note, Record};

use super::sort::{Area, Topic, programs};
use super::{Context, Group, SHUTDOWN};
use crate::finding::Place;
use crate::text::{Text, text};

pub(super) struct Explained {
    pub problem: Text,
    pub subject: String,
    pub origin: Option<Text>,
    pub meaning: Text,
    pub weight: u8,
    pub minor: bool,
    pub causes: Vec<Text>,
    pub remedies: Vec<Text>,
    /// The last error it wrote itself.
    pub said: Option<Text>,
    pub open: Vec<Text>,
    pub places: Vec<Place>,
}

fn base(weight: u8, problem: Text, meaning: Text) -> Explained {
    Explained {
        problem,
        subject: String::new(),
        origin: None,
        meaning,
        weight,
        minor: false,
        causes: vec![],
        remedies: vec![],
        said: None,
        open: vec![],
        places: vec![],
    }
}

fn which_part() -> Text {
    text!(
        "Kayıt olayı kanıtlar, bozuk parçayı göstermez. Donanım, kablo, güç, sürücü ve ayar aynı kaydı üretebilir.",
        "The record proves the event, not a broken part. Hardware, a cable, power, a driver or a setting can write the same."
    )
}

pub(super) fn explain(g: &Group, c: &Context) -> Explained {
    let mut e = match &g.topic {
        Topic::Kernel(kind) => kernel(kind, g, c),
        Topic::MemoryLimit => Explained {
            origin: victim(g, c),
            ..memory_limit(&g.subject)
        },
        Topic::Corrected => corrected(),
        Topic::UncleanEnd => unclean(),
        Topic::Unit => unit(g, c),
        Topic::Dependent => dependent(g),
        Topic::Temporary => temporary(g, c),
        Topic::Crash => crash(g),
        Topic::Notice(area) => notice(*area, &g.subject),
        Topic::Program => program(g),
    };
    if e.subject.is_empty() {
        e.subject = g.subject.clone();
    }
    e
}

fn kernel(kind: &Kind, g: &Group, c: &Context) -> Explained {
    let s = g.subject.as_str();
    let mut e = match kind {
        Kind::DiskError => Explained {
            causes: vec![
                text!(
                    "Kablo ya da takılış (SATA ve USB disklerde)",
                    "Cable or seating (SATA and USB disks)"
                ),
                text!("Diskte okunamayan bölüm", "A sector the disk cannot read"),
                text!("Güç tasarrufu ya da sürücü", "Power saving or the driver"),
            ],
            remedies: vec![
                text!("Önce yedek alın.", "Back up first."),
                text!(
                    "Disk sayfasında SMART değerlerine bakın.",
                    "Look at the SMART values on the disk's page."
                ),
                text!(
                    "SATA ya da USB ise kabloyu ve yuvayı değiştirip gözleyin.",
                    "For SATA or USB, change the cable and socket and watch."
                ),
            ],
            places: vec![Place::Disk(whole_disk(s))],
            ..base(
                2,
                text!("Disk okuma ya da yazma hatası", "Disk read or write error"),
                text!(
                    "Çekirdeğin diskten istediği bir iş tamamlanmadı ya da zamanında bitmedi.",
                    "Work the kernel asked of the disk failed or did not finish in time."
                ),
            )
        },
        Kind::FilesystemError => Explained {
            causes: vec![
                text!("Ani kapanma ya da elektrik kesintisi", "A sudden power-off"),
                text!(
                    "Diskin kendi okuma hatası",
                    "Read errors of the disk itself"
                ),
                text!(
                    "Bellek hatası ya da çekirdek hatası",
                    "A memory error or a kernel bug"
                ),
            ],
            remedies: vec![
                text!("Önce yedek alın.", "Back up first."),
                text!(
                    "Disk bağlı değilken dosya sistemini denetleyin (ext4 için fsck; btrfs için btrfs scrub).",
                    "Check the file system while it is not mounted (fsck for ext4; btrfs scrub for btrfs)."
                ),
            ],
            places: vec![Place::Disk(whole_disk(s))],
            ..base(
                2,
                text!("Dosya sisteminde tutarsızlık", "Inconsistent file system"),
                text!(
                    "Dosya sisteminin kendi kayıtları birbirini tutmuyor. Korunmak için salt okunur olabilir.",
                    "The file system's own records contradict each other. It may become read-only to protect itself."
                ),
            )
        },
        Kind::GpuFault => gpu(g, c),
        Kind::Lockup => Explained {
            causes: vec![
                text!(
                    "Diski ya da ağ sürücüsünü bekleyen iş",
                    "Work waiting for a disk or network mount"
                ),
                text!("Sürücü hatası", "A driver bug"),
                text!("Bellek darlığı", "Shortage of memory"),
            ],
            remedies: vec![
                text!(
                    "Ham kayıtta adı geçen sürücüye ve aynı andaki disk hatalarına bakın.",
                    "Look at the driver named in the raw record and for disk errors at the same time."
                ),
                text!(
                    "Çekirdek ve sürücü güncellemelerini yükleyin.",
                    "Install updates of the kernel and drivers."
                ),
            ],
            ..base(
                2,
                text!(
                    "Çekirdekte ilerlemeyen iş",
                    "Work in the kernel made no progress"
                ),
                text!(
                    "Bir iş ya da işlemci çekirdeği uzun süre ilerlemedi. Sistem o sırada kısmen donmuş olabilir.",
                    "A task or processor core made no progress for long. The system may have been partly frozen."
                ),
            )
        },
        Kind::OutOfMemory => Explained {
            causes: vec![
                text!(
                    "Birlikte çalışan programların toplam bellek gereksinimi",
                    "The combined need of the programs running"
                ),
                text!(
                    "Bir programın sürekli büyüyen belleği",
                    "A program whose memory keeps growing"
                ),
            ],
            remedies: vec![
                text!(
                    "Bellek sayfasında en çok kullananlara bakın.",
                    "See the top users on the memory page."
                ),
                text!(
                    "Büyük işleri aynı anda çalıştırmayın ya da takas alanını büyütün.",
                    "Do not run large jobs together, or enlarge swap."
                ),
            ],
            open: vec![text!(
                "Sonlandırılan program en büyük olandır; belleği dolduran o olmayabilir.",
                "The program that was ended is the largest one; it need not be the one that filled the memory."
            )],
            places: vec![Place::Memory],
            ..base(
                2,
                text!(
                    "Bellek bitti, program sonlandırıldı",
                    "Out of memory, a program was ended"
                ),
                text!(
                    "Boş bellek kalmayınca sistem ayakta kalmak için bir programı kapattı.",
                    "With no free memory left, the system closed a program to stay alive."
                ),
            )
        },
        Kind::Overheated => Explained {
            causes: vec![
                text!(
                    "Toz, duran fan ya da kötü temas",
                    "Dust, a stopped fan or poor contact"
                ),
                text!("Uzun ve ağır yük", "Long and heavy load"),
            ],
            remedies: vec![text!(
                "Fanları ve hava akışını kontrol edin.",
                "Check the fans and the airflow."
            )],
            places: vec![Place::Cpu],
            ..base(
                1,
                text!("Aşırı ısınma bildirimi", "Overheating reported"),
                text!(
                    "Donanım sıcaklık sınırına ulaştığını bildirdi ve korunmak için yavaşladı.",
                    "The hardware reported reaching its temperature limit and slowed down to protect itself."
                ),
            )
        },
        Kind::HardwareError => Explained {
            causes: vec![
                text!(
                    "Hız aşırtma ya da bellek profili (EXPO/XMP)",
                    "Overclocking or a memory profile (EXPO/XMP)"
                ),
                text!(
                    "Güç, ısı ya da kart takılışı",
                    "Power, heat or the seating of a card"
                ),
                text!("Donanımın kendisi", "The hardware itself"),
            ],
            remedies: vec![
                text!(
                    "Hız aşırtmayı ve bellek profilini kapatıp gözleyin.",
                    "Turn off overclocking and memory profiles and watch."
                ),
                text!("Bellek testi yapın.", "Run a memory test."),
            ],
            places: vec![Place::Cpu],
            ..base(
                2,
                text!("Donanım hatası bildirimi", "Hardware error report"),
                text!(
                    "İşlemci ya da bir PCI Express aygıtı kendi hata bildirimini gönderdi.",
                    "The processor or a PCI Express device sent an error report of its own."
                ),
            )
        },
        Kind::UsbError => Explained {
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
                text!(
                    "Aygıtı başka kabloyla ve doğrudan bilgisayara takarak deneyin.",
                    "Try another cable and a socket directly on the computer."
                ),
                text!(
                    "Aynı yuvada başka bir aygıt deneyin.",
                    "Try another device at the same socket."
                ),
            ],
            places: vec![Place::Usb],
            ..base(
                1,
                text!(
                    "USB aygıtıyla iletişim kurulamadı",
                    "No communication with a USB device"
                ),
                text!(
                    "Bir aygıt takıldı, ama bilgisayarın ilk sorularına düzgün yanıt vermedi.",
                    "A device was plugged in but did not answer the computer's first questions properly."
                ),
            )
        },
        _ => Explained {
            causes: vec![
                text!(
                    "Erişim noktasının kendi ayarı ya da yeniden başlaması",
                    "A setting or restart of the access point"
                ),
                text!("Zayıf ya da bozulan sinyal", "A weak or disturbed signal"),
                text!(
                    "Uyku ya da başka erişim noktasına geçiş",
                    "Sleep or a change to another access point"
                ),
            ],
            remedies: vec![text!(
                "Ağ sayfasında sinyale bakın; modemi yaklaştırarak karşılaştırın.",
                "See the signal on the network page; compare closer to the router."
            )],
            places: vec![Place::Network(s.to_string())],
            ..base(
                0,
                text!("Wi-Fi bağlantısı kesildi", "Wi-Fi connection ended"),
                text!(
                    "Bağlantı karşılıklı bildirimle bitti. Aşağıdaki kod bunun gerekçesidir.",
                    "The connection was ended with notice. The code below is the reason given."
                ),
            )
        },
    };
    if matches!(
        kind,
        Kind::DiskError | Kind::GpuFault | Kind::HardwareError | Kind::UsbError | Kind::Lockup
    ) {
        e.open.push(which_part());
    }
    if *kind == Kind::OutOfMemory {
        e.origin = victim(g, c);
    }
    if s.is_empty() {
        e.places
            .retain(|p| !matches!(p, Place::Disk(_) | Place::Network(_)));
    }
    e
}

/// `sda1` lies on `sda`, `nvme0n1p2` and `nvme0` on `nvme0n1`.
fn whole_disk(s: &str) -> String {
    if s.starts_with("nvme") {
        let whole = s.split('p').next().unwrap_or(s);
        return if whole.trim_start_matches("nvme").contains('n') {
            whole.to_string()
        } else {
            format!("{whole}n1")
        };
    }
    if s.starts_with("sd") {
        return s.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    }
    s.to_string()
}

fn gpu(g: &Group, c: &Context) -> Explained {
    let near = |r: &&Record| r.kernel && g.hits.iter().any(|h| (r.at - h.at).abs() < 10.0);
    let around: Vec<&Record> = c.log.records.iter().filter(near).collect();
    // The driver names the program whose work hung.
    let mut names: Vec<String> = Vec::new();
    for r in &around {
        if let Some((_, rest)) = r.text.split_once(" Process ")
            && let Some((name, _)) = rest.trim().split_once(" pid ")
            && !name.is_empty()
            && !names.iter().any(|n| n == name)
        {
            names.push(name.to_string());
        }
    }
    let recovered = around.iter().any(|r| r.text.contains("reset succeeded"));
    let list = names.join(", ");
    let who = (!names.is_empty()).then(|| {
        text!(l =>
            format!("Sürücünün o anda çalışan iş olarak yazdığı program: {list}"),
            format!("Program the driver names as running at that time: {list}"))
    });
    let meaning = if recovered {
        text!(
            "Karta verilen bir iş zamanında bitmedi. Sürücü o bölümü yeniden başlattı ve başarılı olduğunu yazdı.",
            "Work given to the card did not finish in time. The driver reset that part and recorded success."
        )
    } else {
        text!(
            "Karta verilen bir iş zamanında bitmedi ya da kart yeniden başlatıldı.",
            "Work given to the card did not finish in time, or the card was reset."
        )
    };
    Explained {
        origin: who,
        causes: vec![
            text!(
                "Programın kartta yaptığı iş",
                "The work the program does on the card"
            ),
            text!("Ekran kartı sürücüsü", "The graphics driver"),
            text!("Hız aşırtma, ısı ya da güç", "Overclocking, heat or power"),
        ],
        remedies: vec![
            text!(
                "Aynı programla yineleniyor mu, bakın.",
                "See whether it repeats with the same program."
            ),
            text!(
                "Çekirdek ve sürücü güncellemelerini yükleyin.",
                "Install updates of the kernel and driver."
            ),
        ],
        places: vec![Place::Gpu(g.subject.clone())],
        ..base(
            if recovered { 1 } else { 2 },
            text!(
                "Ekran kartı yanıt vermedi",
                "The graphics card did not answer"
            ),
            meaning,
        )
    }
}

/// The unit or application the ended program belonged to; the kernel writes
/// it in the line before.
fn victim(g: &Group, c: &Context) -> Option<Text> {
    let last = g.hits.last()?;
    let line = (c.log.records.iter())
        .rfind(|r| r.text.starts_with("oom-kill:") && (0.0..5.0).contains(&(last.at - r.at)))?;
    let path = line.text.split_once("task_memcg=")?.1.split(',').next()?;
    if let Some(app) = ksd_olcum::cgroup::app_id_from_path(path) {
        return Some(text!(l => format!("Uygulama: {app}"), format!("Application: {app}")));
    }
    let unit = ksd_olcum::cgroup::unit(path)?;
    let command = c
        .log
        .commands
        .get(unit)
        .map(|cmd| programs(cmd).join(" → "));
    let unit = command.map_or(unit.to_string(), |cmd| format!("{unit} ({cmd})"));
    Some(text!(l => format!("Birim: {unit}"), format!("Unit: {unit}")))
}

fn memory_limit(name: &str) -> Explained {
    Explained {
        subject: name.to_string(),
        causes: vec![text!(
            "Sınır bu iş için düşük ya da programın belleği sürekli büyüyor",
            "The limit is low for this work, or the program's memory keeps growing"
        )],
        remedies: vec![text!(
            "Hizmetin ya da kapsayıcının bellek sınırını ve programın kullanımını karşılaştırın.",
            "Compare the memory limit of the service or container with what the program uses."
        )],
        places: vec![Place::Memory],
        ..base(
            1,
            text!(
                "Program kendi bellek sınırını aştı",
                "A program exceeded its own memory limit"
            ),
            text!(
                "Bilgisayarın belleği bitmedi; yalnızca bu hizmete ya da kapsayıcıya ayrılan sınır doldu.",
                "The computer had memory left; only the limit set for this service or container was reached."
            ),
        )
    }
}

fn corrected() -> Explained {
    Explained {
        causes: vec![text!(
            "Bağlantıda güç tasarrufu, kartın takılışı ya da sinyal bozulması",
            "Power saving on the connection, the seating of a card or a disturbed signal"
        )],
        remedies: vec![text!(
            "Seyrekse bir şey yapmanız gerekmez. Artıyorsa kartın takılışına ve BIOS güncellemesine bakın.",
            "Nothing needs doing when it is rare. If it grows, check the seating of the card and BIOS updates."
        )],
        open: vec![which_part()],
        ..base(
            0,
            text!(
                "Kendiliğinden düzeltilen donanım hatası",
                "Hardware error that was corrected"
            ),
            text!(
                "Donanım hatayı fark etti ve düzeltti; veri kaybı bildirilmedi.",
                "The hardware noticed the error and corrected it; no loss of data was reported."
            ),
        )
    }
}

fn unclean() -> Explained {
    Explained {
        causes: vec![text!(
            "Elektrik kesintisi, güç tuşu, donma ya da ani çökme",
            "A power cut, the power button, a freeze or a sudden crash"
        )],
        remedies: vec![text!(
            "O anda ne yaptığınızı not edin; tekrarında karşılaştırın.",
            "Note what you were doing, and compare if it happens again."
        )],
        open: vec![text!(
            "Bu nedenler günlükte aynı görünür.",
            "These causes look the same in the log."
        )],
        ..base(
            1,
            text!(
                "Sistem düzgün kapanmadan yeniden başladı",
                "The system restarted without shutting down"
            ),
            text!(
                "Yeniden başlamadan önce günlükte kapanış kaydı yok.",
                "The log has no shutdown before this start."
            ),
        )
    }
}

/// The last error the program or systemd's own preparation wrote.
fn own_words(g: &Group) -> Option<Text> {
    let r = (g.hits.iter().rev()).find(|r| r.note.is_none() && r.program != "systemd")?;
    let said = r
        .text
        .split_once(&format!("{}: ", r.unit.as_deref().unwrap_or("?")));
    let said = said.map_or(r.text.as_str(), |(_, m)| m);
    let said: String = said.chars().take(220).collect();
    Some(Text::name(&said))
}

fn result<'a>(g: &'a Group) -> &'a str {
    let last = g.hits.iter().rev().find_map(|r| match &r.note {
        Some(Note::Failed(x)) => Some(x.as_str()),
        _ => None,
    });
    last.unwrap_or("")
}

fn status(g: &Group) -> Option<u16> {
    g.hits.iter().rev().find_map(|r| match &r.note {
        Some(Note::Exited(how, s)) if how == "exited" => s.parse().ok(),
        _ => None,
    })
}

/// Every failure fell into the minutes before an orderly shutdown.
fn at_shutdown(g: &Group, c: &Context) -> bool {
    let near =
        |r: &&Record| (c.ended.get(r.boot.as_str())).is_some_and(|end| end - r.at < SHUTDOWN);
    !g.hits.is_empty() && g.hits.iter().all(near)
}

/// AppArmor refused something to the program in the same moment.
fn denied(g: &Group, c: &Context) -> bool {
    (c.log.records.iter())
        .filter(|r| r.kernel && r.text.contains("apparmor=\"DENIED\""))
        .filter_map(|r| Some((r.at, r.text.split_once("comm=\"")?.1.split_once('"')?.0)))
        .any(|(at, comm)| {
            let comm = comm.trim_matches(['(', ')']);
            g.hits.iter().any(|h| {
                (h.at - at).abs() < 2.0 && (h.text.contains(comm) || g.subject.contains(comm))
            })
        })
}

fn why_failed(g: &Group, c: &Context) -> (Vec<Text>, Vec<Text>) {
    let mut causes = vec![];
    let mut remedies = vec![];
    if denied(g, c) {
        causes.push(text!(
            "AppArmor aynı anda bu programın bir isteğini reddetti; kayıtta yazıyor",
            "AppArmor refused a request of this program at the same moment; the log says so"
        ));
        remedies.push(text!(
            "Programın yalıtımı gerekli mi, bakın. Güvenlik kuralını topluca kapatmayın.",
            "See whether the program needs its isolation. Do not turn the security rule off as a whole."
        ));
    }
    match (result(g), status(g)) {
        (_, Some(203)) => causes.push(text!(
            "Program taşınmış, silinmiş ya da çalıştırma izni yok",
            "The program was moved or deleted, or may not be run"
        )),
        (_, Some(200 | 209 | 226)) => causes.push(text!(
            "Birim dosyasındaki bir klasör yok ya da yalıtım ayarı bu ortamda desteklenmiyor",
            "A folder in the unit file is missing, or its isolation setting is not supported here"
        )),
        ("timeout", _) => {
            causes.push(text!(
                "Beklediği ağ, disk ya da başka bir hizmet yanıt vermiyor",
                "The network, a disk or another service it waits for does not answer"
            ));
            remedies.push(text!(
                "Beklediği şeyi denetleyin; iş gerçekten uzunsa süre sınırını artırın.",
                "Check what it waits for; if the work really takes long, raise its time limit."
            ));
        }
        ("oom-kill", _) => causes.push(text!(
            "Bellek ya da hizmetin bellek sınırı yetmedi",
            "Memory, or the memory limit of the service, was not enough"
        )),
        ("signal", _) => causes.push(text!(
            "Kullanıcı, başka bir program ya da systemd kapattı",
            "The user, another program or systemd ended it"
        )),
        ("core-dump", _) => causes.push(text!(
            "Programın kendi hatası",
            "A bug of the program itself"
        )),
        _ if causes.is_empty() => causes.push(text!(
            "Programın ayarı, eksik dosya ya da ulaşamadığı bir hizmet",
            "A setting of the program, a missing file or a service it cannot reach"
        )),
        _ => {}
    }
    (causes, remedies)
}

fn unit(g: &Group, c: &Context) -> Explained {
    let name = &g.subject;
    let (causes, mut remedies) = why_failed(g, c);
    remedies.insert(
        0,
        text!(
            "Hizmetin ayrıntılarını açın; kendi kayıtları nedeni çoğunlukla söyler.",
            "Open the details of the service; its own records mostly tell why."
        ),
    );
    let closing = at_shutdown(g, c);
    let meaning = if closing {
        text!(
            "Yalnızca sistem kapanırken yazıldı. O sırada hizmetlerin yarıda kesilmesi olağandır.",
            "Written only while the system shut down. Services being cut short then is normal."
        )
    } else {
        text!(
            "systemd bu hizmeti başarısız saydı; yaptığı iş o sırada yapılmadı ya da yarıda kaldı.",
            "systemd counted this service as failed; its work was not done or was cut short."
        )
    };
    let about = (c.units.get(&(name.as_str(), g.user)))
        .map(|u| u.description.as_str())
        .filter(|d| !d.is_empty() && d != name);
    Explained {
        origin: about.map(Text::name),
        causes: if closing { vec![] } else { causes },
        remedies: if closing { vec![] } else { remedies },
        said: own_words(g),
        places: vec![Place::Unit {
            name: name.clone(),
            user: g.user,
        }],
        minor: closing,
        ..base(
            1,
            text!(l => format!("Hizmet başarısız oldu: {name}"), format!("Service failed: {name}")),
            meaning,
        )
    }
}

fn dependent(g: &Group) -> Explained {
    let mut names: Vec<&str> = g.hits.iter().filter_map(|r| r.unit.as_deref()).collect();
    names.sort_unstable();
    names.dedup();
    let vital = |u: &&str| u.ends_with(".mount") || u.ends_with(".target");
    let matters = names.iter().any(vital);
    let subject = names.join(", ");
    Explained {
        subject,
        causes: vec![text!(
            "Gereken birim başarısız oldu ya da kurulu ama ayarlanmamış olduğu için atlandı",
            "The unit they need failed, or was skipped because it is installed but not set up"
        )],
        remedies: vec![text!(
            "Bunları kullanmıyorsanız bir şey yapmanız gerekmez. Kullanıyorsanız gereken birimin kaydına bakın.",
            "Nothing needs doing if you do not use them. If you do, look at the record of the unit they need."
        )],
        minor: !matters,
        ..base(
            u8::from(matters),
            {
                let name = &g.subject;
                text!(l => format!("Bağımlı birimler başlamadı: {name}"), format!("Dependent units did not start: {name}"))
            },
            text!(
                "Bunlar kendileri hata vermedi; önce başlaması gereken başka bir birim çalışmadığı için başlatılmadılar.",
                "These did not fail themselves; they were not started because another unit that must run first did not."
            ),
        )
    }
}

fn temporary(g: &Group, c: &Context) -> Explained {
    let units = || {
        g.hits
            .iter()
            .rev()
            .filter_map(|r| Some((r.unit.as_deref()?, r.user)))
    };
    // Steps before the command write about the unit under another name.
    let named = units().find(|(u, _)| c.commands.contains_key(*u));
    let (last, _) = named
        .or(units().next())
        .or(g.unit.as_ref().map(|(u, user)| (u.as_str(), *user)))
        .unwrap_or((&g.subject, g.user));
    let command = c.commands.get(last).cloned();
    let app = ksd_olcum::cgroup::app_id_from_path(&format!("/app.slice/{last}"));
    let packaged = command.as_deref().and_then(package);
    let mut open = vec![];
    let origin = match (app.or(packaged), &command) {
        (Some(app), _) => text!(l => format!("Uygulama: {app}"), format!("Application: {app}")),
        (None, Some(cmd)) => {
            // `run-p123-i456`: the process that asked for it.
            let asked =
                (last.strip_prefix("run-p")).and_then(|r| r.split('-').next()?.parse::<u32>().ok());
            open.push(match asked {
                Some(pid) => text!(l =>
                    format!("Komutu isteyen süreç PID {pid} idi. Hangi uygulamaya ait olduğunu günlük yazmıyor."),
                    format!("The process that asked for it was PID {pid}. The log does not say which application that belonged to.")),
                None => text!(
                    "Komutu hangi uygulamanın istediğini günlük yazmıyor.",
                    "The log does not say which application asked for the command."
                ),
            });
            let short: String = cmd.chars().take(300).collect();
            text!(l => format!("systemd-run ile çalıştırılan komut: {short}"), format!("Command run through systemd-run: {short}"))
        }
        (None, None) => text!(
            "Günlükte komutu ve uygulaması yazmıyor.",
            "The log names neither its command nor its application."
        ),
    };
    let (causes, remedies) = why_failed(g, c);
    let subject = match &command {
        Some(cmd) => programs(cmd).join(" → "),
        None => g.subject.clone(),
    };
    let heavy = ["oom-kill", "core-dump", "watchdog"].contains(&result(g));
    Explained {
        origin: Some(origin),
        causes,
        remedies,
        said: own_words(g),
        open,
        minor: !heavy,
        ..base(
            u8::from(heavy),
            text!(l => format!("Geçici görev hatayla bitti: {subject}"), format!("Temporary task ended with an error: {subject}")),
            text!(
                "Kurulu bir hizmet değil; tek bir komut ya da uygulama açılışı için oluşturulmuş geçici bir birim.",
                "Not an installed service; a temporary unit made for one command or one start of an application."
            ),
        )
    }
}

/// The application a command belongs to, when its path names one.
fn package(command: &str) -> Option<String> {
    if command.contains("/glycin-loaders/") {
        return Some("GNOME (glycin)".into());
    }
    command.split_whitespace().find_map(|w| {
        let rest = w
            .strip_prefix("/snap/")
            .or(w.strip_prefix("/opt/"))
            .or(w.strip_prefix("--app-id="))?;
        let name = rest.split('/').next()?;
        (!name.is_empty() && name != "bin").then(|| name.to_string())
    })
}

fn crash(g: &Group) -> Explained {
    let name = &g.subject;
    Explained {
        causes: vec![text!(
            "Programın kendi hatası, uyumsuz eklentisi ya da kitaplığı",
            "A bug of the program, or an add-on or library that does not fit"
        )],
        remedies: vec![
            text!(
                "Programı güncelleyin; eklentileri kapatıp deneyin.",
                "Update the program; try without its add-ons."
            ),
            text!(
                "Değişik programlar rastgele çöküyorsa bellek testi yapın.",
                "If various programs crash at random, run a memory test."
            ),
        ],
        ..base(
            1,
            text!(l => format!("Program çöktü: {name}"), format!("Program crashed: {name}")),
            text!(
                "Program beklenmedik biçimde sonlandı.",
                "The program ended unexpectedly."
            ),
        )
    }
}

fn notice(area: Area, name: &str) -> Explained {
    let problem = if name.is_empty() {
        text!("Çekirdeğin diğer uyarıları", "Other warnings of the kernel")
    } else {
        text!(l => format!("Sürücü uyarıları: {name}"), format!("Driver warnings: {name}"))
    };
    Explained {
        minor: true,
        remedies: vec![text!(
            "Bu aygıtta gerçekten bir sorun yaşıyorsanız ham kayıtlara bakın; yoksa bir şey yapmanız gerekmez.",
            "Look at the raw records if you do have trouble with this device; otherwise nothing needs doing."
        )],
        places: if area == Area::Usb {
            vec![Place::Usb]
        } else {
            vec![]
        },
        ..base(
            0,
            problem,
            text!(
                "Tek başına arıza göstermeyen uyarılar. Çoğu her açılışta yinelenir.",
                "Warnings that show no fault by themselves. Most repeat at every start."
            ),
        )
    }
}

fn program(g: &Group) -> Explained {
    let name = &g.subject;
    let time = name == "chronyd" || name == "systemd-timesyncd";
    let last = g
        .hits
        .last()
        .map(|r| r.text.chars().take(220).collect::<String>());
    let last = last.unwrap_or_default();
    let v6 = g
        .hits
        .iter()
        .filter(|r| r.text.contains(" [") && r.text.contains("]:"))
        .count();
    let mut e = base(
        0,
        text!(l => format!("Programın hata kayıtları: {name}"), format!("Errors written by a program: {name}")),
        text!(l =>
            format!("Programın kendi yazdığı hatalar. Sonuncusu: {last}"),
            format!("Errors the program itself wrote. The latest: {last}")),
    );
    e.minor = true;
    if time {
        e.problem = text!(
            "Saat sunucularının bir kısmına ulaşılamıyor",
            "Some time servers cannot be reached"
        );
        e.causes = vec![text!(
            "Ağda bağlantı yok ya da sunucunun kapısı engelli",
            "No connection, or the server's port is blocked"
        )];
        if v6 * 2 > g.hits.len() {
            e.causes.insert(
                0,
                text!(
                    "Kayıtların çoğu IPv6 adresleri için; ağınızda IPv6 olmayabilir",
                    "Most records are about IPv6 addresses; your network may have no IPv6"
                ),
            );
        }
        e.remedies = vec![text!(
            "Saat doğruysa önemsizdir. Denetlemek için: timedatectl",
            "Harmless while the clock is right. To check: timedatectl"
        )];
    } else {
        e.remedies = vec![text!(
            "Program düzgün çalışıyorsa bir şey yapmanız gerekmez.",
            "Nothing needs doing while the program works as it should."
        )];
    }
    e
}
