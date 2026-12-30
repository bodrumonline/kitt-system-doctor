//! "The mouse stopped" or "everything froze": was the system still working?

use ksd_olcum::faults::{Fault, Outcome};
use ksd_olcum::input::is_wireless_name;
use ksd_olcum::journal::{Event, Kind};

use super::hardware::unclean_ends;
use crate::evidence::{Evidence, Symptom};
use crate::faults as texts;
use crate::finding::{Certainty, Finding, Report, Severity};
use crate::text::{Text, duration, text};

pub fn check(e: &Evidence, r: &mut Report) {
    if !matches!(e.symptom, Symptom::MouseLost | Symptom::Freeze) {
        return;
    }
    let (from, to) = e.period;
    let within: Vec<&Event> = e
        .events()
        .iter()
        .filter(|x| x.at >= from && x.at <= to)
        .collect();
    let faults = |stops: bool| {
        let of = |x: &&&Event| matches!(x.kind, Kind::Fault(c) if c.stops() == stops);
        within.iter().filter(of).count()
    };
    let (stopped, others) = (faults(true) > 0, faults(false));
    let owned: Vec<Event> = within.iter().map(|x| (*x).clone()).collect();
    let cut_off = unclean_ends(&owned).is_some() || first_start_was_unclean(e.events(), from, to);

    let mut evidence = Vec::new();
    let mut open = Vec::new();
    let mut alive = false;
    match &e.activity {
        Ok(a) if a.records > 0 => {
            alive = true;
            let (n, p, gap) = (a.records, a.programs, a.longest_gap);
            evidence.push(text!(l =>
                format!("{} içinde {p} program {n} kayıt yazdı; en uzun sessizlik {}.", duration(l, to - from), duration(l, gap)),
                format!("Within {}, {p} programs wrote {n} records; the longest silence was {}.", duration(l, to - from), duration(l, gap))));
        }
        Ok(_) => open.push(text!(
            "Bu aralıkta hiç kayıt yok; sistemin çalışıp çalışmadığı bilinmiyor.",
            "There are no records in this period; whether the system was working is unknown."
        )),
        Err(w) => r.unmeasured.push(super::unmeasured(
            text!("Sistem etkinliği", "System activity"),
            *w,
        )),
    }
    // From the same model as every page. A card that did not answer keeps the
    // picture still; whether the system stopped is another question.
    let hangs = match &e.faults {
        Ok(f) => f.hangs(from, to),
        Err(_) => vec![],
    };
    if e.events.is_ok() && (hangs.is_empty() || stopped || cut_off) {
        evidence.push(match (stopped, cut_off) {
            (true, _) => text!(
                "Çekirdek bu aralıkta kilitlenme bildirdi.",
                "The kernel reported a lockup in this period."
            ),
            (false, true) => text!(
                "Sistem bu aralıkta kapanış kaydı olmadan yeniden başladı.",
                "The system restarted in this period without a shutdown record."
            ),
            (false, false) if others > 0 => text!(l =>
                format!("Kilitlenme kaydı yok, ama çekirdek bu aralıkta {others} aygıt ya da sürücü uyarısı yazdı."),
                format!("There is no record of a lockup, but the kernel wrote {others} warnings about devices or drivers in this period.")),
            (false, false) => text!(
                "Bu aralıkta kilitlenme, ekran kartı hatası ya da ani kapanma kaydı yok.",
                "There is no record of a lockup, graphics fault or sudden end in this period."
            ),
        });
    }
    for f in &hangs {
        let (what, times, ended) = (f.subject(), texts::counted(&[*f]), texts::ended(f));
        evidence.push(text!(l =>
            format!("Ekran kartı ({what}) yanıt vermedi: {} · {}.", times.get(l), ended.get(l)),
            format!("The graphics card ({what}) did not answer: {} · {}.", times.get(l), ended.get(l))));
    }
    let hung = !hangs.is_empty();
    let system_worked = alive && !stopped && !cut_off && e.events.is_ok();

    if e.symptom == Symptom::Freeze {
        r.findings.push(freeze(
            system_worked,
            stopped,
            cut_off,
            &hangs,
            evidence,
            open,
        ));
        return;
    }

    let (name, port) = mouse(e);
    let left = within
        .iter()
        .find(|x| x.kind == Kind::UsbGone && same_port(&x.device, &port))
        .copied();
    let mut swapped = false;
    if let Some(gone) = left {
        let back = within
            .iter()
            .find(|x| x.at > gone.at && x.kind == Kind::UsbFound && x.device == gone.device);
        let device = &gone.device;
        evidence.push(text!(l =>
            format!("\"{name}\" {device} yuvasından ayrıldı."),
            format!("\"{name}\" left port {device}.")));
        if let Some(b) = back {
            let (secs, product) = (b.at - gone.at, &b.text);
            swapped = !name.contains(product.as_str());
            evidence.push(text!(l =>
                format!("{} sonra aynı yuvada \"{product}\" bulundu.", duration(l, secs)),
                format!("\"{product}\" was found at the same port {} later.", duration(l, secs))));
        }
        if swapped {
            open.push(text!(
                "Yerine başka bir ürün takıldığı için bu ayrılma elle değiştirme gibi görünüyor; farenin ondan önce neden durduğunu açıklamaz.",
                "A different product took its place, so this looks like a replacement by hand; it does not explain why the mouse had stopped before."
            ));
        }
    } else if !name.is_empty() && e.events.is_ok() {
        evidence.push(text!(l =>
            format!("\"{name}\" bu aralıkta USB'den hiç ayrılmadı."),
            format!("\"{name}\" never left the USB bus in this period.")));
    }
    let elsewhere: Vec<&&Event> = within
        .iter()
        .filter(|x| x.kind == Kind::UsbError && !same_port(&x.device, &port))
        .collect();
    if let Some(x) = elsewhere.first() {
        let (n, d) = (elsewhere.len(), &x.device);
        open.push(text!(l =>
            format!("Başka bir yuvada ({d}) {n} USB hatası var; fareyle ilgili olduğunu gösteren kanıt yok."),
            format!("Another port ({d}) had {n} USB errors; nothing shows that they concern the mouse.")));
    }

    let wireless = is_wireless_name(&name)
        || e.mice
            .as_ref()
            .is_ok_and(|m| m.iter().any(|m| m.is_wireless()));
    let left = left.filter(|_| !swapped);
    if wireless && left.is_none() {
        open.push(text!(
            "Fare ile alıcısı arasındaki radyo bağlantısını sistem göremez: alıcı takılı kaldığı sürece kopma kaydı oluşmaz.",
            "The system cannot see the radio link between the mouse and its receiver: while the receiver is plugged in, no loss is recorded."
        ));
    }
    open.push(match e.mouse_battery.get() {
        Some(b) => text!(l => format!("Farenin bildirdiği pil %{b:.0}."), format!("The mouse reports a charge of {b:.0}%.")),
        None => text!(
            "Pil durumu bildirilmiyor. Pil, uzaklık, parazit ve farenin kendisi eşit derecede olası; hiçbiri ölçülmedi.",
            "No battery state is reported. The battery, distance, interference and the mouse itself are all possible; none was measured."
        ),
    });
    if system_worked {
        open.push(text!("Yalnız masaüstünün donması bu kayıtlarda görünmeyebilir; o sırada klavye çalıştıysa o da dışlanır.", "A freeze of the desktop alone may not show in these records; if the keyboard still worked, that is ruled out too."));
    }

    let named = (!name.is_empty()).then(|| Text::name(&name));
    let (problem, cause, certainty) = if stopped || cut_off {
        (
            text!(
                "Fare değil, sistem yanıt vermiyordu",
                "The system stopped responding, not the mouse"
            ),
            text!(
                "Aynı aralıkta sistemin kendisi durmuş.",
                "The system itself stopped in the same period."
            ),
            Certainty::Strong,
        )
    } else if hung && left.is_none() {
        (
            text!(
                "İmleç durduğunda ekran kartı da yanıt vermiyordu",
                "When the pointer stopped, the graphics card did not answer either"
            ),
            text!(
                "Kart yanıt vermezken görüntü yenilenmez ve imleç durmuş görünür. Farenin de durup durmadığı bu kayıtlardan anlaşılmaz.",
                "While the card does not answer, the picture stands still and the pointer seems to stop. These records do not show whether the mouse stopped as well."
            ),
            Certainty::Likely,
        )
    } else if left.is_some() {
        (
            text!(
                "Fare ya da alıcısı USB'den ayrıldı; sistem çalışıyordu",
                "The mouse or its receiver left the USB bus; the system was working"
            ),
            text!(
                "Çekirdek aygıtın yuvadan ayrıldığını kaydetti. Elle çekilmesi ile kendiliğinden kopması aynı görünür.",
                "The kernel recorded that the device left. Unplugging it and a fault look the same."
            ),
            Certainty::Proven,
        )
    } else if system_worked {
        (
            text!(
                "Fare durdu ama sistem kilitlenmedi",
                "The mouse stopped but the system did not lock up"
            ),
            text!(
                "Sorun fare ile alıcısı arasında ya da farenin kendisinde; hangisi olduğu ölçülemiyor.",
                "The problem is between the mouse and its receiver or in the mouse; which one cannot be measured."
            ),
            Certainty::Likely,
        )
    } else {
        (
            text!(
                "Farenin neden durduğu belirlenemedi",
                "Why the mouse stopped could not be determined"
            ),
            text!(
                "Kayıtlar sistemin o sırada çalıştığını göstermeye yetmiyor.",
                "The records do not suffice to show that the system was working."
            ),
            Certainty::Unknown,
        )
    };
    r.findings.push(Finding {
        id: "mouse",
        places: vec![],
        severity: Severity::Warning,
        problem,
        responsible: if stopped || cut_off || hung && left.is_none() { None } else { named.map(Into::into) },
        cause,
        certainty,
        evidence,
        impact: if left.is_some() || system_worked && !hung {
            text!("Yalnız fare etkilenir; açık programlar ve veriler güvende, yeniden başlatma gerekmez.", "Only the mouse is affected; open programs and data are safe and no restart is needed.")
        } else {
            text!("İmleç hareket etmez.", "The pointer does not move.")
        },
        open,
        remedies: vec![
            text!("Yeniden başlatmadan önce klavyeyi deneyin (Süper tuşu): çalışıyorsa sistem ayaktadır.", "Before restarting, try the keyboard (Super key): if it works, the system is alive."),
            text!("Sırayla deneyin: farenin pilini ya da şarjını, alıcıyı başka bir yuvada, başka bir fareyi. Sorunu kesen adım nedeni gösterir.", "Try in turn: the battery or charge, the receiver in another port, another mouse. The step that helps shows the cause."),
        ],
    });
}

