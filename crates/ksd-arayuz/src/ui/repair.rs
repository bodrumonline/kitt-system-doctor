//! The Repair Center: loading a plan, choosing its steps, seeing what came of
//! them and putting changes back. What changes something goes through
//! `ui::confirm`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ksd_cozum::Say;
use ksd_cozum::catalog::Risk;
use ksd_cozum::engine::{Choice, Preview, Reversal, State as Fate};
use ksd_cozum::plan::Plan;
use ksd_cozum::result::{self, Fate as Problem};
use ksd_cozum_linux::{Diary, Entry, Notice, Refused, Run, Session, Stage, describe, load, read};
use ksd_rapor::doc::Unit;
use ksd_rapor::gather::Progress;
use ksd_rapor::save;
use ksd_rapor::words::moment;
use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{self, Lang, t};
use crate::ui::confirm::{self, Effect};
use crate::ui::task::Task;
use crate::{EffectRow, MainWindow, RepairEntry, RepairNote, RepairStep, StatLine, UserRow};

/// Commands are shown in full only up to here in the lists of the page.
const VALUES: usize = 30;

/// A run as the user approved it.
#[derive(Clone)]
pub struct Order {
    work: Arc<Mutex<Session>>,
    choices: Vec<Choice>,
    stage: Arc<Mutex<Option<Stage>>>,
    title: String,
    commands: Vec<String>,
}

impl Order {
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn command(&self) -> String {
        self.commands.join("\n")
    }

    pub fn run(&self, stop: &std::sync::atomic::AtomicBool) -> Option<Run> {
        let mut work = self.work.lock().ok()?;
        Some(work.run(&self.choices, stop, &mut |s| {
            if let Ok(mut now) = self.stage.lock() {
                *now = Some(s);
            }
        }))
    }
}

struct Checking {
    progress: Arc<Progress>,
    task: Option<Task<Result<Session, Refused>>>,
    shown: u32,
}

impl Drop for Checking {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

/// A checked plan. The session itself may be busy in another thread.
struct Checked {
    work: Arc<Mutex<Session>>,
    plan: Plan,
    notices: Vec<Notice>,
    previews: Vec<Preview>,
    choices: Vec<Choice>,
    stage: Arc<Mutex<Option<Stage>>>,
    shown: Option<Stage>,
    run: Option<Run>,
}

enum Message {
    Cancelled,
    Slept,
    Empty,
    Failed,
    NoFile,
    Unreadable(String),
    Saved(PathBuf),
    NotSaved(io::Error),
}

pub struct State {
    pub history: bool,
    pub anonymous: bool,
    checking: Option<Checking>,
    /// What is wrong with the last file, by place in it.
    faults: Option<ksd_cozum::plan::Faults>,
    checked: Option<Box<Checked>>,
    running: bool,
    message: Option<Message>,
    saving: Option<Task<io::Result<PathBuf>>>,
    found: Vec<PathBuf>,
    entries: Vec<Entry>,
    /// As in `ui::report`: the lists change only when this does.
    version: u32,
    drawn: Option<(u32, Lang)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            history: false,
            anonymous: true,
            checking: None,
            faults: None,
            checked: None,
            running: false,
            message: None,
            saving: None,
            found: vec![],
            entries: vec![],
            version: 0,
            drawn: None,
        }
    }
}

enum From {
    File(PathBuf),
    Text(String),
}

impl State {
    /// When the page is opened, and at the user's request.
    pub fn reload(&mut self) {
        let mut all = Vec::new();
        for folder in [save::folder(), save::downloads()] {
            all.extend(save::newest(&folder, |n| n.ends_with(".ksdrepair")));
        }
        all.dedup();
        self.found = all;
        self.entries = Diary::default().all();
        self.version += 1;
    }

    pub fn show_history(&mut self, on: bool) {
        self.history = on;
        self.reload();
    }

    pub fn found(&self, i: usize) -> Option<&Path> {
        self.found.get(i).map(PathBuf::as_path)
    }

    pub fn open(&mut self, path: &str, gpu: bool) {
        if !path.trim().is_empty() {
            self.check(From::File(save::typed(path)), gpu);
        }
    }

