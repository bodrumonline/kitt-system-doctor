//! Measurements on the command line. Runs once and exits; only the black box
//! goes on until it is stopped.

mod kutu;
mod plan;
mod rapor;
mod teshis;

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::thread;
use std::time::Duration;

use ksd_olcum::latency;
use ksd_olcum::network::Usage;
use ksd_olcum::processes::{ProcId, ProcessScanner};
use ksd_olcum::reading::{Lang, Reading};
use ksd_olcum::sampler::{Sampler, Snapshot};

const HELP_TR: &str = "\
Kullanım: ksd-cli KOMUT
  teshis [SEÇENEK...]       Yavaşlığın nedenini ara (yaklaşık 12 saniye)
      --belirti internet|fare|donma   Yaşadığınız sorun
      --saat 19:40-19:51              Sorunun yaşandığı aralık
      --hiz-testi-inen MBIT           Hız testinizin indirme sonucu
      --hiz-testi-giden MBIT          Hız testinizin yükleme sonucu
      --sure SANİYE                   Gözlem süresi (varsayılan 8)
      --hedef IPv4                    Gecikmesi ölçülecek internet sunucusu
  rapor [SEÇENEK...]        Sistem raporu oluştur (seçeneksiz: ekrana Markdown)
      --tur tam|sorunlar|ag|donanim|hatalar|cokus|surecler
      --bolumler problems,load,hardware,processes,services,network,errors,crash
      --bicim md|pdf|xlsx|json|txt|ksdreport
      --dosya AD
      --sure SANİYE                   Ortalamalar için ölçüm süresi (3-600)
      --gunluk SAAT                   Günlüğün ne kadar gerisi (varsayılan 24)
      --gecikme                       Yönlendirici, DNS ve internet gecikmesini de ölç
      --yapay-zeka                    Başına inceleme talebini ekle (yalnızca md ya da txt)
      --anonim-degil                  Adları ve adresleri değiştirmeden yaz
      --karsilastir ÖNCE.json SONRA.json
  plan DOSYA|-              Çözüm planını denetle ve ne yapacağını göster; hiçbir şeyi değiştirmez
      --talep [--dosya AD] [--anonim-degil]   Yapay zekâya verilecek çözüm talebini yaz
      --sema                          Planın JSON şeması
      --ornek                         Örnek plan
  kara-kutu KOMUT           Çöküş öncesini kaydeden isteğe bağlı kaydedici (varsayılan olarak kapalı)
      durum                           Çalışıyor mu, hangi kayıtlar var
      baslat | durdur                 Pencere kapalıyken de çalışan kaydediciyi başlat, durdur
      otomatik-ac | otomatik-kapat    Oturum açılışında kendiliğinden başlasın, başlamasın
      calis [--sure SANİYE] [--klasor KLASÖR]   Bu uçbirimde, Ctrl+C'ye kadar kaydet
  udp [SANİYE]              UDP/QUIC trafiğini süreç bazında say (yönetici yetkisi ister)
  ozet                      Sistem, GPU, disk ve ağ durumu
  ag [SANİYE]               Hizmet, süreç ve bağlantı bazında TCP kullanımı
  gecikme [IPv4] [ADET]     Yanıt süresi (varsayılan: ağ geçidi, 10 deneme)
  izle MS ADET [PID...]     Ham ölçüm satırları (sınama için)
  --version, --help";
