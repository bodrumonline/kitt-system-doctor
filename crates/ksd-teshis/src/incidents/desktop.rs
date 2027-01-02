//! A crash of the desktop with what came before and after it. The crash, the
//! end of the session and the services that fell are facts of their own, and
//! what joins them is never told more firmly than the records carry it.

use ksd_olcum::crashes::desktop::{Desktop, Omen};
use ksd_olcum::crashes::{Role, Tie, Witness};
use ksd_olcum::faults::limits::{AFTERMATH, AT_ONCE, SHUTDOWN};
use ksd_olcum::faults::{Adapter, Boot};
use ksd_olcum::records::Record;

use super::{Context, Group, moment};
use crate::faults::device;
use crate::remedy::Remedy;
use crate::text::{Lang, Text, text};

/// Crashes whose course is shown step by step, the newest.
const COURSES: usize = 2;

#[derive(Default)]
pub(super) struct Told {
    pub meaning: Option<Text>,
    pub proven: Vec<Text>,
    pub likely: Vec<Text>,
    pub guessed: Vec<Text>,
    pub open: Vec<Text>,
    pub chain: Vec<Text>,
    pub remedies: Vec<Remedy>,
}

fn desktop(r: &Record) -> Option<&Desktop> {
    r.process.as_ref()?.desktop.as_deref()
}

/// A record of a service that is told with the crash that took it along. One
/// that is still failed now stays a matter of its own.
pub(super) fn taken<'a>(all: &'a [Record], r: &Record, c: &Context) -> Option<&'a Record> {
    let name = r.unit.as_deref().filter(|_| r.user)?;
    let now = c.units.get(&(name, true));
    if now.is_some_and(|u| u.active == "failed") {
        return None;
    }
    all.iter().find(|k| {
        let near = (-AT_ONCE..=AFTERMATH).contains(&(r.at - k.at));
        near && k.boot == r.boot
            && desktop(k).is_some_and(|d| d.units.iter().any(|u| u.unit == name))
    })
}

/// The session ended right after the crash, and the computer was not being
/// shut down.
pub(super) fn ended_session(r: &Record, c: &Context) -> bool {
    let down = c.ended.get(r.boot.as_str());
    desktop(r).is_some_and(|d| !d.ended.is_empty()) && down.is_none_or(|end| end - r.at >= SHUTDOWN)
}

fn role(r: Role) -> Text {
    match r {
        Role::Screen => text!(
            "Bu program ekranı çizer. Çökünce açık programlar ekran bağlantılarını yitirir.",
            "This program draws the screen. When it crashes, open programs lose their connection to the screen."
        ),
        Role::Windows => text!(
            "Bu program pencereleri düzenler.",
            "This program arranges the windows."
        ),
        Role::Shell => text!(
            "Bu program masaüstünün bir parçasıdır.",
            "This program is a part of the desktop."
        ),
        Role::Bridge => text!(
            "Bu program X11 için yazılmış programları Wayland oturumunda gösterir.",
            "This program shows programs made for X11 in a Wayland session."
        ),
        Role::Login => text!(
            "Bu program oturum açma ekranına ya da oturum yöneticisine aittir.",
            "This program belongs to the login screen or the session manager."
        ),
    }
}

fn witness(w: Witness) -> Text {
    match w {
        Witness::Login => text!(
            "oturum yöneticisinin kaydı",
            "a record of the login manager"
        ),
        Witness::Seat => text!("systemd-logind kaydı", "a record of systemd-logind"),
        Witness::Target => text!(
            "kullanıcının systemd kaydı (graphical-session.target)",
            "a record of the user's systemd (graphical-session.target)"
        ),
    }
}

/// Whether the place of the crash itself has to do with the graphics.
fn at_graphics(r: &Record) -> bool {
    const WORDS: [&str; 12] = [
        "crtc",
        "kms",
        "drm",
        "gpu",
        "egl",
        "glx",
        "vulkan",
        "framebuffer",
        "scanout",
        "swapchain",
        "mode_set",
        "modeset",
    ];
    let Some(s) = r.process.as_ref().and_then(|p| p.sign.as_ref()) else {
        return false;
    };
    let said = [&s.expression, &s.function, &s.source];
    let all = said.into_iter().chain(&s.calls);
    all.map(|w| w.to_lowercase())
        .any(|w| WORDS.iter().any(|x| w.contains(x)))
}

