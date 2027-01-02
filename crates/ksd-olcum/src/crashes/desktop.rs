//! Crashes of the programs a desktop is made of: what the same process wrote
//! about the graphics before, whether the session really ended, and which
//! services fell with it. That the program crashed and that the session ended
//! are two facts, and each needs a record of its own.

use std::collections::{HashMap, HashSet};

use super::sign;
use crate::faults::limits::{AFTERMATH, AT_ONCE};
use crate::faults::{is_boot, nodes};
use crate::records::{Note, Record, entries};

/// Crashes asked about, the newest ones, and units of them.
const MOST: usize = 20;
const UNITS: usize = 60;
/// Lines kept of what a process wrote before.
const OMENS: usize = 3;
const FIELDS: &str = "--output-fields=MESSAGE,MESSAGE_ID,USER_UNIT,SYSLOG_IDENTIFIER,_PID,_UID,_SYSTEMD_UNIT,_SYSTEMD_USER_UNIT";

// Documented in systemd's `sd-messages.h`; they never change.
pub(super) const STOPPED: &str = "9d1aaa27d60140bd96365438aad20286";
pub(super) const SESSION_GONE: &str = "3354939424b4456d9802ca8333ed424a";

/// What a program does for the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Draws the screen; every window loses its connection with it.
    Screen,
    /// Only arranges the windows of an X server.
    Windows,
    /// Panels, background and the program that keeps the session.
    Shell,
    /// Shows programs made for X in a Wayland session.
    Bridge,
    /// Login screen and session manager.
    Login,
}

const SCREEN: [&str; 18] = [
    "gnome-shell",
    "gnome-kiosk",
    "mutter",
    "kwin_wayland",
    "sway",
    "Hyprland",
    "hyprland",
    "labwc",
    "wayfire",
    "river",
    "niri",
    "cage",
    "phoc",
    "weston",
    "cosmic-comp",
    "miriway",
    "Xorg",
    "Xorg.bin",
];
const WINDOWS: [&str; 10] = [
    "kwin_x11",
    "xfwm4",
    "cinnamon",
    "muffin",
    "marco",
    "metacity",
    "openbox",
    "i3",
    "compiz",
    "budgie-wm",
];
const SHELL: [&str; 14] = [
    "plasmashell",
    "ksmserver",
    "startplasma-wayland",
    "startplasma-x11",
    "xfce4-session",
    "xfce4-panel",
    "xfdesktop",
    "cinnamon-session",
    "cinnamon-session-binary",
    "gnome-session-binary",
    "gnome-session-service",
    "mate-session",
    "mate-panel",
    "lxqt-session",
];
const LOGIN: [&str; 14] = [
    "gdm",
    "gdm3",
    "gdm-session-worker",
    "gdm-wayland-session",
    "gdm-x-session",
    "sddm",
    "sddm-helper",
    "sddm-greeter",
    "sddm-greeter-qt6",
    "lightdm",
    "lightdm-gtk-greeter",
    "greetd",
    "lxdm",
    "plasmalogin",
];

/// By the name of the file. Some distributions start the real program as
/// `.sway-wrapped`.
pub fn role(program: &str) -> Option<Role> {
    let plain = program.trim_start_matches('.').trim_end_matches("-wrapped");
    let is = |all: &[&str]| all.contains(&plain);
    match plain {
        _ if is(&SCREEN) => Some(Role::Screen),
        _ if is(&WINDOWS) => Some(Role::Windows),
        _ if is(&SHELL) => Some(Role::Shell),
        "Xwayland" => Some(Role::Bridge),
        _ if is(&LOGIN) => Some(Role::Login),
        _ => None,
    }
}

/// Trouble with the graphics that the same process wrote before it crashed.
#[derive(Clone, Debug, PartialEq)]
pub struct Omen {
    pub at: f64,
    pub text: String,
    /// The number in `/dev/dri/cardN`, where it names one.
    pub card: Option<u32>,
}