const HELP_EN: &str = "\
Usage: ksd-cli COMMAND
  diagnose [OPTION...]      Find out why it is slow (about 12 seconds)
      --symptom internet|mouse|freeze   What you noticed
      --time 19:40-19:51                When it happened
      --speed-down MBIT                 Download result of your speed test
      --speed-up MBIT                   Upload result of your speed test
      --seconds SECONDS                 Observation time (default 8)
      --target IPv4                     Internet server to measure latency to
  report [OPTION...]        Make a system report (no options: Markdown on the screen)
      --kind full|problems|network|hardware|errors|crash|software
      --sections problems,load,hardware,processes,services,network,errors,crash
      --format md|pdf|xlsx|json|txt|ksdreport
      --file NAME
      --seconds SECONDS                 Time to measure averages over (3-600)
      --log HOURS                       How far back to read the log (default 24)
      --latency                         Also measure the delay to router, DNS and internet
      --for-ai                          Put the request for a review in front (md or txt only)
      --not-anonymous                   Leave names and addresses as they are
      --compare BEFORE.json AFTER.json
  plan FILE|-               Check a repair plan and show what it would do; changes nothing
      --request [--file NAME] [--not-anonymous]   Write the request for an assistant
      --schema                          JSON schema of a plan
      --example                         Example of a plan
  black-box COMMAND         Optional recorder of what precedes a crash (off by default)
      status                          Whether it runs, and which recordings there are
      start | stop                    Start or stop the recorder that also runs without the window
      enable | disable                Start it by itself at every login, or no longer
      run [--seconds SECONDS] [--folder FOLDER]   Record in this terminal until Ctrl+C
  udp [SECONDS]             Count UDP/QUIC traffic by process (needs administrator rights)
  summary                   System, GPU, disk and network state
  network [SECONDS]         TCP usage by service, process and connection
  latency [IPv4] [COUNT]    Round-trip time (default: gateway, 10 probes)
  watch MS COUNT [PID...]   Raw measurement lines (for tests)
  --version, --help";

fn main() -> ExitCode {
    let lang = Lang::from_env();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let number = |i: usize, default: u64| arg(i).map_or(Some(default), |v| v.parse().ok());
    let done = match arg(0) {
        Some("teshis" | "diagnose") => teshis::options(&args[1..]).map(|o| teshis::run(lang, &o)),
        Some("rapor" | "report") => rapor::order(&args[1..]).map(|o| rapor::run(lang, &o)),
        Some("plan") => plan::order(&args[1..]).map(|o| plan::run(lang, &o)),
        Some("kara-kutu" | "black-box") => kutu::order(&args[1..]).map(|o| kutu::run(lang, &o)),
        Some("udp") => number(1, 5)
            .filter(|s| (1..=60).contains(s))
            .map(|s| teshis::udp(lang, s as u32)),
        Some("ozet" | "summary") => Some(summary(lang)),
        Some("ag" | "network") => number(1, 2)
            .filter(|s| *s > 0)
            .map(|s| network(lang, Duration::from_secs(s))),
        Some("gecikme" | "latency") => {
            let target = arg(1).map(|a| a.parse::<Ipv4Addr>());
            match (target, number(2, 10)) {
                (Some(Err(_)), _) | (_, None) => None,
                (t, Some(n)) => Some(ping(lang, t.and_then(Result::ok), n as u32)),
            }
        }
        Some("izle" | "watch") => match (number(1, 1000), number(2, 5)) {
            (Some(ms), Some(n)) => {
                let pids: Vec<u32> = args.iter().skip(3).filter_map(|a| a.parse().ok()).collect();
                Some(watch(ms, n, &pids))
            }
            _ => None,
        },
        Some("--version" | "-V") => {
            println!("KITT System Doctor {}", env!("CARGO_PKG_VERSION"));
            Some(ExitCode::SUCCESS)
        }
        Some("--help" | "-h") => {
            println!("{}", pick(lang, HELP_TR, HELP_EN));
            Some(ExitCode::SUCCESS)
        }
        _ => None,
    };
    done.unwrap_or_else(|| {
        eprintln!("{}", pick(lang, HELP_TR, HELP_EN));
        ExitCode::from(2)
    })
}

fn pick(lang: Lang, tr: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Tr => tr,
        Lang::En => en,
    }
}