/// Name and port of the mouse in use at the end of the period.
fn mouse(e: &Evidence) -> (String, String) {
    let (from, to) = e.period;
    // The one present when the trouble began, not a replacement.
    let recorded = |until: f64| {
        e.events()
            .iter()
            .rfind(|x| x.kind == Kind::MouseFound && x.at <= until)
            .map(|x| (x.text.clone(), x.device.clone()))
    };
    recorded(from)
        .or_else(|| recorded(to))
        .or_else(|| {
            let m = e.mice.as_ref().ok()?.first()?;
            Some((m.name.clone(), m.port.clone().unwrap_or_default()))
        })
        .unwrap_or_default()
}

/// `1-2.4` (bus and port) against `2.4` (port on some bus).
fn same_port(device: &str, port: &str) -> bool {
    !port.is_empty() && (device == port || device.split_once('-').is_some_and(|(_, p)| p == port))
}

/// Whether the first start within the period followed a sudden end.
fn first_start_was_unclean(events: &[Event], from: f64, to: f64) -> bool {
    let Some(i) = events
        .iter()
        .position(|x| x.kind == Kind::Boot && x.at >= from && x.at <= to)
    else {
        return false;
    };
    let before = &events[..i];
    let last = before
        .iter()
        .rfind(|x| matches!(x.kind, Kind::Boot | Kind::ShutdownBegun));
    last.is_some_and(|x| x.kind == Kind::Boot)
}

