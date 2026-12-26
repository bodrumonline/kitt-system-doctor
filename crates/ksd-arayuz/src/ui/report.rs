//! Making, reading, saving and comparing reports. What was measured is kept,
//! so another kind, language or format needs no new measurement.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ksd_rapor::build::{Area, Choice, build};
use ksd_rapor::compare::compare;
use ksd_rapor::doc::{Doc, Kind};
use ksd_rapor::gather::{Plan, Progress, Raw, Stop, Subject, Window, gather};
use ksd_rapor::privacy::Identity;
use ksd_rapor::read::{self, Old, Wrong};
use ksd_rapor::save;
use ksd_rapor::write::{self, Format, Line, Look};
use slint::{Model, ModelRc, ModelTracker, SharedString, VecModel};

use crate::lang::{self, Lang, t};
use crate::ui::task::Task;
use crate::{MainWindow, PreviewCell, PreviewLine};

/// In the order of the page; `Single` takes the chosen subject.
const KINDS: [Kind; 9] = [
    Kind::Full,
    Kind::Problems,
    Kind::Network,
    Kind::Hardware,
    Kind::Errors,
    Kind::Crash,
    Kind::Software,
    Kind::Single(0),
    Kind::Custom,
];
const DURATIONS: [Option<u32>; 5] = [None, Some(10), Some(30), Some(60), Some(300)];
const PERIODS: [f64; 4] = [3600.0, 86_400.0, 7.0 * 86_400.0, 30.0 * 86_400.0];

/// What the values of a report were measured with.
type Made = (usize, usize, bool);

struct Run {
    progress: Arc<Progress>,
    /// Empty only for a moment, or when it ended without a result.
    task: Option<Task<Result<Raw, Stop>>>,
    made: Made,
    shown: u32,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

enum Source {
    Measured(Arc<Raw>, Made),
    Files(Arc<(Old, Old, Identity)>),
}

struct Drawn {
    doc: Arc<Doc>,
    lines: Arc<Vec<Line>>,
    /// The request for a repair plan, when the report names targets.
    request: Option<Request>,
}

struct Request {
    text: String,
    lines: Arc<Vec<Line>>,
}

/// Kept as a value, so that it changes with the language.
#[derive(Debug)]
enum Message {
    Cancelled,
    Slept,
    Failed,
    Copied,
    Requested,
    Saved(PathBuf),
    NotSaved(io::Error),
    /// Which of the two files, and why.
    Wrong(bool, Wrong),
}

/// The two files to compare, or which of them could not be read.
type Pair = Result<(Old, Old, Identity), (bool, Wrong)>;

pub struct State {
    comparing: bool,
    kind: usize,
    parts: [bool; Area::ALL.len()],
    subject: usize,
    pub duration: usize,
    pub period: usize,
    pub latency: bool,
    anonymous: bool,
    asking: bool,
    format: usize,
    requesting: bool,
    run: Option<Run>,
    reading: Option<Task<Pair>>,
    source: Option<Source>,
    drawing: Option<Task<Drawn>>,
    drawn: Option<Drawn>,
    drawn_in: Lang,
    saving: Option<Task<io::Result<PathBuf>>>,
    found: Vec<PathBuf>,
    message: Option<Message>,
    /// Lists of the page are replaced only when this or the language changed:
    /// a click on a replaced row would be lost.
    version: u32,
    shown: Option<(u32, Lang)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            comparing: false,
            kind: 0,
            parts: [true; Area::ALL.len()],
            subject: 0,
            duration: 0,
            period: 1,
            latency: false,
            anonymous: true,
            asking: false,
            format: 0,
            requesting: false,
            run: None,
            reading: None,
            source: None,
            drawing: None,
            drawn: None,
            drawn_in: Lang::En,
            saving: None,
            found: Vec::new(),
            message: None,
            version: 0,
            shown: None,
        }
    }
}

impl State {
    pub fn compare(&mut self, on: bool, folder: &str) {
        if self.comparing == on {
            return;
        }
        self.comparing = on;
        self.cancel();
        self.clear();
        if on {
            self.list(folder);
        }
    }