fn show<T: Copy>(lang: Lang, r: &Reading<T>, f: impl Fn(T) -> String) -> String {
    match r {
        Reading::Value { value, .. } => f(*value),
        Reading::Unmeasured(w) => {
            format!(
                "{} ({})",
                pick(lang, "ölçülemedi", "unmeasured"),
                w.text(lang)
            )
        }
    }
}

fn mib(bytes: u64) -> String {
    format!("{:.0} MiB", bytes as f64 / 1_048_576.0)
}

/// Network speed in the unit providers advertise.
fn mbit(bytes_per_sec: f64) -> String {
    format!("{:.2} Mbit/s", bytes_per_sec * 8.0 / 1e6)
}

fn start(ms: u64) -> Sampler {
    let on = |v| Arc::new(AtomicBool::new(v));
    Sampler::start(Arc::new(AtomicU64::new(ms)), on(false), on(true))
}

fn next(sampler: &Sampler, previous: &Arc<Snapshot>) -> Arc<Snapshot> {
    loop {
        thread::sleep(Duration::from_millis(5));
        let s = sampler.snapshot();
        if !Arc::ptr_eq(&s, previous) {
            return s;
        }
    }
}

fn summary(lang: Lang) -> ExitCode {
    let t = |tr, en| pick(lang, tr, en);
    let sampler = start(1000);
    sampler.set_sensors_active(true);
    let first = next(&sampler, &sampler.snapshot());
    let s = next(&sampler, &first);
    let y = &s.system;
    println!(
        "CPU      {} | {:.0}% | {} | {}",
        y.cpu_brand,
        y.cpu_total,
        show(lang, &y.cpu_freq_mhz, |v| format!("{v} MHz")),
        show(lang, &y.cpu_temp_c, |v| format!("{v:.0} °C")),
    );
    println!(
        "{}   {} / {} ({:.0}%)",
        t("Bellek", "Memory"),
        mib(y.ram_used),
        mib(y.ram_total),
        y.ram_used_pct
    );
    for g in &s.gpus {
        println!("GPU      {}", g.name);
        println!(
            "  {}  {}",
            t("yük      ", "load     "),
            show(lang, &g.util_pct, |v| format!("{v:.0}%"))
        );
        println!(
            "  VRAM       {} / {}",
            show(lang, &g.mem_used, mib),
            show(lang, &g.mem_total, mib)
        );
        println!(
            "  {}  {}",
            t("sıcaklık ", "temp     "),
            show(lang, &g.temp_c, |v| format!("{v:.0} °C"))
        );
        println!(
            "  {}  {}",
            t("güç      ", "power    "),
            show(lang, &g.power_w, |v| format!("{v:.1} W"))
        );
        println!(
            "  {}  {} / {}",
            t("saat     ", "clocks   "),
            show(lang, &g.clock_mhz, |v| format!("{v} MHz")),
            show(lang, &g.mem_clock_mhz, |v| format!("{v} MHz"))
        );
    }
    for d in &y.disks {
        println!(
            "Disk     {} | {} {} | {} {} | {}",
            d.name,
            t("okuma", "read"),
            show(lang, &d.read_bps, |v| format!("{:.1} MB/s", v / 1e6)),
            t("yazma", "write"),
            show(lang, &d.write_bps, |v| format!("{:.1} MB/s", v / 1e6)),
            show(lang, &d.temp_c, |v| format!("{v:.0} °C"))
        );
    }
    for n in &y.nets {
        println!(
            "{}       {} | ↓ {} | ↑ {}",
            t("Ağ", "Net"),
            n.name,
            mbit(n.rx_bps),
            mbit(n.tx_bps)
        );
        if let Some(w) = &n.wifi {
            let mbps = |v: f32| format!("{v:.1} Mbit/s");
            println!(
                "  {}  {}",
                t("sinyal        ", "signal        "),
                show(lang, &w.signal_dbm, |v| format!("{v:.0} dBm"))
            );
            println!(
                "  {}  {} / {}",
                t("kanal         ", "channel       "),
                show(lang, &w.frequency_mhz, |v| format!("{v} MHz")),
                show(lang, &w.width_mhz, |v| format!("{v} MHz"))
            );
            println!(
                "  {}  ↓ {} | ↑ {}",
                t("bağlantı hızı ", "link rate     "),
                show(lang, &w.rx_link_mbps, mbps),
                show(lang, &w.tx_link_mbps, mbps)
            );
            println!(
                "  {}  {}",
                t("güç tasarrufu ", "power saving  "),
                show(lang, &w.power_save, |on| if on {
                    t("açık", "on")
                } else {
                    t("kapalı", "off")
                }
                .into())
            );
        }
    }
    ExitCode::SUCCESS
}