/// Who recorded that the session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Witness {
    /// The login manager closed the session it had opened.
    Login,
    /// `systemd-logind` removed the very session the program ran in.
    Seat,
    /// The user's systemd stopped `graphical-session.target`.
    Target,
}

#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub at: f64,
    pub by: Witness,
}

/// What ties a failed service to the crash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tie {
    /// The service the program itself ran as.
    Own,
    /// It wrote that it lost the screen.
    Words,
    /// A service of the same user that failed while the session ended; its
    /// own reason is not recorded.
    Session,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fallen {
    pub unit: String,
    pub at: f64,
    pub tie: Tie,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desktop {
    pub role: Role,
    /// The newest lines, oldest first, and how many there were.
    pub before: Vec<Omen>,
    pub omens: usize,
    /// Each witness once, in order of time.
    pub ended: Vec<End>,
    /// The session was being closed already when the program crashed.
    pub closing: bool,
    pub units: Vec<Fallen>,
}

/// A record of one of the queries, with what is needed here.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Line {
    pub boot: String,
    pub at: f64,
    pub pid: u32,
    pub uid: Option<u32>,
    /// Unit of the system and of the user the writer ran in.
    pub unit: String,
    pub user_unit: String,
    /// Unit the record is about, and its kind.
    pub about: String,
    pub id: String,
    pub text: String,
}

pub(super) fn parse(text: &str) -> Vec<Line> {
    let all = entries(text).filter_map(|e| {
        let own = |k: &str| e.get(k).copied().unwrap_or("").to_string();
        Some(Line {
            boot: own("_BOOT_ID"),
            at: e.get("__REALTIME_TIMESTAMP")?.parse::<f64>().ok()? / 1e6,
            pid: own("_PID").parse().unwrap_or(0),
            uid: own("_UID").parse().ok(),
            unit: own("_SYSTEMD_UNIT"),
            user_unit: own("_SYSTEMD_USER_UNIT"),
            about: own("USER_UNIT"),
            id: own("MESSAGE_ID"),
            text: own("MESSAGE"),
        })
    });
    all.collect()
}

/// Trouble of the graphics, in the words of any compositor or display server.
fn omen(text: &str) -> Option<Omen> {
    const ABOUT: [&str; 9] = [
        "/dev/dri/",
        "page flip",
        "pageflip",
        "atomic commit",
        "atomic modeset",
        "drm",
        "gpu reset",
        "device lost",
        "context lost",
    ];
    const WRONG: [&str; 8] = [
        "fail",
        "error",
        "timed out",
        "timeout",
        "lost",
        "busy",
        "denied",
        "reset",
    ];
    let low = text.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| low.contains(w));
    // The last words tell of the crash itself.
    let last = low.contains("assertion") || sign::said(&[text]).is_some();
    (has(&ABOUT) && has(&WRONG) && !last).then(|| Omen {
        at: 0.0,
        text: text.trim().to_string(),
        card: nodes::card(text),
    })
}

/// Whether a program says that the screen it drew on is gone.
fn lost(text: &str) -> bool {
    const WORDS: [&str; 10] = [
        "lost connection to wayland",
        "lost connection to the wayland",
        "error reading events from display",
        "error dispatching to wayland display",
        "the wayland connection broke",
        "the wayland connection experienced a fatal error",
        "cannot open display",
        "could not connect to display",
        "needs a running display server",
        "fatal io error",
    ];
    let low = text.to_lowercase();
    WORDS.iter().any(|w| low.contains(w))
}

/// Login managers as their PAM service begins; the greeter's own session is
/// none of a user.
fn login(text: &str) -> bool {
    const SERVICES: [&str; 6] = ["gdm", "sddm", "lightdm", "greetd", "lxdm", "plasmalogin"];
    let Some((service, rest)) = (text.strip_prefix("pam_unix(")).and_then(|t| t.split_once(':'))
    else {
        return false;
    };
    rest.starts_with("session): session closed")
        && SERVICES.iter().any(|s| service.starts_with(s))
        && !["greeter", "launch-environment"]
            .iter()
            .any(|w| service.contains(w))
}

