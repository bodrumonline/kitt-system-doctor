//! Runs the diagnosis. The start page looks at this machine by itself, briefly
//! and without sending a packet; the detailed diagnosis runs only when the user
//! starts it. Closing the window ends either.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use ksd_olcum::journal;
use ksd_teshis::finding::{Finding, Place, Report, Severity, Standing, Taken};
use ksd_teshis::text::Text;
use ksd_teshis::{Options, SpeedTest, Symptom, diagnose, observe};
use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{self, t};
use crate::ui::home::{HOT, LOADED, OFFLINE};
use crate::{FindingCard, FindingPart, HomeLeftover, MainWindow};

#[cfg(test)]
#[path = "diagnosis_tests.rs"]
mod tests;

/// Problems the start page shows; the rest is one click away.
const ON_START_PAGE: usize = 3;
/// What an observation usually takes, for the progress line.
const USUAL_SECS: u64 = 12;
/// How soon the start page looks again: when a resource reached or left its
/// limit, while one is at its limit, and otherwise.
const LOOK_CHANGED: Duration = Duration::from_secs(20);
/// Peaks shorter than this are no reason to look.
const LOOK_HOLD: Duration = Duration::from_secs(3);
const LOOK_BUSY: Duration = Duration::from_secs(60);
const LOOK_QUIET: Duration = Duration::from_secs(600);
/// After this many seconds a report tells what was, not what is.
const OLD: f64 = 120.0;