fn boot<'a>(r: &Record, c: &Context<'a>) -> Option<&'a Boot> {
    c.faults.boots.iter().find(|b| b.id == r.boot)
}

/// The card a line names, as the same start knew it.
fn meant(o: &Omen, b: Option<&Boot>) -> Option<Text> {
    let n = o.card?;
    Some(match b.and_then(|b| b.card(n)) {
        Some(a) => device(&a.hardware),
        None => text!(l =>
            format!("/dev/dri/card{n}; hangi aygıt olduğu bu açılışın kayıtlarında yok"),
            format!("/dev/dri/card{n}; the records of this start do not say which device that is")),
    })
}

/// Which card gave the picture and which had the trouble, where there are
/// several. Both come from the kernel's records of that start.
pub(super) fn cards(b: &Boot, struck: &[&str]) -> Vec<Text> {
    if b.cards.len() < 2 {
        return vec![];
    }
    let list = |want: &dyn Fn(&&Adapter) -> bool| -> Vec<Text> {
        let all = b.cards.iter().filter(want);
        all.map(|a| device(&a.hardware)).collect()
    };
    let join = |v: &[Text], l: Lang| v.iter().map(|t| t.get(l)).collect::<Vec<_>>().join("; ");
    let shown = list(&|a| a.shown);
    let bad = list(&|a| struck.contains(&a.hardware.address.as_str()));
    let mut out = vec![if shown.is_empty() {
        text!(
            "Görüntüyü hangi kartın verdiği kayıtlarda yok.",
            "The records do not say which card gave the picture."
        )
    } else {
        text!(l =>
            format!("Açılışta görüntüyü veren kart: {}", join(&shown, l)),
            format!("Card that gave the picture at the start: {}", join(&shown, l)))
    }];
    if !bad.is_empty() {
        out.push(text!(l =>
            format!("Hatanın ait olduğu kart: {}", join(&bad, l)),
            format!("Card the error is about: {}", join(&bad, l))));
    }
    if (b.cards.iter()).any(|a| a.dark && struck.contains(&a.hardware.address.as_str())) {
        out.push(text!(
            "Çekirdek hatanın ait olduğu kartta bağlı ekran bulamadı.",
            "The kernel found no screen connected to the card the error is about."
        ));
    }
    out
}

/// Cards that the crashes of this group are about, in the newest start.
pub(super) fn cards_of(g: &Group, c: &Context) -> Vec<Text> {
    let about = g.hits.iter().rev().find_map(|r| {
        let b = boot(r, c)?;
        let all = desktop(r)?.before.iter().filter_map(|o| b.card(o.card?));
        let all: Vec<&str> = all.map(|a| a.hardware.address.as_str()).collect();
        (!all.is_empty()).then_some((b, all))
    });
    about.map_or_else(Vec::new, |(b, struck)| cards(b, &struck))
}

fn names(all: &[(&str, usize)]) -> String {
    let one = |(n, k): &(&str, usize)| match k {
        1 => n.to_string(),
        k => format!("{n} ×{k}"),
    };
    all.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// Services by what ties them, each with the number of crashes.
fn fallen<'a>(all: &[&'a Desktop], of: &[Tie]) -> Vec<(&'a str, usize)> {
    let mut out: Vec<(&str, usize)> = Vec::new();
    let units = all.iter().flat_map(|d| &d.units);
    for u in units.filter(|u| of.contains(&u.tie)) {
        match out.iter_mut().find(|(n, _)| *n == u.unit) {
            Some((_, k)) => *k += 1,
            None => out.push((&u.unit, 1)),
        }
    }
    out
}

