//! Queues that build up on the way to the internet, and full links.

use ksd_olcum::reading::Why;
use std::net::IpAddr;

use super::{HEAVY_BPS, unmeasured};
use crate::evidence::{Evidence, Flow, Source};
use crate::finding::{Certainty, Finding, Report, Severity, Who};
use crate::text::{Text, mbit, ms, pct, text};

/// Waiting time that people notice in calls, games and page loads.
const ADDED_MS: f64 = 100.0;
const TIMES_BASE: f64 = 3.0;
/// Without a known best value, only a delay no normal path has counts.
const ALWAYS_HIGH_MS: f64 = 300.0;
/// A link this close to the user's speed test is at its limit.
const FULL: f64 = 0.85;

pub struct BySource<'a> {
    pub source: &'a Source,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub flows: Vec<&'a Flow>,
}

/// Traffic outside tunnels, summed by program, busiest first.
pub fn by_source(e: &Evidence) -> Vec<BySource<'_>> {
    let mut out: Vec<BySource> = Vec::new();
    for f in &e.net.flows {
        let i = out
            .iter()
            .position(|s| *s.source == f.source)
            .unwrap_or_else(|| {
                out.push(BySource {
                    source: &f.source,
                    rx_bps: 0.0,
                    tx_bps: 0.0,
                    flows: Vec::new(),
                });
                out.len() - 1
            });
        out[i].rx_bps += f.rx_bps;
        out[i].tx_bps += f.tx_bps;
        out[i].flows.push(f);
    }
    out.sort_by(|a, b| (b.rx_bps + b.tx_bps).total_cmp(&(a.rx_bps + a.tx_bps)));
    out
}

/// Programs that hold UDP sockets, for traffic nobody can be charged with.
/// Those with an open conversation to a QUIC server come first.
pub fn udp_candidates(e: &Evidence) -> Vec<Who> {
    let mut all: Vec<Who> = Vec::new();
    let (quic, other): (Vec<_>, Vec<_>) = e
        .net
        .udp_holders
        .iter()
        .partition(|s| e.net.quic.contains(s));
    for (s, talks_quic) in quic
        .into_iter()
        .map(|s| (s, true))
        .chain(other.into_iter().map(|s| (s, false)))
    {
        let mut who = e.who(s);
        if talks_quic {
            who.text = text!(l => format!("{} (açık QUIC bağlantısı var)", who.get(l)), format!("{} (has an open QUIC connection)", who.get(l)));
        }
        if !all.iter().any(|w| w.text == who.text) {
            all.push(who);
        }
    }
    all.truncate(4);
    all
}

/// The candidates in one line.
pub fn udp_names(e: &Evidence) -> Text {
    let all = udp_candidates(e);
    let list = |l| all.iter().map(|w| w.get(l)).collect::<Vec<_>>().join("; ");
    text!(l => list(l), list(l))
}

fn unattributed_udp(e: &Evidence) -> Who {
    Who {
        text: text!("UDP/QUIC trafiği", "UDP/QUIC traffic"),
        source: None,
        candidates: udp_candidates(e),
    }
}

pub struct Delay {
    pub base_ms: Option<f64>,
    pub now_ms: f64,
}

impl Delay {
    pub fn is_high(&self) -> bool {
        match self.base_ms {
            Some(b) if self.now_ms - b >= ADDED_MS && self.now_ms >= TIMES_BASE * b => true,
            // The best value may itself have been taken while the queue was full.
            _ => self.now_ms >= ALWAYS_HIGH_MS,
        }
    }
}

/// Answer time of an internet server now and at its best.
pub fn delay(e: &Evidence) -> Option<Delay> {
    let (target, l) = e.net.internet.as_ref().ok()?;
    let seen = e
        .net
        .flows
        .iter()
        .filter(|f| f.remote == IpAddr::V4(*target) && f.health.min_rtt_ms > 0.0)
        .map(|f| f.health.min_rtt_ms);
    Some(Delay {
        base_ms: seen.chain([l.min_ms]).min_by(f64::total_cmp),
        now_ms: l.median_ms,
    })
}

