//! Groups of values on the network page.

use ksd_eylem::speed::{Delays, Direction, Outcome};
use ksd_olcum::latency::Latency;
use ksd_olcum::links::{Kind, Link};
use ksd_olcum::network::Connection;
use ksd_olcum::reading::Why;
use ksd_olcum::route;
use ksd_olcum::udp::Rates;
use ksd_olcum::wifi::WifiInfo;

use super::{Probe, State, mbit, tables};
use crate::TableRow;
use crate::lang::{self, num, pct, t};
use crate::monitor::Snapshot;
use crate::settings::Line;
use crate::ui::errors::when;
use crate::ui::groups::Group;
use crate::ui::widgets::{format_bps, format_bytes, format_duration};

/// A router in the same home answers faster than this.
const SLOW_ROUTER_MS: f64 = 20.0;
/// Extra waiting under load that calls and games do not notice, and that
/// everybody does.
const NOTICED_MS: f64 = 30.0;
const HIGH_MS: f64 = 100.0;

fn ms(v: f64) -> String {
    let digits = usize::from(v < 100.0);
    num(format!("{v:.digits$} ms"))
}

/// A remainder within the error of measurement is dropped, which does not make
/// it a measured zero.
pub(super) fn estimate(r: Rates) -> String {
    let one = |bps: f64| {
        if bps > 0.0 {
            format_bps(bps)
        } else {
            "~0".to_string()
        }
    };
    format!("↓ {}   ↑ {}", one(r.rx_bps), one(r.tx_bps))
}

fn both(r: Rates) -> String {
    format!("↓ {}   ↑ {}", format_bps(r.rx_bps), format_bps(r.tx_bps))
}

/// Channel number and band as routers name them.
fn channel(mhz: u32) -> String {
    let (band, n) = match mhz {
        2484 => ("2.4", 14),
        2412..=2472 => ("2.4", (mhz - 2407) / 5),
        5955..=7115 => ("6", (mhz - 5950) / 5),
        5160..=5885 => ("5", (mhz - 5000) / 5),
        _ => return format!("{mhz} MHz"),
    };
    format!(
        "{mhz} MHz · {} {n} · {} GHz",
        t("kanal", "channel"),
        num(band.to_string())
    )
}

fn wifi(name: &str, w: &WifiInfo) -> Group {
    Group::new(format!("Wi-Fi · {name}"))
        .reading(t("Sinyal", "Signal"), &w.signal_dbm, |v| {
            match w.quality_pct.get() {
                Some(q) => format!("{v:.0} dBm · {} {}", t("kalite", "quality"), pct(q.into(), 0)),
                None => format!("{v:.0} dBm"),
            }
        })
        .warn_if(w.signal_dbm.get().is_some_and(|v| v <= -75.0))
        .reading(t("Frekans", "Frequency"), &w.frequency_mhz, channel)
        .reading(t("Kanal genişliği", "Channel width"), &w.width_mhz, |v| {
            format!("{v} MHz")
        })
        .reading(
            t("Bağlantı hızı, alma", "Link rate, receiving"),
            &w.rx_link_mbps,
            |v| format!("{v:.0} Mbit/s"),
        )
        .reading(
            t("Bağlantı hızı, gönderme", "Link rate, sending"),
            &w.tx_link_mbps,
            |v| format!("{v:.0} Mbit/s"),
        )
        .reading(t("Güç tasarrufu", "Power saving"), &w.power_save, |v| {
            if v {
                t("açık; gecikmeyi artırabilir", "on; can add delay").into()
            } else {
                t("kapalı", "off").into()
            }
        })
        .warn_if(w.power_save.get() == Some(true))
        .reading(t("Bağlı kalma süresi", "Connected for"), &w.connected_secs, |v| {
            format_duration(v.into())
        })
        .note(t(
            "Bağlantı hızı telsizin anlaştığı en yüksek hızdır; gerçek aktarım bunun yaklaşık yarısıdır.",
            "The link rate is the highest rate the radios agreed on; real transfers reach about half of it.",
        ))
}

fn lost(g: Group, l: &Link) -> Group {
    let c = &l.counters;
    let errors = c.rx_errors + c.tx_errors + c.carrier_lost;
    g.row(
        t("Hata / atılan paket", "Errors / dropped packets"),
        format!("{errors} / {}", c.rx_dropped + c.tx_dropped),
    )
    .warn_if(errors > 0)
}

