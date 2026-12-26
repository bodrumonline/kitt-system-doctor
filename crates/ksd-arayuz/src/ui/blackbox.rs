//! The black box: whether it runs, what it has kept, and the curves of an
//! earlier session. It is started and stopped only through `ui::confirm`.

use std::time::{Duration, Instant};

use ksd_eylem::service::{Action, Request};
use ksd_kutu::UNIT;
use ksd_olcum::reading::Why;
use ksd_olcum::services::ServiceScope;
use ksd_olcum::tape::{self, Tape};
use ksd_olcum::unit_state::{self, UnitState};
use ksd_teshis::crash::recording::Curve;
use ksd_teshis::crash::{Recording, short, span};
use ksd_teshis::text::Lang;
use slint::{ModelRc, VecModel};

use crate::lang::t;
use crate::ui::graph;
use crate::ui::task::Task;
use crate::ui::widgets::format_bytes;
use crate::{MainWindow, NamedLine, RecordedCurve, TableRow};

/// How long what is shown may be old while its part of the page is open.
const EVERY: Duration = Duration::from_secs(10);
/// Recordings the page lists.
const SHOWN: usize = 12;

struct Found {
    unit: Result<UnitState, Why>,
    /// Someone holds the lock, be it the unit or the command line.
    runs: bool,
    files: usize,
    bytes: u64,
    tapes: Vec<Tape>,
    lost: usize,
    unreadable: bool,
}

#[derive(Default)]
pub struct State {
    found: Option<Found>,
    task: Option<Task<Found>>,
    read: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Unknown,
    NotInstalled,
    Off,
    Running,
}

fn look() -> Found {
    let folder = tape::folder();
    let files = tape::files(&folder);
    let all = tape::all(&folder);
    let unreadable = files.is_err() || all.is_err();
    let files = files.unwrap_or_default();
    let (mut tapes, lost) = all.unwrap_or_default();
    // Only their ends are listed.
    for t in &mut tapes {
        t.events.clear();
    }
    Found {
        unit: unit_state::read(UNIT, &ServiceScope::User),
        runs: ksd_kutu::running(&folder),
        files: files.len(),
        bytes: files.iter().map(|f| f.1).sum(),
        tapes,
        lost,
        unreadable,
    }
}

impl Found {
    fn mode(&self) -> Mode {
        match &self.unit {
            _ if self.runs => Mode::Running,
            Err(_) => Mode::Unknown,
            Ok(u) if u.load != "loaded" => Mode::NotInstalled,
            Ok(_) => Mode::Off,
        }
    }

    fn unit_runs(&self) -> bool {
        self.unit.as_ref().is_ok_and(UnitState::runs)
    }

    fn by_itself(&self) -> bool {
        self.unit.as_ref().is_ok_and(|u| u.file == "enabled")
    }
}

impl State {
    pub fn reload(&mut self) {
        self.read = None;
    }

    /// Call it while the part of the page is open. True when something new is
    /// there to be shown.
    pub fn poll(&mut self) -> bool {
        let old = self.read.is_none_or(|r| r.elapsed() >= EVERY);
        if old && self.task.is_none() {
            self.read = Some(Instant::now());
            self.task = Some(Task::run(look));
        }
        let Some(found) = Task::take(&mut self.task) else {
            return false;
        };
        self.found = Some(found);
        true
    }

    /// The change behind the button, to be put to the user.
    pub fn request(&self, by_itself: bool) -> Option<Request> {
        let f = self.found.as_ref()?;
        let action = match by_itself {
            true if f.by_itself() => Action::Disable,
            true => Action::Enable,
            false if f.unit_runs() => Action::Stop,
            false => Action::Start,
        };
        Some(Request {
            name: UNIT.into(),
            scope: ServiceScope::User,
            action,
        })
    }
}

fn line(name: &str, body: String) -> NamedLine {
    NamedLine {
        name: name.into(),
        body: body.into(),
    }
}