    fn clear(&mut self) {
        self.source = None;
        self.drawing = None;
        self.drawn = None;
        self.message = None;
        self.version += 1;
    }

    pub fn pick_kind(&mut self, i: usize) {
        self.kind = i.min(KINDS.len() - 1);
        self.draw();
    }

    /// From the page of crash analysis; making the report stays a click.
    pub fn choose_crash(&mut self) {
        if !self.comparing {
            let crash = KINDS.iter().position(|k| *k == Kind::Crash);
            self.pick_kind(crash.unwrap_or(0));
            self.version += 1;
        }
    }

    pub fn toggle_part(&mut self, i: usize) {
        if let Some(p) = self.parts.get_mut(i) {
            *p = !*p;
            self.version += 1;
            self.draw();
        }
    }

    pub fn pick_subject(&mut self, i: usize) {
        self.subject = i;
        self.draw();
    }

    pub fn pick_format(&mut self, i: usize) {
        self.format = i.min(Format::ALL.len() - 1);
        self.draw();
    }

    /// Switching it off takes a second, deliberate click.
    pub fn toggle_anonymous(&mut self) {
        if self.anonymous {
            self.asking = !self.asking;
        } else {
            self.anonymous = true;
            self.draw();
        }
    }

    pub fn answer(&mut self, open: bool) {
        if std::mem::take(&mut self.asking) && open {
            self.anonymous = false;
            self.draw();
        }
    }

    pub fn begin(&mut self, window: Window, gpu: bool, files: (&str, &str)) {
        if self.run.is_some() {
            return;
        }
        self.clear();
        if self.comparing {
            let (a, b) = (save::typed(files.0), save::typed(files.1));
            self.reading = Some(Task::run(move || {
                let one = save::load(&a).map_err(|w| (false, w))?;
                let two = save::load(&b).map_err(|w| (true, w))?;
                Ok((one, two, Identity::read(Vec::new())))
            }));
            return;
        }
        let seconds = DURATIONS[self.duration.min(DURATIONS.len() - 1)];
        let latency = self.latency && seconds.is_some();
        let plan = Plan {
            seconds,
            latency,
            log_secs: PERIODS[self.period.min(PERIODS.len() - 1)],
            gpu,
            window: Some(window),
        };
        let progress = Arc::new(Progress::default());
        let seen = progress.clone();
        self.run = Some(Run {
            progress,
            task: Some(Task::run(move || gather(plan, &seen))),
            made: self.settings(),
            shown: 0,
        });
    }

    fn settings(&self) -> Made {
        (self.duration, self.period, self.latency)
    }

    pub fn cancel(&mut self) {
        if self.run.take().is_some() {
            self.message = Some(Message::Cancelled);
        }
        self.reading = None;
    }