/// The program that fills most of the link in one direction.
pub struct Load<'a> {
    pub upload: bool,
    pub bps: f64,
    pub link_bps: f64,
    pub who: Who,
    /// `None` when the traffic is not TCP and cannot be charged with certainty.
    pub main: Option<&'a BySource<'a>>,
}

pub fn heavy_load<'a>(e: &Evidence, sources: &'a [BySource<'a>], upload: bool) -> Option<Load<'a>> {
    let link = e.net.link.as_ref()?;
    let (link_bps, not_tcp) = if upload {
        (link.tx_bps, e.net.not_tcp.tx_bps)
    } else {
        (link.rx_bps, e.net.not_tcp.rx_bps)
    };
    let link_bps = link_bps.get()?;
    if link_bps < HEAVY_BPS {
        return None;
    }
    let speed = |s: &BySource| if upload { s.tx_bps } else { s.rx_bps };
    let top = sources.iter().max_by(|a, b| speed(a).total_cmp(&speed(b)));
    if let Some(s) = top.filter(|s| speed(s) >= link_bps / 2.0) {
        return Some(Load {
            upload,
            bps: speed(s),
            link_bps,
            who: e.who(s.source),
            main: Some(s),
        });
    }
    (not_tcp >= link_bps / 2.0).then(|| Load {
        upload,
        bps: not_tcp,
        link_bps,
        who: unattributed_udp(e),
        main: None,
    })
}

pub fn share_line(load: &Load) -> Text {
    let share = load.bps / load.link_bps;
    let (bps, all) = (load.bps, load.link_bps);
    match (load.main.is_some(), load.upload) {
        (true, true) => text!(l =>
            format!("Gönderilen trafiğin {} kadarı ona ait: {} / {}.", pct(l, share), mbit(l, bps), mbit(l, all)),
            format!("It sends {} of all traffic: {} of {}.", pct(l, share), mbit(l, bps), mbit(l, all))),
        (true, false) => text!(l =>
            format!("Alınan trafiğin {} kadarı ona ait: {} / {}.", pct(l, share), mbit(l, bps), mbit(l, all)),
            format!("It receives {} of all traffic: {} of {}.", pct(l, share), mbit(l, bps), mbit(l, all))),
        (false, _) => text!(l =>
            format!("Trafiğin {} kadarı TCP değil (UDP/QUIC): {} / {}. Çekirdek bunu süreç bazında saymaz.", pct(l, share), mbit(l, bps), mbit(l, all)),
            format!("{} of the traffic is not TCP (UDP/QUIC): {} of {}. The kernel does not count it per process.", pct(l, share), mbit(l, bps), mbit(l, all))),
    }
}

pub fn check(e: &Evidence, r: &mut Report) {
    match (&e.net.route, &e.net.link) {
        (Err(Why::NoTarget), _) => {
            r.findings.push(no_route());
            return;
        }
        (Ok(_), Some(_)) => {}
        (route, _) => {
            r.unmeasured.push(unmeasured(
                text!("İnternete çıkan bağlantı", "Link to the internet"),
                *route.as_ref().err().unwrap_or(&Why::ReadFailed),
            ));
            return;
        }
    }
    if let Some(w) = e.net.link.as_ref().and_then(|l| l.rx_bps.why()) {
        r.unmeasured.push(unmeasured(
            text!("Hattın toplam trafiği", "Total traffic of the line"),
            w,
        ));
    }
    tunnel(e, r);
    let queue = queue(e);
    let found_queue = queue.is_some();
    r.findings.extend(queue);
    if !found_queue {
        r.findings.extend(full(e));
    }
    loss(e, found_queue, r);
    match (delay(e), &e.net.internet) {
        (Some(d), _) if !d.is_high() => r.fine.push(text!(l =>
            format!("İnternet yanıt süresi {}.", ms(l, d.now_ms)),
            format!("Internet answer time {}.", ms(l, d.now_ms)))),
        (None, Err(w)) => r.unmeasured.push(unmeasured(
            text!("İnternet gecikmesi", "Internet latency"),
            *w,
        )),
        _ => {}
    }
}

fn no_route() -> Finding {
    Finding {
        id: "no-route",
        places: vec![],
        severity: Severity::Serious,
        problem: text!(
            "Bu bilgisayarın internete çıkış yolu yok",
            "This computer has no route to the internet"
        ),
        responsible: None,
        cause: text!(
            "Çekirdeğin yönlendirme tablosunda internete giden bir kayıt yok: ağ bağlı değil ya da adres alınamadı.",
            "The kernel's routing table has no entry that leads to the internet: the network is down or gave no address."
        ),
        certainty: Certainty::Proven,
        evidence: vec![text!(
            "Varsayılan rota bulunamadı.",
            "No default route was found."
        )],
        impact: text!(
            "Hiçbir program internete ulaşamaz.",
            "No program can reach the internet."
        ),
        open: vec![],
        remedies: vec![text!(
            "Ağ bağlantısını (kablo ya da Wi-Fi) yeniden kurun.",
            "Reconnect the network (cable or Wi-Fi)."
        )],
    }
}

fn queue(e: &Evidence) -> Option<Finding> {
    let sources = by_source(e);
    let probe = delay(e);
    let up = heavy_load(e, &sources, true);
    let down = heavy_load(e, &sources, false);
    // The sender's own connection measures the queue it stands in. For
    // downloads this machine sends too little to measure it that way.
    let own = up.as_ref().and_then(|u| {
        let flows = &u.main?.flows;
        let h = flows
            .iter()
            .max_by(|a, b| a.tx_bps.total_cmp(&b.tx_bps))?
            .health;
        let rise = Delay {
            base_ms: Some(h.min_rtt_ms).filter(|m| *m > 0.0),
            now_ms: h.rtt_ms,
        };
        rise.is_high().then_some(rise)
    });
    let probed = probe.as_ref().filter(|d| d.is_high());
    // A full line delays everybody. When the probe came through in time, only
    // that connection is slow, which is no queue on the line.
    let own = own.filter(|_| probe.is_none() || probed.is_some());
    let worst = probed.or(own.as_ref())?;
    let gateway = e.net.gateway.as_ref().ok().map(|g| g.median_ms);
    let at_gateway = gateway.is_some_and(|g| g >= worst.now_ms / 2.0);

    let mut evidence = vec![match (probed, worst.base_ms) {
        (Some(d), Some(b)) => text!(l =>
            format!("İnternet yanıt süresi {}; ölçülen en düşük değer {}.", ms(l, d.now_ms), ms(l, b)),
            format!("Internet answer time {}; lowest measured value {}.", ms(l, d.now_ms), ms(l, b))),
        (Some(d), None) => text!(l =>
            format!("İnternet yanıt süresi {}.", ms(l, d.now_ms)),
            format!("Internet answer time {}.", ms(l, d.now_ms))),
        (None, _) => text!(
            "Ayrı bir gecikme ölçümü yok; değer bağlantının kendisinden.",
            "No separate latency probe; the value is the connection's own."
        ),
    }];

    // When both directions are busy, a sender whose own delay rose is it.
    let load = match (up, down) {
        (Some(u), Some(d)) if own.is_none() && d.bps > 4.0 * u.bps => Some(d),
        (Some(u), _) => Some(u),
        (None, d) => d,
    };
    let Some(load) = load else {
        // A slow gateway without load is explained by the local network rule.
        return (!at_gateway).then(|| not_ours(e, worst, gateway, evidence));
    };
    evidence.push(share_line(&load));
    if let (true, Some(o)) = (load.upload, &own) {
        let (base, now) = (o.base_ms.unwrap_or(0.0), o.now_ms);
        evidence.push(text!(l =>
            format!("Aynı bağlantının kendi gecikmesi {} iken {} oldu.", ms(l, base), ms(l, now)),
            format!("The delay of that very connection rose from {} to {}.", ms(l, base), ms(l, now))));
    }
    if let Some(g) = gateway {
        evidence.push(if at_gateway {
            text!(l =>
                format!("Ağ geçidi de {} sonra yanıt veriyor: kuyruk bu bilgisayar ile ağ geçidi arasında.", ms(l, g)),
                format!("The gateway answers after {} too: the queue is between this computer and the gateway.", ms(l, g)))
        } else {
            text!(l =>
                format!("Ağ geçidi {} içinde yanıt veriyor: kuyruk ağ geçidinden sonra, internet hattında.", ms(l, g)),
                format!("The gateway answers within {}: the queue is behind it, on the internet line.", ms(l, g)))
        });
    }
    let certainty = match (&load.main, probed.is_some(), own.is_some()) {
        (Some(_), true, true) => Certainty::Strong,
        (Some(_), true, false) if !load.upload && load.bps >= 0.8 * load.link_bps => {
            Certainty::Strong
        }
        _ => Certainty::Likely,
    };
    let mut open = vec![text!(
        "Ağdaki başka cihazların trafiği bu bilgisayardan görülemez.",
        "Traffic of other devices on the network cannot be seen from here."
    )];
    if load.main.is_none() {
        open.push(text!(
            "UDP trafiğini hangi adayın ürettiği ayrıcalıksız ölçülemez; yönetici olarak \"ksd-cli udp\" bunu sayar.",
            "Which candidate causes the UDP traffic cannot be measured without privileges; \"ksd-cli udp\" counts it as administrator."
        ));
    }
    if e.net
        .link
        .as_ref()
        .and_then(|l| l.wifi.as_ref())
        .is_some_and(|w| w.power_save.get() == Some(true))
    {
        open.push(text!(
            "Wi-Fi güç tasarrufu da açık. Gecikmenin ne kadarının ondan geldiği, yük varken ayrılamaz.",
            "Wi-Fi power saving is on as well. How much of the delay it adds cannot be told apart under load."
        ));
    }
    let who = load.who.clone();
    Some(Finding {
        id: "queue",
        places: vec![],
        severity: if worst.now_ms >= ALWAYS_HIGH_MS {
            Severity::Serious
        } else {
            Severity::Warning
        },
        problem: if load.upload {
            text!(
                "Yükleme hattı doldu, internet gecikmesi yükseldi (bufferbloat)",
                "The upload line is full and internet latency rose (bufferbloat)"
            )
        } else {
            text!(
                "İndirme hattı doldu, internet gecikmesi yükseldi (bufferbloat)",
                "The download line is full and internet latency rose (bufferbloat)"
            )
        },
        responsible: Some(who.clone()),
        cause: if load.upload {
            text!(l =>
            format!("{} hattın taşıyabileceğinden fazla veri veriyor; paketler kuyrukta bekliyor ve diğer bütün trafik aynı kuyruğa giriyor.", who.get(l)),
            format!("{} offers more data than the line can carry; packets wait in a queue that all other traffic has to join.", who.get(l)))
        } else {
            text!(l =>
            format!("{} hattın bütün indirme hızını kullanıyor; gelen paketler kuyrukta bekliyor ve diğer bütün trafik aynı kuyruğa giriyor.", who.get(l)),
            format!("{} uses all of the download speed; incoming packets wait in a queue that all other traffic has to join.", who.get(l)))
        },
        certainty,
        evidence,
        impact: text!(l =>
            format!("Her sayfa, görüşme ve oyun isteği yaklaşık {} bekliyor.", ms(l, worst.now_ms)),
            format!("Every page, call and game request waits about {}.", ms(l, worst.now_ms))),
        open,
        remedies: limit_remedies(e, &load),
    })
}

fn limit_remedies(e: &Evidence, load: &Load) -> Vec<Text> {
    let mut out = Vec::new();
    let unit = load.main.and_then(|s| {
        let by_path = s.source.cgroup.as_deref().and_then(|c| e.unit(c));
        by_path.or_else(|| s.source.pid.and_then(|p| e.unit_of(p)))
    });
    if let Some(u) = unit.filter(|u| u.unit.is_service()) {
        let user = if u.unit.is_user() { "--user " } else { "" };
        let name = &u.unit.name;
        out.push(text!(l =>
            format!("İşi şimdilik durdurun: systemctl {user}stop {name}"),
            format!("Stop the job for now: systemctl {user}stop {name}")));
        if !u.details.triggered_by.is_empty() {
            let t = u.details.triggered_by.join(", ");
            out.push(text!(l =>
                format!("Zamanlayıcıyı ({t}) kullanılmayan bir saate alın."),
                format!("Move its timer ({t}) to a time the computer is not in use.")));
        }
    } else if load.main.is_some() {
        out.push(text!("Aktarımı duraklatın.", "Pause the transfer."));
    }
    out.push(if load.upload {
        text!(
            "Programa hız sınırı verin (örneğin restic --limit-upload, rclone --bwlimit); hattın yaklaşık %80'i kuyruğu önler.",
            "Give the program a speed limit (e.g. restic --limit-upload, rclone --bwlimit); about 80% of the line avoids the queue."
        )
    } else {
        text!(
            "Programa indirme sınırı verin (örneğin curl --limit-rate, restic --limit-download); hattın yaklaşık %80'i kuyruğu önler.",
            "Give the program a download limit (e.g. curl --limit-rate, restic --limit-download); about 80% of the line avoids the queue."
        )
    });
    out.push(text!(
        "Yönlendiricide akıllı kuyruk yönetimi (SQM, fq_codel ya da CAKE) varsa açın.",
        "Turn on smart queue management (SQM, fq_codel or CAKE) in the router if it has it."
    ));
    out
}

fn not_ours(e: &Evidence, d: &Delay, gateway: Option<f64>, mut evidence: Vec<Text>) -> Finding {
    let own = e
        .net
        .link
        .as_ref()
        .and_then(|l| l.rx_bps.get().zip(l.tx_bps.get()));
    if let Some((rx, tx)) = own {
        evidence.push(text!(l =>
            format!("Bu bilgisayarın trafiği az: alınan {}, gönderilen {}.", mbit(l, rx), mbit(l, tx)),
            format!("This computer moves little: {} in, {} out.", mbit(l, rx), mbit(l, tx))));
    }
    if let Some(g) = gateway {
        evidence.push(text!(l =>
            format!("Ağ geçidi {} içinde yanıt veriyor.", ms(l, g)),
            format!("The gateway answers within {}.", ms(l, g))));
    }
    if let Some((hop, l0)) = &e.net.provider {
        let (a, m) = (hop.address, l0.median_ms);
        evidence.push(text!(l =>
            format!("İnternet tarafındaki ilk yönlendirici ({a}) {} içinde yanıt veriyor.", ms(l, m)),
            format!("The first router on the internet side ({a}) answers within {}.", ms(l, m))));
    }
    let provider_ok = e
        .net
        .provider
        .as_ref()
        .is_some_and(|(_, l)| l.median_ms < d.now_ms / 2.0);
    Finding {
        id: "delay-outside",
        places: vec![],
        severity: Severity::Warning,
        problem: if own.is_some() {
            text!(
                "İnternet gecikmesi yüksek, ama bu bilgisayar hattı doldurmuyor",
                "Internet latency is high, but this computer does not fill the line"
            )
        } else {
            text!("İnternet gecikmesi yüksek", "Internet latency is high")
        },
        responsible: None,
        cause: if own.is_none() {
            text!(
                "Hattın trafiği ölçülemedi; yükün bu bilgisayardan gelip gelmediği söylenemez.",
                "The traffic on the line could not be measured, so it is unknown whether this computer causes the load."
            )
        } else if provider_ok {
            text!(
                "Gecikme sağlayıcının ilk yönlendiricisinden sonra, uzak rota ya da sunucuda ekleniyor.",
                "The delay is added behind the provider's first router, on the remote route or at the server."
            )
        } else {
            text!(
                "Gecikme ağ geçidinden sonra ekleniyor: ağdaki başka bir cihaz hattı doldurmuş ya da sağlayıcı tarafı yavaş olabilir.",
                "The delay is added behind the gateway: another device may be filling the line, or the provider's side is slow."
            )
        },
        certainty: if own.is_some() {
            Certainty::Likely
        } else {
            Certainty::Unknown
        },
        evidence,
        impact: text!(l =>
            format!("İnternet istekleri yaklaşık {} bekliyor.", ms(l, d.now_ms)),
            format!("Internet requests wait about {}.", ms(l, d.now_ms))),
        open: vec![text!(
            "Ağdaki başka cihazların trafiği bu bilgisayardan görülemez.",
            "Traffic of other devices on the network cannot be seen from here."
        )],
        remedies: vec![
            text!(
                "Ağdaki diğer cihazların yükleme ya da indirme yapıp yapmadığına bakın.",
                "Check whether other devices on the network are uploading or downloading."
            ),
            text!(
                "Aynı ölçümü biraz sonra tekrarlayın; sürüyorsa sağlayıcıya bu değerleri iletin.",
                "Repeat the measurement later; if it persists, give these numbers to the provider."
            ),
        ],
    }
}

/// The link carries as much as it can, without a harmful queue.
fn full(e: &Evidence) -> Option<Finding> {
    let sources = by_source(e);
    let link = e.net.link.as_ref()?;
    [true, false].into_iter().find_map(|upload| {
        let load = heavy_load(e, &sources, upload)?;
        let (tested, radio) = if upload {
            (e.net.speed_test.up_bps, link.wifi.and_then(|w| w.tx_link_mbps.get()))
        } else {
            (e.net.speed_test.down_bps, link.wifi.and_then(|w| w.rx_link_mbps.get()))
        };
        // Wi-Fi spends about half of its nominal rate on its own overhead.
        let radio = radio.map(|m| f64::from(m) * 1e6 / 8.0 * 0.55);
        let by_test = tested.filter(|t| load.link_bps >= FULL * t);
        let by_radio = radio.filter(|t| load.link_bps >= *t);
        let limit = by_test.or(by_radio)?;
        let mut evidence = vec![share_line(&load)];
        evidence.push(if by_test.is_some() {
            text!(l =>
                format!("Hız testinizdeki değer {}; şu anki toplam {}.", mbit(l, limit), mbit(l, load.link_bps)),
                format!("Your speed test gave {}; the total right now is {}.", mbit(l, limit), mbit(l, load.link_bps)))
        } else {
            text!(l =>
                format!("Wi-Fi bağlantı hızının pratikte taşıyabildiği yaklaşık {}; şu anki toplam {}.", mbit(l, limit), mbit(l, load.link_bps)),
                format!("The Wi-Fi link can carry about {} in practice; the total right now is {}.", mbit(l, limit), mbit(l, load.link_bps)))
        });
        let who = load.who.clone();
        Some(Finding {
            id: "link-full",
            places: vec![],
            severity: Severity::Note,
            problem: match (by_test.is_some(), upload) {
                (true, true) => text!("Yükleme kapasitesi tamamen kullanılıyor", "The upload capacity is fully used"),
                (true, false) => text!("İndirme kapasitesi tamamen kullanılıyor", "The download capacity is fully used"),
                (false, _) => text!("Wi-Fi bağlantısı taşıyabileceği hıza ulaştı", "The Wi-Fi link has reached the speed it can carry"),
            },
            responsible: Some(who.clone()),
            cause: text!(l =>
                format!("Hattın çoğunu {} kullanıyor.", who.get(l)),
                format!("Most of the line is used by {}.", who.get(l))),
            certainty: match (load.main.is_some(), by_test.is_some()) {
                (true, true) => Certainty::Strong,
                _ => Certainty::Likely,
            },
            evidence,
            impact: text!("Yeni aktarımlar kalan payı bölüşür. Dolu bir hat tek başına arıza değildir.", "New transfers share what is left. A full line alone is no fault."),
            open: match delay(e) {
                Some(d) => vec![text!(l => format!("Gecikme şu an yükselmiş değil: {}.", ms(l, d.now_ms)), format!("Latency has not risen: {}.", ms(l, d.now_ms)))],
                None => vec![text!("Bu bakışta gecikme ölçülmedi; hattın başka işleri yavaşlatıp yavaşlatmadığını ayrıntılı teşhis gösterir.", "This look did not measure latency; the detailed diagnosis shows whether the line slows other work down.")],
            },
            remedies: vec![text!("Diğer işler yavaşlıyorsa bu aktarıma hız sınırı verin ya da duraklatın.", "If other work slows down, limit or pause this transfer.")],
        })
    })
}

fn loss(e: &Evidence, found_queue: bool, r: &mut Report) {
    let lost = |l: &ksd_olcum::latency::Latency| (l.sent - l.received, l.sent);
    let gateway = e.net.gateway.as_ref().ok().map(lost);
    let internet = e.net.internet.as_ref().ok().map(|(_, l)| lost(l));
    let bad = |l: Option<(u32, u32)>| l.is_some_and(|(n, all)| n >= 2 && n * 10 >= all);
    if !bad(gateway) && !bad(internet) {
        return;
    }
    let local = bad(gateway);
    // A full queue drops what does not fit: one problem, not two.
    if let (false, true, Some((n, all)), Some(f)) =
        (local, found_queue, internet, r.findings.last_mut())
        && f.id == "queue"
    {
        f.evidence.push(text!(l =>
            format!("{all} internet denemesinden {n} tanesi kayboldu; dolu kuyruğa sığmayan paketler atılır."),
            format!("{n} of {all} internet probes were lost; a full queue drops what does not fit.")));
        return;
    }
    let mut evidence = Vec::new();
    if let Some((n, all)) = gateway {
        evidence.push(text!(l => format!("Ağ geçidi: {all} denemeden {n} tanesi yanıtsız."), format!("Gateway: {n} of {all} probes unanswered.")));
    }
    if let Some((n, all)) = internet {
        evidence.push(text!(l => format!("İnternet sunucusu: {all} denemeden {n} tanesi yanıtsız."), format!("Internet server: {n} of {all} probes unanswered.")));
    }
    r.findings.push(Finding {
        id: "loss",
        places: vec![],
        severity: Severity::Warning,
        problem: if local {
            text!("Yerel ağda paket kaybı var", "Packets are lost on the local network")
        } else {
            text!("İnternet yolunda paket kaybı var", "Packets are lost on the way to the internet")
        },
        responsible: None,
        cause: if local {
            text!("Kayıp ağ geçidine varmadan oluyor.", "The loss happens before the gateway.")
        } else {
            text!("Ağ geçidine kadar kayıp yok; kayıp ondan sonra.", "Nothing is lost up to the gateway; the loss happens behind it.")
        },
        certainty: Certainty::Likely,
        evidence,
        impact: text!("Kaybolan her paket yeniden gönderilir; görüşmelerde kesinti, indirmelerde yavaşlama olur.", "Every lost packet is sent again; calls break up and downloads slow down."),
        open: vec![text!("Bazı yönlendiriciler deneme paketlerini bilerek yanıtsız bırakır; kayıp tek başına arıza demek değildir.", "Some routers ignore probes on purpose; loss alone does not prove a fault.")],
        remedies: vec![if local {
            text!("Kabloyla bağlanıp ölçümü tekrarlayın; kayıp kesilirse sorun kablosuz bölümde.", "Connect by cable and measure again; if the loss stops, the wireless part is the problem.")
        } else {
            text!("Ölçümü birkaç kez tekrarlayın; sürüyorsa sağlayıcıya iletin.", "Repeat the measurement a few times; if it persists, tell the provider.")
        }],
    });
}

fn tunnel(e: &Evidence, r: &mut Report) {
    let Ok(route) = &e.net.route else { return };
    let ts = e.net.tailscale.clone().unwrap_or_default();
    if route.tunnel || ts.exit_node.is_some() {
        let name = &route.interface;
        let mut evidence = vec![text!(l =>
            format!("İnternet trafiğinin çıktığı arayüz: {name}."),
            format!("Interface that internet traffic leaves by: {name}."))];
        if let Some(n) = &ts.exit_node {
            evidence.push(text!(l =>
                format!("Tailscale çıkış düğümü: {n}."),
                format!("Tailscale exit node: {n}.")));
        }
        r.findings.push(Finding {
            id: "tunnel",
            places: vec![],
            severity: Severity::Note,
            problem: text!("Bütün internet trafiği bir VPN tünelinden geçiyor", "All internet traffic goes through a VPN tunnel"),
            responsible: Some(Text::name(ts.exit_node.as_deref().unwrap_or(name)).into()),
            cause: text!("Yönlendirme tablosu internet trafiğini tünele veriyor.", "The routing table sends internet traffic into the tunnel."),
            certainty: Certainty::Proven,
            evidence,
            impact: text!("Hız ve gecikme, tünelin diğer ucunun hattına da bağlıdır.", "Speed and latency also depend on the line at the other end."),
            open: vec![text!("Tünelin ne kadar yavaşlattığı ancak tünel kapalıyken yapılan ölçümle karşılaştırılarak anlaşılır.", "How much it slows things down shows only in comparison with a measurement without it.")],
            remedies: vec![text!("Tüneli kapatıp ölçümü tekrarlayın.", "Turn the tunnel off and measure again.")],
        });
    }
    for p in ts.active.iter().filter(|p| p.relay.is_some()) {
        let (name, relay) = (&p.name, p.relay.as_deref().unwrap_or(""));
        r.findings.push(Finding {
            id: "relay",
            places: vec![],
            severity: Severity::Note,
            problem: text!(l =>
                format!("{name} ile Tailscale bağlantısı doğrudan değil"),
                format!("The Tailscale connection to {name} is not direct")),
            responsible: Some(Text::name("tailscaled").into()),
            cause: text!(l =>
                format!("Trafik \"{relay}\" aktarma sunucusundan geçiyor."),
                format!("Traffic goes through the relay server \"{relay}\".")),
            certainty: Certainty::Proven,
            evidence: vec![text!(l =>
                format!("Tailscale bu cihazı \"relay {relay}\" olarak bildiriyor."),
                format!("Tailscale reports this device as \"relay {relay}\"."))],
            impact: text!("Bu cihaza erişim daha yavaş ve gecikmelidir; diğer internet trafiği etkilenmez.", "Access to this device is slower; other internet traffic is not affected."),
            open: vec![text!("Doğrudan bağlantıyı hangi tarafın güvenlik duvarının engellediği buradan görülemez.", "Which side's firewall prevents a direct connection cannot be seen from here.")],
            remedies: vec![text!("Uçlardan birinde UDP 41641 bağlantı noktasına izin verin.", "Allow UDP port 41641 on one of the two ends.")],
        });
    }
}
