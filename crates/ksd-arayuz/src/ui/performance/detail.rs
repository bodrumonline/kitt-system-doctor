//! What the hardware pages say about one device.

use std::collections::VecDeque;

use ksd_olcum::cpu_temp;
use ksd_olcum::disks::{Bus, DiskInfo};
use ksd_olcum::gpu::{Form, GpuInfo};
use ksd_olcum::health::Health;
use ksd_olcum::pcie::Link;
use ksd_olcum::processes::ProcInfo;
use ksd_olcum::reading::{Reading, Why};

use super::{Section, iface_label, series_f32, series_f64, short_disk_name, ss};
use crate::lang::{self, num, pct, t};
use crate::monitor::{Snapshot, battery};
use crate::theme;
use crate::ui::errors::when;
use crate::ui::groups::Group;
use crate::ui::processes::explain;
use crate::ui::widgets::{self, format_bps, format_bytes, format_duration};
use crate::{CoreCell, GraphSeries, UserRow};

const ROWS: usize = 8;

#[derive(Default)]
pub struct Detail {
    pub title: String,
    pub subtitle: String,
    pub graph_title: String,
    pub series: Vec<GraphSeries>,
    pub aux: Vec<GraphSeries>,
    pub aux_title: String,
    pub groups: Vec<Group>,
    pub cores: Vec<CoreCell>,
    pub warning: String,
    pub users: Option<Users>,
}

#[derive(Default)]
pub struct Users {
    pub title: String,
    pub first: String,
    pub second: String,
    pub note: String,
    pub rows: Vec<UserRow>,
}

pub fn of(section: Section, snap: &Snapshot, health: Option<&Result<Health, Why>>) -> Detail {
    match section {
        Section::Cpu => cpu(snap),
        Section::Memory => memory(snap),
        Section::Disk(i) => match snap.system.disks.get(i) {
            Some(d) => disk(d, snap, health),
            None => missing(t("Disk yok", "No disk")),
        },
        Section::Gpu(i) => match snap.gpus.get(i) {
            Some(g) => gpu(g, i, snap),
            None => missing(t(
                "Ekran kartı bulunamadı ya da izlenmesi ayarlardan kapalı",
                "No graphics card found, or watching it is off in the settings",
            )),
        },
        Section::Network(i) => network(i, snap),
        Section::Battery => match &snap.battery {
            Some(b) => battery_detail(b, snap),
            None => missing(t("Pil yok", "No battery")),
        },
    }
}

fn missing(title: &str) -> Detail {
    Detail {
        title: title.into(),
        ..Default::default()
    }
}

fn usage_title() -> String {
    t(
        "Kullanım · üst kenar %100 · son 60 örnek",
        "Usage · top edge 100% · last 60 samples",
    )
    .into()
}

/// Now, average and peak over what the graph shows, so that a single value
/// is not taken for the whole picture.
fn window_rows(g: Group, values: &VecDeque<f64>, show: impl Fn(f64) -> String) -> Group {
    let known: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if known.len() < 2 {
        return g;
    }
    let mean = known.iter().sum::<f64>() / known.len() as f64;
    let peak = known.iter().copied().fold(f64::MIN, f64::max);
    g.row(t("Grafikteki ortalama", "Average in the graph"), show(mean))
        .row(t("Grafikteki en yüksek", "Peak in the graph"), show(peak))
}

fn wide(q: &VecDeque<f32>) -> VecDeque<f64> {
    q.iter().map(|v| f64::from(*v)).collect()
}

fn mhz(v: u32) -> String {
    if v >= 1000 {
        format!("{} GHz", num(format!("{:.2}", f64::from(v) / 1000.0)))
    } else {
        format!("{v} MHz")
    }
}

fn celsius(v: f32) -> String {
    format!("{v:.0} °C")
}

fn link_text(l: Link) -> String {
    format!("{} GT/s ×{}", num(format!("{:.1}", l.speed)), l.lanes)
}

/// The biggest users of something, and who they are.
fn users<K: PartialOrd>(
    procs: &[ProcInfo],
    key: impl Fn(&ProcInfo) -> Option<K>,
    first: impl Fn(&ProcInfo) -> String,
    second: impl Fn(&ProcInfo) -> String,
) -> Vec<UserRow> {
    let mut all: Vec<(K, &ProcInfo)> = procs.iter().filter_map(|p| Some((key(p)?, p))).collect();
    all.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    all.into_iter()
        .take(ROWS)
        .map(|(_, p)| UserRow {
            name: ss(&format!("{} ({})", p.name, p.pid)),
            pid: p.pid as i32,
            first: ss(&first(p)),
            second: ss(&second(p)),
        })
        .collect()
}