pub(super) fn tell(g: &Group, c: &Context) -> Told {
    let own: Vec<(&Record, &Desktop)> = (g.hits.iter())
        .filter_map(|r| Some((*r, desktop(r)?)))
        .collect();
    let Some((_, first)) = own.first() else {
        return Told::default();
    };
    let mut out = Told {
        meaning: Some(role(first.role)),
        ..Told::default()
    };
    let all: Vec<&Desktop> = own.iter().map(|(_, d)| *d).collect();
    let n = own.len();

    let ended: Vec<&(&Record, &Desktop)> =
        own.iter().filter(|(r, _)| ended_session(r, c)).collect();
    if let Some((r, d)) = ended.last() {
        let k = ended.len();
        let by: Vec<Text> = d.ended.iter().map(|e| witness(e.by)).collect();
        let by = |l: Lang| by.iter().map(|t| t.get(l)).collect::<Vec<_>>().join(", ");
        let late = d.ended[0].at - r.at;
        let late = late.max(0.0).round();
        out.proven.push(text!(l =>
            format!("Grafik oturumu kapandı: {n} çökmenin {k} tanesinde, sonuncusunda {late} sn sonra. Kanıtı: {}.", by(l)),
            format!("The graphical session ended: after {k} of {n} crashes, the last time {late} s later. Evidence: {}.", by(l))));
        if first.role == Role::Screen {
            out.likely.push(text!(
                "Oturumu muhtemelen bu çökme kapattı: ekranı çizen program çöktükten hemen sonra kapandı. Kayıtlar sırayı gösterir, nedeni yazmaz.",
                "This crash probably ended the session: it ended right after the program that draws the screen crashed. The records show the order, not the cause."
            ));
        }
    } else if all.iter().any(|d| d.closing) {
        out.open.push(text!(
            "Oturum çökmeden önce kapanmaya başlamıştı; onu bu çökme kapatmadı.",
            "The session had begun to close before the crash; this crash did not end it."
        ));
    } else {
        out.open.push(text!(
            "Oturumun kapandığını gösteren kayıt yok.",
            "No record shows that the session ended."
        ));
    }

    let told = fallen(&all, &[Tie::Own, Tie::Words]);
    if !told.is_empty() {
        let list = names(&told);
        out.proven.push(text!(l =>
            format!("Onunla birlikte düşen hizmetler: {list}. Ekran bağlantısını yitirdiklerini kendileri yazdı ya da çöken programın kendi hizmeti."),
            format!("Services that fell with it: {list}. They wrote themselves that they lost the screen, or are the service of the crashed program.")));
    }
    let silent = fallen(&all, &[Tie::Session]);
    if !silent.is_empty() {
        let list = names(&silent);
        out.likely.push(text!(l =>
            format!("Muhtemelen oturumla birlikte düşen hizmetler: {list}. Oturum kapanırken başarısız oldular, ama nedenlerini yazmadılar."),
            format!("Services that probably fell with the session: {list}. They failed while it ended, but did not write a reason of their own.")));
    }

    before(&own, c, &mut out);
    for (r, d) in own.iter().rev().take(COURSES).rev() {
        out.chain.extend(course(r, d, c));
    }
    if !out.chain.is_empty() {
        out.chain.push(text!(
            "Sıra tek başına neden-sonuç ilişkisini kanıtlamaz.",
            "The order alone does not prove cause and effect."
        ));
    }
    if first.role == Role::Screen {
        out.remedies.push(Remedy::undoable(
            text!(
                "Oturum açma ekranında başka bir oturum türü varsa (Wayland ya da X11) onunla deneyin.",
                "If the login screen offers another kind of session (Wayland or X11), try that."
            ),
            text!("Yalnızca sonraki oturumların türü.", "Only the kind of the next sessions."),
            text!(
                "Oturum açma ekranında eski türü seçin.",
                "Choose the former kind at the login screen."
            ),
        ));
    }
    out
}