/// The start and process number of desktop programs that crashed.
fn fell(r: &Record) -> Option<(String, u32, Role)> {
    let p = r.process.as_ref()?;
    matches!(r.note, Some(Note::Crashed(_)))
        .then(|| Some((r.boot.clone(), p.pid, role(&r.program)?)))
        .flatten()
        .filter(|(boot, ..)| is_boot(boot))
}

fn query(since: f64, asked: &[String]) -> Vec<Line> {
    if asked.is_empty() {
        return vec![];
    }
    let since = format!("--since=@{:.0}", since - AFTERMATH);
    let mut args = vec!["-o", "export", FIELDS, &since];
    args.extend(asked.iter().map(String::as_str));
    // Without these lines the crash still stands, only alone.
    crate::journal::query(&args).map_or_else(|_| vec![], |t| parse(&t))
}

/// Matches joined by "or".
fn any(all: impl Iterator<Item = Vec<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for one in all {
        if !out.is_empty() {
            out.push("+".to_string());
        }
        out.extend(one);
    }
    out
}

/// Services of users that failed in the window after a program that draws the
/// screen crashed.
fn failed<'a>(records: &'a [Record], crash: &'a Record) -> impl Iterator<Item = &'a Record> {
    records.iter().filter(move |r| {
        let made = matches!(r.note, Some(Note::Failed(_) | Note::NotStarted(_)));
        made && r.user && r.boot == crash.boot && after(crash.at, r.at)
    })
}

fn after(crash: f64, at: f64) -> bool {
    (-AT_ONCE..=AFTERMATH).contains(&(at - crash))
}

/// Gives each crash of a desktop program what belongs to it.
pub(crate) fn add(records: &mut [Record], since: f64) {
    let all: Vec<(String, u32, Role)> = records.iter().rev().filter_map(fell).take(MOST).collect();
    if all.is_empty() {
        return;
    }
    let own = any((all.iter()).map(|(b, p, _)| vec![format!("_BOOT_ID={b}"), format!("_PID={p}")]));
    let names = [
        "gdm-password]",
        "gdm-autologin]",
        "gdm-fingerprint]",
        "gdm-smartcard]",
        "gdm-passkey]",
        "gdm-switchable-auth]",
        "sddm-helper",
        "sddm",
        "lightdm",
        "greetd",
        "lxdm-session",
        "lxdm-binary",
        "plasmalogin-helper",
    ];
    let mut ends: Vec<Vec<String>> = vec![
        vec![
            format!("MESSAGE_ID={STOPPED}"),
            "USER_UNIT=graphical-session.target".into(),
        ],
        vec![format!("MESSAGE_ID={SESSION_GONE}")],
    ];
    ends.extend(names.map(|n| vec![format!("SYSLOG_IDENTIFIER={n}")]));
    let mut units: Vec<(String, String)> = Vec::new();
    for c in records.iter().rev().filter(|r| drew(r)).take(MOST) {
        for u in failed(records, c).filter_map(|r| r.unit.clone()) {
            let key = (c.boot.clone(), u);
            if units.len() < UNITS && !units.contains(&key) {
                units.push(key);
            }
        }
    }
    let words = any((units.iter())
        .map(|(b, u)| vec![format!("_BOOT_ID={b}"), format!("_SYSTEMD_USER_UNIT={u}")]));
    let lines = Lines {
        own: query(since, &own),
        ends: query(since, &any(ends.into_iter())),
        words: query(since, &words),
    };
    put(records, &lines);
}

fn drew(r: &Record) -> bool {
    fell(r).is_some_and(|(.., role)| role == Role::Screen)
}

