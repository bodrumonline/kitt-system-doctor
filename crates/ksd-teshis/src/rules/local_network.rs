//! The way to the gateway: Wi-Fi power saving, signal, drops, name servers.

use ksd_olcum::journal::Kind;

use super::network::{by_source, delay, heavy_load};
use super::unmeasured;
use crate::evidence::{Evidence, Link};
use crate::finding::{Certainty, Finding, Report, Severity};
use crate::text::{Text, duration, ms, num, pct, text};

/// A gateway in the same building answers within a few milliseconds.
const SLOW_MEDIAN_MS: f64 = 20.0;
const SLOW_P90_MS: f64 = 60.0;
const WEAK_DBM: f32 = -72.0;
const CROWDED: f64 = 0.6;
const REPEATED: f64 = 0.2;
const DNS_SLOW_MS: f64 = 150.0;
const DROP_WINDOW_SECS: f64 = 86_400.0;

pub fn check(e: &Evidence, r: &mut Report) {
    let Some(link) = &e.net.link else { return };
    slow_gateway(e, link, r);
    drops(e, r);
    weak_signal(link, r);
    dns(e, r);
}

fn slow_gateway(e: &Evidence, link: &Link, r: &mut Report) {
    let what = || text!("Yerel ağ gecikmesi", "Local network latency");
    let g = match &e.net.gateway {
        Ok(g) => g,
        Err(w) => return r.unmeasured.push(unmeasured(what(), *w)),
    };
    if g.median_ms < SLOW_MEDIAN_MS && g.p90_ms < SLOW_P90_MS {
        let saving = link.wifi.as_ref().and_then(|w| w.power_save.get()) == Some(true);
        r.fine.push(if saving {
            text!(l =>
                format!("Ağ geçidi {} içinde yanıt veriyor; Wi-Fi güç tasarrufu açık ama şu an ölçülebilir gecikme eklemiyor.", ms(l, g.median_ms)),
                format!("The gateway answers within {}; Wi-Fi power saving is on but adds no measurable delay right now.", ms(l, g.median_ms)))
        } else {
            text!(l =>
                format!("Ağ geçidi {} içinde yanıt veriyor.", ms(l, g.median_ms)),
                format!("The gateway answers within {}.", ms(l, g.median_ms)))
        });
        return;
    }
    let sources = by_source(e);
    let busy = [true, false]
        .iter()
        .any(|up| heavy_load(e, &sources, *up).is_some());
    if busy {
        // A queue explains this better, and the queue rule reports it.
        return;
    }
    let mut evidence = vec![text!(l =>
        format!("Ağ geçidi, araya boşluk konunca {} (onda dokuzu {} altında) içinde yanıt veriyor.", ms(l, g.median_ms), ms(l, g.p90_ms)),
        format!("With pauses in between, the gateway answers within {} (nine of ten below {}).", ms(l, g.median_ms), ms(l, g.p90_ms)))];
    let awake = e.net.gateway_awake.as_ref().ok().map(|a| a.median_ms);
    if let Some(a) = awake {
        evidence.push(text!(l =>
            format!("Aralıksız denemede {} içinde yanıt veriyor.", ms(l, a)),
            format!("Without pauses it answers within {}.", ms(l, a))));
    }
    if link.rx_bps.get().is_some() {
        evidence.push(text!("Hatta yük yok.", "The link is not under load."));
    }
    let sleeps = awake.is_some_and(|a| a * 2.0 <= g.median_ms);

    let mut open = Vec::new();
    let wifi = link.wifi.as_ref();
    let saving = wifi.and_then(|w| w.power_save.get());
    let signal = wifi.and_then(|w| w.signal_dbm.get());
    if let Some(on) = saving {
        evidence.push(if on {
            text!("Wi-Fi güç tasarrufu açık.", "Wi-Fi power saving is on.")
        } else {
            text!("Wi-Fi güç tasarrufu kapalı.", "Wi-Fi power saving is off.")
        });
    }
    let name = &link.name;
    let (cause, certainty, remedy) = if saving == Some(true) {
        open.push(text!(
            "Kesinleşmesi için güç tasarrufu kapatılıp ölçüm tekrarlanmalı.",
            "To be certain, turn power saving off and measure again."
        ));
        (
            text!(
                "Wi-Fi güç tasarrufu: radyo paketler arasında uyuyor, gelen yanıt uyanmasını bekliyor.",
                "Wi-Fi power saving: the radio sleeps between packets and answers wait until it wakes up."
            ),
            if sleeps {
                Certainty::Strong
            } else {
                Certainty::Likely
            },
            text!(l =>
                format!("Güç tasarrufunu deneme için kapatın (yeniden başlatınca geri döner): sudo iw dev {name} set power_save off"),
                format!("Turn power saving off as a test (back after a restart): sudo iw dev {name} set power_save off")),
        )
    } else if signal.is_some_and(|s| s <= WEAK_DBM) {
        (
            text!(
                "Wi-Fi sinyali zayıf; paketler yeniden gönderilirken zaman geçiyor.",
                "The Wi-Fi signal is weak and repeating packets takes time."
            ),
            Certainty::Likely,
            text!(
                "Erişim noktasına yaklaşın ya da kabloyla bağlanıp ölçümü tekrarlayın.",
                "Move closer to the access point, or connect by cable and measure again."
            ),
        )
    } else if let Some(b) = link.channel_busy.filter(|b| *b >= CROWDED) {
        evidence.push(text!(l =>
            format!("Radyo kanalı zamanın {} kadarında dolu.", pct(l, b)),
            format!("The radio channel is in use {} of the time.", pct(l, b))));
        (
            text!(
                "Wi-Fi kanalı kalabalık; gönderim sırası bekleniyor.",
                "The Wi-Fi channel is crowded and sending has to wait."
            ),
            Certainty::Likely,
            text!(
                "Erişim noktasını daha boş bir kanala ya da 5 GHz bandına alın.",
                "Move the access point to a quieter channel or to 5 GHz."
            ),
        )
    } else {
        open.push(text!(
            "Ağ geçidinin kendisi meşgul olabilir ya da deneme paketlerini geç yanıtlıyor olabilir; ikisi ayrılamaz.",
            "The gateway itself may be busy, or may answer probes late on purpose; the two cannot be told apart."
        ));
        (
            text!(
                "Ölçümler tek bir nedeni göstermiyor.",
                "The measurements do not point to one cause."
            ),
            Certainty::Unknown,
            text!(
                "Kabloyla bağlanıp ölçümü tekrarlayın; değer düşerse sorun kablosuz bölümde.",
                "Connect by cable and measure again; if the value drops, the wireless part is the problem."
            ),
        )
    };
    r.findings.push(Finding {
        id: "local-delay",
        places: vec![],
        severity: Severity::Warning,
        problem: text!("Yerel ağ yavaş yanıt veriyor", "The local network answers slowly"),
        responsible: Some(match saving {
            Some(true) => text!(l => format!("{name} arayüzü (Wi-Fi güç tasarrufu)"), format!("Interface {name} (Wi-Fi power saving)")),
            _ => text!(l => format!("{name} arayüzü"), format!("Interface {name}")),
        }.into()),
        cause,
        certainty,
        evidence,
        impact: text!(l =>
            format!("Her internet isteğine daha evden çıkmadan yaklaşık {} ekleniyor.", ms(l, g.median_ms)),
            format!("Every internet request loses about {} before it leaves the building.", ms(l, g.median_ms))),
        open,
        remedies: vec![remedy],
    });
}

