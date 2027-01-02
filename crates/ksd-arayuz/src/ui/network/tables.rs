//! Rows of the lists on the network page.

use std::collections::HashMap;
use std::net::SocketAddr;

use ksd_olcum::network::{Connection, NetworkSample, Usage, service_name};
use ksd_olcum::processes::ProcId;
use ksd_teshis::finding::Place;

use super::{Counted, unit_of};
use crate::TableRow;
use crate::lang::{self, num, pct, t};
use crate::monitor::Snapshot;
use crate::ui::confirm::COUNT_SECS;
use crate::ui::errors::when;
use crate::ui::widgets::{format_bps, format_bytes};

const ROWS: usize = 25;
const CONNECTIONS: usize = 60;
/// Less than this is keeping a connection alive, not a transfer.
const TRANSFER_BPS: f64 = 1000.0;
/// Data a program that keeps up does not leave behind.
const WAITING_BYTES: u32 = 16 * 1024;
/// Share of lost or reordered packets that slows a connection down.
const LOSSY: f64 = 0.02;

pub fn comm(pid: u32) -> Option<String> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    Some(s.trim_end().to_string())
}

fn name(id: ProcId, names: &mut HashMap<ProcId, String>) -> String {
    let known = names
        .entry(id)
        .or_insert_with(|| comm(id.pid).unwrap_or_default());
    format!("{known} ({})", id.pid)
}

/// A dash is what has no measurement. A program without a TCP connection has
/// none here, while a quiet connection really carries nothing.
fn speed(bps: f64, tcp_sockets: u32) -> String {
    if tcp_sockets == 0 && bps <= 0.0 {
        "—".into()
    } else {
        format_bps(bps)
    }
}

fn busy(u: &Usage) -> f64 {
    u.rx_bps + u.tx_bps
}

/// The systemd unit behind each name in the list of services.
pub fn units(s: &NetworkSample) -> HashMap<String, (String, bool)> {
    let tcp = s.connections.iter().filter_map(|c| c.cgroup.as_deref());
    let udp = s.udp.iter().filter_map(|u| u.cgroup.as_deref());
    tcp.chain(udp)
        .filter_map(|path| Some((service_name(path)?, unit_of(path)?)))
        .collect()
}

pub fn programs(
    s: &NetworkSample,
    units: &HashMap<String, (String, bool)>,
    origins: &HashMap<String, Option<Vec<String>>>,
) -> (Vec<TableRow>, Vec<Option<Place>>) {
    let mut places = Vec::new();
    let mut rows = Vec::new();
    for (i, svc) in s.services.iter().take(ROWS).enumerate() {
        let unit = units.get(&svc.service);
        let started_by = match unit {
            Some((u, _)) if u.ends_with(".service") => match origins.get(u) {
                Some(Some(by)) if by.is_empty() => t("zamanlayıcısı yok", "no timer").to_string(),
                Some(Some(by)) => by.join(", "),
                Some(None) => t("okunamadı", "could not be read").to_string(),
                None => "…".to_string(),
            },
            Some(_) => t("oturumdaki uygulama", "application in the session").to_string(),
            None => "—".to_string(),
        };
        places.push(unit.map(|(name, user)| Place::Unit {
            name: name.clone(),
            user: *user,
        }));
        rows.push(TableRow {
            id: i as i32,
            a: svc.service.as_str().into(),
            b: speed(svc.usage.rx_bps, svc.usage.tcp_sockets).into(),
            c: speed(svc.usage.tx_bps, svc.usage.tcp_sockets).into(),
            d: svc.usage.tcp_sockets.to_string().into(),
            e: svc.usage.udp_sockets.to_string().into(),
            f: started_by.into(),
            ..Default::default()
        });
    }
    (rows, places)
}