#[derive(Debug, Default)]
pub(super) struct Lines {
    /// Of the processes that crashed.
    pub own: Vec<Line>,
    /// That a session or its target ended.
    pub ends: Vec<Line>,
    /// Of the services that failed afterwards.
    pub words: Vec<Line>,
}

pub(super) fn put(records: &mut [Record], lines: &Lines) {
    let mut own: HashMap<(&str, u32), Vec<&Line>> = HashMap::new();
    for l in &lines.own {
        own.entry((&l.boot, l.pid)).or_default().push(l);
    }
    let found: Vec<(usize, Desktop)> = (records.iter().enumerate())
        .filter_map(|(i, r)| {
            let (boot, pid, role) = fell(r)?;
            let own = own
                .get(&(boot.as_str(), pid))
                .map_or(&[][..], Vec::as_slice);
            Some((i, of(r, role, own, lines, records)))
        })
        .collect();
    for (i, d) in found {
        if let Some(p) = &mut records[i].process {
            p.desktop = Some(Box::new(d));
        }
    }
}

fn of(r: &Record, role: Role, own: &[&Line], lines: &Lines, records: &[Record]) -> Desktop {
    let mut before: Vec<Omen> = (own.iter())
        .filter(|l| l.at <= r.at)
        .filter_map(|l| {
            Some(Omen {
                at: l.at,
                ..omen(&l.text)?
            })
        })
        .collect();
    let omens = before.len();
    before.drain(..omens.saturating_sub(OMENS));

    let uid = own.iter().find_map(|l| l.uid);
    let scope = (own.iter()).find_map(|l| l.unit.strip_prefix("session-")?.strip_suffix(".scope"));
    let witness = |l: &Line| match l.id.as_str() {
        STOPPED => (uid.is_some() && l.uid == uid).then_some(Witness::Target),
        SESSION_GONE => {
            let gone = l.text.strip_prefix("Removed session ")?;
            (scope == Some(gone.trim_end_matches('.'))).then_some(Witness::Seat)
        }
        _ => login(&l.text).then_some(Witness::Login),
    };
    let here = lines.ends.iter().filter(|l| l.boot == r.boot);
    let all: Vec<End> = here
        .filter_map(|l| {
            Some(End {
                at: l.at,
                by: witness(l)?,
            })
        })
        .collect();
    // Who logs out ends the session first and the program second.
    let closing = (all.iter()).any(|e| (-AFTERMATH..-AT_ONCE).contains(&(e.at - r.at)));
    let mut ended: Vec<End> = Vec::new();
    for e in all.into_iter().filter(|e| !closing && after(r.at, e.at)) {
        if !ended.iter().any(|k| k.by == e.by) {
            ended.push(e);
        }
    }
    ended.sort_by(|a, b| a.at.total_cmp(&b.at));

    let mut units: Vec<Fallen> = Vec::new();
    if role == Role::Screen && !closing {
        let mut unit = own.iter().map(|l| l.user_unit.as_str());
        let unit = unit.rfind(|u| !u.is_empty()).or(r.unit.as_deref());
        let told: HashSet<&str> = (lines.words.iter())
            .filter(|l| l.boot == r.boot && after(r.at, l.at) && lost(&l.text))
            .map(|l| l.user_unit.as_str())
            .collect();
        for f in failed(records, r).filter(|f| uid.is_none() || f.uid.is_none() || f.uid == uid) {
            let Some(name) = f.unit.as_deref() else {
                continue;
            };
            let tie = if unit == Some(name) {
                Tie::Own
            } else if told.contains(name) {
                Tie::Words
            } else if !ended.is_empty() {
                Tie::Session
            } else {
                // Close in time and nothing else.
                continue;
            };
            if !units.iter().any(|u| u.unit == name) {
                units.push(Fallen {
                    unit: name.to_string(),
                    at: f.at,
                    tie,
                });
            }
        }
    }
    Desktop {
        role,
        before,
        omens,
        ended,
        closing,
        units,
    }
}

#[cfg(test)]
#[path = "desktop_tests.rs"]
mod tests;
