//! The setup of the computer and its changes, a part of the page of crash
//! analysis. The user's own notes are written only when a button is pressed.

use std::io;

use ksd_olcum::journal;
use ksd_olcum::schedule::{from_local, local_time};
use ksd_olcum::setup::{Item, Key};
use ksd_rapor::history;
use ksd_teshis::crash::{Analysis, short, span};
use ksd_teshis::setup::{Change, Counter, Group, Notes, REPORTABLE, Side, Told, compare};
use ksd_teshis::setup::{counters_now, label, reason, value};
use ksd_teshis::text::Lang;
use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{self, t};
use crate::ui::task::Task;
use crate::{ChangeGroup, MainWindow, NamedLine, TableRow};

/// Versions and speeds are short; anything longer is a mistake.
const LONGEST: usize = 80;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Note {
    #[default]
    None,
    Saved,
    Added,
    Removed,
    /// The file of the notes could not be read or written.
    Failed(io::ErrorKind),
    NoValue,
    NoTime,
}

#[derive(Default)]
pub struct State {
    notes: Notes,
    lost: Option<io::ErrorKind>,
    writing: Option<Task<io::Result<Notes>>>,
    /// Said once the writing is done.
    then: Note,
    note: Note,
    open: bool,
    key: usize,
    device: usize,
}

type Named = ((u16, u16), String);

/// Parts whose sleep can be allowed or forbidden, each model once.
fn devices(a: &Analysis) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    for i in (a.setup.items.iter()).filter(|i| i.key == Key::RuntimeControl) {
        let Some(p) = &i.part else { continue };
        let id = (p.id.vendor, p.id.device);
        if !p.name.is_empty() && !out.iter().any(|(known, _)| *known == id) {
            out.push((id, p.name.clone()));
        }
    }
    out
}

/// "26.12.2026 02:45"
fn typed_time(s: &str) -> Option<f64> {
    let (date, time) = s.trim().split_once(' ')?;
    let mut d = date.split('.').map(|n| n.parse::<u32>().ok());
    let (day, month, year) = (d.next()??, d.next()??, d.next()??);
    let (h, m) = time.trim().split_once(':')?;
    from_local(
        year.try_into().ok()?,
        month,
        day,
        h.parse().ok()?,
        m.parse().ok()?,
    )
}

fn shown_time(at: f64) -> String {
    local_time(at).map_or(String::new(), |(y, mo, d, h, m, _)| {
        format!("{d:02}.{mo:02}.{y} {h:02}:{m:02}")
    })
}

/// For the field of the form.
pub fn now() -> String {
    shown_time(journal::now())
}

impl State {
    /// With each new analysis.
    pub fn take(&mut self, notes: io::Result<Notes>) {
        self.lost = notes.as_ref().err().map(io::Error::kind);
        self.notes = notes.unwrap_or_default();
    }

    pub fn poll(&mut self) -> bool {
        if self.writing.is_none() {
            return false;
        }
        let done = Task::take(&mut self.writing);
        if done.is_none() && self.writing.is_some() {
            return false;
        }
        self.note = match done {
            Some(Ok(notes)) => {
                self.notes = notes;
                self.lost = None;
                self.then
            }
            Some(Err(e)) => Note::Failed(e.kind()),
            None => Note::Failed(io::ErrorKind::Other),
        };
        true
    }

    fn write(&mut self, then: Note, what: impl FnOnce(&mut Notes) + Send + 'static) {
        if self.writing.is_none() {
            self.then = then;
            self.note = Note::None;
            self.writing = Some(Task::run(move || history::change(&history::path(), what)));
        }
    }

    pub fn save(&mut self, a: &Analysis) {
        let setup = a.setup.clone();
        self.write(Note::Saved, move |n| {
            n.saved.retain(|s| s.at != setup.at);
            n.saved.push(setup);
        });
    }

    pub fn show_form(&mut self, on: bool) {
        self.open = on;
        self.note = Note::None;
    }

    pub fn pick_key(&mut self, i: usize) {
        self.key = i.min(REPORTABLE.len() - 1);
    }

    pub fn pick_device(&mut self, i: usize) {
        self.device = i;
    }

    pub fn add(&mut self, a: &Analysis, before: &str, after: &str, when: &str) {
        match self.entry(a, before, after, when, journal::now()) {
            Ok(told) => {
                self.write(Note::Added, move |n| n.told.push(told));
                self.open = false;
            }
            Err(note) => self.note = note,
        }
    }