fn cpu(snap: &Snapshot) -> Detail {
    let s = &snap.system;
    let c = &snap.cpu;
    let mut load = Group::new(t("Yük", "Load"))
        .row(t("Şu an", "Now"), pct(s.cpu_total.into(), 0))
        .warn_if(s.cpu_total >= 95.0);
    load = window_rows(load, &wide(&snap.history.cpu_total), |v| pct(v, 0));
    if let Some((i, v)) = s
        .per_core
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
    {
        load = load.row(
            t("En yüklü çekirdek", "Busiest core"),
            format!("CPU {i} · {}", pct((*v).into(), 0)),
        );
    }
    load = load.row(
        t("Açık kalma süresi", "Uptime"),
        format_duration(s.uptime_secs),
    );

    let known: Vec<u32> = c.mhz.iter().filter_map(Reading::get).collect();
    let mut speed = Group::new(t("Frekans", "Clock"));
    speed = if known.is_empty() {
        speed.reading(t("Şu an", "Now"), &s.cpu_freq_mhz, |v| mhz(v as u32))
    } else {
        let mean = known.iter().map(|v| u64::from(*v)).sum::<u64>() / known.len() as u64;
        speed
            .row(
                t("Çekirdek ortalaması", "Average of the cores"),
                mhz(mean as u32),
            )
            .some(
                t("En hızlı çekirdek", "Fastest core"),
                known.iter().max().map(|v| mhz(*v)),
            )
    };
    let info = &c.info;
    speed = speed
        .some(
            t("Alt / üst sınır", "Lowest / highest"),
            info.min_mhz
                .zip(info.max_mhz)
                .map(|(a, b)| format!("{} / {}", mhz(a), mhz(b))),
        )
        .some(
            t("Yönetici / sürücü", "Governor / driver"),
            info.governor
                .as_ref()
                .zip(info.driver.as_ref())
                .map(|(a, b)| format!("{a} / {b}")),
        )
        .some(
            t("Güç tercihi", "Energy preference"),
            info.preference.clone(),
        )
        .some(t("Turbo", "Boost"), info.boost.map(on_off));

    let heat = Group::new(t("Sıcaklık ve kısıtlama", "Temperature and limits"))
        .reading(t("İşlemci sıcaklığı", "Processor"), &s.cpu_temp_c, celsius)
        .warn_if(
            s.cpu_temp_c
                .get()
                .is_some_and(|v| cpu_temp::is_near(v, s.cpu_limit)),
        )
        .some(
            t("Sıcaklık sınırı", "Temperature limit"),
            s.cpu_limit.map(|l| {
                let source = if l.reported {
                    t("işlemcinin bildirdiği", "as reported by the processor")
                } else {
                    t("üreticinin yayımladığı", "as published by the manufacturer")
                };
                format!("{} · {source}", celsius(l.celsius))
            }),
        )
        .reading(
            t("Isı yüzünden yavaşlama", "Slowed down by heat"),
            &c.throttled,
            |n| match n {
                0 => t("açılıştan beri yok", "not since start").into(),
                n => format!("{n} {}", t("kez, açılıştan beri", "times since start")),
            },
        );
    // Only some processors count it; saying nothing would read as "never".
    let heat = if c.throttled.why() == Some(Why::NotReported) {
        heat.note(t(
            "Bu işlemci ısı yüzünden yavaşlayıp yavaşlamadığını işletim sistemine bildirmiyor.",
            "This processor does not tell the system whether heat slowed it down.",
        ))
    } else {
        heat
    };

    let build = Group::new(t("Yapı", "Structure"))
        .row(
            t("Fiziksel çekirdek", "Physical cores"),
            s.physical_cores.to_string(),
        )
        .row(
            t("Mantıksal işlemci", "Logical processors"),
            s.logical_cores.to_string(),
        )
        .some(
            t("İşlemci yuvası", "Sockets"),
            Some(info.packages())
                .filter(|n| *n > 0)
                .map(|n| n.to_string()),
        )
        .some(
            t("En büyük önbellek", "Largest cache"),
            info.cache_kib.map(|k| format_bytes(k * 1024)),
        );

    let cores = s
        .per_core
        .iter()
        .enumerate()
        .map(|(i, v)| CoreCell {
            label: match info.cores.get(i) {
                Some((_, core)) => format!("CPU {i} · {} {core}", t("çekirdek", "core")),
                None => format!("CPU {i}"),
            }
            .into(),
            value: ss(&pct((*v).into(), 0)),
            detail: c
                .mhz
                .get(i)
                .and_then(Reading::get)
                .map_or(String::new(), mhz)
                .into(),
            share: v / 100.0,
        })
        .collect();

    Detail {
        title: s.cpu_brand.trim().to_string(),
        subtitle: format!(
            "{} {} · {} {}",
            s.physical_cores,
            t("fiziksel çekirdek", "physical cores"),
            s.logical_cores,
            t("mantıksal işlemci", "logical processors")
        ),
        graph_title: usage_title(),
        series: vec![series_f32(
            &snap.history.cpu_total,
            100.0,
            theme::graph_cpu(),
        )],
        groups: vec![load, speed, heat, build],
        cores,
        users: Some(Users {
            title: t("İşlemciyi en çok kullananlar", "Top processor users").into(),
            first: t("İşlemci", "Processor").into(),
            second: t("Bellek", "Memory").into(),
            rows: users(
                &snap.processes,
                |p| p.cpu_pct.get().filter(|v| *v > 0.0),
                |p| explain(&p.cpu_pct, |v| pct(v.into(), 1)),
                |p| format_bytes(p.mem_bytes),
            ),
            note: t(
                "Son 3 saniyenin ortalaması; %100, bir mantıksal işlemcinin tamamıdır.",
                "Average of the last 3 seconds; 100% is one whole logical processor.",
            )
            .into(),
        }),
        ..Default::default()
    }
}

