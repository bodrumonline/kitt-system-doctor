//! One slow transfer while the line itself has room.

use super::HEAVY_BPS;
use super::network::{BySource, by_source, delay};
use crate::evidence::{Evidence, Flow, Symptom};
use crate::finding::{Certainty, Finding, Report, Severity, Who};
use crate::text::{mbit, ms, pct, text};

/// Slower is background chatter, not a transfer somebody waits for.
const TRANSFER_BPS: f64 = 25_000.0;
const SLOW_SHARE: f64 = 0.5;
const LOSSY: f64 = 0.02;
/// A program this often behind is the brake; below the second share it is not.
const BEHIND: f64 = 0.5;
const KEEPS_UP: f64 = 0.2;

pub fn check(e: &Evidence, r: &mut Report) {
    for s in by_source(e).iter().take(5) {
        r.findings.extend(slow_receiver(e, s));
        r.findings.extend(slow_download(e, s));
    }
}

/// The remote side cannot take data as fast as this machine offers it. The
/// kernel counts the time spent waiting for that.
fn slow_receiver(e: &Evidence, s: &BySource) -> Option<Finding> {
    let f = s
        .flows
        .iter()
        .max_by(|a, b| a.tx_bps.total_cmp(&b.tx_bps))?;
    if f.tx_bps < TRANSFER_BPS || f.health.remote_window_share < 0.5 {
        return None;
    }
    let (who, remote, share, bps) = (
        e.who(s.source),
        f.remote,
        f.health.remote_window_share,
        f.tx_bps,
    );
    Some(Finding {
        id: "remote-receiver",
        places: vec![],
        severity: Severity::Note,
        problem: text!(
            "Karşı taraf veriyi yavaş alıyor",
            "The remote side takes data slowly"
        ),
        responsible: Some(
            text!(l => format!("Uzak sunucu {remote}"), format!("Remote server {remote}")).into(),
        ),
        cause: text!(
            "Alıcının açtığı pencere dolu; gönderimi hat değil karşı taraf sınırlıyor.",
            "The receiver's window is full; the other side limits the upload, not the line."
        ),
        certainty: Certainty::Proven,
        evidence: vec![
            text!(l =>
                format!("Çekirdek, sürenin {} kadarında karşı tarafın penceresini beklemiş.", pct(l, share)),
                format!("The kernel spent {} of the time waiting for the remote window.", pct(l, share))),
            text!(l =>
                format!("Gönderen: {}, {}.", who.get(l), mbit(l, bps)),
                format!("Sender: {}, {}.", who.get(l), mbit(l, bps))),
        ],
        impact: text!(
            "Yalnız bu aktarım yavaş; diğer trafik etkilenmez.",
            "Only this transfer is slow; other traffic is not affected."
        ),
        open: vec![text!(
            "Sunucunun neden yavaş aldığı (disk, işlemci, bilerek konan sınır) buradan görülemez.",
            "Why the server is slow (disk, processor, a deliberate limit) cannot be seen from here."
        )],
        remedies: vec![text!(
            "Bu bilgisayarda yapılacak bir ayar yok; sunucu tarafına bakılmalı.",
            "Nothing to change on this computer; look at the server."
        )],
    })
}