fn addresses(g: Group, l: &Link) -> Group {
    let own: Vec<String> = l
        .addresses
        .iter()
        .filter(|a| !matches!(a, std::net::IpAddr::V6(a) if a.is_unicast_link_local()))
        .take(2)
        .map(ToString::to_string)
        .collect();
    if own.is_empty() {
        g
    } else {
        g.row(t("Yerel adres", "Local address"), own.join(", "))
    }
}

fn ethernet(l: &Link) -> Group {
    let g = Group::new(format!("Ethernet · {}", l.name));
    if !l.connected {
        return g.unknown(
            t("Durum", "State"),
            t(
                "kablo takılı değil ya da karşı uç kapalı",
                "no cable, or the other end is off",
            ),
        );
    }
    let g = g
        .row(t("Durum", "State"), t("bağlı", "connected"))
        .some(
            t("Anlaşılan hız", "Agreed speed"),
            l.speed_mbps.map(|s| format!("{s} Mbit/s")),
        )
        // Worn or four-wire cables fall back to this.
        .warn_if(l.speed_mbps.is_some_and(|s| s <= 100))
        .some(
            t("Çift yönlü", "Duplex"),
            l.full_duplex.map(|f| {
                if f {
                    t("tam", "full")
                } else {
                    t("yarım; yavaşlatır", "half; slows down")
                }
            }),
        )
        .warn_if(l.full_duplex == Some(false));
    lost(addresses(g, l), l)
}

fn tunnels(state: &State, all: &[Link]) -> Group {
    let mut g = Group::new(t("VPN ve Tailscale", "VPN and Tailscale"));
    for l in all.iter().filter(|l| l.kind == Kind::Tunnel) {
        g = if l.connected {
            g.row(
                &l.name,
                both(Rates {
                    rx_bps: l.rx_bps,
                    tx_bps: l.tx_bps,
                }),
            )
        } else {
            g.unknown(&l.name, t("bağlı değil", "not connected"))
        };
    }
    match &state.tailscale {
        Some(Ok(s)) => {
            g = g.row(
                t("Tailscale çıkış düğümü", "Tailscale exit node"),
                s.exit_node
                    .clone()
                    .unwrap_or_else(|| t("kullanılmıyor", "not in use").into()),
            );
            for p in &s.active {
                g = match &p.relay {
                    Some(r) => g
                        .row(
                            &p.name,
                            format!(
                                "{} ({r})",
                                t("aktarma sunucusu üzerinden", "through a relay")
                            ),
                        )
                        .warn_if(true),
                    None => g.row(&p.name, t("doğrudan bağlantı", "direct connection")),
                };
            }
        }
        Some(Err(Why::NotReported)) | None => {}
        Some(Err(w)) => g = g.unknown("Tailscale", w.text(lang::current())),
    }
    if g.is_empty() {
        return g;
    }
    g.note(t(
        "Tünel trafiği gerçek bağlantıdan da geçer; toplama iki kez katılmaz.",
        "Tunnel traffic also crosses a real link; it is not added twice.",
    ))
}

/// Middle answer time of the open connections to the internet.
fn seen_delay(snap: &Snapshot) -> Option<(f64, usize)> {
    let mut all: Vec<f64> = snap
        .network
        .connections
        .iter()
        .filter(|c| !c.same_host && c.health.rtt_ms > 0.0)
        .filter(|c| match c.remote.ip() {
            std::net::IpAddr::V4(a) => route::is_public(a),
            std::net::IpAddr::V6(a) => !a.is_unicast_link_local() && !a.is_unique_local(),
        })
        .map(|c| c.health.rtt_ms)
        .collect();
    all.sort_by(f64::total_cmp);
    Some((*all.get(all.len() / 2)?, all.len()))
}

fn share(g: Group, label: &str, bps: f64, line: Option<f64>) -> Group {
    match line.filter(|l| *l > 0.0) {
        Some(l) => g
            .row(
                label,
                format!("{} · {} / {}", pct(bps / l * 100.0, 0), mbit(bps), mbit(l)),
            )
            .warn_if(bps >= l * 0.85),
        None => g,
    }
}