    pub fn paste(&mut self, text: String, gpu: bool) {
        if text.trim().is_empty() {
            self.message = Some(Message::Empty);
        } else {
            self.check(From::Text(text), gpu);
        }
    }

    /// Reads and measures only.
    fn check(&mut self, from: From, gpu: bool) {
        if self.running {
            return;
        }
        self.close();
        self.history = false;
        let l = lang::current();
        self.start(gpu, l, move || match from {
            From::File(p) => load(&p),
            From::Text(s) => read(s.as_bytes()),
        });
    }

    pub fn check_again(&mut self, gpu: bool) {
        if self.running {
            return;
        }
        if let Some(c) = self.checked.take() {
            self.close();
            self.start(gpu, lang::current(), move || Ok(c.plan));
        }
    }

    fn start(
        &mut self,
        gpu: bool,
        l: Lang,
        plan: impl FnOnce() -> Result<Plan, Refused> + Send + 'static,
    ) {
        let progress = Arc::new(Progress::default());
        let seen = progress.clone();
        let work = move || Session::prepare(plan()?, l, gpu, &seen);
        self.checking = Some(Checking {
            progress,
            task: Some(Task::run(work)),
            shown: 0,
        });
    }

    pub fn cancel(&mut self) {
        if self.checking.take().is_some() {
            self.message = Some(Message::Cancelled);
        }
    }

    pub fn close(&mut self) {
        if self.running {
            return;
        }
        self.checking = None;
        self.faults = None;
        self.checked = None;
        self.message = None;
        self.version += 1;
    }

    /// A second click takes the choice back.
    pub fn choose(&mut self, i: usize, choice: Choice) {
        let Some(c) = self.checked.as_mut().filter(|c| c.run.is_none()) else {
            return;
        };
        let free = c.previews.get(i).is_some_and(|p| p.blocked.is_none());
        if let Some(now) = c.choices.get_mut(i).filter(|_| free && !self.running) {
            *now = if *now == choice { Choice::Open } else { choice };
            self.version += 1;
        }
    }

    pub fn choose_all(&mut self) {
        let Some(c) = self.checked.as_mut().filter(|c| c.run.is_none()) else {
            return;
        };
        for (now, p) in c.choices.iter_mut().zip(&c.previews) {
            if *now == Choice::Open && p.blocked.is_none() {
                *now = Choice::Take;
            }
        }
        self.version += 1;
    }

    /// What the user is asked to approve.
    pub fn order(&self) -> Option<(Order, Vec<Effect>)> {
        let c = self.checked.as_ref()?;
        let taken = c.choices.iter().filter(|x| **x == Choice::Take).count();
        if taken == 0 || self.running || c.run.is_some() {
            return None;
        }
        let of_plan = || c.plan.steps.iter().zip(&c.previews).zip(&c.choices);
        let commands = of_plan()
            .filter(|((_, p), x)| **x == Choice::Take && !p.command.is_empty())
            .map(|((_, p), _)| p.command.clone());
        let order = Order {
            work: c.work.clone(),
            choices: c.choices.clone(),
            stage: c.stage.clone(),
            title: format!(
                "{} ({taken} {})",
                t("Çözüm planını uygula", "Apply the repair plan"),
                match (lang::current(), taken) {
                    (Lang::Tr, _) => "işlem",
                    (Lang::En, 1) => "action",
                    (Lang::En, _) => "actions",
                }
            ),
            commands: commands.collect(),
        };
        Some((order, effects(&c.plan, &c.previews, &c.choices)))
    }

    pub fn started(&mut self) {
        self.running = true;
        if let Some(c) = &mut self.checked {
            c.shown = None;
            if let Ok(mut s) = c.stage.lock() {
                *s = None;
            }
        }
        self.version += 1;
    }