    /// Whether something came that the page has to show.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(run) = &mut self.run {
            let done = (run.progress.done() * 200.0) as u32;
            changed = std::mem::replace(&mut run.shown, done) != done;
            match Task::take(&mut run.task) {
                Some(Ok(raw)) => {
                    let made = run.made;
                    self.run = None;
                    self.subject = 0;
                    self.version += 1;
                    self.source = Some(Source::Measured(Arc::new(raw), made));
                    self.draw();
                    changed = true;
                }
                Some(Err(stop)) => {
                    self.run = None;
                    self.message = Some(match stop {
                        Stop::Cancelled => Message::Cancelled,
                        Stop::Slept => Message::Slept,
                    });
                    changed = true;
                }
                None if run.task.is_none() => {
                    self.run = None;
                    self.message = Some(Message::Failed);
                    changed = true;
                }
                None => {}
            }
        }
        match Task::take(&mut self.reading) {
            Some(Ok(files)) => {
                self.source = Some(Source::Files(Arc::new(files)));
                self.draw();
                changed = true;
            }
            Some(Err((second, why))) => {
                self.message = Some(Message::Wrong(second, why));
                changed = true;
            }
            None => {}
        }
        if let Some(d) = Task::take(&mut self.drawing) {
            self.drawn = Some(d);
            self.version += 1;
            changed = true;
        }
        if let Some(done) = Task::take(&mut self.saving) {
            self.message = Some(match done {
                Ok(path) => Message::Saved(path),
                Err(e) => Message::NotSaved(e),
            });
            changed = true;
        }
        changed
    }

    fn choice(&self) -> Choice {
        Choice {
            kind: match KINDS[self.kind] {
                Kind::Single(_) => Kind::Single(self.subject),
                k => k,
            },
            areas: (Area::ALL.into_iter().zip(self.parts))
                .filter_map(|(a, on)| on.then_some(a))
                .collect(),
            lang: lang::current(),
            anonymous: self.anonymous,
        }
    }

    /// Writes the report anew from what is known; in no time for a reader, but
    /// too long for the thread of the window.
    fn draw(&mut self) {
        let choice = self.choice();
        self.drawn_in = choice.lang;
        // The preview shows what the file of this format will hold.
        let format = Format::ALL[self.format];
        let all = matches!(format, Format::Xlsx | Format::Json | Format::Report);
        let finish = move |doc: Doc| Drawn {
            lines: Arc::new(write::lines(&doc, all)),
            request: write::for_repair(&doc).map(|text| Request {
                lines: Arc::new(request_lines(&text)),
                text,
            }),
            doc: Arc::new(doc),
        };
        self.drawing = match &self.source {
            Some(Source::Measured(raw, _)) => {
                if matches!(choice.kind, Kind::Single(i) if raw.subjects().nth(i).is_none()) {
                    self.drawn = None;
                    self.version += 1;
                    None
                } else {
                    let raw = raw.clone();
                    Some(Task::run(move || finish(build(&raw, &choice))))
                }
            }
            Some(Source::Files(f)) => {
                let f = f.clone();
                Some(Task::run(move || {
                    finish(compare(&f.0, &f.1, choice.lang, choice.anonymous, &f.2))
                }))
            }
            None => None,
        };
        if !matches!(self.message, Some(Message::Wrong(..))) {
            self.message = None;
        }
    }

    /// The finished report, but not one that is being replaced: it could still
    /// hold names the user has just asked to leave out.
    fn doc(&self) -> Option<&Arc<Doc>> {
        match self.drawing {
            None => self.drawn.as_ref().map(|d| &d.doc),
            Some(_) => None,
        }
    }

    pub fn save(&mut self, folder: &str) {
        self.save_as(folder, Format::ALL[self.format]);
    }

    /// The report by itself for assistants that take files.
    pub fn save_diagnosis(&mut self, folder: &str) {
        self.save_as(folder, Format::Report);
    }

    fn save_as(&mut self, folder: &str, format: Format) {
        let Some(doc) = self.doc().cloned() else {
            return;
        };
        let folder = save::typed(folder);
        self.message = None;
        self.saving = Some(Task::run(move || {
            save::save(
                &folder,
                &save::name(&doc, format),
                &write::write(&doc, format),
            )
        }));
    }

    /// The request, but like the report not one that is being replaced.
    fn request(&self) -> Option<&Request> {
        self.doc()?;
        self.drawn.as_ref()?.request.as_ref()
    }

    pub fn show_request(&mut self, on: bool) {
        self.requesting = on;
        self.message = None;
        self.version += 1;
    }

    pub fn save_request(&mut self, folder: &str) {
        let Some(r) = self.request() else { return };
        let text = r.text.clone();
        let name = self.doc().map(|d| save::name(d, Format::Markdown));
        let name = name.unwrap_or_default().replacen("ksd-", "ksd-request-", 1);
        let folder = save::typed(folder);
        self.message = None;
        self.saving = Some(Task::run(move || {
            save::save(&folder, &name, text.as_bytes())
        }));
    }

    pub fn for_ai(&mut self) -> Option<String> {
        if self.requesting {
            let text = self.request()?.text.clone();
            self.message = Some(Message::Requested);
            return Some(text);
        }
        let text = write::for_ai(self.doc()?);
        self.message = Some(Message::Copied);
        Some(text)
    }

    pub fn saved(&self) -> Option<&Path> {
        match &self.message {
            Some(Message::Saved(p)) => Some(p),
            _ => None,
        }
    }

    pub fn list(&mut self, folder: &str) {
        self.found = save::found(&save::typed(folder));
        self.version += 1;
    }

    pub fn found(&self, i: usize) -> Option<&Path> {
        self.found.get(i).map(PathBuf::as_path)
    }

    fn subjects(&self) -> Vec<SharedString> {
        let Some(Source::Measured(raw, _)) = &self.source else {
            return Vec::new();
        };
        let l = lang::current();
        let name = |s: Subject| match s {
            Subject::Finding(f) => f.problem.get(l).into(),
            Subject::Incident(i) => {
                let problem = i.problem.get(l);
                let known = i.subject.is_empty() || problem.contains(&i.subject);
                match known {
                    true => problem.into(),
                    false => format!("{problem}: {}", i.subject).into(),
                }
            }
        };
        raw.subjects().map(name).collect()
    }

    /// The line above the report: 0 plain, 1 done, 2 failed.
    fn status(&self) -> (i32, String) {
        if let Some(run) = &self.run {
            let whole = DURATIONS[run.made.0].unwrap_or(0) as f32;
            let done = run.progress.done();
            let text = if whole > 0.0 && done < 1.0 {
                format!(
                    "{} {:.0} / {whole:.0} {}",
                    t("Ölçülüyor:", "Measuring:"),
                    done * whole,
                    t("sn", "s")
                )
            } else {
                t(
                    "Kayıtlar ve hizmetler okunuyor…",
                    "Reading records and services…",
                )
                .into()
            };
            return (0, text);
        }
        if let Some(m) = &self.message {
            return message(m);
        }
        let changed = match &self.source {
            Some(Source::Measured(_, made)) => *made != self.settings(),
            _ => false,
        };
        let text = if changed {
            t(
                "Ölçüm seçenekleri değişti; geçerli olması için raporu yeniden oluşturun.",
                "The options of the measurement changed; generate the report again to use them.",
            )
        } else {
            ""
        };
        (0, text.into())
    }
}