fn network(lang: Lang, time: Duration) -> ExitCode {
    let t = |tr, en| pick(lang, tr, en);
    let sampler = start(time.as_millis() as u64);
    sampler.set_network_active(true);
    let first = next(&sampler, &sampler.snapshot());
    let s = next(&sampler, &first);
    let n = &s.network;
    if let Some(why) = n.status.why() {
        eprintln!(
            "{}: {}",
            t("Ağ ölçülemedi", "Network unmeasured"),
            why.text(lang)
        );
        return ExitCode::FAILURE;
    }
    let names: HashMap<ProcId, String> = ProcessScanner::new()
        .scan(false)
        .into_iter()
        .map(|p| (p.id(), p.name))
        .collect();
    let name = |id: ProcId| {
        format!(
            "{} ({})",
            names.get(&id).map_or("?", String::as_str),
            id.pid
        )
    };
    let line = |who: &str, u: &Usage| {
        let udp = if u.udp_sockets > 0 { " + UDP" } else { "" };
        println!(
            "  ↓ {:>14}  ↑ {:>14}  {who}{udp}",
            mbit(u.rx_bps),
            mbit(u.tx_bps)
        );
    };
    let busy = |u: &Usage| u.rx_bps + u.tx_bps;

    println!("{}", t("Bağlantı (tüm trafik)", "Link (all traffic)"));
    for i in s.system.nets.iter().filter(|i| i.rx_bps + i.tx_bps > 0.0) {
        println!(
            "  ↓ {:>14}  ↑ {:>14}  {}",
            mbit(i.rx_bps),
            mbit(i.tx_bps),
            i.name
        );
    }
    println!("{}", t("Tüm TCP", "All TCP"));
    line("", &n.tcp);
    println!("{}", t("Hizmetler", "Services"));
    for s in n.services.iter().filter(|s| busy(&s.usage) > 0.0).take(10) {
        line(&s.service, &s.usage);
    }
    println!("{}", t("Süreçler", "Processes"));
    let mut procs: Vec<_> = n.processes.iter().filter(|(_, u)| busy(u) > 0.0).collect();
    procs.sort_by(|a, b| busy(b.1).total_cmp(&busy(a.1)));
    for (id, u) in procs.into_iter().take(10) {
        line(&name(*id), u);
    }
    if busy(&n.unknown_process) > 0.0 {
        line(
            t("süreci okunamayan", "process not readable"),
            &n.unknown_process,
        );
    }
    println!("{}", t("Bağlantılar", "Connections"));
    let mut conns: Vec<_> = n
        .connections
        .iter()
        .filter(|c| !c.same_host && c.rx_bps + c.tx_bps > 0.0)
        .collect();
    conns.sort_by(|a, b| (b.rx_bps + b.tx_bps).total_cmp(&(a.rx_bps + a.tx_bps)));
    for c in conns.into_iter().take(10) {
        let h = &c.health;
        println!(
            "  ↓ {:>14}  ↑ {:>14}  {}  {}",
            mbit(c.rx_bps),
            mbit(c.tx_bps),
            c.remote,
            show(lang, &c.process, name)
        );
        println!(
            "      RTT {:.1} ms ({} {:.1}) | {} {} | {} {:.0}% | {} {:.0}% | {} {:.0}%",
            h.rtt_ms,
            t("en düşük", "lowest"),
            h.min_rtt_ms,
            t("yeniden gönderim", "retransmits"),
            mbit(h.retransmit_bps),
            t("gönderim meşgul", "send busy"),
            h.busy_share * 100.0,
            t("karşı pencere", "remote window"),
            h.remote_window_share * 100.0,
            t("gönderim tamponu", "send buffer"),
            h.send_buffer_share * 100.0
        );
    }
    println!(
        "{}",
        t(
            "Not: çekirdek UDP/QUIC baytlarını süreç bazında saymaz; \"+ UDP\" değerleri alt sınırdır.",
            "Note: the kernel does not count UDP/QUIC bytes per process; \"+ UDP\" rows are lower bounds."
        )
    );
    if n.incomplete {
        println!(
            "{}",
            t(
                "Not: kısa bağlantılar eksik olabilir.",
                "Note: short connections may be missing."
            )
        );
    }
    ExitCode::SUCCESS
}