pub fn overview(state: &State, snap: &Snapshot, line: Line, link: usize) -> Vec<Group> {
    let net = snap.system.nets.get(link);
    let (rx, tx) = net.map_or((0.0, 0.0), |n| (n.rx_bps, n.tx_bps));
    let now = Group::new(t("Şu an", "Now"))
        .row(t("İndirme", "Download"), format_bps(rx))
        .row(t("Yükleme", "Upload"), format_bps(tx));
    let now = share(
        now,
        t("Hattın dolan kısmı, indirme", "Line in use, download"),
        rx,
        line.down,
    );
    let now = share(
        now,
        t("Hattın dolan kısmı, yükleme", "Line in use, upload"),
        tx,
        line.up,
    )
    .some(
        t("Açılıştan beri", "Since start-up"),
        net.map(|n| {
            format!(
                "↓ {}   ↑ {}",
                format_bytes(n.rx_total),
                format_bytes(n.tx_total)
            )
        }),
    );
    let now = match seen_delay(snap) {
        Some((v, n)) => now.row(
            t("Bağlantıların yanıt süresi", "Answer time of connections"),
            format!(
                "{} ({n} {})",
                ms(v),
                t("bağlantının ortancası", "connections, median")
            ),
        ),
        None => now,
    };

    let s = &snap.split;
    let protocols = Group::new(t("Protokole göre trafik", "Traffic by protocol"));
    let protocols = match snap.network.status.why() {
        Some(w) => protocols.unknown("TCP", w.text(lang::current())),
        None => protocols
            .row(t("TCP · ölçüldü", "TCP · measured"), both(s.tcp))
            .row(
                t("UDP ve QUIC · tahmin", "UDP and QUIC · estimate"),
                estimate(s.udp),
            )
            .row(
                t("Ölçülemeyen", "Cannot be told"),
                estimate(s.other),
            )
            .note(t(
                "Bütün gerçek bağlantıların toplamı. UDP tahmini, TCP'nin açıklamadığı kısımdır ve UDP paket sayacıyla sınanır. ~0, farkın ölçüm payından küçük olduğunu söyler. Ölçülemeyen kısım kapsayıcı, sanal makine ya da başka protokol trafiğidir.",
                "Sum of all real links. The UDP estimate is what TCP does not explain, checked against the UDP packet counter. ~0 means a difference smaller than the error of measurement. What cannot be told is traffic of containers, virtual machines or other protocols.",
            )),
    };

    let mut out = vec![now, protocols];
    for n in &snap.system.nets {
        if let Some(w) = &n.wifi {
            let g = wifi(&n.name, w);
            out.push(match snap.links.iter().find(|l| l.name == n.name) {
                Some(l) => lost(addresses(g, l), l),
                None => g,
            });
        }
    }
    out.push(tunnels(state, &snap.links));
    let wired = |l: &&Link| matches!(l.kind, Kind::Ethernet | Kind::Mobile);
    out.extend(snap.links.iter().filter(wired).map(ethernet));
    let mut other = Group::new(t(
        "Sanal ağlar (kapsayıcı, sanal makine)",
        "Virtual networks (containers, virtual machines)",
    ));
    for l in snap.links.iter().filter(|l| l.kind == Kind::Virtual) {
        other = if l.connected {
            other.row(
                &l.name,
                both(Rates {
                    rx_bps: l.rx_bps,
                    tx_bps: l.tx_bps,
                }),
            )
        } else {
            other.unknown(&l.name, t("kullanılmıyor", "not in use"))
        };
    }
    out.push(other);
    out
}

fn latency(title: String, r: &Result<Latency, Why>, high_ms: f64) -> Group {
    let g = Group::new(title);
    match r {
        Err(Why::TimedOut) => g
            .row(
                t("Yanıt", "Answer"),
                t("hiç yanıt gelmedi", "no answer at all"),
            )
            .warn_if(true)
            .note(t(
                "Bazı yönlendirici ve sunucular bu isteğe bilerek yanıt vermez; tek başına arıza değildir.",
                "Some routers and servers ignore such requests on purpose; that is no fault by itself.",
            )),
        Err(w) => g.unknown(t("Yanıt", "Answer"), w.text(lang::current())),
        Ok(l) => g
            .row(t("Olağan yanıt süresi", "Usual answer time"), ms(l.median_ms))
            .warn_if(l.median_ms >= high_ms)
            .row(
                t("En hızlı / en yavaş", "Fastest / slowest"),
                format!("{} / {}", ms(l.min_ms), ms(l.max_ms)),
            )
            .row(
                t("Gecikme değişkenliği (jitter)", "Variation (jitter)"),
                ms(l.jitter_ms),
            )
            .warn_if(l.jitter_ms >= NOTICED_MS)
            .row(
                t("Paket kaybı", "Packet loss"),
                format!(
                    "{} ({}/{})",
                    pct(l.loss() * 100.0, 0),
                    l.sent.saturating_sub(l.received),
                    l.sent
                ),
            )
            .judged(Some(l.loss() > 0.0)),
    }
}