/// What the process wrote about the graphics earlier in its own life.
fn before(own: &[(&Record, &Desktop)], c: &Context, out: &mut Told) {
    let with: Vec<&(&Record, &Desktop)> = own.iter().filter(|(_, d)| d.omens > 0).collect();
    let Some((r, d)) = with.last() else {
        return;
    };
    let Some(o) = d.before.last() else {
        return;
    };
    let (k, n, said, at) = (with.len(), own.len(), &o.text, moment(o.at));
    out.proven.push(text!(l =>
        format!("Aynı süreç çökmeden önce ekran kartıyla ilgili hata yazdı ({n} çökmenin {k} tanesinde). Sonuncusu, {at}: {said}"),
        format!("The same process wrote an error about the graphics before it crashed (in {k} of {n} crashes). The last one, {at}: {said}")));
    let card = meant(o, boot(r, c));
    let about = |l: Lang| match &card {
        Some(t) => format!(" ({})", t.get(l)),
        None => String::new(),
    };
    // The same process is one tie; only the place of the crash is a second.
    if at_graphics(r) {
        out.likely.push(text!(l =>
            format!("Çökme muhtemelen bu hatayla ilgili{}: aynı süreç yazdı ve çöktüğü yer de ekran kartı işiyle ilgili. Aradaki adımlar kayıtlı değil.", about(l)),
            format!("The crash probably has to do with this error{}: the same process wrote it, and the place where it crashed deals with the graphics as well. The steps between are not recorded.", about(l))));
    } else {
        out.guessed.push(text!(l =>
            format!("Çökmenin bu hatayla ilgisi{}", about(l)),
            format!("A connection of the crash with this error{}", about(l))));
    }
    out.open.push(text!(
        "Aynı hatanın çökme olmayan oturumlarda da yazılıp yazılmadığı sayılmadı.",
        "Whether the same error was written in sessions without a crash as well was not counted."
    ));
}

/// One crash from the first sign to the services, in order of time.
fn course(r: &Record, d: &Desktop, c: &Context) -> Vec<Text> {
    let mut steps: Vec<(f64, Text)> = Vec::new();
    let b = boot(r, c);
    if let Some(o) = d.before.last() {
        let what = meant(o, b).unwrap_or_else(|| Text::name("drm"));
        steps.push((o.at, text!(l =>
            format!("Öncül: ekran kartı hatası, {} · Kesinleşmiş: aynı süreç yazdı", what.get(l)),
            format!("Before: an error of the graphics, {} · Confirmed: written by the same process", what.get(l)))));
    }
    let name = &r.program;
    steps.push((
        r.at,
        text!(l => format!("{name} çöktü"), format!("{name} crashed")),
    ));
    if ended_session(r, c) {
        let e = &d.ended[0];
        let by = witness(e.by);
        steps.push((
            e.at,
            text!(l =>
            format!("Oturum kapandı · Kesinleşmiş: {}", by.get(l)),
            format!("The session ended · Confirmed: {}", by.get(l))),
        ));
    }
    for (ties, how) in [
        (
            &[Tie::Own, Tie::Words][..],
            text!(
                "Kesinleşmiş: kendi kayıtları",
                "Confirmed: their own records"
            ),
        ),
        (
            &[Tie::Session][..],
            text!(
                "Muhtemel: oturum kapanırken, nedenini yazmadan",
                "Likely: while the session ended, without a reason"
            ),
        ),
    ] {
        let mut own = d.units.iter().filter(|u| ties.contains(&u.tie));
        let Some(first) = own.next() else { continue };
        let n = own.count() + 1;
        let s = if n == 1 { "" } else { "s" };
        steps.push((
            first.at,
            text!(l =>
            format!("{n} hizmet başarısız oldu · {}", how.get(l)),
            format!("{n} service{s} failed · {}", how.get(l))),
        ));
    }
    if steps.len() < 2 {
        return vec![];
    }
    steps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let line = |(at, t): (f64, Text)| {
        let at = moment(at);
        text!(l => format!("{at} · {}", t.get(l)), format!("{at} · {}", t.get(l)))
    };
    steps.into_iter().map(line).collect()
}

#[cfg(test)]
#[path = "desktop_tests.rs"]
mod tests;