fn lines(f: &Found) -> Vec<NamedLine> {
    let mut out = Vec::new();
    let mode = f.mode();
    if mode == Mode::NotInstalled {
        out.push(line(
            t("Hizmet dosyası yok", "The unit is not installed"),
            t(
                "Bu kopya paketten kurulmamış. Kara kutu yine de bir terminalde çalışır: ksd-cli kara-kutu calis",
                "This copy was not installed from the package. The black box still runs in a terminal: ksd-cli black-box run",
            )
            .into(),
        ));
    }
    if mode == Mode::Running && !f.unit_runs() {
        out.push(line(
            t("Terminalden başlatılmış", "Started from a terminal"),
            t(
                "Başlattığınız yerde Ctrl+C ile durur; buradaki düğmeler onu durdurmaz.",
                "Ctrl+C stops it where you started it; the buttons here do not.",
            )
            .into(),
        ));
    }
    if let Ok(u) = &f.unit
        && u.load == "loaded"
    {
        out.push(line(
            t("Otomatik başlatma", "Starts by itself"),
            if f.by_itself() {
                t(
                    "Açık: oturumunuzu açınca başlar, son oturumunuz kapanınca durur.",
                    "On: it starts when you log in and stops when your last session ends.",
                )
            } else {
                t(
                    "Kapalı: bilgisayar yeniden başladığında kara kutu çalışmaz.",
                    "Off: the black box does not run after a restart of the computer.",
                )
            }
            .into(),
        ));
    }
    let limit = ksd_kutu::LIMIT / 1_000_000;
    out.push(line(
        t("Saklanan kayıtlar", "Kept recordings"),
        if f.unreadable {
            t("Klasör okunamadı.", "The folder could not be read.").into()
        } else {
            let mut s = format!(
                "{} · {} · {} {limit} MB\n{}",
                match f.files {
                    1 => t("1 dosya", "1 file").to_string(),
                    n => format!("{n} {}", t("dosya", "files")),
                },
                format_bytes(f.bytes),
                t("en çok", "at most"),
                tape::folder().display()
            );
            if f.lost > 0 {
                s += &format!(
                    "\n{} {}",
                    f.lost,
                    t(
                        "dosya bozuk ya da okunamıyor.",
                        "files are damaged or not readable."
                    )
                );
            }
            s
        },
    ));
    out
}

fn row(tape: &Tape, newest: bool, runs: bool, l: Lang) -> TableRow {
    let end = match tape.ended {
        Some(_) => t("durduruldu", "stopped"),
        None if newest && runs => t("sürüyor", "running"),
        None => t("yarıda kaldı", "cut short"),
    };
    TableRow {
        a: short(tape.head.at).into(),
        b: tape.head.boot.get(..8).unwrap_or(&tape.head.boot).into(),
        c: span(l, (tape.last() - tape.head.up).max(0.0)).into(),
        d: tape.samples.len().to_string().into(),
        e: end.into(),
        ..TableRow::default()
    }
}

pub fn apply(window: &MainWindow, state: &State, l: Lang) {
    let Some(f) = &state.found else { return };
    let mode = f.mode();
    window.set_box_level(match mode {
        Mode::Running => 0,
        _ => -1,
    });
    window.set_box_headline(
        match mode {
            Mode::Unknown => t(
                "Kara kutunun durumu okunamadı",
                "The state of the black box could not be read",
            ),
            Mode::NotInstalled | Mode::Off => t("Kara kutu kapalı", "The black box is off"),
            Mode::Running => t("Kara kutu kaydediyor", "The black box is recording"),
        }
        .into(),
    );
    window.set_box_usable(
        (f.unit_runs() || !f.runs) && f.unit.as_ref().is_ok_and(|u| u.load == "loaded"),
    );
    window.set_box_runs(f.unit_runs());
    window.set_box_auto(f.by_itself());
    window.set_box_lines(ModelRc::new(VecModel::from(lines(f))));
    let rows = (f.tapes.iter().rev().take(SHOWN).enumerate())
        .map(|(i, t)| row(t, i == 0, f.runs, l))
        .collect::<Vec<_>>();
    window.set_box_rows(ModelRc::new(VecModel::from(rows)));
}

/// The top of the scale of a curve; its highest value leaves some room.
fn top(c: &Curve) -> f32 {
    let high = c.peak.unwrap_or(0.0);
    match (c.full, c.unit) {
        (Some(full), _) => full,
        (None, "°C") => high.max(100.0),
        _ => (high * 1.25).max(1.0),
    }
}

fn curve(c: &Curve, l: Lang) -> RecordedCurve {
    let values = c.points.iter().map(|v| v.unwrap_or(f32::NAN)).collect();
    RecordedCurve {
        title: c.title.get(l).into(),
        device: c.subject.as_str().into(),
        last: c.shown(c.last, l).into(),
        peak: c.shown(c.peak, l).into(),
        values: graph::norm_f32(&values, top(c)),
        kind: match c.id.as_str() {
            id if id.starts_with("cpu") => 0,
            id if id.starts_with("gpu") => 3,
            id if id.starts_with("disk") => 2,
            _ => 1,
        },
    }
}

/// The curves of the chosen session, and what was not measured as one text.
pub fn apply_curves(window: &MainWindow, r: Option<&Recording>, long: bool, l: Lang) {
    let all = r.map_or(vec![], |r| {
        r.curves(if long { r.length().max(300.0) } else { 300.0 })
    });
    let (none, some): (Vec<&Curve>, Vec<&Curve>) = all.iter().partition(|c| c.empty());
    let some: Vec<_> = some.into_iter().map(|c| curve(c, l)).collect();
    window.set_crash_curves(ModelRc::new(VecModel::from(some)));
    window.set_crash_curves_long(long);
    let none: Vec<String> = (none.iter())
        .map(|c| {
            let name = match c.subject.as_str() {
                "" => c.title.get(l).to_string(),
                s => format!("{} · {s}", c.title.get(l)),
            };
            format!("{name}: {}", c.shown(c.peak, l))
        })
        .collect();
    window.set_crash_unmeasured(none.join("\n").into());
}

#[cfg(test)]
#[path = "blackbox_tests.rs"]
mod tests;