fn message(m: &Message) -> (i32, String) {
    match m {
        Message::Cancelled => (0, t("Ölçüm iptal edildi.", "Measurement cancelled.").into()),
        Message::Slept => (
            2,
            t(
                "Bilgisayar ölçüm sırasında uyudu; rapor oluşturulmadı.",
                "The computer slept during the measurement; no report was made.",
            )
            .into(),
        ),
        Message::Failed => (
            2,
            t("Rapor oluşturulamadı.", "The report could not be made.").into(),
        ),
        Message::Copied => (
            1,
            t(
                "İnceleme talebi ve rapor panoya kopyalandı. Bir yere yapıştırmadıkça bu bilgisayardan çıkmaz.",
                "The request and the report are on the clipboard. They leave this computer only if you paste them somewhere.",
            )
            .into(),
        ),
        Message::Requested => (
            1,
            t(
                "Çözüm talebi panoya kopyalandı. Bir yere yapıştırmadıkça bu bilgisayardan çıkmaz.",
                "The request for a solution is on the clipboard. It leaves this computer only if you paste it somewhere.",
            )
            .into(),
        ),
        Message::Saved(p) => (1, format!("{} {}", t("Kaydedildi:", "Saved:"), p.display())),
        Message::NotSaved(e) => (
            2,
            format!(
                "{} {}",
                t("Kaydedilemedi:", "Could not be saved:"),
                match e.kind() {
                    io::ErrorKind::NotFound => t("klasör yok.", "there is no such folder."),
                    io::ErrorKind::PermissionDenied =>
                        t("bu klasöre yazma izni yok.", "no permission to write there."),
                    io::ErrorKind::StorageFull => t("diskte yer yok.", "the disk is full."),
                    _ => t("dosya yazılamadı.", "the file could not be written."),
                }
            ),
        ),
        Message::Wrong(second, why) => (
            2,
            format!(
                "{} {}",
                match second {
                    false => t("Önceki rapor:", "Report before:"),
                    true => t("Sonraki rapor:", "Report after:"),
                },
                read::explain(lang::current(), *why)
            ),
        ),
    }
}