pub fn processes(
    s: &NetworkSample,
    names: &mut HashMap<ProcId, String>,
) -> (Vec<TableRow>, Vec<ProcId>) {
    let mut all: Vec<_> = s
        .processes
        .iter()
        .filter(|(_, u)| u.tcp_sockets > 0 || busy(u) > 0.0)
        .collect();
    all.sort_by(|a, b| busy(b.1).total_cmp(&busy(a.1)).then(a.0.pid.cmp(&b.0.pid)));
    all.truncate(ROWS);
    let mut rows: Vec<TableRow> = all
        .iter()
        .enumerate()
        .map(|(i, (id, u))| TableRow {
            id: i as i32,
            a: name(**id, names).into(),
            b: speed(u.rx_bps, u.tcp_sockets).into(),
            c: speed(u.tx_bps, u.tcp_sockets).into(),
            d: u.tcp_sockets.to_string().into(),
            e: u.udp_sockets.to_string().into(),
            f: if u.udp_sockets > 0 {
                t(
                    "UDP payı ayrıca, ölçülmedi",
                    "UDP share extra, not measured",
                )
                .into()
            } else {
                Default::default()
            },
            ..Default::default()
        })
        .collect();
    if s.unknown_process.tcp_sockets > 0 {
        let u = &s.unknown_process;
        rows.push(TableRow {
            id: -1,
            a: t(
                "Başka kullanıcıların süreçleri (adı okunamıyor)",
                "Processes of other users (names not readable)",
            )
            .into(),
            b: speed(u.rx_bps, u.tcp_sockets).into(),
            c: speed(u.tx_bps, u.tcp_sockets).into(),
            d: u.tcp_sockets.to_string().into(),
            level: 1,
            ..Default::default()
        });
    }
    (rows, all.into_iter().map(|(id, _)| *id).collect())
}

/// What an open UDP socket is probably for. A port is a hint, no proof.
fn purpose(remote: Option<SocketAddr>, local: SocketAddr) -> &'static str {
    match (remote.map(|r| r.port()), local.port()) {
        (Some(443), _) => t("QUIC adayı", "QUIC candidate"),
        (Some(53), _) => t("ad sorgusu (DNS)", "name lookup (DNS)"),
        (_, 41641 | 51820) => t("VPN tüneli", "VPN tunnel"),
        _ => t("başka UDP", "other UDP"),
    }
}