    fn entry(
        &self,
        a: &Analysis,
        before: &str,
        after: &str,
        when: &str,
        now: f64,
    ) -> Result<Told, Note> {
        let key = REPORTABLE[self.key];
        let clean = |s: &str| {
            let s = s.trim();
            let fits = s.len() <= LONGEST && !s.chars().any(char::is_control);
            fits.then(|| s.to_string()).ok_or(Note::NoValue)
        };
        let after = clean(after)?;
        if after.is_empty() {
            return Err(Note::NoValue);
        }
        let device = match key {
            Key::RuntimeControl => Some(
                (devices(a).into_iter())
                    .nth(self.device)
                    .ok_or(Note::NoValue)?,
            ),
            _ => None,
        };
        let at = typed_time(when).filter(|at| *at <= now);
        Ok(Told {
            at: at.ok_or(Note::NoTime)?,
            key,
            device,
            before: clean(before)?,
            after,
        })
    }

    pub fn remove(&mut self, i: usize) {
        if let Some(gone) = self.notes.told.get(i).cloned() {
            self.write(Note::Removed, move |n| {
                if let Some(at) = n.told.iter().position(|t| *t == gone) {
                    n.told.remove(at);
                }
            });
        }
    }

    fn message(&self) -> String {
        let why = |kind: io::ErrorKind| match kind {
            io::ErrorKind::InvalidData => t(
                "Notların dosyası bozuk; üzerine yazılmadı:",
                "The file of the notes is damaged; it was not written over:",
            ),
            io::ErrorKind::PermissionDenied => t(
                "Notların dosyasına erişilemiyor:",
                "The file of the notes cannot be reached:",
            ),
            _ => t(
                "Notların dosyası okunamadı ya da yazılamadı:",
                "The file of the notes could not be read or written:",
            ),
        };
        let path = || history::path().display().to_string();
        match (self.note, self.lost) {
            (Note::Failed(kind), _) | (Note::None, Some(kind)) => {
                format!("{} {}", why(kind), path())
            }
            (Note::None, None) => String::new(),
            (Note::Saved, _) => format!(
                "{} {}",
                t(
                    "Yapılandırma bu bilgisayarda kaydedildi:",
                    "The setup was saved on this computer:"
                ),
                path()
            ),
            (Note::Added, _) => t("Bildiriminiz eklendi.", "Your report was added.").into(),
            (Note::Removed, _) => t("Bildirim silindi.", "The report was removed.").into(),
            (Note::NoValue, _) => t(
                "Yeni değeri kısa bir metin olarak yazın.",
                "Type the new value as a short text.",
            )
            .into(),
            (Note::NoTime, _) => t(
                "Zamanı 26.12.2026 02:45 biçiminde yazın; ileri bir tarih olamaz.",
                "Type the time like 26.12.2026 02:45; it cannot lie in the future.",
            )
            .into(),
        }
    }
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn change(c: &Change, l: Lang) -> NamedLine {
    let shown = |v: &str| match v {
        "" => t("bilinmiyor", "not known").to_string(),
        v => value(c.key, v, l),
    };
    let device = c.device.as_ref().map(|d| format!(" · {d}"));
    NamedLine {
        name: format!(
            "{}{}: {} → {}",
            label(c.key).get(l),
            device.unwrap_or_default(),
            shown(&c.before),
            shown(&c.after)
        )
        .into(),
        body: format!("{} · {}", c.basis.text().get(l), c.check.text(c.key).get(l)).into(),
    }
}

fn side(name: &str, s: Side, l: Lang) -> TableRow {
    TableRow {
        a: name.into(),
        b: format!("{} – {}", short(s.from), short(s.to)).into(),
        c: span(l, s.ran).into(),
        d: s.starts.to_string().into(),
        e: s.crashes.to_string().into(),
        ..TableRow::default()
    }
}

fn group(g: &Group, l: Lang) -> ChangeGroup {
    let (from, to) = (g.before.to, g.after.from);
    let when = match to - from {
        ..60.0 => short(to),
        _ => format!("{} – {}", short(from), short(to)),
    };
    let faults = g.rows.iter().map(|r| NamedLine {
        name: match r.subject.as_str() {
            "" => r.title.get(l).into(),
            s => format!("{} · {s}", r.title.get(l)).into(),
        },
        body: match l {
            Lang::Tr => format!(
                "Önce {} ayrı zamanda, sonra {}",
                r.before,
                match r.after {
                    0 => "görülmedi".into(),
                    n => format!("{n} ayrı zamanda"),
                }
            ),
            Lang::En => format!(
                "Before at {} separate times, after {}",
                r.before,
                match r.after {
                    0 => "not seen".into(),
                    n => format!("at {n}"),
                }
            ),
        }
        .into(),
    });
    let verdict: Vec<&str> = g.verdict.iter().map(|v| v.get(l)).collect();
    ChangeGroup {
        title: format!("{} {when}", t("Değişiklikler:", "Changes:")).into(),
        changes: model(g.changes.iter().map(|c| change(c, l)).collect()),
        sides: model(vec![
            side(t("Önce", "Before"), g.before, l),
            side(t("Sonra", "After"), g.after, l),
        ]),
        faults: model(faults.collect()),
        verdict: verdict.join("\n").into(),
    }
}

fn counter(c: &Counter, l: Lang) -> NamedLine {
    let shown = |v: u64| value(c.key, &v.to_string(), l);
    let body = match c.earlier {
        Some((at, v)) => format!(
            "{} {} ({}) · {} +{}",
            t("önceki kayıt", "saved before"),
            shown(v),
            shown_time(at),
            t("artış", "increase"),
            c.now - v
        ),
        None => t(
            "Diskin bütün ömrü boyunca sayılan değer. Önceki değer kaydedilmediği için artış bilinmiyor.",
            "Counted over the whole life of the disk. No earlier value was saved, so the increase is not known.",
        )
        .into(),
    };
    NamedLine {
        name: format!("{} · {}: {}", label(c.key).get(l), c.device, shown(c.now)).into(),
        body: body.into(),
    }
}

fn row(i: &Item, l: Lang) -> TableRow {
    let part = i.part.as_ref().map(|p| match p.name.as_str() {
        "" => p.bdf.clone(),
        n => format!("{n} ({})", p.bdf),
    });
    TableRow {
        a: label(i.key).get(l).into(),
        b: part.unwrap_or_default().into(),
        c: match &i.value {
            Ok(v) => value(i.key, v, l).into(),
            Err(why) => format!("— {}", reason(i.key, *why, l)).into(),
        },
        d: i.source.into(),
        ..TableRow::default()
    }
}

fn told(told: &Told, l: Lang) -> SharedString {
    let device = told.device.as_ref().map(|(_, n)| format!(" · {n}"));
    format!(
        "{} · {}{}: {} → {}",
        shown_time(told.at),
        label(told.key).get(l),
        device.unwrap_or_default(),
        match told.before.as_str() {
            "" => t("bilinmiyor", "not known"),
            b => b,
        },
        told.after
    )
    .into()
}

/// What changes with every step of the form.
pub fn apply_form(window: &MainWindow, s: &State) {
    window.set_setup_note(s.message().into());
    window.set_setup_busy(s.writing.is_some());
    window.set_setup_open(s.open);
    window.set_setup_key(s.key as i32);
    window.set_setup_device(s.device as i32);
    window.set_setup_with_device(REPORTABLE[s.key] == Key::RuntimeControl);
}

pub fn apply(window: &MainWindow, s: &State, a: &Analysis) {
    let l = lang::current();
    let groups = compare(a, &s.notes, a.setup.at);
    let none = counters_now(a, &s.notes);
    let counters = groups.first().map_or(&none, |g| &g.counters);
    window.set_setup_counters(model(counters.iter().map(|c| counter(c, l)).collect()));
    window.set_setup_groups(model(groups.iter().map(|g| group(g, l)).collect()));
    window.set_setup_rows(model(a.setup.items.iter().map(|i| row(i, l)).collect()));
    window.set_setup_told(model(s.notes.told.iter().map(|x| told(x, l)).collect()));
    let keys = REPORTABLE.iter().map(|k| label(*k).get(l).into());
    window.set_setup_keys(model(keys.collect()));
    let names = devices(a).into_iter().map(|(_, n)| n.into());
    window.set_setup_devices(model(names.collect()));
    let saved = match s.notes.saved.last() {
        Some(last) => format!(
            "{} {} ({})",
            s.notes.saved.len(),
            t("kayıtlı yapılandırma var; sonuncusu", "saved setups; the last one"),
            shown_time(last.at)
        ),
        None => t(
            "Kayıtlı yapılandırma yok. BIOS ya da ayar değiştirmeden önce kaydederseniz sonrasıyla karşılaştırılabilir.",
            "No setup is saved. Save one before you change the BIOS or a setting, so that it can be compared afterwards.",
        )
        .into(),
    };
    window.set_setup_saved(saved.into());
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