pub fn delays(probe: Option<&Probe>, snap: &Snapshot) -> Vec<Group> {
    let mut out = Vec::new();
    if let Some(p) = probe {
        match &p.router {
            Some((a, r)) => out.push(latency(
                format!(
                    "{} ({a})",
                    t("Yerel ağ · yönlendirici", "Local network · router")
                ),
                r,
                SLOW_ROUTER_MS,
            )),
            None => out.push(
                Group::new(t("Yerel ağ · yönlendirici", "Local network · router")).unknown(
                    t("Yanıt", "Answer"),
                    t("varsayılan ağ geçidi yok", "no default gateway"),
                ),
            ),
        }
        match &p.internet {
            Some((a, r)) => out.push(latency(
                format!("{} ({a})", t("İnternet · sunucu", "Internet · server")),
                r,
                150.0,
            )),
            None => out.push(
                Group::new(t("İnternet · sunucu", "Internet · server")).unknown(
                    t("Yanıt", "Answer"),
                    t(
                        "şu anda bağlı olunan bir sunucu yok",
                        "no server is connected right now",
                    ),
                ),
            ),
        }
        if let (Some((_, Ok(near))), Some((_, Ok(far)))) = (&p.router, &p.internet) {
            out.push(meaning(near, far));
        }
    }
    let seen = Group::new(t(
        "Açık bağlantılardan okunan",
        "Read from open connections",
    ));
    out.push(match seen_delay(snap) {
        Some((v, n)) => seen
            .row(t("Ortanca yanıt süresi", "Median answer time"), ms(v))
            .row(t("Bağlantı sayısı", "Connections"), n.to_string())
            .note(t(
                "Çekirdeğin kendi ölçümü; bunun için paket gönderilmez.",
                "Measured by the kernel anyway; no packet is sent for it.",
            )),
        None => seen.unknown(
            t("Ortanca yanıt süresi", "Median answer time"),
            t(
                "açık internet bağlantısı yok",
                "no open internet connection",
            ),
        ),
    });
    out
}

/// Where the waiting arises. Compares two series taken at the same time.
fn meaning(near: &Latency, far: &Latency) -> Group {
    let g = Group::new(t("Yorum", "Reading"));
    let beyond = (far.median_ms - near.median_ms).max(0.0);
    let g = g
        .row(
            t(
                "Bilgisayar ile yönlendirici arası",
                "This computer to router",
            ),
            ms(near.median_ms),
        )
        .row(
            t("Yönlendiriciden sonrası", "Beyond the router"),
            ms(beyond),
        );
    g.note(if near.loss() > 0.0 || near.median_ms >= SLOW_ROUTER_MS {
        t(
            "Gecikme ya da kayıp daha yönlendiriciye varmadan başlıyor: Wi-Fi, kablo ya da yönlendiricinin kendisi.",
            "Delay or loss begins before the router: Wi-Fi, the cable or the router itself.",
        )
    } else if far.loss() > 0.0 || beyond >= 150.0 {
        t(
            "Yerel ağ hızlı; gecikme ya da kayıp yönlendiriciden sonra, hatta veya uzak sunucuda.",
            "The local network is fast; delay or loss lies beyond the router, on the line or at the server.",
        )
    } else {
        t(
            "Bu ölçümde yerel ağda da internette de belirgin gecikme ya da kayıp yok.",
            "This measurement shows no notable delay or loss, neither locally nor on the internet.",
        )
    })
}

pub fn probe_note(probe: Option<&Probe>) -> String {
    match probe {
        None => t(
            "Yönlendiriciye ve şu anda zaten bağlı olduğunuz bir sunucuya 20'şer küçük paket, ad sunucularına 5'er sorgu gönderir. Birkaç kilobayt tutar.",
            "Sends 20 small packets each to the router and to a server you are connected to anyway, and 5 questions to each name server. A few kilobytes in all.",
        )
        .to_string(),
        Some(p) => format!("{} {}", t("Son ölçüm:", "Last measurement:"), when(p.at)),
    }
}