/// Verified numbers first, then every program that could be behind the rest.
pub fn udp(
    s: &NetworkSample,
    names: &mut HashMap<ProcId, String>,
    counted: Option<&Counted>,
) -> Vec<TableRow> {
    let mut rows: Vec<TableRow> = Vec::new();
    for (who, rx, tx) in counted.iter().flat_map(|c| &c.rows) {
        rows.push(TableRow {
            a: who.as_str().into(),
            b: t("doğrulandı", "verified").into(),
            c: format_bps(*rx).into(),
            d: format_bps(*tx).into(),
            level: 3,
            ..Default::default()
        });
    }
    let mut seen: Vec<(String, &'static str, u32)> = Vec::new();
    for u in s.udp.iter().filter(|u| !u.local.ip().is_loopback()) {
        let who = match u.process.get() {
            Some(id) => name(id, names),
            None => match u.cgroup.as_deref().and_then(unit_of) {
                Some((unit, _)) => unit,
                None => continue,
            },
        };
        let what = purpose(u.remote, u.local);
        match seen.iter_mut().find(|x| x.0 == who && x.1 == what) {
            Some(x) => x.2 += 1,
            None => seen.push((who, what, 1)),
        }
    }
    let quic = t("QUIC adayı", "QUIC candidate");
    seen.sort_by(|a, b| (b.1 == quic, b.2, &a.0).cmp(&(a.1 == quic, a.2, &b.0)));
    rows.extend(seen.into_iter().take(ROWS).map(|(who, what, n)| TableRow {
        a: who.into(),
        b: t("aday", "candidate").into(),
        c: "—".into(),
        d: "—".into(),
        e: format!("{what} · {n} {}", t("soket", "sockets")).into(),
        ..Default::default()
    }));
    rows
}

pub fn udp_note(counted: Option<&Counted>) -> String {
    let base = t(
        "Çekirdek UDP baytlarını süreç bazında saymaz. Adayların soketi açıktır; trafiğin onlara ait olduğu kanıtlanmamıştır.",
        "The kernel does not count UDP bytes per process. Candidates hold an open socket; that the traffic is theirs is not proven.",
    );
    let Some(c) = counted else {
        return base.to_string();
    };
    let mut out = format!(
        "{} {} ({COUNT_SECS} {}). ",
        t("Doğrulanan sayılar:", "Verified numbers:"),
        when(c.at),
        t("saniyenin ortalaması", "s average")
    );
    if let Some(share) = c.coverage {
        out += &format!(
            "{} {} {} ",
            t("Aynı sıradaki UDP tahmininin", "They explain"),
            pct((share * 100.0).min(100.0), 0),
            t(
                "kadarını açıklıyor; bilgisayarın kendi içindeki UDP de sayılır.",
                "of the UDP estimate of that time; UDP inside this computer counts too."
            )
        );
    }
    out + base
}

pub fn program_note(snap: &Snapshot) -> String {
    let n = &snap.network;
    if let Some(w) = n.status.why() {
        return w.text(lang::current()).to_string();
    }
    let mut out = t(
        "TCP trafiği, son örnek. Çekirdeğin bağlantı sayaçlarından ölçülür.",
        "TCP traffic, last sample. Measured from the kernel's connection counters.",
    )
    .to_string();
    if n.incomplete {
        out += " ";
        out += t(
            "Çok kısa bağlantıların bir kısmı kaçmış olabilir.",
            "Some very short connections may be missing.",
        );
    }
    out
}

/// What keeps a transfer from being faster, as far as this side can tell.
/// The level is that of a table row.
pub fn limit(c: &Connection) -> (&'static str, i32) {
    let h = &c.health;
    if c.rx_bps + c.tx_bps < TRANSFER_BPS {
        return (t("aktarım yok", "no transfer"), 1);
    }
    if c.tx_bps > c.rx_bps {
        return if h.retransmit_bps > c.tx_bps * LOSSY {
            (t("yolda paket kaybı", "packet loss on the way"), 2)
        } else if h.remote_window_share >= 0.5 {
            (
                t("karşı taraf yavaş alıyor", "the other side reads slowly"),
                0,
            )
        } else if h.send_buffer_share >= 0.5 {
            (t("gönderme arabelleği küçük", "small send buffer"), 0)
        } else if h.app_limited || h.busy_share < 0.5 {
            (
                t(
                    "program daha fazlasını vermiyor",
                    "the program offers no more",
                ),
                0,
            )
        } else {
            (t("ağ yolu", "the network path"), 0)
        };
    }
    if h.unread_bytes >= WAITING_BYTES {
        (t("program yavaş okuyor", "the program reads slowly"), 0)
    } else if h.out_of_order_share >= LOSSY {
        (t("yolda paket kaybı", "packet loss on the way"), 2)
    } else {
        // Both look the same from the receiving end.
        (
            t("uzak sunucu ya da ağ yolu", "remote server or network path"),
            0,
        )
    }
}

fn milliseconds(v: f64) -> String {
    let digits = usize::from(v < 10.0);
    num(format!("{v:.digits$} ms"))
}

pub fn connections(
    s: &NetworkSample,
    names: &mut HashMap<ProcId, String>,
    chosen: Option<(SocketAddr, SocketAddr)>,
) -> (Vec<TableRow>, Vec<(SocketAddr, SocketAddr)>) {
    let mut all: Vec<&Connection> = s.connections.iter().filter(|c| !c.same_host).collect();
    all.sort_by(|a, b| {
        let key = |c: &Connection| c.rx_bps + c.tx_bps;
        key(b)
            .total_cmp(&key(a))
            .then_with(|| (a.remote, a.local).cmp(&(b.remote, b.local)))
    });
    all.truncate(CONNECTIONS);
    let rows = all
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let who = match (c.process.get(), &c.service) {
                (Some(id), _) => name(id, names),
                (None, Some(s)) => s.clone(),
                (None, None) => t("bilinmiyor", "unknown").to_string(),
            };
            let (why, level) = limit(c);
            let h = &c.health;
            TableRow {
                id: i as i32,
                a: c.remote.to_string().into(),
                b: who.into(),
                c: format_bps(c.rx_bps).into(),
                d: format_bps(c.tx_bps).into(),
                e: milliseconds(h.rtt_ms).into(),
                f: if h.queued_bytes.max(h.unread_bytes) <= 1 {
                    // The end of a connection counts as one byte.
                    "—".into()
                } else {
                    format!(
                        "↑ {} · ↓ {}",
                        format_bytes(h.queued_bytes.into()),
                        format_bytes(h.unread_bytes.into())
                    )
                    .into()
                },
                g: why.into(),
                level: if level == 1 { 1 } else { 0 },
                marked: chosen == Some((c.local, c.remote)),
            }
        })
        .collect();
    (rows, all.iter().map(|c| (c.local, c.remote)).collect())
}

pub fn connection_note(snap: &Snapshot) -> String {
    let all = snap.network.connections.iter().filter(|c| !c.same_host);
    let n = all.count();
    let base = t(
        "TCP bağlantısı. \"Kuyruk\": ↑ gönderilmiş ama onaylanmamış, ↓ gelmiş ama programın okumadığı veri. \"Sınırlayan\" bir çıkarımdır.",
        "TCP connections. \"Queue\": ↑ sent but not confirmed, ↓ received but not read by the program. \"Limited by\" is an inference.",
    );
    if n > CONNECTIONS {
        format!(
            "{n} {base} {} {CONNECTIONS} {}",
            t("En yoğun", "The busiest"),
            t("bağlantı gösteriliyor.", "are shown.")
        )
    } else {
        format!("{n} {base}")
    }
}