fn ping(lang: Lang, target: Option<Ipv4Addr>, count: u32) -> ExitCode {
    let t = |tr, en| pick(lang, tr, en);
    let Some(target) = target.or_else(|| latency::default_gateway().map(|(ip, _)| ip)) else {
        eprintln!("{}", t("Ağ geçidi bulunamadı.", "No gateway found."));
        return ExitCode::FAILURE;
    };
    match latency::ping(target, count, Duration::from_millis(200)) {
        Ok(Some(l)) => {
            println!(
                "{target}: {} {:.2} ms | {} {:.2} ms | {} {:.2} ms | {} {}/{}",
                t("en düşük", "min"),
                l.min_ms,
                t("ortanca", "median"),
                l.median_ms,
                t("en yüksek", "max"),
                l.max_ms,
                t("yanıt", "replies"),
                l.received,
                l.sent
            );
            ExitCode::SUCCESS
        }
        Ok(None) => {
            println!(
                "{target}: {}",
                t(
                    "yanıt yok (ICMP kapalı olabilir)",
                    "no reply (ICMP may be blocked)"
                )
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("{target}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn watch(ms: u64, count: u64, pids: &[u32]) -> ExitCode {
    let sampler = start(ms);
    sampler.set_processes_active(true);
    sampler.set_sensors_active(true);
    // The first snapshot has no rates yet.
    let mut s = next(&sampler, &sampler.snapshot());
    let raw = |r: &Reading<f64>| r.get().map_or("-".into(), |v| format!("{v:.0}"));
    for _ in 0..count {
        s = next(&sampler, &s);
        for g in &s.gpus {
            println!(
                "gpu name={:?} util={:?} vram={:?} temp={:?} power={:?} clock={:?} why={:?}",
                g.name,
                g.util_pct.get(),
                g.mem_used.get(),
                g.temp_c.get(),
                g.power_w.get(),
                g.clock_mhz.get(),
                g.util_pct.why()
            );
        }
        for d in &s.system.disks {
            println!(
                "disk name={} read={} write={}",
                d.name,
                raw(&d.read_bps),
                raw(&d.write_bps)
            );
        }
        for n in &s.system.nets {
            println!("net name={} rx={:.0} tx={:.0}", n.name, n.rx_bps, n.tx_bps);
        }
        for p in s.processes.iter().filter(|p| pids.contains(&p.pid)) {
            println!(
                "proc pid={} cpu={:?} rss={} read={} write={} rx={} tx={} udp={}",
                p.pid,
                p.cpu_pct.get(),
                p.mem_bytes,
                raw(&p.disk_read_bps),
                raw(&p.disk_write_bps),
                raw(&p.net_rx_bps),
                raw(&p.net_tx_bps),
                p.net_partial
            );
        }
        println!("--");
    }
    ExitCode::SUCCESS
}