fn on_off(on: bool) -> &'static str {
    if on {
        t("açık", "on")
    } else {
        t("kapalı", "off")
    }
}

fn memory(snap: &Snapshot) -> Detail {
    let s = &snap.system;
    let free = s.ram_total.saturating_sub(s.ram_used);
    let mut ram = Group::new("RAM")
        .row(
            t("Kullanılan", "Used"),
            format!(
                "{} ({})",
                format_bytes(s.ram_used),
                pct(s.ram_used_pct.into(), 0)
            ),
        )
        .warn_if(s.ram_used_pct >= 90.0)
        .row(t("Kullanılabilir", "Available"), format_bytes(free))
        .row(t("Toplam", "Total"), format_bytes(s.ram_total));
    ram = window_rows(ram, &wide(&snap.history.ram_used_pct), |v| pct(v, 0));
    let swap = if s.swap_total == 0 {
        Group::new(t("Takas alanı", "Swap")).note(t(
            "Takas alanı tanımlı değil. Bellek dolarsa çekirdek bir süreci sonlandırır.",
            "No swap is set up. When memory is full, the kernel ends a process.",
        ))
    } else {
        Group::new(t("Takas alanı", "Swap"))
            .row(t("Kullanılan", "Used"), format_bytes(s.swap_used))
            .row(t("Toplam", "Total"), format_bytes(s.swap_total))
            .note(t(
                "Takasta veri bulunması tek başına yavaşlık değildir; belirleyici olan, sürekli taşınıp taşınmadığıdır.",
                "Data in swap is not slowness by itself; what counts is whether it keeps moving.",
            ))
    };
    Detail {
        title: t("Sistem belleği", "System memory").into(),
        subtitle: format!("{} {}", t("Toplam", "Total"), format_bytes(s.ram_total)),
        graph_title: usage_title(),
        series: vec![series_f32(
            &snap.history.ram_used_pct,
            100.0,
            theme::graph_ram(),
        )],
        groups: vec![ram, swap],
        users: Some(Users {
            title: t("Belleği en çok kullananlar", "Top memory users").into(),
            first: t("Bellek", "Memory").into(),
            second: t("İşlemci", "Processor").into(),
            rows: users(
                &snap.processes,
                |p| Some(p.mem_bytes),
                |p| format_bytes(p.mem_bytes),
                |p| explain(&p.cpu_pct, |v| pct(v.into(), 1)),
            ),
            note: t(
                "Değerler RSS'tir: paylaşılan kitaplıklar her süreçte ayrıca sayılır, toplamları gerçek kullanımı aşabilir.",
                "Values are RSS: shared libraries count in every process, so their sum can exceed real use.",
            )
            .into(),
        }),
        ..Default::default()
    }
}

pub fn bus_name(b: Bus) -> &'static str {
    match b {
        Bus::Nvme => "NVMe (PCIe)",
        Bus::Sata => "SATA",
        Bus::Usb => "USB",
        Bus::Card => t("Bellek kartı", "Memory card"),
        Bus::Virtual => t("Sanal disk", "Virtual disk"),
        Bus::Other => t("Başka", "Other"),
    }
}

