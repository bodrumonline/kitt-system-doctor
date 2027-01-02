//! Earlier starts of the computer and how they ended. The log is read when the
//! page opens and when the user asks, never on its own.

use std::io;

use ksd_olcum::devices::{Device, Role, below};
use ksd_olcum::faults::{Level, Outcome};
use ksd_olcum::service_detail::Record;
use ksd_rapor::history;
use ksd_teshis::Certainty;
use ksd_teshis::crash::{self, Analysis, Common, Ended, Gear, Past, Step, Suspect};
use ksd_teshis::faults as texts;
use ksd_teshis::incidents::moment;
use ksd_teshis::setup::Notes;
use ksd_teshis::text::{Lang, Text};
use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{self, t};
use crate::ui::task::Task;
use crate::ui::{blackbox, setup};
use crate::{CrashSession, CrashStep, FindingCard, FindingPart, MainWindow, NamedLine};

#[derive(Default)]
pub struct State {
    data: Option<Analysis>,
    task: Option<Task<(Analysis, io::Result<Notes>)>>,
    pub setup: setup::State,
    pub black_box: blackbox::State,
    /// The whole recording instead of its last minutes.
    long: bool,
    section: i32,
    /// `None` takes the latest crash, or the newest session without one.
    chosen: Option<usize>,
    /// The language the lists were made in; `None` when they must be remade.
    shown: Option<Lang>,
}

/// The part of the page about the black box.
const BLACK_BOX: i32 = 4;

/// Title, what the records are, and the records.
pub type Raw = (String, String, Vec<Record>);

impl State {
    pub fn reload(&mut self) {
        self.task = Some(Task::run(|| {
            let notes = history::load(&history::path());
            (crash::analyse(crash::read()), notes)
        }));
    }

    pub fn poll(&mut self) -> bool {
        if self.data.is_none() && self.task.is_none() {
            self.reload();
        }
        let news = self.section == BLACK_BOX && self.black_box.poll();
        let written = self.setup.poll() | news;
        if written {
            self.shown = None;
        }
        let Some((a, notes)) = Task::take(&mut self.task) else {
            return written;
        };
        self.setup.take(notes);
        // The list may have grown at its top.
        self.chosen = None;
        self.data = Some(a);
        self.shown = None;
        true
    }

    pub fn choose_section(&mut self, i: i32) {
        self.black_box.reload();
        self.section = i;
        self.shown = None;
    }

    pub fn choose(&mut self, i: usize) {
        self.chosen = Some(i);
        self.shown = None;
    }

    pub fn pick_curves(&mut self, long: bool) {
        self.long = long;
        self.shown = None;
    }

    /// The part of the page about the setup, once there is one.
    pub fn with_setup(&mut self, f: impl FnOnce(&mut setup::State, &Analysis)) {
        if let Some(a) = &self.data {
            f(&mut self.setup, a);
        }
    }

    /// For the button of the start page.
    pub fn latest(&mut self) {
        self.section = 0;
        self.chosen = None;
        self.shown = None;
    }

    fn index(&self) -> usize {
        let latest = self.data.as_ref().and_then(Analysis::last_crash);
        self.chosen.or(latest).unwrap_or(0)
    }

    fn past(&self) -> Option<&Past> {
        self.data.as_ref()?.sessions.get(self.index())
    }

    /// The last records of all programs of the chosen session.
    pub fn records(&self) -> Option<Raw> {
        let p = self.past().filter(|p| !p.tail.is_empty())?;
        let below = t(
            "Bu oturumun son kayıtları, bütün programlardan; en yenisi üstte.",
            "The last records of this session from all programs, newest first.",
        );
        let title = format!("{} {}", t("Son kayıtlar:", "Last records:"), moment(p.last));
        Some((title, below.into(), newest_first(&p.tail)))
    }