pub fn dns_rows(probe: Option<&Probe>) -> Vec<TableRow> {
    let rows = probe.iter().flat_map(|p| &p.dns);
    rows.map(|r| match r {
        Ok(d) => {
            let (state, level) = if d.answered == 0 {
                (t("yanıt yok", "no answer"), 2)
            } else if d.refused > 0 {
                (t("hata döndürüyor", "answers with errors"), 2)
            } else if d.answered < d.sent {
                (t("bazı sorgular yanıtsız", "some questions unanswered"), 2)
            } else if d.median_ms.is_some_and(|v| v >= 100.0) {
                (t("yavaş", "slow"), 2)
            } else {
                (t("çalışıyor", "works"), 3)
            };
            TableRow {
                a: d.address.to_string().into(),
                b: state.into(),
                c: d.median_ms.map_or("—".into(), ms).into(),
                d: format!("{}/{}", d.answered, d.sent).into(),
                level,
                ..Default::default()
            }
        }
        Err((a, w)) => TableRow {
            a: a.to_string().into(),
            b: w.text(lang::current()).into(),
            c: "—".into(),
            level: 1,
            ..Default::default()
        },
    })
    .collect()
}

pub fn connection(state: &State, c: Option<&Connection>, snap: &Snapshot) -> Vec<Group> {
    let Some((_, remote)) = state.chosen else {
        return Vec::new();
    };
    let g = Group::new(format!(
        "{} {remote}",
        t("Seçilen bağlantı:", "Chosen connection:")
    ));
    let first = match c {
        None => g.note(t(
            "Bu bağlantı artık açık değil.",
            "This connection is no longer open.",
        )),
        Some(c) => {
            let h = &c.health;
            let waiting = (h.rtt_ms - h.min_rtt_ms).max(0.0);
            let through = snap
                .links
                .iter()
                .find(|l| l.addresses.contains(&c.local.ip()))
                .map(|l| l.name.clone());
            g.some(t("Kullandığı bağlantı", "Goes through"), through)
                .row(
                    t("Hız", "Speed"),
                    both(Rates {
                        rx_bps: c.rx_bps,
                        tx_bps: c.tx_bps,
                    }),
                )
                .row(
                    t("Yanıt süresi / en iyisi", "Answer time / best"),
                    format!("{} / {}", ms(h.rtt_ms), ms(h.min_rtt_ms)),
                )
                .row(t("Kuyrukta bekleme", "Waiting in queues"), ms(waiting))
                .warn_if(waiting >= HIGH_MS)
                .row(
                    t("Yeniden gönderilen", "Sent again"),
                    format_bps(h.retransmit_bps),
                )
                .row(
                    t("Sırası bozuk gelen", "Arrived out of order"),
                    pct(h.out_of_order_share * 100.0, 1),
                )
                .row(
                    t("Gönderim kuyruğu", "Send queue"),
                    format!(
                        "{} ({} {})",
                        format_bytes(h.queued_bytes.into()),
                        t("henüz çıkmamış", "not sent yet"),
                        format_bytes(h.unsent_bytes.into())
                    ),
                )
                .row(
                    t("Okunmamış veri", "Unread data"),
                    format_bytes(h.unread_bytes.into()),
                )
                .row(
                    t("Sınırlayan (çıkarım)", "Limited by (inferred)"),
                    tables::limit(c).0,
                )
        }
    };
    let g = Group::new(t("Sunucuya giden yol", "Way to the server"));
    let second = match (&state.way, &state.walking) {
        (_, Some(_)) => g.note(t(
            "Yol inceleniyor; en çok yarım dakika sürer…",
            "Looking at the way; takes half a minute at most…",
        )),
        (Some(w), _) if remote.ip() == std::net::IpAddr::V4(w.target) => match &w.stops {
            Err(why) => g.unknown(t("Yol", "Way"), why.text(lang::current())),
            Ok(stops) => {
                let mut g = g;
                for (h, name) in stops {
                    let who = name
                        .as_ref()
                        .map_or(h.address.to_string(), |n| format!("{n} ({})", h.address));
                    g = g.row(&format!("{}. {who}", h.distance), ms(h.rtt_ms));
                }
                let far = stops.last().map_or(0, |(h, _)| usize::from(h.distance));
                if far > stops.len() {
                    g = g.unknown(
                        t("Kendini göstermeyen durak", "Stops that do not show themselves"),
                        &(far - stops.len()).to_string(),
                    );
                }
                g.note(if w.reached {
                    t(
                        "Sunucuya ulaşıldı. Tek bir duraktaki yüksek süre sonrakiler hızlıysa önemsizdir: yönlendiriciler bu isteklere sıra gelince yanıt verir.",
                        "The server was reached. One slow stop means nothing when later ones are fast: routers answer such requests when they have time.",
                    )
                } else {
                    t(
                        "Son duraklar yanıt vermiyor; sunucu bu isteklere kapalı olabilir. Yanıt vermeyen duraklar listede yok.",
                        "The last stops do not answer; the server may ignore such requests. Silent stops are left out.",
                    )
                })
            }
        },
        _ => g.note(t(
            "\"Rotayı incele\" sunucuya küçük paketler gönderir ve duraklardaki adların karşılığını ad sunucunuza sorar.",
            "\"Trace route\" sends small packets towards the server and asks your name server for the names of the stops.",
        )),
    };
    vec![first, second]
}