fn health_group(health: Option<&Result<Health, Why>>, read: &dyn Fn(u64) -> String) -> Group {
    let g = Group::new(t(
        "Sağlık (diskin kendi bildirimi)",
        "Health (as the drive reports it)",
    ));
    let h = match health {
        None => return g.note(t("Diske soruluyor…", "Asking the drive…")),
        Some(Err(Why::NotReported)) => {
            return g.note(t(
                "Bu disk sağlık bilgisi vermiyor ya da SMART kapalı. USB kutularının çoğu bu bilgiyi iletmez.",
                "This drive gives no health data or SMART is off. Most USB enclosures do not pass it on.",
            ));
        }
        Some(Err(_)) => {
            return g.note(t(
                "Sağlık bilgisi alınamadı. Diske doğrudan sormak yönetici yetkisi ister; bilgi UDisks2 üzerinden alınır ve o yanıt vermedi.",
                "No health data. Asking the drive directly needs administrator rights; the data comes through UDisks2, which did not answer.",
            ));
        }
        Some(Ok(h)) => h,
    };
    let count = |n: u64| n.to_string();
    let minutes = |n: u64| format!("{n} {}", t("dakika", "minutes"));
    let g = g
        .some(
            t("Genel durum", "Overall"),
            h.failing.map(|f| {
                if f {
                    t("disk arıza bildiriyor", "the drive reports a failure")
                } else {
                    t("disk sorun bildirmiyor", "the drive reports no problem")
                }
            }),
        )
        .judged(h.failing)
        .some(
            t("Yazma ömründen kullanılan", "Rated life used"),
            h.used_pct.map(|v| pct(v.into(), 0)),
        )
        .warn_if(h.used_pct.is_some_and(|v| v >= 90))
        .some(
            t("Yedek hücre", "Spare cells"),
            h.spare_pct.map(|v| match h.spare_limit_pct {
                Some(l) => format!(
                    "{} ({} {})",
                    pct(v.into(), 0),
                    t("alt sınır", "lowest allowed"),
                    pct(l.into(), 0)
                ),
                None => pct(v.into(), 0),
            }),
        )
        .warn_if(
            h.spare_pct
                .zip(h.spare_limit_pct)
                .is_some_and(|(v, l)| v <= l),
        )
        .some(t("Veri hatası", "Media errors"), h.media_errors.map(count))
        .warn_if(h.media_errors.is_some_and(|n| n > 0))
        .some(t("Bozuk sektör", "Bad sectors"), h.bad_sectors.map(count))
        .warn_if(h.bad_sectors.is_some_and(|n| n > 0))
        .some(
            t("Çalışma süresi", "Powered on"),
            h.hours.map(|n| format!("{n} {}", t("saat", "hours"))),
        )
        .some(t("Açılış sayısı", "Power cycles"), h.starts.map(count))
        .some(
            t("Ani elektrik kesilmesi", "Power lost without notice"),
            h.unsafe_stops.map(count),
        )
        .some(t("Toplam yazılan", "Total written"), h.written.map(read))
        .some(t("Toplam okunan", "Total read"), h.read.map(read))
        .some(
            t("Uyarı sıcaklığının üstünde", "Above warning temperature"),
            h.warm_minutes.map(minutes),
        )
        .some(
            t("Kritik sıcaklığın üstünde", "Above critical temperature"),
            h.critical_minutes.map(minutes),
        );
    match h.asked {
        Some(at) => g.note(format!(
            "{} {}. {}",
            t("Diske son sorulma:", "Drive last asked:"),
            when(at as f64),
            t(
                "Sayılar diskin bütün ömrüne aittir.",
                "Counts cover the whole life of the drive."
            )
        )),
        None => g,
    }
}