    /// The job ended, with or without a result.
    pub fn ended(&mut self, run: Option<Run>) {
        self.running = false;
        if let (Some(c), Some(run)) = (&mut self.checked, run)
            && c.plan.sum == run.entry.sum
        {
            c.run = Some(run);
        }
        self.reload();
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn took(&mut self, entry: Entry) {
        let run = self.checked.as_mut().and_then(|c| c.run.as_mut());
        if let Some(run) = run.filter(|r| r.entry.started == entry.started) {
            run.took(entry);
        }
        self.reload();
    }

    /// The changes of the run on the page that can be put back: one or all,
    /// the last one first.
    pub fn undo_here(&self, step: Option<usize>) -> Option<(Entry, Vec<String>)> {
        let run = self.checked.as_ref()?.run.as_ref()?;
        let open = |o: &ksd_cozum::engine::Outcome| {
            let u = o.undo.as_ref().filter(|u| !u.done)?;
            Some(u.step.clone())
        };
        let steps: Vec<String> = match step {
            Some(i) => run.outcomes.get(i).and_then(open).into_iter().collect(),
            None => run.outcomes.iter().rev().filter_map(open).collect(),
        };
        (!steps.is_empty()).then(|| (run.entry.clone(), steps))
    }

    pub fn undo_earlier(&self, entry: usize, note: usize) -> Option<(Entry, Vec<String>)> {
        let e = self.entries.get(entry)?;
        let n = e.notes.get(note).filter(|n| !n.done)?;
        Some((e.clone(), vec![n.step.clone()]))
    }

    pub fn save(&mut self, folder: &str) {
        let Some((plan, run)) =
            (self.checked.as_ref()).and_then(|c| c.run.as_ref().map(|r| (&c.plan, r)))
        else {
            return;
        };
        let data = run.result(plan, lang::current(), self.anonymous);
        let at: String = (moment(run.finished as f64).chars())
            .filter(|c| !"-:".contains(*c))
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let folder = save::typed(folder);
        self.saving = Some(Task::run(move || {
            save::save(&folder, &format!("ksd-result-{at}.ksdresult"), &data)
        }));
    }

    pub fn saved(&self) -> Option<&Path> {
        match &self.message {
            Some(Message::Saved(p)) => Some(p),
            _ => None,
        }
    }

    /// Whether something came that the page has to show.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(c) = &mut self.checking {
            let done = (c.progress.done() * 100.0) as u32;
            changed = std::mem::replace(&mut c.shown, done) != done;
            let came = Task::take(&mut c.task);
            if came.is_some() || c.task.is_none() {
                self.checking = None;
                self.version += 1;
                changed = true;
                match came {
                    Some(Ok(s)) => self.checked = Some(Box::new(Checked::new(s))),
                    Some(Err(why)) => self.refused(why),
                    None => self.message = Some(Message::Failed),
                }
            }
        }
        if let Some(c) = &mut self.checked
            && self.running
        {
            let now = c.stage.lock().ok().and_then(|s| *s);
            if now != c.shown {
                c.shown = now;
                self.version += 1;
                changed = true;
            }
        }
        if let Some(done) = Task::take(&mut self.saving) {
            self.message = Some(match done {
                Ok(p) => Message::Saved(p),
                Err(e) => Message::NotSaved(e),
            });
            changed = true;
        }
        changed
    }

    fn refused(&mut self, why: Refused) {
        match why {
            Refused::Faults(f) => self.faults = Some(f),
            Refused::Cancelled => self.message = Some(Message::Cancelled),
            Refused::Slept => self.message = Some(Message::Slept),
            Refused::NoFile => self.message = Some(Message::NoFile),
            Refused::Unreadable(e) => self.message = Some(Message::Unreadable(e)),
        }
    }

    fn status(&self) -> (i32, String) {
        if self.checking.is_some() {
            return (0, t("Plan okunuyor ve bilgisayarın şu anki durumu ölçülüyor; hiçbir şey değiştirilmiyor…", "Reading the plan and measuring the computer as it is now; nothing is changed…").into());
        }
        let stage = self.checked.as_ref().and_then(|c| c.shown);
        if self.running {
            return (
                0,
                match stage {
                    Some(Stage::Before) => {
                        t("Önceki durum ölçülüyor…", "Measuring the state before…").into()
                    }
                    Some(Stage::Step(i)) => {
                        format!("{} {}…", t("Uygulanan adım:", "Step in progress:"), i + 1)
                    }
                    Some(Stage::After) => {
                        t("Sonraki durum ölçülüyor…", "Measuring the state after…").into()
                    }
                    None => t("Başlıyor…", "Starting…").into(),
                },
            );
        }
        match &self.message {
            Some(m) => message(m),
            None => (0, String::new()),
        }
    }
}