/// Added waiting under load, in words, and whether it needs attention.
fn bloat(idle: Option<Latency>, busy: Option<Latency>) -> Option<(String, bool)> {
    let added = busy?.median_ms - idle?.median_ms;
    let word = if added < NOTICED_MS {
        t("iyi", "good")
    } else if added < HIGH_MS {
        t("fark edilir", "noticeable")
    } else {
        t("yüksek", "high")
    };
    Some((
        format!("+{} · {word}", ms(added.max(0.0))),
        added >= HIGH_MS,
    ))
}

fn direction(title: &str, d: &Direction, idle: &Delays) -> Group {
    let g = Group::new(title);
    let g = match d.bps {
        Some(b) => g.row(t("Hız", "Speed"), mbit(b)),
        None => g.unknown(
            t("Hız", "Speed"),
            t("aktarım başlamadı", "no transfer took place"),
        ),
    };
    let server = bloat(idle.server, d.delays.server);
    let router = bloat(idle.router, d.delays.router);
    let bad = |b: &Option<(String, bool)>| b.as_ref().is_some_and(|(_, bad)| *bad);
    let (server_bad, router_bad) = (bad(&server), bad(&router));
    g.some(
        t("Yük altında ek gecikme", "Added delay under load"),
        server.map(|(s, _)| s),
    )
    .warn_if(server_bad)
    .some(
        t(
            "Bunun yönlendiriciye kadar olanı",
            "Of that up to the router",
        ),
        router.map(|(s, _)| s),
    )
    .warn_if(router_bad)
    .row(
        t("Aktarılan veri", "Data used"),
        format!(
            "{} · {} {}",
            format_bytes(d.bytes),
            num(format!("{:.1}", d.secs)),
            t("sn", "s")
        ),
    )
}

pub fn speed(last: Option<&(f64, Outcome)>, line: Line, snap: &Snapshot) -> Vec<Group> {
    let (rx, tx) = snap
        .link
        .iter()
        .fold((0.0, 0.0), |(rx, tx), l| (rx + l.rx_bps, tx + l.tx_bps));
    let use_now = share(
        Group::new(t("Hattın şu anki kullanımı", "Use of the line now")),
        t("İndirme", "Download"),
        rx,
        line.down,
    );
    let use_now = share(use_now, t("Yükleme", "Upload"), tx, line.up);
    let mut out = vec![use_now];
    let Some((at, o)) = last else {
        return out;
    };
    out.push(
        Group::new(format!("{} {}", t("Hız testi", "Speed test"), when(*at)))
            .row(t("Sunucu", "Server"), o.host.clone())
            .some(
                t("Boştayken sunucunun yanıtı", "Answer of the server, idle"),
                o.idle.server.map(|l| ms(l.median_ms)),
            )
            .some(
                t("Boştayken yönlendiricinin yanıtı", "Answer of the router, idle"),
                o.idle.router.map(|l| ms(l.median_ms)),
            )
            .note(t(
                "Sonuç bu sunucuya kadar olan yolu ölçer; o sırada başka trafik varsa düşük çıkar.",
                "The result covers the way to this server and comes out low when other traffic runs.",
            )),
    );
    out.push(direction(t("İndirme", "Download"), &o.down, &o.idle));
    out.push(
        direction(t("Yükleme", "Upload"), &o.up, &o.idle).note(t(
            "Yük altında artan gecikme (bufferbloat) kuyrukların dolduğunu gösterir. Artış yönlendiriciye kadar oluyorsa Wi-Fi'da, sonrasındaysa hattadır; hattı biraz altında sınırlamak (SQM) çözer.",
            "Delay that grows under load (bufferbloat) means queues fill up. If it arises before the router it is the Wi-Fi, beyond it the line; limiting traffic slightly below the line's speed (SQM) cures it.",
        )),
    );
    out
}