fn disk(d: &DiskInfo, snap: &Snapshot, health: Option<&Result<Health, Why>>) -> Detail {
    let h = &d.hardware;
    let empty = VecDeque::new();
    let r = snap.history.disk_read_bps.get(&d.name).unwrap_or(&empty);
    let w = snap.history.disk_write_bps.get(&d.name).unwrap_or(&empty);
    let max = widgets::max_in(r.iter().zip(w.iter()).map(|(a, b)| a + b)).max(1.0);

    let ms = |v: f64| format!("{} ms", num(format!("{v:.2}")));
    let per_sec = |v: f64| format!("{v:.0} /{}", t("sn", "s"));
    let idle = |r: &Reading<f64>, label, g: Group| match r.why() {
        // Without requests there is nothing that could have been slow.
        Some(Why::NoTarget) => g.unknown(label, t("istek yok", "no requests")),
        _ => g.reading(label, r, ms),
    };
    let rates = Group::new(t("Hız", "Speed"))
        .reading(t("Okuma", "Read"), &d.read_bps, format_bps)
        .reading(t("Yazma", "Write"), &d.write_bps, format_bps)
        .reading(t("Okuma isteği", "Read requests"), &d.read_iops, per_sec)
        .reading(t("Yazma isteği", "Write requests"), &d.write_iops, per_sec);
    let mut waits = Group::new(t("Gecikme ve kuyruk", "Latency and queue"));
    waits = idle(&d.read_ms, t("Okuma gecikmesi", "Read latency"), waits);
    waits = idle(&d.write_ms, t("Yazma gecikmesi", "Write latency"), waits);
    waits = waits
        .reading(t("Ortalama kuyruk", "Average queue"), &d.queue, |v| {
            num(format!("{v:.2}"))
        })
        .reading(
            t("Meşgul geçen süre", "Time spent busy"),
            &d.busy_share,
            |v| pct(v * 100.0, 0),
        )
        .note(t(
            "Son örnekleme aralığının ortalaması; kuyrukta bekleme gecikmeye dâhildir. NVMe disklerde %100 meşgul, sınıra ulaşıldığı anlamına gelmez.",
            "Average of the last interval; waiting in the queue is part of the latency. On NVMe drives 100% busy does not mean the limit is reached.",
        ));
    let device = Group::new(t("Aygıt", "Device"))
        .some(
            t("Model", "Model"),
            Some(h.model.clone()).filter(|m| !m.is_empty()),
        )
        .some(
            t("Kapasite", "Capacity"),
            (h.size > 0)
                .then(|| format!("{} ({:.0} GB)", format_bytes(h.size), h.size as f64 / 1e9)),
        )
        .row(t("Bağlantı", "Connection"), bus_name(h.bus))
        .some(
            t("Bağlantı hızı", "Link speed"),
            h.link.map(|(now, best)| {
                if now == best {
                    format!("PCIe {}", link_text(now))
                } else {
                    format!(
                        "PCIe {} ({} {})",
                        link_text(now),
                        t("en fazla", "at most"),
                        link_text(best)
                    )
                }
            }),
        )
        .some(
            t("Tür", "Kind"),
            // Virtual disks call themselves rotating whatever lies behind them.
            (h.size > 0 && h.bus != Bus::Virtual).then(|| {
                if h.rotational {
                    t("Dönen plakalı (HDD)", "Spinning plates (HDD)")
                } else {
                    "SSD"
                }
            }),
        )
        .some(
            t("Aygıt yazılımı", "Firmware"),
            Some(h.firmware.clone()).filter(|f| !f.is_empty()),
        )
        .some(
            t("Kuyruk derinliği", "Queue depth"),
            h.queue_depth.map(|n| n.to_string()),
        )
        .reading(t("Sıcaklık", "Temperature"), &d.temp_c, celsius);
    let mut parts = Group::new(t("Bölümler", "Partitions"));
    for p in &h.partitions {
        let mut text = Vec::new();
        if !p.fs.is_empty() {
            text.push(p.fs.clone());
        }
        text.push(match p.space {
            Some((total, used)) => format!("{} / {}", format_bytes(used), format_bytes(total)),
            None => format_bytes(p.size),
        });
        text.push(match p.mounts.first() {
            Some(m) => m.clone(),
            None => t("bağlı değil", "not mounted").into(),
        });
        let full = p
            .space
            .is_some_and(|(total, used)| total > 0 && used as f64 / total as f64 >= 0.95);
        parts = parts.row(&p.name, text.join(" · ")).warn_if(full);
    }
    if h.partitions.is_empty() {
        parts = parts.note(t("Bölüm tablosu yok.", "No partition table."));
    }
    let hidden = snap
        .processes
        .iter()
        .filter(|p| p.disk_read_bps.why() == Some(Why::PermissionDenied))
        .count();
    let rate = |p: &ProcInfo| {
        let v = p.disk_read_bps.get()? + p.disk_write_bps.get()?;
        (v > 0.0).then_some(v)
    };
    Detail {
        title: if h.model.is_empty() {
            short_disk_name(&d.name)
        } else {
            h.model.clone()
        },
        subtitle: format!(
            "{} · {} · {}",
            d.name,
            bus_name(h.bus),
            format_bytes(if h.size > 0 { h.size } else { d.total })
        ),
        graph_title: speed_title(
            t("Okuma yeşil, yazma turuncu", "Read green, write orange"),
            max,
        ),
        series: vec![
            series_f64(r, max, theme::graph_disk()),
            series_f64(w, max, theme::graph_net()),
        ],
        groups: vec![
            rates,
            waits,
            device,
            health_group(health, &format_bytes),
            parts,
        ],
        users: Some(Users {
            title: t("Disk kullanan uygulamalar", "Programs using disks").into(),
            first: t("Okuma", "Read").into(),
            second: t("Yazma", "Write").into(),
            rows: users(
                &snap.processes,
                rate,
                |p| explain(&p.disk_read_bps, format_bps),
                |p| explain(&p.disk_write_bps, format_bps),
            ),
            note: format!(
                "{} {hidden} {}",
                t(
                    "Çekirdek süreçlerin toplamını sayar, hangi diske gittiğini söylemez; liste bütün diskler içindir.",
                    "The kernel counts per process but not which disk it went to; the list covers all disks.",
                ),
                t(
                    "sürecin değeri başka kullanıcıya ait olduğu için okunamadı.",
                    "processes belong to other users and could not be read.",
                )
            ),
        }),
        ..Default::default()
    }
}