fn drops(e: &Evidence, r: &mut Report) {
    let now = e.period.1;
    let codes: Vec<(f64, u16, &str)> = e
        .events()
        .iter()
        .filter(|x| x.at <= now && now - x.at <= DROP_WINDOW_SECS)
        .filter_map(|x| match x.kind {
            Kind::WifiDropped(c) => Some((x.at, c, x.device.as_str())),
            _ => None,
        })
        .collect();
    let [first, .., last] = &codes[..] else {
        return;
    };
    let mut counted: Vec<(u16, usize)> = Vec::new();
    for (_, c, _) in &codes {
        match counted.iter_mut().find(|(k, _)| k == c) {
            Some((_, n)) => *n += 1,
            None => counted.push((*c, 1)),
        }
    }
    counted.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let low_ack = counted.iter().any(|(c, _)| *c == 34);
    let (n, span, ago, device) = (codes.len(), last.0 - first.0, now - last.0, last.2);
    let mut evidence = vec![text!(l =>
        format!("Çekirdek günlüğünde {n} kesilme var; ilk ve son arasında {}, sonuncusu incelenen aralığın sonundan {} önce.", duration(l, span), duration(l, ago)),
        format!("The kernel log has {n} disconnects within {}, the last one {} before the end of the examined period.", duration(l, span), duration(l, ago)))];
    for (code, n) in counted {
        let why = reason(code);
        evidence.push(text!(l =>
            format!("{n} kez neden kodu {code}: {}.", why.get(l)),
            format!("{n} times reason code {code}: {}.", why.get(l))));
    }
    let mut open = vec![text!(
        "Kodlar erişim noktasının gerekçesidir; altındaki nedeni (radyo, erişim noktası ayarı ya da arızası) göstermez.",
        "The codes are the access point's reasons; they do not show what is behind them (radio, settings or a fault of the access point)."
    )];
    if low_ack {
        open.push(text!(
            "Yanıtsız kalan paketlerin iki olağan nedeni zayıf radyo ve uyuyan radyodur (güç tasarrufu); o anki ayar kayıtta yok.",
            "The usual reasons for unanswered packets are a weak radio and a sleeping one (power saving); the setting at that time is not on record."
        ));
    }
    r.findings.push(Finding {
        id: "wifi-drops",
        places: vec![],
        severity: if ago < 3600.0 { Severity::Warning } else { Severity::Note },
        problem: text!("Erişim noktası Wi-Fi bağlantısını tekrar tekrar kesti", "The access point ended the Wi-Fi connection repeatedly"),
        responsible: Some(text!(l =>
            format!("{device} arayüzünün bağlı olduğu erişim noktası"),
            format!("The access point {device} was connected to")).into()),
        cause: text!("Kesmeyi bu bilgisayar değil erişim noktası başlattı.", "The access point ended the connection, not this computer."),
        certainty: Certainty::Proven,
        evidence,
        impact: text!("Her kesilmede bütün bağlantılar kopar ve yeniden kurulması beklenir.", "Each time, every connection breaks and has to be set up again."),
        open,
        remedies: vec![
            text!("Erişim noktasını yeniden başlatın; sürerse yazılımını güncelleyin.", "Restart the access point; if it goes on, update its firmware."),
            text!("Kesilmeler sırasında yeniden teşhis çalıştırın; sinyal ve güç tasarrufu o an ölçülür.", "Run the diagnosis again while it happens, so that signal and power saving are measured."),
        ],
    });
}