fn slow_download(e: &Evidence, s: &BySource) -> Option<Finding> {
    let f: &Flow = s
        .flows
        .iter()
        .max_by(|a, b| a.rx_bps.total_cmp(&b.rx_bps))?;
    if f.rx_bps < TRANSFER_BPS || f.tunnel {
        return None;
    }
    let link = e.net.link.as_ref()?;
    let tested = e.net.speed_test.down_bps;
    // Only a slow transfer is a problem, and slow needs a yardstick: the
    // user's speed test or the user's own complaint.
    let below_test = tested.is_some_and(|t| f.rx_bps < SLOW_SHARE * t);
    if !below_test && (tested.is_some() || e.symptom != Symptom::SlowInternet) {
        return None;
    }
    let who = e.who(s.source);
    let (remote, h) = (f.remote, f.health);
    let (waiting, looks) = f.unread_looks;
    let behind = (looks > 0).then(|| f64::from(waiting) / f64::from(looks));
    if behind.is_some_and(|b| b >= BEHIND) {
        return Some(local_program(&who, waiting, looks));
    }
    let keeps_up = behind.is_some_and(|b| b < KEEPS_UP);
    // Something else fills the line: another finding explains that.
    let all = link.rx_bps.get();
    let others = all.map_or(0.0, |a| a - f.rx_bps);
    let room = tested.zip(all).map(|(t, a)| t - a);
    if room.is_some_and(|x| x < f.rx_bps.max(HEAVY_BPS)) || (tested.is_none() && others > f.rx_bps)
    {
        return None;
    }
    let queue = delay(e);
    if queue.as_ref().is_some_and(|d| d.is_high()) {
        return None;
    }

    let mut evidence = vec![text!(l =>
        format!("Bu indirme {}; gönderen {remote}.", mbit(l, f.rx_bps)),
        format!("This download runs at {}; sender {remote}.", mbit(l, f.rx_bps)))];
    if let (Some(t), Some(a), Some(x)) = (tested, all, room) {
        evidence.push(text!(l =>
            format!("Hız testiniz {}; hattın toplam trafiği {}, yani {} boş.", mbit(l, t), mbit(l, a), mbit(l, x)),
            format!("Your speed test gave {}; the line carries {} in total, so {} is free.", mbit(l, t), mbit(l, a), mbit(l, x))));
    }
    if let Some(d) = &queue {
        evidence.push(text!(l =>
            format!("Yanıt süresi {}: hatta kuyruk yok.", ms(l, d.now_ms)),
            format!("Answer time {}: there is no queue on the line.", ms(l, d.now_ms))));
    }
    if looks > 0 {
        evidence.push(text!(l =>
            format!("Programın okumadığı veri {looks} bakıştan {waiting} tanesinde birikmişti."),
            format!("Data the program had not read was waiting in {waiting} of {looks} looks.")));
    }
    let lossy = h.out_of_order_share >= LOSSY;
    evidence.push(text!(l =>
        format!("Sırası bozuk gelen paket payı {}.", pct(l, h.out_of_order_share)),
        format!("Share of packets that arrive out of order: {}.", pct(l, h.out_of_order_share))));
    // Heavy load on this machine could also hold the program back.
    let busy = e.cpu.load() > 0.9;
    let certainty = match (room.is_some() && queue.is_some() && keeps_up, busy) {
        (true, false) => Certainty::Strong,
        _ => Certainty::Likely,
    };
    let mut open = vec![if lossy {
        text!(
            "Sırası bozuk paketler kaybı düşündürür; bu, sunucudan çok aradaki rotayı işaret eder ama kanıtlamaz.",
            "Packets out of order suggest loss, which points to the route rather than the server but does not prove it."
        )
    } else {
        text!(
            "Sunucunun bilerek mi sınırladığı, yoğun mu olduğu, yoksa aradaki rotanın mı dar olduğu buradan ayrılamaz.",
            "Whether the server limits on purpose, is overloaded, or the route in between is narrow cannot be told apart from here."
        )
    }];
    open.push(text!(
        "Video ve benzeri akışlar bilerek bu hızda gönderilir; o durumda sorun yoktur.",
        "Video and similar streams are sent at this pace on purpose; then nothing is wrong."
    ));
    if tested.is_none() {
        open.push(text!(
            "Hattın kapasitesi bilinmiyor; hız testi sonucu verilirse karşılaştırılabilir.",
            "The capacity of the line is unknown; a speed test result would allow a comparison."
        ));
    }
    Some(Finding {
        id: "remote-limit",
        places: vec![],
        severity: Severity::Warning,
        problem: text!(l =>
            format!("Tek bir indirme yavaş: {}", mbit(l, f.rx_bps)),
            format!("A single download is slow: {}", mbit(l, f.rx_bps))),
        responsible: Some(
            text!(l =>
            format!("Uzak taraf ({remote}); indiren: {}", who.get(l)),
            format!("Remote side ({remote}); downloading: {}", who.get(l)))
            .into(),
        ),
        cause: text!(
            "Yavaşlık bu bilgisayarda ya da internet hattınızda değil; karşı sunucuda veya ona giden rotada.",
            "The limit is not on this computer or your internet line but at the server or on the route to it."
        ),
        certainty,
        evidence,
        impact: text!(
            "Yalnız bu kaynaktan gelen veri yavaş; diğer indirmeler tam hızı kullanabilir.",
            "Only data from this source is slow; other downloads can use the full speed."
        ),
        open,
        remedies: vec![
            text!(
                "Aynı dosyayı başka bir yansı ya da sunucudan indirin.",
                "Download the same file from another mirror or server."
            ),
            text!(
                "Sunucu izin veriyorsa birden çok bağlantı kullanan bir indirici deneyin.",
                "If the server allows it, try a downloader that opens several connections."
            ),
        ],
    })
}

fn local_program(who: &Who, waiting: u32, looks: u32) -> Finding {
    Finding {
        id: "slow-reader",
        places: vec![],
        severity: Severity::Warning,
        problem: text!(
            "İndirmeyi yapan program veriyi geç okuyor",
            "The downloading program reads its data late"
        ),
        responsible: Some(who.clone()),
        cause: text!(
            "Veri bu bilgisayara ulaşıyor ama program onu daha yavaş okuyor.",
            "The data reaches this computer but the program reads it more slowly."
        ),
        certainty: Certainty::Strong,
        evidence: vec![text!(l =>
            format!("{looks} bakıştan {waiting} tanesinde, gelmiş ama programın okumadığı veri bekliyordu."),
            format!("In {waiting} of {looks} looks, data had arrived that the program had not read."))],
        impact: text!(
            "İndirme, programın işleme hızıyla sınırlanır.",
            "The download is limited by how fast the program works."
        ),
        open: vec![text!(
            "Programın neden yavaş okuduğu (disk, işlemci, programa konmuş hız sınırı) buradan ayrılamaz.",
            "Why the program reads slowly (disk, processor, a speed limit set in it) cannot be told apart from here."
        )],
        remedies: vec![text!(
            "Programda hız sınırı olup olmadığına, sonra işlemci ve disk kullanımına bakın.",
            "Check the program for a speed limit, then its processor and disk use."
        )],
    }
}