fn gpu(g: &GpuInfo, i: usize, snap: &Snapshot) -> Detail {
    let empty = VecDeque::new();
    let util = snap.history.gpu_util.get(i).unwrap_or(&empty);
    let mem = snap.history.gpu_mem_pct.get(i).unwrap_or(&empty);
    let watt = |v: f32| format!("{} W", num(format!("{v:.1}")));
    let driver = match g.driver.as_str() {
        "" => t("sürücü yok", "no driver"),
        name => name,
    };

    let mut load =
        Group::new(t("Yük", "Load")).reading(t("Şu an", "Now"), &g.util_pct, |v| pct(v.into(), 0));
    load = window_rows(load, &wide(util), |v| pct(v, 0))
        .reading(t("Çekirdek saati", "Core clock"), &g.clock_mhz, mhz)
        .reading(t("Bellek saati", "Memory clock"), &g.mem_clock_mhz, mhz);

    let mut memory = Group::new(if g.mem_shared {
        t(
            "Bellek (sistemle paylaşılan)",
            "Memory (shared with the system)",
        )
    } else {
        "VRAM"
    });
    memory = match (g.mem_used.get(), g.mem_total.get()) {
        (Some(used), Some(total)) if total > 0 => memory
            .row(
                t("Kullanılan", "Used"),
                format!(
                    "{} ({})",
                    format_bytes(used),
                    pct(used as f64 / total as f64 * 100.0, 0)
                ),
            )
            .warn_if(!g.mem_shared && !g.integrated() && used as f64 / total as f64 >= 0.93)
            .row(t("Boş", "Free"), format_bytes(total.saturating_sub(used)))
            .row(t("Toplam", "Total"), format_bytes(total)),
        _ => memory.reading(t("Kullanılan", "Used"), &g.mem_used, format_bytes),
    };
    if g.integrated() {
        memory = memory.note(t(
            "Dâhilî ekran kartının ayrılmış belleği sistem belleğinden kesilir; dolunca sistem belleğini kullanmayı sürdürür.",
            "Integrated graphics carve this out of system memory and go on using system memory when it is full.",
        ));
    }

    let heat = Group::new(t("Sıcaklık, güç ve fan", "Temperature, power and fan"))
        .reading(t("Çip", "Chip"), &g.temp_c, celsius)
        .reading(t("En sıcak nokta", "Hot spot"), &g.hotspot_c, celsius)
        .reading(t("Bellek", "Memory"), &g.mem_temp_c, celsius)
        .reading(t("Güç", "Power"), &g.power_w, watt)
        .reading(t("Güç sınırı", "Power limit"), &g.power_cap_w, watt)
        .reading(t("Fan", "Fan"), &g.fan_rpm, |v| match v {
            0 => t("duruyor (0 devir/dk)", "stopped (0 rpm)").into(),
            v => format!("{v} {}", t("devir/dk", "rpm")),
        })
        .reading(t("Fan ayarı", "Fan setting"), &g.fan_pct, |v| {
            pct(v.into(), 0)
        });

    let card = Group::new(t("Kart", "Card"))
        .row(
            t("Tür", "Kind"),
            match g.form {
                Form::Integrated => t(
                    "dâhilî (işlemcinin parçası)",
                    "integrated (part of the processor)",
                ),
                Form::Card => t("ayrı ekran kartı", "separate graphics card"),
                Form::Virtual => t("sanal makinenin ekranı", "display of a virtual machine"),
                Form::Unknown => t("sürücü bildirmiyor", "not told by the driver"),
            },
        )
        .row(
            t("Üretici / sürücü", "Vendor / driver"),
            format!("{} / {}", g.vendor, driver),
        )
        .some(
            t("PCI adresi", "PCI address"),
            Some(g.address.clone()).filter(|a| !a.is_empty()),
        )
        .some(
            t("Yuva bağlantısı", "Slot link"),
            g.link.map(|(now, _)| format!("PCIe {}", link_text(now))),
        )
        .some(
            t("Yuvanın en fazlası", "Best of the slot"),
            g.link.map(|(_, best)| format!("PCIe {}", link_text(best))),
        )
        .note(if g.link.is_some() {
            t(
                "Boştaki kart bağlantısını yavaşlatır; yük altındaki değere bakın.",
                "An idle card slows its link down; look at the value under load.",
            )
        } else {
            ""
        });

    let name = |pid: u32| {
        snap.processes
            .iter()
            .find(|p| p.pid == pid)
            .map_or_else(|| format!("PID {pid}"), |p| format!("{} ({pid})", p.name))
    };
    let rows: Vec<UserRow> = snap
        .gpu_users
        .iter()
        .filter(|u| u.address == g.address)
        .filter(|u| u.load_pct.get() > Some(0.05) || u.memory.get() > Some(1 << 20))
        .take(ROWS + 4)
        .map(|u| UserRow {
            name: ss(&name(u.pid)),
            pid: u.pid as i32,
            first: ss(&explain(&u.load_pct, |v| pct(v.into(), 0))),
            second: ss(&explain(&u.memory, format_bytes)),
        })
        .collect();

    let has_memory = g.mem_pct().get().is_some();
    Detail {
        title: g.name.clone(),
        subtitle: format!(
            "{} · {} · {}",
            match g.form {
                Form::Integrated => t("Dâhilî", "Integrated"),
                Form::Card => t("Ayrı kart", "Separate card"),
                Form::Virtual => t("Sanal kart", "Virtual card"),
                Form::Unknown => t("Ekran kartı", "Graphics card"),
            },
            g.vendor,
            match g.driver.is_empty() {
                true => driver.to_string(),
                false => format!("{} {driver}", t("sürücü", "driver")),
            }
        ),
        warning: g
            .util_pct
            .why()
            .filter(|w| *w != Why::NoBaseline)
            .map_or(String::new(), |w| match (w, g.driver.is_empty()) {
                (_, true) => t(
                    "Kartın sürücüsü yüklü değil; yükü ve sıcaklığı ölçülemez.",
                    "The card has no driver loaded; its load and temperature cannot be measured.",
                )
                .into(),
                (Why::NotReported, _) => t(
                    "Kartın sürücüsü yükünü bildirmiyor.",
                    "The card's driver does not report its load.",
                )
                .into(),
                _ => w.text(lang::current()).into(),
            }),
        graph_title: usage_title(),
        series: vec![series_f32(util, 100.0, theme::graph_gpu())],
        aux: if has_memory {
            vec![series_f32(mem, 100.0, theme::graph_ram())]
        } else {
            Vec::new()
        },
        aux_title: match (has_memory, g.mem_shared) {
            (false, _) => "",
            (_, true) => t(
                "Bellek, paylaşılan · üst kenar %100 · son 60 örnek",
                "Memory, shared · top edge 100% · last 60 samples",
            ),
            _ => t("VRAM · üst kenar %100 · son 60 örnek", "VRAM · top edge 100% · last 60 samples"),
        }
        .into(),
        groups: vec![load, memory, heat, card],
        users: Some(Users {
            title: t("Bu kartı kullananlar", "Programs using this card").into(),
            first: t("Yük", "Load").into(),
            second: t("Bellek", "Memory").into(),
            rows,
            note: t(
                "Yük, sürecin en çok çalıştırdığı kart biriminin payıdır; son 3 saniyenin ortalaması. Başka kullanıcıların süreçleri görünmez.",
                "Load is the share of the card's unit the process uses most, averaged over the last 3 seconds. Processes of other users are not visible.",
            )
            .into(),
        }),
        ..Default::default()
    }
}