impl Checked {
    fn new(s: Session) -> Self {
        Self {
            plan: s.plan.clone(),
            notices: s.notices.clone(),
            choices: vec![Choice::Open; s.previews.len()],
            previews: s.previews.clone(),
            work: Arc::new(Mutex::new(s)),
            stage: Arc::default(),
            shown: None,
            run: None,
        }
    }
}

fn message(m: &Message) -> (i32, String) {
    match m {
        Message::Cancelled => (0, t("Vazgeçildi.", "Cancelled.").into()),
        Message::Slept => (
            2,
            t(
                "Bilgisayar ölçüm sırasında uyudu; planı yeniden denetleyin.",
                "The computer slept during the measurement; check the plan again.",
            )
            .into(),
        ),
        Message::Empty => (
            2,
            t("Panoda metin yok.", "There is no text on the clipboard.").into(),
        ),
        Message::Failed => (
            2,
            t("Plan denetlenemedi.", "The plan could not be checked.").into(),
        ),
        Message::NoFile => (2, t("Bu bir dosya değil.", "This is not a file.").into()),
        Message::Unreadable(e) => (
            2,
            format!(
                "{} {e}",
                t("Dosya okunamadı:", "The file could not be read:")
            ),
        ),
        Message::Saved(p) => (1, format!("{} {}", t("Kaydedildi:", "Saved:"), p.display())),
        Message::NotSaved(e) => (
            2,
            format!("{} {e}", t("Kaydedilemedi:", "Could not be saved:")),
        ),
    }
}

/// Everything the chosen steps will do, numbered as in the plan.
fn effects(plan: &Plan, previews: &[Preview], choices: &[Choice]) -> Vec<Effect> {
    let tr = lang::current() == Lang::Tr;
    let mut out = Vec::new();
    let all = plan.steps.iter().zip(previews).zip(choices).enumerate();
    for (n, ((step, p), _)) in all.filter(|(_, (_, c))| **c == Choice::Take) {
        let n = n + 1;
        let mut text = format!("{n}. {}", step.action.title().get(tr));
        if !p.target.is_empty() {
            text += &format!(": {}", p.target);
        }
        if let Some(c) = change(p, tr) {
            text += &format!(" ({c})");
        }
        out.push(Effect {
            level: if p.risk == Risk::High { 2 } else { 0 },
            text,
        });
        if p.admin {
            out.push(Effect {
                level: 1,
                text: format!(
                    "{n}. {}",
                    t(
                        "Masaüstü yönetici parolasını sorar.",
                        "The desktop asks for the administrator's password."
                    )
                ),
            });
        }
        let more = p.effects.iter().filter(|e| e.level > 0);
        out.extend(more.map(|e| Effect {
            level: e.level.into(),
            text: format!("{n}. {}", e.text.get(tr)),
        }));
        if let Reversal::Impossible(why) = &p.reversal {
            out.push(Effect {
                level: 1,
                text: format!("{n}. {}", why.get(tr)),
            });
        }
    }
    out.push(Effect {
        level: 0,
        text: t(
            "Adımlar sırayla uygulanır; biri başarısız olursa ona bağlı olanlar atlanır. Bittiğinde ölçüm yinelenir.",
            "The steps are run in order; if one fails, those that depend on it are left out. The measurement is repeated at the end.",
        )
        .into(),
    });
    out
}

fn change(p: &Preview, tr: bool) -> Option<String> {
    let (a, b) = (p.before.get(tr), p.after.get(tr));
    (!a.is_empty() && !b.is_empty()).then(|| format!("{a} → {b}"))
}

