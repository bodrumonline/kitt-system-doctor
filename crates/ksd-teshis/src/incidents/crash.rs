//! Crashes of programs: what the record proves of them, and what it does not.

use ksd_olcum::crashes::{How, Report, Sign, sign};
use ksd_olcum::records::{Note, Record};

use super::explain::{Explained, base};
use super::{Context, Group, desktop};
use crate::remedy::Remedy;
use crate::text::{Text, text};

/// Program and signature: crashes that share both are one matter.
pub(super) fn identity(r: &Record) -> Option<(String, String)> {
    let sign = sign_of(r);
    let key = sign.as_ref().map_or(String::new(), Sign::key);
    if let Some(Note::Crashed(_)) = r.note {
        return Some((r.program.clone(), key));
    }
    let thread = r.kernel.then(|| sign::fallen(&r.text)).flatten()?.name;
    // The kernel names the thread; the file it ran tells the program.
    let program = sign.as_ref()?.spot.as_ref().and_then(|s| s.program());
    Some((program.unwrap_or(thread).to_string(), key))
}

fn sign_of(r: &Record) -> Option<Sign> {
    let known = r.process.as_ref().and_then(|p| p.sign.clone());
    known.or_else(|| Some(sign::fallen(r.kernel.then_some(r.text.as_str())?)?.sign()))
}

/// Why there is no report to look into, by how many crashes.
fn reports(g: &Group) -> Vec<Text> {
    let count = |s: Report| {
        (g.hits.iter())
            .filter(|r| r.process.as_ref().is_some_and(|p| p.report == s))
            .count()
    };
    let (kept, gone) = (count(Report::Kept), count(Report::Gone));
    let (skipped, refused) = (count(Report::Skipped), count(Report::Refused));
    let all = [
        (
            kept,
            text!(l =>
            format!("Apport raporu duruyor: {kept} çökme."),
            format!("Apport still has the report of {kept} of the crashes.")),
        ),
        (
            gone,
            text!(l =>
            format!("Apport raporu yazılmış, ama artık yok: {gone} çökme."),
            format!("Apport wrote a report of {gone} of the crashes, but it is gone.")),
        ),
        (
            skipped,
            text!(l =>
            format!("Apport rapor tutmadı, çünkü aynı programın önceki raporu duruyordu: {skipped} çökme."),
            format!("Apport kept no report of {skipped} of the crashes, because an earlier one of the program was still there.")),
        ),
        (
            refused,
            text!(l =>
            format!("Apport rapor tutmadı, çünkü program bir paketten gelmiyor ya da listeyle dışlanmış: {refused} çökme."),
            format!("Apport kept no report of {refused} of the crashes, because the program belongs to no package or is excluded by a list.")),
        ),
    ];
    all.into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, t)| t)
        .collect()
}

/// What the record itself states of the end.
fn how(h: How) -> Text {
    match h {
        How::Assertion => text!(
            "Program kendi içindeki bir denetimin tutmadığını gördü ve kendini durdurdu.",
            "The program saw that a check of its own did not hold, and stopped itself."
        ),
        How::Panic => text!(
            "Program düzeltemediği bir durumla karşılaştı ve kendini durdurdu (Rust panic).",
            "The program met a state it could not handle, and stopped itself (Rust panic)."
        ),
        How::Exception => text!(
            "Programda oluşan bir hatayı hiçbir bölümü karşılamadı; program durduruldu (C++).",
            "No part of the program handled an error raised in it; it was stopped (C++)."
        ),
        How::Fatal => text!(
            "Program sürdüremeyeceğini bildirip kendini durdurdu.",
            "The program said that it cannot go on, and stopped itself."
        ),
        How::Breakpoint => text!(
            "Program kendini durdurdu (int3, SIGTRAP). Bellek erişim hatası değildir; program bunu beklemediği bir durumda bilerek yapar.",
            "The program stopped itself (int3, SIGTRAP). This is no bad memory access; programs do it on purpose in a state they do not expect."
        ),
        How::Opcode => text!(
            "Program geçersiz bir komuta geldi (SIGILL). Derleyiciler böyle komutları ulaşılmaması gereken yerlere bilerek koyar; tek başına işlemci arızası göstermez.",
            "The program reached an invalid command (SIGILL). Compilers place such commands where a program must never get to; this alone shows no fault of the processor."
        ),
        How::Protection => text!(
            "Program geçersiz bir adres kullandı ve işlemci bunu reddetti (general protection fault).",
            "The program used an invalid address and the processor refused it (general protection fault)."
        ),
        How::Segfault => text!(
            "Program olmayan ya da kendine ait olmayan bir belleğe erişti (segfault).",
            "The program used memory that does not exist or is not its own (segfault)."
        ),
        How::Trap => text!(
            "İşlemci programın bir işlemini reddetti, örneğin sıfıra bölmeyi.",
            "The processor refused an operation of the program, such as a division by zero."
        ),
    }
}