pub(crate) fn reason(code: u16) -> Text {
    match code {
        2 => text!(
            "önceki kimlik doğrulama artık geçerli değil",
            "previous authentication no longer valid"
        ),
        3 => text!(
            "erişim noktası kapandı ya da ağdan ayrıldı",
            "access point shut down or left the network"
        ),
        4 => text!("uzun süre işlem olmadı", "inactivity"),
        5 => text!("erişim noktası dolu", "access point is full"),
        6 | 7 => text!(
            "erişim noktası bu cihazı bağlı saymıyor",
            "access point does not consider this device connected"
        ),
        15 | 16 => text!(
            "anahtar yenileme tamamlanmadı",
            "key exchange did not finish"
        ),
        34 => text!(
            "gönderilen paketlere yeterince yanıt gelmedi",
            "too many packets were not acknowledged"
        ),
        _ => text!("diğer", "other"),
    }
}

fn weak_signal(link: &Link, r: &mut Report) {
    let Some(w) = &link.wifi else { return };
    let Some(dbm) = w.signal_dbm.get() else {
        if let Some(why) = w.signal_dbm.why() {
            r.unmeasured
                .push(unmeasured(text!("Wi-Fi sinyali", "Wi-Fi signal"), why));
        }
        return;
    };
    let repeated = link.repeated.filter(|x| *x >= REPEATED);
    let at = w.frequency_mhz.get().unwrap_or(0);
    if dbm > WEAK_DBM && repeated.is_none() {
        r.fine.push(text!(l =>
            format!("Wi-Fi sinyali {dbm:.0} dBm, {at} MHz."),
            format!("Wi-Fi signal {dbm:.0} dBm at {at} MHz.")));
        return;
    }
    let mut evidence = vec![
        text!(l => format!("Sinyal {dbm:.0} dBm, {at} MHz."), format!("Signal {dbm:.0} dBm at {at} MHz.")),
    ];
    if let Some(rate) = w.rx_link_mbps.get() {
        evidence.push(text!(l =>
            format!("Bağlantı hızı {} Mbit/sn'ye düştü.", num(l, rate.into(), 1)),
            format!("The link runs at {} Mbit/s.", num(l, rate.into(), 1))));
    }
    if let Some(x) = repeated {
        evidence.push(text!(l =>
            format!("Gönderilen paketlerin {} kadarı tekrarlandı.", pct(l, x)),
            format!("{} of the packets sent were repeated.", pct(l, x))));
    }
    let name = &link.name;
    r.findings.push(Finding {
        id: "weak-signal",
        places: vec![],
        severity: Severity::Warning,
        problem: text!("Wi-Fi bağlantısı zayıf", "The Wi-Fi link is weak"),
        responsible: Some(
            text!(l => format!("{name} arayüzü"), format!("Interface {name}")).into(),
        ),
        cause: if dbm <= WEAK_DBM {
            text!(
                "Erişim noktasının sinyali bu noktada zayıf.",
                "The access point's signal is weak at this place."
            )
        } else {
            text!(
                "Sinyal yeterli ama paketler karşıya ulaşmıyor; parazit olası.",
                "The signal is sufficient but packets do not get through; interference is possible."
            )
        },
        certainty: if dbm <= WEAK_DBM {
            Certainty::Strong
        } else {
            Certainty::Likely
        },
        evidence,
        impact: text!(
            "Hız düşer, gecikme oynar, bağlantı kopabilir.",
            "Speed drops, latency varies, and the connection may break."
        ),
        open: vec![text!(
            "Sinyali uzaklığın mı, bir engelin mi, antenin mi zayıflattığı ölçülemez.",
            "Whether distance, an obstacle or the antenna weakens the signal cannot be measured."
        )],
        remedies: vec![text!(
            "Erişim noktasına yaklaşın, araya giren engeli kaldırın ya da kablo kullanın.",
            "Move closer to the access point, remove obstacles, or use a cable."
        )],
    });
}

