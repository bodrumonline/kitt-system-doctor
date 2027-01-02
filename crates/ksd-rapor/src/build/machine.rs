//! The parts of the computer: what they are and what their sensors say.

use ksd_olcum::battery::Status;
use ksd_olcum::disks::Bus;
use ksd_olcum::gpu::Form;
use ksd_olcum::health::Health;
use ksd_olcum::reading::Reading;
use ksd_olcum::sensors::Part;
use ksd_olcum::usb::Class;
use ksd_teshis::text::num;

use super::{Area, Build};
use crate::doc::{Block, Cell, Section, Table, Unit};
use crate::words::{bytes, cell, percent, unmeasured};

impl Build<'_> {
    pub(super) fn hardware(&self) -> Section {
        let mut blocks = vec![self.processor(), self.disks(), self.partitions()];
        blocks.extend(self.health());
        blocks.push(self.cards());
        blocks.push(self.sensors());
        blocks.extend(self.battery());
        blocks.push(self.usb());
        Section {
            id: "hardware",
            title: Area::Hardware.text(self.l).into(),
            intro: vec![],
            blocks,
        }
    }

    fn unknown(&self) -> Cell {
        Cell::Missing(self.t("bilinmiyor", "unknown").into())
    }

    fn known(&self, s: &str) -> Cell {
        if s.trim().is_empty() {
            self.unknown()
        } else {
            Cell::Text(s.trim().into())
        }
    }

    fn mhz(&self, v: Option<u32>) -> Cell {
        v.map_or(self.unknown(), |v| {
            Cell::Number(f64::from(v), format!("{v} MHz"))
        })
    }

    fn processor(&self) -> Block {
        let (l, r) = (self.l, self.raw);
        let (s, info) = (&r.system, &r.cpu.info);
        let limit = match s.cpu_limit {
            Some(c) => Cell::Number(
                f64::from(c.celsius),
                format!(
                    "{} °C ({})",
                    num(l, f64::from(c.celsius), 0),
                    if c.reported {
                        self.t("sürücü bildiriyor", "reported by the driver")
                    } else {
                        self.t(
                            "üreticinin bu model için yayımladığı",
                            "published by the maker for this model",
                        )
                    }
                ),
            ),
            None => self.unknown(),
        };
        let facts = vec![
            self.fact(
                "processor",
                "İşlemci",
                "Processor",
                self.known(&s.cpu_brand),
            ),
            self.fact(
                "cores",
                "Çekirdek / iş parçacığı",
                "Cores / threads",
                Cell::Text(format!("{} / {}", s.physical_cores, s.logical_cores)),
            ),
            self.fact("base", "Temel hız", "Base clock", self.mhz(info.base_mhz)),
            self.fact(
                "highest",
                "En yüksek hız",
                "Highest clock",
                self.mhz(info.max_mhz),
            ),
            self.fact(
                "driver",
                "Hız sürücüsü / kipi",
                "Clock driver / governor",
                self.known(
                    &[info.driver.as_deref(), info.governor.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" / "),
                ),
            ),
            self.fact(
                "temperature",
                "Sıcaklık",
                "Temperature",
                cell(l, &s.cpu_temp_c, |l, v| Unit::Celsius.text(l, v)),
            ),
            self.fact("limit", "Sıcaklık sınırı", "Temperature limit", limit),
            self.fact(
                "throttled",
                "Isı yüzünden yavaşlatılma (açılıştan beri)",
                "Slowed down by heat (since start)",
                match r.cpu.throttled {
                    Reading::Value { value, .. } => Cell::Number(value as f64, value.to_string()),
                    Reading::Unmeasured(w) => unmeasured(l, w),
                },
            ),
            self.fact(
                "memory",
                "Bellek",
                "Memory",
                Cell::Number(s.ram_total as f64, bytes(l, s.ram_total as f64)),
            ),
            self.fact(
                "swap",
                "Takas",
                "Swap",
                Cell::Number(s.swap_total as f64, bytes(l, s.swap_total as f64)),
            ),
        ];
        Block::Facts {
            id: "processor",
            title: self.t("İşlemci ve bellek", "Processor and memory").into(),
            facts,
        }
    }

    fn disks(&self) -> Block {
        let l = self.l;
        let rows = (self.raw.system.disks.iter())
            .map(|d| {
                let h = &d.hardware;
                let kind = match (h.bus, h.rotational) {
                    (Bus::Nvme, _) => "NVMe",
                    (Bus::Sata, true) => self.t("SATA (döner)", "SATA (spinning)"),
                    (Bus::Sata, false) => "SATA SSD",
                    (Bus::Usb, _) => "USB",
                    (Bus::Card, _) => self.t("bellek kartı", "memory card"),
                    (Bus::Virtual, _) => self.t("sanal", "virtual"),
                    (Bus::Other, _) => self.t("başka", "other"),
                };
                let rate = |r| cell(l, r, |l, v| Unit::BytesPerSec.text(l, v));
                vec![
                    Cell::plain(d.name.trim_start_matches("/dev/")),
                    self.known(&h.model),
                    Cell::plain(kind),
                    Cell::Number(h.size as f64, bytes(l, h.size as f64)),
                    cell(l, &d.temp_c, |l, v| Unit::Celsius.text(l, v)),
                    rate(&d.read_bps),
                    rate(&d.write_bps),
                    cell(l, &d.latency_ms, |l, v| Unit::Ms.text(l, v)),
                ]
            })
            .collect();
        Block::Table(Table {
            id: "disks",
            title: self.t("Diskler", "Disks").into(),
            note: self
                .t(
                    "Hızlar en son ölçüm aralığına aittir. İstek almayan diskin yanıt süresi yoktur.",
                    "Rates belong to the latest interval. A disk without requests has no response time.",
                )
                .into(),
            short: usize::MAX,
            columns: vec![
                self.column("disk", "Disk", "Disk"),
                self.column("model", "Model", "Model"),
                self.column("type", "Tür", "Type"),
                self.number("size_bytes", "Boyut", "Size"),
                self.number("temperature_celsius", "Sıcaklık", "Temperature"),
                self.number("read_bytes_per_second", "Okuma", "Read"),
                self.number("write_bytes_per_second", "Yazma", "Written"),
                self.number("response_ms", "Yanıt süresi", "Response time"),
            ],
            rows,
        })
    }

    fn partitions(&self) -> Block {
        let l = self.l;
        let mut rows = Vec::new();
        for d in &self.raw.system.disks {
            for p in &d.hardware.partitions {
                let (used, share) = match p.space {
                    Some((total, used)) => {
                        let pct = used as f64 / total.max(1) as f64 * 100.0;
                        (
                            Cell::Number(used as f64, bytes(l, used as f64)),
                            Cell::Number(pct, percent(l, pct)),
                        )
                    }
                    None => (
                        Cell::Missing(self.t("bağlı değil", "not mounted").into()),
                        Cell::Empty,
                    ),
                };
                rows.push(vec![
                    Cell::plain(&p.name),
                    Cell::plain(&p.fs),
                    Cell::Number(p.size as f64, bytes(l, p.size as f64)),
                    used,
                    share,
                    Cell::plain(&p.mounts.join(", ")),
                ]);
            }
        }
        Block::Table(Table {
            id: "partitions",
            title: self.t("Bölümler ve doluluk", "Partitions and space").into(),
            note: String::new(),
            short: 30,
            columns: vec![
                self.column("partition", "Bölüm", "Partition"),
                self.column("file_system", "Dosya sistemi", "File system"),
                self.number("size_bytes", "Boyut", "Size"),
                self.number("used_bytes", "Kullanılan", "Used"),
                self.number("used_percent", "Doluluk", "Full"),
                self.column("mounted_at", "Bağlandığı yer", "Mounted at"),
            ],
            rows,
        })
    }

    fn health(&self) -> Option<Block> {
        let l = self.l;
        let count = |v: Option<u64>| {
            v.map_or(
                Cell::Missing(self.t("bildirilmiyor", "not reported").into()),
                |v| Cell::Number(v as f64, v.to_string()),
            )
        };
        let share = |v: Option<u32>| {
            v.map_or(
                Cell::Missing(self.t("bildirilmiyor", "not reported").into()),
                |v| Cell::Number(f64::from(v), percent(l, f64::from(v))),
            )
        };
        let row = |disk: &str, h: &Health| {
            vec![
                Cell::plain(disk.trim_start_matches("/dev/")),
                match h.failing {
                    Some(true) => {
                        Cell::plain(self.t("disk arıza bildiriyor", "the drive reports a failure"))
                    }
                    Some(false) => Cell::plain(
                        self.t("disk arıza bildirmiyor", "the drive reports no failure"),
                    ),
                    None => Cell::Missing(self.t("bildirilmiyor", "not reported").into()),
                },
                share(h.used_pct),
                count(h.media_errors.or(h.bad_sectors)),
                count(h.hours),
                count(h.unsafe_stops),
                h.asked.map_or(Cell::Empty, |a| Cell::Time(a as f64)),
            ]
        };
        let rows: Vec<_> = (self.raw.health.iter())
            .filter_map(|(d, h)| Some(row(d, h.as_ref().ok()?)))
            .collect();
        (!rows.is_empty()).then(|| {
            Block::Table(Table {
                id: "disk_health",
                title: self.t("Disk sağlığı", "Disk health").into(),
                note: self
                    .t(
                        "Diskin kendi bildirimi; UDisks2 en son ne zaman sorduysa o ana ait.",
                        "The drive's own report, as of the time UDisks2 last asked it.",
                    )
                    .into(),
                short: usize::MAX,
                columns: vec![
                    self.column("disk", "Disk", "Disk"),
                    self.column("state", "Durum", "State"),
                    self.number("life_used_percent", "Kullanılan ömür", "Life used"),
                    self.number(
                        "damaged",
                        "Veri hatası / bozuk sektör",
                        "Data errors / bad sectors",
                    ),
                    self.number("hours", "Çalışma saati", "Hours in use"),
                    self.number(
                        "unsafe_stops",
                        "Habersiz güç kesintisi",
                        "Sudden power losses",
                    ),
                    self.column("asked", "Sorulduğu an", "Asked"),
                ],
                rows,
            })
        })
    }

    fn cards(&self) -> Block {
        let l = self.l;
        if self.raw.gpus.is_empty() {
            return Block::Lines {
                id: "graphics",
                title: self.t("Ekran kartları", "Graphics cards").into(),
                lines: vec![
                    self.t(
                        "Ekran kartı bulunmadı veya ölçümü ayarlarda kapalı.",
                        "No graphics card was found, or measuring it is switched off in the settings.",
                    )
                    .into(),
                ],
            };
        }
        let rows = (self.raw.gpus.iter())
            .map(|g| {
                let size = |r: Reading<u64>| cell(l, &r.map(|v| v as f64), bytes);
                vec![
                    self.known(&g.name),
                    Cell::plain(match g.form {
                        Form::Card => self.t("ayrı kart", "separate card"),
                        Form::Integrated => self.t("işlemciyle tümleşik", "part of the processor"),
                        Form::Virtual => self.t("sanal", "virtual"),
                        Form::Unknown => self.t("bilinmiyor", "unknown"),
                    }),
                    self.known(&g.driver),
                    cell(l, &g.util_pct, percent),
                    size(g.mem_used),
                    size(g.mem_total),
                    cell(l, &g.temp_c, |l, v| Unit::Celsius.text(l, v)),
                    cell(l, &g.power_w, |l, v| format!("{} W", num(l, v, 0))),
                    match g.thermal_limit {
                        Reading::Value { value, .. } => Cell::plain(if value {
                            self.t("evet", "yes")
                        } else {
                            self.t("hayır", "no")
                        }),
                        Reading::Unmeasured(w) => unmeasured(l, w),
                    },
                ]
            })
            .collect();
        Block::Table(Table {
            id: "graphics",
            title: self.t("Ekran kartları", "Graphics cards").into(),
            note: self
                .t(
                    "Uyuyan kart rapor için uyandırılmaz.",
                    "A sleeping card is not woken for a report.",
                )
                .into(),
            short: usize::MAX,
            columns: vec![
                self.column("name", "Kart", "Card"),
                self.column("form", "Tür", "Type"),
                self.column("driver", "Sürücü", "Driver"),
                self.number("load_percent", "Yük", "Load"),
                self.number("memory_used_bytes", "Kullanılan bellek", "Memory used"),
                self.number("memory_total_bytes", "Toplam bellek", "Memory in all"),
                self.number("temperature_celsius", "Sıcaklık", "Temperature"),
                self.number("power_watts", "Güç", "Power"),
                self.column("slowed_by_heat", "Isı yavaşlatıyor", "Slowed by heat"),
            ],
            rows,
        })
    }

    fn sensors(&self) -> Block {
        let l = self.l;
        let limit = |v: Option<f32>| {
            v.map_or(Cell::Empty, |v| {
                Cell::Number(f64::from(v), Unit::Celsius.text(l, f64::from(v)))
            })
        };
        let mut rows = Vec::new();
        for c in &self.raw.chips {
            let part = match c.part {
                Part::Processor => self.t("İşlemci", "Processor"),
                Part::Disk => "Disk",
                Part::Memory => self.t("Bellek modülü", "Memory module"),
                Part::Network => self.t("Ağ kartı", "Network card"),
                Part::Board => self.t("Anakart", "Mainboard"),
                Part::Other => self.t("Başka", "Other"),
            };
            let device = if c.device.is_empty() {
                &c.driver
            } else {
                &c.device
            };
            for x in &c.temps {
                rows.push(vec![
                    Cell::plain(part),
                    Cell::plain(device),
                    Cell::plain(&x.label),
                    cell(l, &x.celsius, |l, v| Unit::Celsius.text(l, v)),
                    limit(x.warm),
                    limit(x.critical),
                    Cell::plain("°C"),
                ]);
            }
            for x in &c.fans {
                rows.push(vec![
                    Cell::plain(part),
                    Cell::plain(device),
                    Cell::plain(&x.label),
                    cell(l, &x.rpm, |_, v| {
                        format!("{v:.0} {}", self.t("devir/dk", "rpm"))
                    }),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::plain("rpm"),
                ]);
            }
        }
        Block::Table(Table {
            id: "sensors",
            title: self.t("Sıcaklık ve fan sensörleri", "Temperature and fan sensors").into(),
            note: self
                .t(
                    "Yüksek sıcaklık tek başına yavaşlatma demek değildir; onu yalnızca aygıtın sayacı gösterir. Sınırlar aygıtın kendi bildirdikleridir.",
                    "A high temperature alone does not mean slowing down; only the device's counter shows that. Limits are those the device reports itself.",
                )
                .into(),
            short: 40,
            columns: vec![
                self.column("part", "Parça", "Part"),
                self.column("device", "Aygıt", "Device"),
                self.column("sensor", "Sensör", "Sensor"),
                self.number("value", "Değer", "Value"),
                self.number("warm", "Uyarı sınırı", "Warning limit"),
                self.number("critical", "Kritik sınır", "Critical limit"),
                crate::doc::Column {
                    data: true,
                    ..self.column("unit", "Ham birim", "Raw unit")
                },
            ],
            rows,
        })
    }

    fn battery(&self) -> Option<Block> {
        let (l, b) = (self.l, self.raw.battery.as_ref()?);
        let share = |r| cell(l, r, percent);
        let state = match b.status {
            Status::Charging => self.t("şarj oluyor", "charging"),
            Status::Discharging => self.t("boşalıyor", "discharging"),
            Status::Full => self.t("dolu", "full"),
            Status::NotCharging => self.t("şarj olmuyor", "not charging"),
            Status::Unknown => self.t("bilinmiyor", "unknown"),
        };
        Some(Block::Facts {
            id: "battery",
            title: self.t("Pil", "Battery").into(),
            facts: vec![
                self.fact("model", "Model", "Model", self.known(&b.model)),
                self.fact("charge", "Doluluk", "Charge", share(&b.capacity_pct)),
                self.fact("state", "Durum", "State", Cell::plain(state)),
                self.fact(
                    "health",
                    "Yeni hâline göre kapasite",
                    "Capacity compared to new",
                    share(&b.health_pct),
                ),
                self.fact(
                    "cycles",
                    "Şarj döngüsü",
                    "Charge cycles",
                    cell(l, &b.cycle_count, |_, v| format!("{v:.0}")),
                ),
            ],
        })
    }

    fn usb(&self) -> Block {
        let title = self.t("USB aygıtları", "USB devices").to_string();
        let devices = match &self.raw.usb {
            Ok(d) => d,
            Err(w) => {
                return Block::Lines {
                    id: "usb",
                    title,
                    lines: vec![format!(
                        "{}: {}",
                        self.t("Okunamadı", "Could not be read"),
                        w.text(self.l)
                    )],
                };
            }
        };
        let class = |c: &Class| match c {
            Class::Keyboard => self.t("klavye", "keyboard"),
            Class::Mouse => self.t("fare", "mouse"),
            Class::OtherInput => self.t("başka giriş aygıtı", "other input"),
            Class::Audio => self.t("ses", "sound"),
            Class::Video => self.t("kamera", "camera"),
            Class::Storage => self.t("depolama", "storage"),
            Class::Network => self.t("ağ / seri bağlantı", "network / serial"),
            Class::Bluetooth => "Bluetooth",
            Class::Printer => self.t("yazıcı", "printer"),
            Class::Phone => self.t("telefon / kamera", "phone / camera"),
            Class::Hub => self.t("çoklayıcı", "hub"),
            Class::Other => self.t("başka", "other"),
        };
        let rows = (devices.iter())
            .map(|d| {
                let name = format!("{} {}", d.maker, d.name);
                vec![
                    Cell::plain(&d.port),
                    self.known(&name),
                    Cell::plain(&d.classes.iter().map(class).collect::<Vec<_>>().join(", ")),
                    d.mbps.map_or(self.unknown(), |v| {
                        Cell::Number(
                            f64::from(v),
                            format!("{} Mbit/s", num(self.l, f64::from(v), 0)),
                        )
                    }),
                ]
            })
            .collect();
        Block::Table(Table {
            id: "usb",
            title,
            note: String::new(),
            short: 30,
            columns: vec![
                self.column("port", "Bağlantı noktası", "Port"),
                self.column("device", "Aygıt", "Device"),
                self.column("type", "Tür", "Type"),
                self.number("speed_mbit_per_second", "Anlaşılan hız", "Agreed speed"),
            ],
            rows,
        })
    }
}