/// "25.12.2026 14:03 · full" out of the name of a file this program wrote.
fn file_label(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut parts = name.trim_start_matches("ksd-").splitn(3, '-');
    let (kind, day, time) = (parts.next(), parts.next(), parts.next());
    let digits =
        |s: &str, n: usize| s.len() >= n && s.as_bytes()[..n].iter().all(u8::is_ascii_digit);
    match (kind, day, time) {
        (Some(k), Some(d), Some(h)) if digits(d, 8) && digits(h, 6) => {
            let kind = KINDS.into_iter().find(|x| x.id() == k);
            format!(
                "{}.{}.{} {}:{} · {}",
                &d[6..8],
                &d[4..6],
                &d[..4],
                &h[..2],
                &h[2..4],
                kind.map_or(k, |x| x.title(lang::current()))
            )
        }
        _ => name.into(),
    }
}

/// The request as the page shows it, before anything leaves the computer.
fn request_lines(text: &str) -> Vec<Line> {
    let line = |l: &str| Line {
        look: match l.trim_start_matches('#').len() {
            n if n + 1 == l.len() => Look::Title,
            n if n + 2 == l.len() => Look::Section,
            n if n < l.len() => Look::Heading,
            _ => Look::Text,
        },
        label: String::new(),
        text: l.trim_start_matches('#').trim_end().into(),
        depth: 0,
        cells: vec![],
    };
    text.lines().map(line).collect()
}

/// Makes a line of the preview only when it is looked at; a report with every
/// process has thousands.
struct Preview(Arc<Vec<Line>>);

impl Model for Preview {
    type Data = PreviewLine;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn row_data(&self, row: usize) -> Option<PreviewLine> {
        let l = self.0.get(row)?;
        let cells = l.cells.iter().map(|c| PreviewCell {
            text: c.text.as_str().into(),
            share: c.share,
            right: c.right,
        });
        Some(PreviewLine {
            look: match l.look {
                Look::Title => 0,
                Look::Section => 1,
                Look::Heading => 2,
                Look::Text => 3,
                Look::Dim => 4,
                Look::Fact => 5,
                Look::Header => 6,
                Look::Row => 7,
                Look::Item => 8,
                Look::Tree => 9,
            },
            label: l.label.as_str().into(),
            text: l.text.as_str().into(),
            depth: l.depth as i32,
            cells: model(cells.collect()),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        // The lines never change; a new report is a new model.
        &()
    }
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn apply(window: &MainWindow, state: &mut State) {
    let l = lang::current();
    if state.drawn_in != l && state.source.is_some() {
        state.draw();
    }
    window.set_report_comparing(state.comparing);
    window.set_report_kind(state.kind as i32);
    window.set_report_subject(state.subject as i32);
    window.set_report_duration(state.duration as i32);
    window.set_report_period(state.period as i32);
    window.set_report_latency(state.latency);
    window.set_report_anonymous(state.anonymous);
    window.set_report_asking(state.asking);
    window.set_report_format(state.format as i32);
    window.set_report_running(state.run.is_some() || state.reading.is_some());
    window.set_report_progress(state.run.as_ref().map_or(0.0, |r| r.progress.done()));
    let request = state.drawn.as_ref().is_some_and(|d| d.request.is_some());
    window.set_report_can_request(request);
    window.set_report_requesting(state.requesting && request);
    window.set_report_ready(state.drawn.is_some());
    window.set_report_has_saved(state.saved().is_some());
    let (level, status) = state.status();
    window.set_report_status(status.into());
    window.set_report_status_level(level);
    if state.shown == Some((state.version, l)) {
        return;
    }
    state.shown = Some((state.version, l));
    let titles = KINDS.iter().map(|k| k.title(l).into()).collect();
    window.set_report_kinds(model(titles));
    let parts = Area::ALL.iter().map(|a| a.text(l).into()).collect();
    window.set_report_parts(model(parts));
    window.set_report_parts_on(model(state.parts.to_vec()));
    window.set_report_subjects(model(state.subjects()));
    let found = state.found.iter().map(|p| file_label(p).into()).collect();
    window.set_report_found(model(found));
    let lines = (state.drawn.as_ref()).map_or_else(Default::default, |d| match &d.request {
        Some(r) if state.requesting => r.lines.clone(),
        _ => d.lines.clone(),
    });
    window.set_report_lines(ModelRc::new(Preview(lines)));
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