fn freeze(
    worked: bool,
    stopped: bool,
    cut_off: bool,
    hangs: &[&Fault],
    evidence: Vec<Text>,
    mut open: Vec<Text>,
) -> Finding {
    let (problem, cause, certainty) = if stopped {
        (
            text!("Sistem gerçekten durmuş", "The system really stopped"),
            text!(
                "Çekirdeğin kendi kaydı donmayı doğruluyor; ayrıntısı ilgili bulguda.",
                "The kernel's own record confirms the freeze; see the related finding."
            ),
            Certainty::Proven,
        )
    } else if cut_off {
        (
            text!("Sistem aniden kesilmiş", "The system ended suddenly"),
            text!(
                "Kapanış kaydı yok; donma, güç kesintisi ya da güç tuşu olabilir.",
                "There is no shutdown record; a freeze, a power cut or the power button are all possible."
            ),
            Certainty::Unknown,
        )
    } else if !hangs.is_empty() {
        let cause = if worked {
            text!(
                "Sistem o sırada kayıt yazmayı sürdürmüş; kart yanıt vermediği için görüntü donmuş olabilir. Çekirdek sistemin durduğunu yazmadı.",
                "The system went on writing records meanwhile; the picture may have frozen because the card did not answer. The kernel did not record a stop of the system."
            )
        } else {
            text!(
                "Kart yanıt vermediği için görüntü donmuş olabilir. Sistemin kendisinin durup durmadığı bu kayıtlardan anlaşılmaz.",
                "The picture may have frozen because the card did not answer. These records do not show whether the system itself stopped."
            )
        };
        (
            text!(
                "Ekran kartı bir süre yanıt vermemiş",
                "The graphics card did not answer for a while"
            ),
            cause,
            Certainty::Likely,
        )
    } else if worked {
        (
            text!(
                "Kayıtlara göre sistem kilitlenmedi",
                "According to the records the system did not lock up"
            ),
            text!(
                "Çekirdek ve hizmetler çalışmayı sürdürmüş. Donan şey bir program, masaüstü ya da giriş aygıtı olabilir.",
                "The kernel and services kept working. What froze may have been a program, the desktop or an input device."
            ),
            Certainty::Likely,
        )
    } else {
        (
            text!("Donma doğrulanamadı", "The freeze could not be confirmed"),
            text!(
                "Bu aralık için yeterli kayıt yok.",
                "There are not enough records for this period."
            ),
            Certainty::Unknown,
        )
    };
    open.push(text!(
        "Masaüstünün tek başına donması çekirdek kaydı bırakmaz.",
        "A freeze of the desktop alone leaves no kernel record."
    ));
    Finding {
        id: "freeze",
        places: vec![],
        severity: if stopped || hangs.iter().any(|f| f.outcome == Outcome::Failed) {
            Severity::Serious
        } else {
            Severity::Warning
        },
        problem,
        responsible: None,
        cause,
        certainty,
        evidence,
        impact: text!(
            "Yanıt alamadığınız sürece çalışamazsınız.",
            "You cannot work while nothing responds."
        ),
        open,
        remedies: vec![text!(
            "Tekrarında önce klavyeyi (Süper tuşu, Ctrl+Alt+F3) deneyin ve saati not edin; sonra bu teşhisi o saat için çalıştırın.",
            "Next time try the keyboard first (Super key, Ctrl+Alt+F3) and note the time; then run this diagnosis for that time."
        )],
    }
}