struct Run {
    /// Started by the start page, not by the user.
    quick: bool,
    /// The user asked about something that already happened.
    past: bool,
    alarms: u32,
    cancel: Arc<AtomicBool>,
    done: Receiver<Report>,
    started: Instant,
    shown_secs: u64,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct State {
    pub symptom: i32,
    run: Option<Run>,
    /// What the user asked for; shown until closed.
    report: Option<Report>,
    /// The report is about something that already happened.
    past: bool,
    /// Last look of the start page, when it ended and what stood out then.
    look: Option<(Report, Instant, u32)>,
    /// What stands out now and since when.
    alarms_since: Option<(u32, Instant)>,
    problem: Option<Problem>,
    /// The report shown no longer speaks of this moment.
    old: bool,
    /// The cards are replaced only for a new report, so that opened ones stay
    /// open: number of the report, and language.
    version: u32,
    drawn: Option<(u32, lang::Lang)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Problem {
    Period,
    Speed,
    Failed,
    Slept,
}

impl State {
    pub fn start(&mut self, period: &str, down: &str, up: &str) {
        let options = match options(self.symptom, period, down, up) {
            Ok(o) => o,
            Err(p) => {
                self.problem = Some(p);
                return;
            }
        };
        self.problem = None;
        self.report = None;
        self.version += 1;
        self.run(options, false, 0);
    }

    fn run(&mut self, options: Options, quick: bool, alarms: u32) {
        let past = matches!(options.symptom, Symptom::MouseLost | Symptom::Freeze);
        let cancel = Arc::new(AtomicBool::new(false));
        let (send, done) = channel();
        let stop = cancel.clone();
        thread::spawn(move || {
            if let Some(e) = observe(&options, &stop) {
                // Nobody listens any more when the window has closed.
                let _ = send.send(diagnose(&e));
            }
        });
        self.run = Some(Run {
            quick,
            past,
            alarms,
            cancel,
            done,
            started: Instant::now(),
            shown_secs: 0,
        });
    }

    pub fn cancel(&mut self) {
        self.run = None;
    }

    /// Back from the detailed report to the start page's own look.
    pub fn close_report(&mut self) {
        self.report = None;
        self.version += 1;
    }

    /// Call while the start page is on screen.
    pub fn look_if_due(&mut self, alarms: u32) {
        let since = match self.alarms_since {
            Some((a, t)) if a == alarms => t.elapsed(),
            _ => {
                self.alarms_since = Some((alarms, Instant::now()));
                Duration::ZERO
            }
        };
        if self.run.is_none()
            && self.report.is_none()
            && due(
                self.look.as_ref().map(|l| Last {
                    age: l.1.elapsed(),
                    alarms: l.2,
                    live: is_live(&l.0),
                    faded: faded(&l.0, alarms),
                }),
                alarms,
                since,
            )
        {
            self.run(Options::quick(), true, alarms);
        }
    }

    /// What was found before the computer slept is no longer what is going on,
    /// and a run it interrupted has measured the sleep.
    pub fn woke(&mut self) {
        if self.detailed_run().is_some() {
            self.problem = Some(Problem::Slept);
        }
        self.run = None;
        self.look = None;
        self.alarms_since = None;
        self.version += 1;
    }

    /// Ends a look whose page is no longer on screen.
    pub fn stop_look(&mut self) {
        if self.run.as_ref().is_some_and(|r| r.quick) {
            self.run = None;
        }
    }

    fn shown(&self) -> Option<&Report> {
        self.report.as_ref().or(self.look.as_ref().map(|l| &l.0))
    }

    pub fn place(&self, finding: usize, link: usize) -> Option<Place> {
        self.shown()?
            .findings
            .get(finding)?
            .places
            .get(link)
            .cloned()
    }

    pub fn leftover(&self, index: usize) -> Option<Place> {
        self.shown()?.leftovers.get(index).map(|l| l.place.clone())
    }

    /// Whether what is shown became old, or new again.
    pub fn grow_old(&mut self) -> bool {
        let calm = self
            .alarms_since
            .filter(|(_, t)| t.elapsed() >= LOOK_HOLD)
            .map(|(a, _)| a);
        let old = self.shown().is_some_and(|r| {
            is_live(r) && (journal::now() - r.taken.at >= OLD || calm.is_some_and(|a| faded(r, a)))
        });
        let changed = old != self.old;
        self.old = old;
        self.version += u32::from(changed);
        changed
    }

    /// Without new samples nothing is known about what stands out.
    pub fn paused(&mut self) {
        self.alarms_since = None;
    }

    fn detailed_run(&self) -> Option<&Run> {
        self.run.as_ref().filter(|r| !r.quick)
    }

    /// Whether something changed that the page shows.
    pub fn poll(&mut self) -> bool {
        let Some(run) = &mut self.run else {
            return false;
        };
        match run.done.try_recv() {
            Ok(report) if run.quick => self.look = Some((report, Instant::now(), run.alarms)),
            Ok(report) => {
                self.past = run.past;
                self.report = Some(report);
            }
            Err(TryRecvError::Disconnected) if run.quick => {}
            Err(TryRecvError::Disconnected) => self.problem = Some(Problem::Failed),
            Err(TryRecvError::Empty) => {
                let secs = run.started.elapsed().as_secs();
                let changed = secs != run.shown_secs && !run.quick;
                run.shown_secs = secs;
                return changed;
            }
        }
        self.run = None;
        self.version += 1;
        true
    }

    /// What was found last about the present, and whether the user asked.
    pub fn known(&self) -> Option<(Report, bool)> {
        match &self.report {
            Some(r) if !self.past => Some((r.clone(), true)),
            _ => self.look.as_ref().map(|l| (l.0.clone(), false)),
        }
    }

    pub fn report_text(&self) -> Option<String> {
        self.report.as_ref().map(|r| r.to_text(lang::current()))
    }

    fn status(&self) -> String {
        if let Some(run) = self.detailed_run() {
            return format!(
                "{} {} / ~{USUAL_SECS} {}",
                t("Ölçülüyor:", "Measuring:"),
                run.shown_secs,
                t("sn", "s")
            );
        }
        match self.problem {
            Some(Problem::Slept) => t(
                "Bilgisayar uyuduğu için teşhis yarıda kaldı. Yeniden başlatın.",
                "The computer went to sleep, which ended the diagnosis. Start it again.",
            ),
            Some(Problem::Period) => t(
                "Saat aralığı anlaşılamadı. Örnek: 19:40-19:51",
                "The time range is not valid. Example: 19:40-19:51",
            ),
            Some(Problem::Speed) => t(
                "Hız testi değeri sayı olmalı. Örnek: 65,81",
                "The speed test value must be a number. Example: 65.81",
            ),
            Some(Problem::Failed) => t("Ölçüm tamamlanamadı.", "The measurement did not finish."),
            None => "",
        }
        .into()
    }

    /// Colour of the state lamp, headline and the line below it.
    fn overall(&self) -> (i32, String, String) {
        let Some(r) = self.shown() else {
            return (
                -1,
                t("Sistem inceleniyor…", "Looking at the system…").into(),
                t(
                    "Birkaç saniye sürer; ağa paket gönderilmez.",
                    "Takes a few seconds; no packet is sent to the network.",
                )
                .into(),
            );
        };
        let (mut level, mut headline) = verdict(r, self.past && self.report.is_some());
        if self.old {
            level = -1;
            headline = format!(
                "{}: {headline}",
                t("Önceki ölçümde", "At the last measurement")
            );
        }
        let mut below = vec![format!(
            "{}: {} ({})",
            t("Ölçüm", "Measured"),
            r.taken.text(lang::current()),
            age(journal::now() - r.taken.at)
        )];
        if self.old {
            below.push(
                if self.report.is_some() {
                    t(
                        "güncel durum için yeniden teşhis çalıştırın",
                        "run the diagnosis again for the present state",
                    )
                } else {
                    t(
                        "durum değişti, yeniden ölçülecek",
                        "things changed, it will be measured again",
                    )
                }
                .into(),
            );
        }
        if self.report.is_none() {
            below.push(
                t(
                    "internet gecikmesi yalnız ayrıntılı teşhiste ölçülür",
                    "internet latency is measured only by the detailed diagnosis",
                )
                .into(),
            );
        }
        (level, headline, below.join(" · "))
    }
}

/// What the diagnosis page shows beyond the start page. The numbers are the
/// ends of the problems, the notes and the past events in the list.
fn more(problems: usize, notes: usize, all: usize) -> String {
    let count = |n: usize, one, many| (n > 0).then(|| format!("{n} {}", plural(n, one, many)));
    [
        count(
            problems.saturating_sub(ON_START_PAGE),
            t("sorun daha", "more problem"),
            t("sorun daha", "more problems"),
        ),
        count(
            notes - problems,
            t("bilgi notu", "note"),
            t("bilgi notu", "notes"),
        ),
        count(
            all - notes,
            t("geçmiş olay", "past event"),
            t("geçmiş olay", "past events"),
        ),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// How old a measurement is, in steps that do not redraw the line every second.
fn age(secs: f64) -> String {
    match secs.max(0.0) as u64 {
        s if s < 60 => format!("{s} {}", t("sn önce", "s ago")),
        s if s < 3600 => format!("{} {}", s / 60, t("dk önce", "min ago")),
        s => format!("{} {}", s / 3600, t("saat önce", "h ago")),
    }
}

/// Colour and wording of the overall state. It counts the same findings the
/// page shows, so it can never say less than the cards below it.
fn verdict(r: &Report, asked_past: bool) -> (i32, String) {
    let s = r.summary();
    let count = |n: usize, one, many| (n > 0).then(|| format!("{n} {}", plural(n, one, many)));
    let past = count(
        s.past,
        t("geçmiş olay kayıtlı", "past event on record"),
        t("geçmiş olay kayıtlı", "past events on record"),
    );
    let mut parts: Vec<String> = [
        count(
            s.serious,
            t("ciddi sorun", "serious problem"),
            t("ciddi sorun", "serious problems"),
        ),
        count(s.warnings, t("uyarı", "warning"), t("uyarı", "warnings")),
    ]
    .into_iter()
    .flatten()
    .collect();
    parts.extend(count(
        s.unrecovered,
        t(
            "donanım olayı kurtarılamadı",
            "event of a device was not recovered",
        ),
        t(
            "donanım olayı kurtarılamadı",
            "events of devices were not recovered",
        ),
    ));
    let level = match (s.serious, s.warnings) {
        (0, 0) => i32::from(s.unrecovered > 0 || asked_past && s.past > 0),
        (0, _) => 1,
        _ => 2,
    };
    if parts.is_empty() {
        let at_limit = count(
            s.at_limit,
            t("kaynak sınırında çalışıyor", "resource works at its limit"),
            t(
                "kaynak sınırında çalışıyor",
                "resources work at their limit",
            ),
        );
        if let (true, Some(p)) = (asked_past, &past) {
            return (level, p.clone());
        }
        parts.push(t("Şu anda sorun görünmüyor", "No problem in sight right now").into());
        parts.extend(at_limit);
    }
    parts.extend(past);
    (level, parts.join(" · "))
}

fn plural(n: usize, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 { one } else { many }
}

/// `last` is the age of the last look and what stood out then, `since` how
/// long the present state has lasted.
/// The look before, for deciding on the next.
struct Last {
    age: Duration,
    /// What stood out when it began.
    alarms: u32,
    live: bool,
    faded: bool,
}

/// Findings about this moment, which has to be looked at again.
fn is_live(r: &Report) -> bool {
    r.findings.iter().any(|f| f.standing() < Standing::Info)
}

/// The report speaks of a busy or hot processor, and it is neither any more.
/// The alarms alone do not tell: the load may have come during the look.
fn faded(r: &Report, alarms: u32) -> bool {
    [("cpu-full", LOADED), ("cpu-hot", HOT)]
        .iter()
        .any(|(id, bit)| alarms & bit == 0 && r.findings.iter().any(|f| f.id == *id))
}

fn due(last: Option<Last>, alarms: u32, since: Duration) -> bool {
    last.is_none_or(|l| {
        let before = l.alarms;
        let changed = (alarms != before || l.faded) && since >= LOOK_HOLD;
        l.age
            >= if changed {
                LOOK_CHANGED
            } else if l.live || alarms & before & !OFFLINE != 0 {
                LOOK_BUSY
            } else {
                LOOK_QUIET
            }
    })
}

fn options(symptom: i32, period: &str, down: &str, up: &str) -> Result<Options, Problem> {
    let symptom = match symptom {
        1 => Symptom::SlowInternet,
        2 => Symptom::MouseLost,
        3 => Symptom::Freeze,
        _ => Symptom::General,
    };
    // Fields the page does not show for this symptom must not matter.
    let past = matches!(symptom, Symptom::MouseLost | Symptom::Freeze);
    let speed = |s: &str| match s.trim() {
        "" => Ok(None),
        _ if past => Ok(None),
        s => ksd_teshis::observe::parse_speed(s)
            .map(Some)
            .ok_or(Problem::Speed),
    };
    Ok(Options {
        symptom,
        period: match period.trim() {
            "" => None,
            _ if !past => None,
            s => Some(journal::parse_period(s).ok_or(Problem::Period)?),
        },
        speed_test: SpeedTest {
            down_bps: speed(down)?,
            up_bps: speed(up)?,
        },
        ..Options::default()
    })
}

pub fn place_label(p: &Place) -> String {
    match p {
        Place::Process(pid) => format!("{} {pid}", t("Süreç", "Process")),
        Place::Unit { name, .. } => name.clone(),
        Place::Cpu => t("İşlemci", "Processor").into(),
        Place::Memory => t("Bellek", "Memory").into(),
        Place::Disk(name) => crate::ui::performance::disk_label(name),
        Place::Gpu(_) => t("Ekran kartı", "Graphics card").into(),
        Place::Network(_) => t("Ağ", "Network").into(),
        Place::Usb => t("USB aygıtları", "USB devices").into(),
        Place::KernelLog => t("Sistem hataları", "System errors").into(),
    }
}

fn card(f: &Finding, taken: Taken, old: bool, expanded: bool) -> FindingCard {
    let l = lang::current();
    let parts: Vec<FindingPart> = f
        .parts(l, taken)
        .into_iter()
        .map(|(label, lines)| FindingPart {
            label: label.into(),
            text: lines.join("\n").into(),
        })
        .collect();
    let who = match (f.candidates(), &f.responsible) {
        ([], None) => String::new(),
        ([], Some(w)) => format!("{}: {} · ", t("Sorumlu", "Responsible"), w.get(l)),
        (c, _) => format!(
            "{}: {} · ",
            t("Adaylar (doğrulanmadı)", "Candidates (not confirmed)"),
            c.iter().map(|w| w.get(l)).collect::<Vec<_>>().join(", ")
        ),
    };
    let links: Vec<SharedString> = f.places.iter().map(|p| place_label(p).into()).collect();
    FindingCard {
        problem: f.problem.get(l).into(),
        // What is over is no present alarm, however serious it was.
        severity: if f.standing() == Standing::Past && f.unrecovered() {
            f.severity as i32
        } else if old || f.standing() == Standing::Past {
            -1
        } else {
            f.severity as i32
        },
        severity_text: if old && f.standing() != Standing::Past {
            format!("{} · {}", t("Önceki ölçüm", "Earlier"), f.label(l)).into()
        } else {
            f.label(l).into()
        },
        parts: ModelRc::new(VecModel::from(parts)),
        brief: format!(
            "{who}{} {}",
            f.cause.get(l),
            f.evidence.first().map_or("", |e| e.get(l))
        )
        .trim_end_matches([' ', ':'])
        .into(),
        expanded,
        links: ModelRc::new(VecModel::from(links)),
    }
}

fn lines(all: &[Text]) -> SharedString {
    let l = lang::current();
    all.iter()
        .map(|x| x.get(l))
        .collect::<Vec<_>>()
        .join("\n")
        .into()
}

/// The lamp, the headline and the age of the measurement.
pub fn apply_state(window: &MainWindow, state: &State) {
    let (level, headline, below) = state.overall();
    window.set_home_level(level);
    window.set_home_headline(headline.into());
    window.set_home_subline(below.into());
}

pub fn apply(window: &MainWindow, state: &mut State) {
    window.set_diag_symptom(state.symptom);
    window.set_diag_running(state.detailed_run().is_some());
    window.set_diag_status(state.status().into());
    let detailed = state.report.is_some();
    window.set_diag_detailed(detailed);
    apply_state(window, state);

    let l = lang::current();
    let version = Some((state.version, l));
    if state.drawn == version {
        return;
    }
    state.drawn = version;
    let empty = Report::default();
    let r = state.shown().unwrap_or(&empty);
    // The findings are sorted by standing, and the markup numbers them on
    // through the three lists.
    let up_to = |s: Standing| r.findings.partition_point(|f| f.standing() < s);
    let (first_note, first_past) = (up_to(Standing::AtLimit), up_to(Standing::Past));
    let mut cards: Vec<FindingCard> = r
        .findings
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let worst = i == 0 && f.severity == Severity::Serious;
            card(f, r.taken, state.old, detailed || (worst && first_note > 0))
        })
        .collect();
    // The start page shows the worst problems only, closed but for a serious
    // one, and names what else there is.
    let top: Vec<FindingCard> = cards[..first_note.min(ON_START_PAGE)].to_vec();
    window.set_home_more(more(first_note, first_past, r.findings.len()).into());
    window.set_home_findings(ModelRc::new(VecModel::from(top)));
    let past = cards.split_off(first_past);
    let notes = cards.split_off(first_note);
    window.set_diag_past(ModelRc::new(VecModel::from(past)));
    window.set_diag_notes(ModelRc::new(VecModel::from(notes)));
    window.set_diag_findings(ModelRc::new(VecModel::from(cards)));
    let left: Vec<HomeLeftover> = r
        .leftovers
        .iter()
        .map(|x| HomeLeftover {
            who: x.who.get(l).into(),
            facts: x.facts.get(l).into(),
        })
        .collect();
    window.set_home_leftovers(ModelRc::new(VecModel::from(left)));
    // The brief look leaves the network out on purpose, so its list of what
    // was not measured would only repeat that.
    window.set_diag_fine(if detailed {
        lines(&r.fine)
    } else {
        SharedString::default()
    });
    window.set_diag_unmeasured(if detailed {
        lines(&r.unmeasured)
    } else {
        SharedString::default()
    });
}