/// What undoing will run, for the approval.
pub fn undo_effects(entry: &Entry, steps: &[String]) -> (Vec<Effect>, Vec<String>) {
    let mut effects = Vec::new();
    let mut commands = Vec::new();
    for n in steps
        .iter()
        .filter_map(|s| entry.notes.iter().find(|n| n.step == *s))
    {
        let (command, admin) = describe(n).unwrap_or_default();
        effects.push(Effect {
            level: 0,
            text: format!(
                "{}: {} ({})",
                t("Önceki durumuna döner", "Returns to its former state"),
                n.target,
                n.action
            ),
        });
        if admin {
            effects.push(Effect {
                level: 1,
                text: t(
                    "Masaüstü yönetici parolasını sorar.",
                    "The desktop asks for the administrator's password.",
                )
                .into(),
            });
        }
        commands.push(command);
    }
    effects.push(Effect {
        level: 0,
        text: t(
            "Ayar o zamandan beri başka biri tarafından değiştirildiyse üzerine yazılmaz.",
            "A setting that somebody else changed since is not overwritten.",
        )
        .into(),
    });
    (effects, commands)
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn rows(all: impl Iterator<Item = (u8, String)>) -> ModelRc<EffectRow> {
    model(
        all.map(|(level, text)| EffectRow {
            level: level.into(),
            text: text.into(),
        })
        .collect(),
    )
}

fn steps(c: &Checked, running: bool) -> Vec<RepairStep> {
    let tr = lang::current() == Lang::Tr;
    let all = c.plan.steps.iter().enumerate();
    all.map(|(i, step)| {
        let p = &c.previews[i];
        let done = c.run.as_ref().and_then(|r| r.outcomes.get(i));
        let mut facts = Vec::new();
        if step.claimed.is_some_and(|r| r < p.risk) {
            let said = step.claimed.map(Risk::text).unwrap_or_default();
            facts.push((
                1,
                format!(
                    "{} \"{}\". {}",
                    t("Planın yazdığı risk:", "Risk according to the plan:"),
                    said.get(tr),
                    t(
                        "Geçerli olan programın değerlendirmesidir.",
                        "What counts is the program's own assessment."
                    )
                ),
            ));
        }
        facts.extend(p.effects.iter().map(|e| (e.level, e.text.get(tr).into())));
        let (undo, undo_level) = match &p.reversal {
            _ if p.blocked.is_some() => (String::new(), 0),
            Reversal::NotNeeded => (t("Hiçbir şeyi değiştirmez.", "Changes nothing.").into(), 0),
            Reversal::Possible(how) => (
                format!(
                    "{} {}",
                    t("Geri alınabilir.", "Can be undone."),
                    how.get(tr)
                ),
                0,
            ),
            Reversal::Impossible(why) => (why.get(tr).to_string(), 1),
        };
        let mut lines: Vec<(u8, String)> = Vec::new();
        if let Some(o) = done {
            if o.why != Say::default() {
                lines.push((1, o.why.get(tr).into()));
            }
            if o.now != Say::default() {
                let now = o.now.get(tr);
                lines.push((0, format!("{} {now}", t("Şimdi:", "Now:"))));
            }
            lines.extend(o.lines.iter().map(|l| (0, l.get(tr).to_string())));
        }
        let undone = done.and_then(|o| o.undo.as_ref());
        let after: Vec<String> = step.after.iter().map(|n| (n + 1).to_string()).collect();
        RepairStep {
            number: format!("{}", i + 1).into(),
            title: step.action.title().get(tr).into(),
            target: if p.target.is_empty() {
                step.target_name.as_str().into()
            } else {
                p.target.as_str().into()
            },
            purpose: step.purpose.as_str().into(),
            benefit: step.benefit.as_str().into(),
            said: step.side_effects.as_str().into(),
            after: after.join(", ").into(),
            change: change(p, tr).unwrap_or_default().into(),
            command: p.command.as_str().into(),
            risk: p.risk.text().get(tr).into(),
            risk_level: p.risk as i32,
            admin: p.admin,
            undo: undo.into(),
            undo_level,
            blocked: p.blocked.as_ref().map_or("", |b| b.get(tr)).into(),
            effects: rows(facts.into_iter()),
            choice: c.choices[i] as i32,
            state: match done.map(|o| &o.state) {
                None if running && c.shown == Some(Stage::Step(i)) => 5,
                None => 0,
                Some(Fate::Succeeded) => 1,
                Some(Fate::Failed { .. }) => 2,
                Some(Fate::Skipped) => 3,
                Some(Fate::Rejected) => 4,
            },
            outcome: rows(lines.into_iter()),
            can_undo: undone.is_some_and(|u| !u.done),
            undone: undone.is_some_and(|u| u.done),
        }
    })
    .collect()
}

/// "3 succeeded · 1 rejected", without the kinds there are none of.
fn counts(run: &Run) -> String {
    let count = |is: fn(&Fate) -> bool| run.outcomes.iter().filter(|o| is(&o.state)).count();
    let all = [
        (count(|s| *s == Fate::Succeeded), "başarılı", "succeeded"),
        (
            count(|s| matches!(s, Fate::Failed { .. })),
            "başarısız",
            "failed",
        ),
        (count(|s| *s == Fate::Skipped), "atlandı", "skipped"),
        (count(|s| *s == Fate::Rejected), "reddedildi", "rejected"),
    ];
    let all = all.iter().filter(|a| a.0 > 0);
    all.map(|(n, tr, en)| format!("{n} {}", t(tr, en)))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn values(run: &Run) -> Vec<UserRow> {
    let l = lang::current();
    let Some(m) = &run.measured else {
        return vec![];
    };
    let text = |u: Unit, v: Option<f64>| match v {
        Some(v) => u.text(l, v),
        None => t("ölçülemedi", "not measured").into(),
    };
    let row = |x: &result::Metric| {
        let u = Unit::from_id(&x.unit)?;
        (x.before.is_some() || x.after.is_some()).then(|| UserRow {
            name: x.label.as_str().into(),
            first: text(u, x.before).into(),
            second: text(u, x.after).into(),
            ..Default::default()
        })
    };
    m.metrics.iter().filter_map(row).take(VALUES).collect()
}

fn problems(run: &Run) -> Vec<(u8, String)> {
    let Some(m) = &run.measured else {
        return vec![(
            1,
            t(
                "Sonraki ölçüm yapılamadı; sorunların giderilip giderilmediği bilinmiyor.",
                "The measurement afterwards was not possible; whether the problems are solved is not known.",
            )
            .into(),
        )];
    };
    let one = |p: &result::Problem| {
        let (level, tr, en) = match p.fate {
            Problem::Gone => (
                0,
                "Sonraki ölçümde görülmedi:",
                "Not seen in the measurement after:",
            ),
            Problem::Continuing => (2, "Sürüyor:", "Continues:"),
            Problem::New => (1, "Yeni görüldü:", "Newly seen:"),
            Problem::Undecided => (1, "Karar verilemedi:", "Undecided:"),
        };
        (level, format!("{} {}", t(tr, en), p.title))
    };
    let mut all: Vec<_> = m.problems.iter().map(one).collect();
    if all.is_empty() {
        all.push((
            0,
            t(
                "Önceki ve sonraki ölçümde süren bir sorun bulunmadı.",
                "No problem was going on in the measurements before and after.",
            )
            .into(),
        ));
    }
    all
}

fn entries(all: &[Entry]) -> Vec<RepairEntry> {
    let one = |e: &Entry| {
        let notes = e.notes.iter().map(|n| RepairNote {
            text: format!("{} · {}", n.target, n.action).into(),
            command: describe(n).map(|d| d.0).unwrap_or_default().into(),
            undone: n.done,
        });
        RepairEntry {
            title: e.title.as_str().into(),
            at: moment(e.started as f64).into(),
            notes: model(notes.collect()),
        }
    };
    all.iter().map(one).collect()
}

/// 0 nothing loaded, 1 checking, 2 the file is not a plan, 3 checked,
/// 4 running, 5 finished.
fn phase(state: &State) -> i32 {
    match &state.checked {
        _ if state.checking.is_some() => 1,
        _ if state.faults.is_some() => 2,
        Some(_) if state.running => 4,
        Some(c) if c.run.is_some() => 5,
        Some(_) => 3,
        None => 0,
    }
}

pub fn apply(window: &MainWindow, state: &mut State) {
    let l = lang::current();
    let tr = l == Lang::Tr;
    window.set_repair_history(state.history);
    window.set_repair_phase(phase(state));
    window.set_repair_anonymous(state.anonymous);
    window.set_repair_has_saved(state.saved().is_some());
    let progress = (state.checking.as_ref()).map_or(0.0, |c| c.progress.done());
    window.set_repair_progress(progress);
    let (level, status) = state.status();
    window.set_repair_status(status.into());
    window.set_repair_status_level(level);
    if state.drawn == Some((state.version, l)) {
        return;
    }
    state.drawn = Some((state.version, l));
    let faults = (state.faults.as_ref()).map_or(vec![], |f| f.lines(tr));
    let faults = faults.into_iter().map(SharedString::from).collect();
    window.set_repair_faults(model(faults));
    let label = |p: &PathBuf| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .as_ref()
            .into()
    };
    window.set_repair_found(model(state.found.iter().map(label).collect()));
    window.set_repair_entries(model(entries(&state.entries)));
    let Some(c) = &state.checked else {
        window.set_repair_steps(ModelRc::default());
        window.set_repair_values(ModelRc::default());
        return;
    };
    window.set_repair_title(c.plan.title.as_str().into());
    window.set_repair_summary(c.plan.summary.as_str().into());
    let facts = [
        (
            t("Hazırlayan (planın yazdığı)", "Made by (as the plan says)"),
            c.plan.author.clone(),
        ),
        (
            t("Dayandığı rapor", "Report it is based on"),
            moment(c.plan.origin.created as f64),
        ),
    ];
    let facts = facts.into_iter().filter(|f| !f.1.is_empty());
    window.set_repair_facts(model(
        facts
            .map(|(label, value)| StatLine {
                label: label.into(),
                value: value.into(),
                ..Default::default()
            })
            .collect(),
    ));
    window.set_repair_notices(rows(
        c.notices.iter().map(|n| (n.level, n.text.get(tr).into())),
    ));
    let taken = c.choices.iter().filter(|x| **x == Choice::Take).count();
    window.set_repair_taken(taken as i32);
    window.set_repair_steps(model(steps(c, state.running)));
    let undo = state.undo_here(None).map_or(0, |u| u.1.len());
    window.set_repair_undo_count(undo as i32);
    if let Some(run) = &c.run {
        window.set_repair_counts(counts(run).into());
        window.set_repair_caution(result::caution().get(tr).into());
        window.set_repair_values(model(values(run)));
        window.set_repair_problems(rows(problems(run).into_iter()));
    }
}

/// So that the title of a job can name what is put back.
pub fn undo_title(entry: &Entry, steps: &[String]) -> String {
    let what = t("Geri al", "Undo");
    let first = steps
        .first()
        .and_then(|s| entry.notes.iter().find(|n| n.step == *s));
    match (steps.len(), first) {
        (1, Some(n)) => format!("{what}: {}", n.target),
        (n, _) => format!("{what}: {n} {}", t("değişiklik", "changes")),
    }
}

/// Puts the changes back one after the other; one that cannot be put back
/// does not keep the others from it.
pub fn put_back(
    mut entry: Entry,
    steps: &[String],
    stop: &std::sync::atomic::AtomicBool,
) -> confirm::Done {
    let tr = lang::current() == Lang::Tr;
    let mut failed = Vec::new();
    for s in steps {
        if let Err(why) = entry.put_back(s, stop) {
            let name = entry.notes.iter().find(|n| n.step == *s);
            let name = name.map_or(s.as_str(), |n| n.target.as_str());
            failed.push(format!("{name}: {}", why.get(tr)));
        }
    }
    confirm::Done::PutBack(Box::new(entry), failed)
}

#[cfg(test)]
#[path = "repair_tests.rs"]
mod tests;