fn dns(e: &Evidence, r: &mut Report) {
    if e.net.dns.is_empty() {
        return r.unmeasured.push(text!(
            "Ad sunucusu: yapılandırılmış sunucu bulunamadı",
            "Name server: none configured"
        ));
    }
    for (address, asked) in &e.net.dns {
        let s = match asked {
            Ok(s) => s,
            Err(w) => {
                r.unmeasured.push(unmeasured(
                    text!(l => format!("Ad sunucusu {address}"), format!("Name server {address}")),
                    *w,
                ));
                continue;
            }
        };
        let (sent, answered) = (s.sent, s.answered);
        let slow = s.median_ms.filter(|m| *m >= DNS_SLOW_MS);
        if answered == sent && s.refused == 0 && slow.is_none() {
            let m = s.median_ms.unwrap_or(0.0);
            r.fine.push(text!(l =>
                format!("Ad sunucusu {address} {} içinde yanıt veriyor.", ms(l, m)),
                format!("Name server {address} answers within {}.", ms(l, m))));
            continue;
        }
        // On a slow line every answer is late; that is not the name server.
        let line_slow = delay(e).is_some_and(|d| d.is_high())
            || e.net
                .gateway
                .as_ref()
                .is_ok_and(|g| g.median_ms >= SLOW_MEDIAN_MS);
        if answered == sent && s.refused == 0 && line_slow {
            continue;
        }
        let mut evidence = vec![text!(l =>
            format!("{sent} sorgudan {answered} tanesi yanıtlandı."),
            format!("{answered} of {sent} queries were answered."))];
        if let Some(m) = s.median_ms {
            evidence.push(text!(l => format!("Yanıt süresi {}.", ms(l, m)), format!("Answer time {}.", ms(l, m))));
        }
        let n = s.refused;
        if n > 0 {
            evidence.push(text!(l => format!("{n} yanıt hata bildirdi."), format!("{n} answers reported an error.")));
        }
        r.findings.push(Finding {
            id: "dns",
            places: vec![],
            severity: if answered == 0 { Severity::Serious } else { Severity::Warning },
            problem: match (answered, n) {
                (0, _) => text!("Ad sunucusu yanıt vermiyor", "The name server does not answer"),
                (_, 0) => text!("Ad sunucusu geç ya da eksik yanıt veriyor", "The name server answers late or not always"),
                _ => text!("Ad sunucusu hata bildiriyor", "The name server reports errors"),
            },
            responsible: Some(text!(l => format!("Ad sunucusu {address}"), format!("Name server {address}")).into()),
            cause: text!("Sorgular doğrudan bu sunucuya soruldu; sorun onda ya da ona giden yolda.", "The queries went straight to this server; the problem is there or on the way to it."),
            certainty: Certainty::Strong,
            evidence,
            impact: text!("Yeni açılan her site ve sunucu adı bu süreyi bekler; kurulmuş bağlantılar etkilenmez.", "Every newly opened site waits for this; existing connections are not affected."),
            open: vec![],
            remedies: vec![text!("Ağ ayarlarında başka bir ad sunucusu seçin.", "Choose another name server in the network settings.")],
        });
    }
}