/// These graphs scale with their contents, so the title has to name the top.
fn speed_title(colors: &str, max: f64) -> String {
    format!(
        "{colors} · {} {} · {}",
        t("üst kenar", "top edge"),
        format_bps(max),
        t("son 60 örnek", "last 60 samples")
    )
}

fn network(i: usize, snap: &Snapshot) -> Detail {
    let Some(n) = snap.system.nets.get(i) else {
        return missing(t("Arayüz yok", "No interface"));
    };
    let empty = VecDeque::new();
    let rx = snap.history.net_rx_bps.get(&n.name).unwrap_or(&empty);
    let tx = snap.history.net_tx_bps.get(&n.name).unwrap_or(&empty);
    let max = widgets::max_in(rx.iter().chain(tx.iter()).copied()).max(1.0);
    Detail {
        title: iface_label(&snap.system.nets, i),
        subtitle: n.name.clone(),
        graph_title: speed_title(
            t(
                "İndirme turuncu, yükleme yeşil",
                "Download orange, upload green",
            ),
            max,
        ),
        series: vec![
            series_f64(rx, max, theme::graph_net()),
            series_f64(tx, max, theme::graph_disk()),
        ],
        aux: match snap.history.wifi_quality.get(&n.name) {
            Some(q) => vec![series_f32(q, 100.0, theme::graph_wifi())],
            None => Vec::new(),
        },
        aux_title: t(
            "Sinyal kalitesi · üst kenar %100 · son 60 örnek",
            "Signal quality · top edge 100% · last 60 samples",
        )
        .into(),
        ..Default::default()
    }
}