    /// The raw records of a suspect.
    pub fn follow(&self, suspect: usize) -> Option<Raw> {
        let s = self.past()?.suspects.get(suspect)?;
        let faults = &self.data.as_ref()?.faults;
        let f = faults.all.iter().find(|f| f.id == s.fault)?;
        let below = format!(
            "{} · {} {}",
            f.id,
            f.records,
            t("kayıt; en yenisi üstte.", "records, newest first.")
        );
        Some((
            s.title.get(lang::current()).into(),
            below,
            newest_first(&f.raw),
        ))
    }
}

fn newest_first(all: &[(f64, String)]) -> Vec<Record> {
    let record = |(at, text): &(f64, String)| Record {
        at: *at,
        text: text.clone(),
    };
    all.iter().rev().map(record).collect()
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn joined(all: &[Text], l: Lang) -> SharedString {
    let all: Vec<&str> = all.iter().map(|t| t.get(l)).collect();
    all.join("\n").into()
}

fn part(label: &str, text: SharedString) -> Option<FindingPart> {
    (!text.is_empty()).then(|| FindingPart {
        label: label.into(),
        text,
    })
}

/// Lamp, headline and the line below it.
fn overall(a: &Analysis) -> (i32, String, String) {
    let below = format!(
        "{} {} · {} {} · {} {}",
        a.sessions.len(),
        t("oturum incelendi", "sessions examined"),
        a.crashes,
        t("beklenmeyen bitiş", "unexpected ends"),
        a.orderly,
        t("düzgün kapanış", "orderly shutdowns")
    );
    match a.last_crash().map(|i| &a.sessions[i]) {
        Some(p) => {
            let when = format!(
                "{} {}",
                t("Son beklenmeyen bitiş:", "Latest unexpected end:"),
                moment(p.last)
            );
            (1, when, below)
        }
        // Grey, not green: what the log does not show may still have happened.
        None => (
            -1,
            t(
                "Günlükte beklenmeyen bitiş görünmüyor",
                "The log shows no unexpected end",
            )
            .into(),
            below,
        ),
    }
}

fn session(p: &Past, l: Lang) -> CrashSession {
    let (grave, _, loose) = p.counts;
    let mut detail = crash::span(l, p.ran);
    if p.ended != Ended::Unknown && grave > 0 {
        detail += &format!(" · {grave} {}", t("arıza", "faults"));
    }
    if loose > 0 {
        detail += &format!(" · {loose} {}", t("sınıfsız", "unclassified"));
    }
    CrashSession {
        when: format!("{} – {}", crash::short(p.first), crash::short(p.last)).into(),
        how: p.ended.text().get(l).into(),
        detail: detail.into(),
        level: match p.ended {
            Ended::Unexpected | Ended::Crashed => 2,
            Ended::Unknown => 1,
            Ended::Orderly | Ended::Running => 0,
        },
    }
}

fn step(s: &Step, before: bool, l: Lang) -> CrashStep {
    let apart = crash::span(l, s.apart);
    let mut detail = Vec::new();
    if s.outcome != Outcome::Unknown {
        detail.push(texts::outcome(s.outcome).get(l).to_string());
    }
    if s.records > 1 {
        detail.push(format!("{} {}", s.records, t("kayıt", "records")));
    }
    if !s.bdf.is_empty() {
        detail.push(s.bdf.clone());
    }
    CrashStep {
        apart: format!("{}{apart}", if before { "-" } else { "+" }).into(),
        title: s.title.get(l).into(),
        device: s.subject.as_str().into(),
        detail: detail.join(" · ").into(),
        text: s.text.as_str().into(),
        level: match s.level {
            Level::Note => 0,
            Level::Warning => 1,
            Level::Serious | Level::Critical => 2,
        },
    }
}

fn suspect(s: &Suspect, l: Lang) -> FindingCard {
    let parts = [
        part(t("Aygıt", "Device"), s.subject.as_str().into()),
        part(t("Destekleyen", "For it"), joined(&s.reasons, l)),
        part(t("Karşı çıkan", "Against it"), joined(&s.doubts, l)),
        part(t("Olası nedenler", "Possible causes"), joined(&s.causes, l)),
        part(t("Ne yapılabilir", "What to do"), joined(&s.remedies, l)),
        part(t("Olay kimliği", "Event id"), s.fault.as_str().into()),
    ];
    let first = s.reasons.first().map_or("", |r| r.get(l));
    let brief = match s.subject.as_str() {
        "" => first.to_string(),
        name => format!("{name}\n{first}"),
    };
    FindingCard {
        problem: s.title.get(l).into(),
        severity: match s.certainty {
            Certainty::Proven => 2,
            Certainty::Unknown => 0,
            _ => 1,
        },
        severity_text: s.certainty.text(l).into(),
        parts: model(parts.into_iter().flatten().collect()),
        brief: brief.into(),
        expanded: false,
        links: model(vec![t("Ham kayıtlar", "Raw records").into()]),
    }
}

fn gear(g: &Gear, l: Lang) -> NamedLine {
    let h = &g.hardware;
    let id = h.id.map(|i| format!("{:04x}:{:04x}", i.vendor, i.device));
    let today = match &g.today[..] {
        [] => t(
            "bugün bilgisayarda görünmüyor",
            "not visible on the computer today",
        )
        .into(),
        [one] if *one == h.address => {
            t("bugün de aynı adreste", "at the same address today").into()
        }
        others => format!(
            "{} {}",
            t("bugünkü adresi", "address today"),
            others.join(", ")
        ),
    };
    let mut body = [
        crash::role(g.role).get(l).to_string(),
        h.address.clone(),
        id.unwrap_or_default(),
        today,
        texts::matched(h.matched).get(l).to_string(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    if !g.below.is_empty() {
        body += &format!(
            "\n{} {}",
            t("Ona bağlı:", "Connected to it:"),
            g.below.join(", ")
        );
    }
    let name = match h.name.as_str() {
        "" => t("Adı bilinmeyen aygıt", "Device without a known name"),
        n => n,
    };
    NamedLine {
        name: name.into(),
        body: body.into(),
    }
}

fn common(c: &Common, a: &Analysis, l: Lang) -> NamedLine {
    let name = match c.subject.as_str() {
        "" => c.title.get(l).to_string(),
        s => format!("{} · {s}", c.title.get(l)),
    };
    let body = match l {
        Lang::Tr => format!(
            "{} beklenmeyen bitişin {} tanesinden önceki son saatte · düzgün kapanan {} oturumun {} tanesinde",
            a.crashes, c.near, a.orderly, c.orderly
        ),
        Lang::En => format!(
            "In the last hour before {} of {} unexpected ends · in {} of {} orderly sessions",
            c.near, a.crashes, c.orderly, a.orderly
        ),
    };
    NamedLine {
        name: name.into(),
        body: body.into(),
    }
}

/// Graphics and USB4, and the bridges with a fault or a setting of their own.
fn worth_showing(d: &Device, a: &Analysis) -> bool {
    let named = || {
        let gear = a.sessions.iter().flat_map(|s| &s.gear);
        gear.into_iter().any(|g| g.today.contains(&d.bdf))
    };
    d.graphics() || d.role == Role::Usb4 || d.role == Role::Bridge && named()
}

fn device(d: &Device, all: &[Device], l: Lang) -> NamedLine {
    let mut first = vec![crash::role(d.role).get(l).to_string(), d.bdf.clone()];
    first.push(format!("{:04x}:{:04x}", d.id.vendor, d.id.device));
    first.push(match d.driver.as_str() {
        "" => t("sürücüsü yok", "no driver").into(),
        n => format!("{} {n}", t("sürücü", "driver")),
    });
    let mut body = vec![first.join(" · ")];
    let p = &d.power;
    if let Some(status) = &p.status {
        let mut line = format!("{} {status}", t("Güç durumu", "Power state"));
        if let Some(c) = &p.control {
            line += &format!(" · {} {c}", t("ayar", "setting"));
        }
        if let Some((on, off)) = p.active.zip(p.suspended) {
            line += &format!(
                " · {} {} · {} {}",
                t("çalıştığı", "active"),
                crash::span(l, on),
                t("uyuduğu", "asleep"),
                crash::span(l, off)
            );
        }
        body.push(line);
    }
    if d.graphics() {
        let used: Vec<&str> = (d.connectors.iter())
            .filter(|c| c.connected)
            .map(|c| c.name.as_str())
            .collect();
        body.push(match &used[..] {
            [] => t("Bağlı ekran yok", "No screen connected").into(),
            some => format!("{} {}", t("Bağlı ekran:", "Screen on:"), some.join(", ")),
        });
    }
    if let Some(v) = &d.vbios {
        body.push(format!("VBIOS {v}"));
    }
    let hanging: Vec<String> = (below(all, &d.bdf).iter())
        .filter(|x| x.role != Role::Bridge && !x.name.is_empty())
        .map(|x| x.name.clone())
        .collect();
    if !hanging.is_empty() {
        body.push(format!(
            "{} {}",
            t("Ona bağlı:", "Connected to it:"),
            hanging.join(", ")
        ));
    }
    let name = match d.name.as_str() {
        "" => d.bdf.as_str(),
        n => n,
    };
    NamedLine {
        name: name.into(),
        body: body.join("\n").into(),
    }
}

fn verdict(p: &Past, l: Lang) -> Vec<FindingPart> {
    let boot = p.boot.get(..8).unwrap_or(&p.boot);
    [
        part(t("Kanıt", "Evidence"), joined(&p.proof, l)),
        part(t("Belirsiz", "Uncertain"), joined(&p.open, l)),
        part(
            t("Oturum", "Session"),
            format!(
                "{boot} · {} · {} {}",
                moment(p.first),
                crash::span(l, p.ran),
                t("çalıştı", "running")
            )
            .into(),
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub fn apply(window: &MainWindow, state: &mut State) {
    let l = lang::current();
    window.set_crash_loading(state.task.is_some());
    window.set_crash_section(state.section);
    setup::apply_form(window, &state.setup);
    if state.shown == Some(l) {
        return;
    }
    blackbox::apply(window, &state.black_box, l);
    let Some(a) = &state.data else { return };
    let (level, headline, below) = overall(a);
    window.set_crash_level(level);
    window.set_crash_headline(headline.into());
    window.set_crash_subline(below.into());
    window.set_crash_limits(joined(&a.limits, l));
    window.set_crash_chosen(state.index() as i32);
    window.set_crash_sessions(model(a.sessions.iter().map(|p| session(p, l)).collect()));
    window.set_crash_common(model(a.common.iter().map(|c| common(c, a, l)).collect()));
    let shown = a.devices.iter().filter(|d| worth_showing(d, a));
    window.set_crash_devices(model(shown.map(|d| device(d, &a.devices, l)).collect()));
    setup::apply(window, &state.setup, a);
    if let Some(p) = state.past() {
        window.set_crash_title(p.ended.text().get(l).into());
        window.set_crash_verdict(model(verdict(p, l)));
        window.set_crash_steps(model(p.steps.iter().map(|s| step(s, true, l)).collect()));
        window.set_crash_after(model(p.after.iter().map(|s| step(s, false, l)).collect()));
        window.set_crash_suspects(model(p.suspects.iter().map(|s| suspect(s, l)).collect()));
        window.set_crash_gear(model(p.gear.iter().map(|g| gear(g, l)).collect()));
        blackbox::apply_curves(window, p.recording.as_deref(), state.long, l);
        window.set_crash_steps_note(steps_note(p).into());
        window.set_crash_records(match p.tail.len() {
            0 => SharedString::default(),
            n => format!("{} ({n})", t("Son kayıtlar", "Last records")).into(),
        });
    }
    state.shown = Some(l);
}

fn steps_note(p: &Past) -> String {
    let mut note = t(
        "Süreler oturumun bitişine göredir. Sıra kesindir, aralarındaki bağ değil.",
        "Times count back from the end of the session. The order is certain, a connection is not.",
    )
    .to_string();
    if p.more > 0 {
        note += &format!(
            " {} {}",
            p.more,
            t("önemsiz adım gösterilmiyor.", "minor steps are not shown.")
        );
    }
    note
}

#[cfg(test)]
#[path = "crash_tests.rs"]
mod tests;