/// The place where it ended, as the record has it.
fn place(s: &Sign) -> Vec<Text> {
    let mut out = Vec::new();
    let (x, f, src) = (&s.expression, &s.function, &s.source);
    if !x.is_empty() {
        let mut at: Vec<&str> = [f, src].map(String::as_str).into();
        at.retain(|w| !w.is_empty());
        let at = match at.is_empty() {
            true => String::new(),
            false => format!(" ({})", at.join(", ")),
        };
        out.push(match s.how {
            How::Assertion => text!(l =>
                format!("Tutmayan denetim: {x}{at}. Bunu programın kendisi yazdı."),
                format!("The check that did not hold: {x}{at}. The program itself wrote this.")),
            _ => text!(l =>
                format!("Programın son sözü: {x}{at}"),
                format!("The last words of the program: {x}{at}")),
        });
    }
    if let Some(p) = &s.spot {
        let (m, o) = (&p.module, p.offset);
        out.push(text!(l =>
            format!("Durduğu yer: {m}, ofset {o:x}. Bunu çekirdek yazdı."),
            format!("Where it ended: {m}, offset {o:x}. The kernel wrote this.")));
    }
    if !s.calls.is_empty() {
        let calls = s.calls.join(" ← ");
        out.push(text!(l =>
            format!("Yığının üstündeki işlevler: {calls}"),
            format!("Functions on top of the stack: {calls}")));
    }
    out
}

/// What a Chromium or Electron program used the process for.
fn kinds(g: &Group) -> Option<Text> {
    let mut all: Vec<&str> = (g.hits.iter())
        .filter_map(|r| r.process.as_ref()?.kind)
        .collect();
    all.sort_unstable();
    all.dedup();
    let list = all.join(", ");
    (!all.is_empty()).then(|| {
        text!(l =>
            format!("Programın bu süreci kullandığı iş: {list}"),
            format!("What the program used this process for: {list}"))
    })
}

fn remedies() -> Vec<Remedy> {
    vec![
        Remedy::free(text!(
            "Çökme sırasında ne yaptığınızı not edin; aynı işte yineleniyor mu, bakın.",
            "Note what you were doing, and see whether it repeats with the same work."
        )),
        Remedy::free(text!(
            "Değişik programlar rastgele çöküyorsa bellek testi yapın.",
            "If various programs crash at random, run a memory test."
        )),
        Remedy::undoable(
            text!(
                "Eklentilerini kapatıp deneyin.",
                "Try the program without its add-ons."
            ),
            text!(
                "Yalnızca programın eklenti ayarı.",
                "Only which add-ons the program uses."
            ),
            text!("Eklentileri yeniden açın.", "Turn the add-ons on again."),
        ),
        Remedy::lasting(
            text!("Programı güncelleyin.", "Update the program."),
            text!("Kurulu sürüm.", "The installed version."),
            text!(
                "Yalnızca eski sürüm hâlâ sunuluyorsa kurulabilir.",
                "Only possible while the older version is still offered."
            ),
        ),
    ]
}

pub(super) fn explain(g: &Group, c: &Context) -> Explained {
    let name = &g.subject;
    let sign = g.hits.iter().rev().find_map(|r| sign_of(r));
    let sign = sign.as_ref();
    let mut open = reports(g);
    match sign {
        None => open.push(text!(
            "Programın neresinde durduğunu hiçbir kayıt yazmıyor. Bu yüzden buradaki çökmelerin aynı hata olduğu söylenemez.",
            "No record tells where in the program it ended. So the crashes here cannot be said to be the same error."
        )),
        Some(s) if s.how == How::Opcode || s.how.by_itself() => open.push(text!(
            "Kayıt programın nerede durduğunu kanıtlar, bu duruma nasıl geldiğini göstermez.",
            "The record proves where the program stopped, not how it came to that state."
        )),
        Some(_) => open.push(text!(
            "Yanlış adresin nereden geldiğini kayıt göstermez.",
            "The record does not show where the wrong address came from."
        )),
    }
    let stopped = sign.is_some_and(|s| s.how == How::Breakpoint);
    let told = desktop::tell(g, c);
    let mut proven = sign.map(place).unwrap_or_default();
    proven.extend(told.proven);
    open.extend(told.open);
    let mut causes = told.guessed;
    causes.push(text!(
        "Programın kendi hatası, uyumsuz eklentisi ya da kitaplığı",
        "A bug of the program, or an add-on or library that does not fit"
    ));
    let mut remedies = remedies();
    remedies.extend(told.remedies);
    let meaning = sign.map_or_else(
        || {
            text!(
                "Program beklenmedik biçimde sonlandı.",
                "The program ended unexpectedly."
            )
        },
        |s| how(s.how),
    );
    Explained {
        origin: kinds(g),
        proven,
        likely: told.likely,
        open,
        causes,
        remedies,
        ..base(
            1,
            if stopped {
                text!(l => format!("Program kendini durdurdu: {name}"), format!("Program stopped itself: {name}"))
            } else {
                text!(l => format!("Program çöktü: {name}"), format!("Program crashed: {name}"))
            },
            match told.meaning {
                Some(role) => text!(l =>
                    format!("{} {}", meaning.get(l), role.get(l)),
                    format!("{} {}", meaning.get(l), role.get(l))),
                None => meaning,
            },
        )
    }
}