fn battery_detail(b: &battery::BatteryInfo, snap: &Snapshot) -> Detail {
    let (graph_title, series) = if b.status == battery::Status::Full {
        // ~0 W when full would read as an empty graph; plot the (full) charge
        // level instead.
        (
            t("Şarj (son 60 örnek)", "Charge (last 60 samples)"),
            vec![series_f32(
                &snap.history.battery_pct,
                100.0,
                theme::graph_battery(),
            )],
        )
    } else {
        // Split the signed series so discharge (orange) and charge (green)
        // segments keep their color through the history.
        let power = &snap.history.battery_power_w;
        // `max` alone would turn an unmeasured sample into 0 W.
        let part = |v: f32| if v.is_nan() { v } else { v.max(0.0) };
        let max = widgets::max_in(power.iter().map(|v| v.abs() as f64)).max(1.0) as f32;
        let drain: VecDeque<f32> = power.iter().map(|v| part(*v)).collect();
        let gain: VecDeque<f32> = power.iter().map(|v| part(-v)).collect();
        (
            t("Güç (son 60 örnek)", "Power (last 60 samples)"),
            vec![
                series_f32(&drain, max, theme::graph_battery_drain()),
                series_f32(&gain, max, theme::graph_battery()),
            ],
        )
    };
    let status = if b.ac_online && b.status != battery::Status::Charging {
        format!(
            "{} ({})",
            lang::state(b.status.label()),
            t("prize takılı", "AC connected")
        )
    } else {
        lang::state(b.status.label()).to_string()
    };
    let wh = |v: f32| format!("{} Wh", num(format!("{v:.1}")));
    let now = Group::new(t("Durum", "Status"))
        .reading(t("Şarj", "Charge"), &b.capacity_pct, |v| pct(v.into(), 0))
        .row(t("Durum", "Status"), status)
        .reading(t("Güç", "Power"), &b.power_w, |v| {
            format!("{} W", num(format!("{v:.1}")))
        })
        .some(
            if b.status == battery::Status::Charging {
                t("Dolmasına kalan", "Time to full")
            } else {
                t("Kalan süre", "Time remaining")
            },
            b.time_left_secs().map(format_duration),
        );
    let health = Group::new(t("Sağlık", "Health"))
        .reading(t("Şu anki enerji", "Energy now"), &b.energy_now_wh, wh)
        .reading(t("Doluyken", "When full"), &b.energy_full_wh, wh)
        .reading(t("Yeniyken", "When new"), &b.energy_full_design_wh, wh)
        .reading(t("Sağlık", "Health"), &b.health_pct, |v| pct(v.into(), 0))
        .reading(t("Döngü sayısı", "Cycle count"), &b.cycle_count, |n| {
            n.to_string()
        })
        .some(
            t("Pil sayısı", "Batteries"),
            (b.count > 1).then(|| b.count.to_string()),
        );
    let parts: Vec<&str> = [b.model.as_str(), b.technology.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    Detail {
        title: t("Pil", "Battery").into(),
        subtitle: parts.join(" · "),
        graph_title: graph_title.into(),
        series,
        groups: vec![now, health],
        ..Default::default()
    }
}
