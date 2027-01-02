//! The errors in the system's log as incidents: grouped, explained and told
//! apart by whether they still go on.

use std::time::Duration;

use ksd_olcum::crashes::Gap;
use ksd_olcum::faults::{self, Faults};
use ksd_olcum::reading::Why;
use ksd_olcum::schedule::local_time;
use ksd_olcum::service_detail::Record;
use ksd_olcum::{journal, records, services};
use ksd_teshis::faults as texts;
use ksd_teshis::finding::Place;
use ksd_teshis::incidents::{self, Area, Incident, moment};
use ksd_teshis::text::{Lang, Text};
use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{self, t};
use crate::ui::diagnosis::place_label;
use crate::ui::task::Task;
use crate::{ErrorItem, FindingCard, FindingPart, MainWindow};

const PERIODS: [Duration; 3] = [
    Duration::from_secs(3600),
    Duration::from_secs(86_400),
    Duration::from_secs(7 * 86_400),
];
/// Filters in the first row; the rest goes below.
const FIRST_ROW: usize = 6;

struct Data {
    incidents: Vec<Incident>,
    /// The log as a whole or the kernel's part of it could not be read.
    log: Option<Why>,
    kernel: Option<Why>,
    /// What is missing among the crashes of programs.
    gaps: Vec<Gap>,
}

pub enum Link {
    Place(Place),
    /// Title, what the records are, and the records.
    Raw(String, String, Vec<Record>),
}

pub struct State {
    /// Index into `PERIODS`.
    pub period: i32,
    area: Option<Area>,
    minor: bool,
    data: Option<Data>,
    task: Option<Task<Data>>,
    /// The language the cards were made in; `None` when they must be remade.
    /// Doing that with every sample would close the open ones.
    shown: Option<Lang>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            // Only a longer period shows what repeats.
            period: 2,
            area: None,
            minor: false,
            data: None,
            task: None,
            shown: None,
        }
    }
}

fn load(period: Duration) -> Data {
    let now = journal::now();
    match records::read(now - period.as_secs_f64()) {
        Ok(log) => Data {
            incidents: incidents::find(
                &log,
                &faults::find(&log),
                &services::list(),
                &records::present(),
                now,
            ),
            log: None,
            kernel: log.kernel,
            gaps: log.gaps,
        },
        Err(why) => Data {
            incidents: incidents::find(
                &records::Log {
                    kernel: Some(why),
                    ..records::Log::default()
                },
                &Faults::default(),
                &services::list(),
                &records::Present::default(),
                now,
            ),
            log: Some(why),
            kernel: None,
            gaps: vec![],
        },
    }
}

impl State {
    pub fn reload(&mut self) {
        let period = PERIODS[(self.period.max(0) as usize).min(PERIODS.len() - 1)];
        self.task = Some(Task::run(move || load(period)));
    }

    pub fn poll(&mut self) -> bool {
        if self.data.is_none() && self.task.is_none() {
            self.reload();
        }
        match Task::take(&mut self.task) {
            Some(d) => {
                self.data = Some(d);
                self.shown = None;
                true
            }
            None => false,
        }
    }

    pub fn choose_area(&mut self, index: usize) {
        self.area = index
            .checked_sub(1)
            .and_then(|i| self.areas().get(i).map(|(a, _)| *a));
        self.shown = None;
    }

    pub fn toggle_minor(&mut self) {
        self.minor = !self.minor;
        self.shown = None;
    }

    fn all(&self) -> &[Incident] {
        self.data.as_ref().map_or(&[], |d| &d.incidents)
    }

    /// Areas with incidents that matter, and how many.
    fn areas(&self) -> Vec<(Area, usize)> {
        let mut out: Vec<(Area, usize)> = Vec::new();
        for i in self.all().iter().filter(|i| self.minor || !i.minor) {
            match out.iter_mut().find(|(a, _)| *a == i.area) {
                Some((_, n)) => *n += 1,
                None => out.push((i.area, 1)),
            }
        }
        // The chosen one stays, or its filter could not be seen.
        if let Some(a) = self.area.filter(|a| !out.iter().any(|(x, _)| x == a)) {
            out.push((a, 0));
        }
        out.sort_by_key(|(a, _)| *a);
        out
    }

    fn in_area(&self) -> impl Iterator<Item = &Incident> {
        let area = self.area;
        (self.all().iter()).filter(move |i| area.is_none_or(|a| a == i.area))
    }

    fn visible(&self) -> Vec<&Incident> {
        self.in_area().filter(|i| self.minor || !i.minor).collect()
    }

    pub fn follow(&self, index: usize, link: usize) -> Option<Link> {
        let i = *self.visible().get(index)?;
        if let Some(p) = i.places.get(link) {
            return Some(Link::Place(p.clone()));
        }
        let below = if i.raw.len() < i.records {
            format!(
                "{} {} · {} {}",
                t("En yeni", "Newest"),
                i.raw.len(),
                t("toplam", "total"),
                i.records
            )
        } else {
            t(
                "Günlükte yazdığı gibi, en yenisi üstte.",
                "As the log has them, newest first.",
            )
            .into()
        };
        let below = match i.lines(lang::current()) {
            Some(lines) => format!("{below} {}: {lines}.", t("Sayım", "Count")),
            None => below,
        };
        let raw = i.raw.iter().map(|(at, text)| Record {
            at: *at,
            text: text.clone(),
        });
        Some(Link::Raw(
            i.problem.get(lang::current()).into(),
            below,
            raw.collect(),
        ))
    }
}

/// "25.12. 14:03" in local time.
pub fn when(at: f64) -> String {
    local_time(at).map_or(String::new(), |(_, month, day, h, m, _)| {
        format!("{day:02}.{month:02}. {h:02}:{m:02}")
    })
}

/// Colour of the card: what is over is no present alarm.
fn severity(i: &Incident) -> i32 {
    match (i.state, i.minor) {
        (incidents::State::Ongoing, false) => i32::from(i.weight).max(1),
        (incidents::State::Repeating, false) if i.unrecovered => i32::from(i.weight),
        (incidents::State::Repeating, false) => i32::from(i.weight).min(1),
        (incidents::State::Past, false) if i.unrecovered => i32::from(i.weight),
        // Over, but too grave to look like any other old record.
        (incidents::State::Past, false) if i.grave() => 1,
        _ => -1,
    }
}

fn brief(i: &Incident) -> String {
    let hangs = i.hangs();
    let hangs = hangs.as_ref().map(|h| h.get(lang::current()));
    let times = match (i.first, i.last) {
        (Some(a), Some(b)) if hangs.is_some() && i.times > 1 => format!(
            "{} {} · {} {} · {}",
            t("İlk", "First"),
            moment(a),
            t("Son", "Last"),
            moment(b),
            hangs.unwrap_or_default()
        ),
        (_, Some(b)) if hangs.is_some() => {
            format!("{} · {}", moment(b), hangs.unwrap_or_default())
        }
        (Some(a), Some(b)) if i.times > 1 => format!(
            "{} {} · {} {} · {} {}",
            t("İlk", "First"),
            moment(a),
            t("Son", "Last"),
            moment(b),
            i.times,
            t("kez", "times")
        ),
        (_, Some(b)) => format!("{} · {}", moment(b), t("bir kez", "once")),
        _ if i.hidden => t("Kayıtları okunamadı", "Its records could not be read").into(),
        _ => t("Seçilen sürede kaydı yok", "No record in this period").into(),
    };
    let subject = match i.subject.as_str() {
        s if s.is_empty() || i.problem.get(lang::current()).contains(s) => String::new(),
        s => format!("{s} · "),
    };
    let l = lang::current();
    // All services fail in the same words; the codes tell them apart.
    let codes: Vec<&str> = i.codes.iter().take(2).map(|(_, m)| m.get(l)).collect();
    let what = if i.area == Area::Service && !i.minor && !codes.is_empty() {
        format!("{}: {}", t("Bildirilen", "Reported"), codes.join(" · "))
    } else {
        i.meaning.get(l).to_string()
    };
    format!("{subject}{times}\n{what}")
}

/// "Past" beside the colour of an alarm would contradict itself.
fn standing(i: &Incident) -> &'static str {
    if i.unrecovered && i.state != incidents::State::Ongoing {
        t("Kurtarılamadı", "Not recovered")
    } else {
        i.state.text(lang::current())
    }
}

fn card(i: &Incident) -> FindingCard {
    let l = lang::current();
    let parts: Vec<FindingPart> = (i.parts(l).into_iter())
        .map(|(label, lines)| FindingPart {
            label: label.into(),
            text: lines.join("\n").into(),
        })
        .collect();
    let mut links: Vec<SharedString> = i.places.iter().map(|p| place_label(p).into()).collect();
    if !i.raw.is_empty() {
        let raw = format!("{} ({})", t("Ham kayıtlar", "Raw records"), i.records);
        links.push(raw.into());
    }
    FindingCard {
        problem: i.problem.get(l).into(),
        severity: severity(i),
        severity_text: format!("{} · {}", i.area.text(l), standing(i)).into(),
        parts: model(parts),
        brief: brief(i).into(),
        expanded: false,
        links: model(links),
    }
}

fn heading(i: &Incident) -> &'static str {
    match (i.minor, i.state) {
        (true, _) => t(
            "Önemsiz: tek seferlik komutlar, kapanış sırasında yazılanlar ve arıza göstermeyen uyarılar",
            "Unimportant: one-time commands, records from shutting down and warnings that show no fault",
        ),
        (_, incidents::State::Ongoing) => {
            t("Sürüyor (şu anda doğrulandı)", "Ongoing (checked just now)")
        }
        _ if i.unrecovered => t(
            "Kurtarılamayan donanım olayları (sonradan düzeldiğini gösteren kayıt yok)",
            "Events of devices that were not recovered (no record shows that it worked later)",
        ),
        _ if i.grave() => t(
            "Ciddi olaylar (şu anda sürdüğü doğrulanmadı)",
            "Serious events (not confirmed to go on now)",
        ),
        (_, incidents::State::Repeating) => t("Tekrarlayan", "Repeating"),
        (_, incidents::State::Past) => t("Geçmiş, bir kez oldu", "Past, happened once"),
    }
}

fn items(list: &[&Incident]) -> Vec<ErrorItem> {
    let mut last = "";
    (list.iter())
        .map(|i| {
            let now = heading(i);
            let new = std::mem::replace(&mut last, now) != now;
            ErrorItem {
                heading: if new { now.into() } else { Default::default() },
                card: card(i),
            }
        })
        .collect()
}

/// Lamp, headline and the line below it.
fn overall(state: &State) -> (i32, String, String) {
    let of = |s: incidents::State| {
        (state.all().iter())
            .filter(|i| !i.minor && i.state == s)
            .collect::<Vec<_>>()
    };
    let (now, again, past) = (
        of(incidents::State::Ongoing),
        of(incidents::State::Repeating).len(),
        of(incidents::State::Past).len(),
    );
    let minor = state.all().iter().filter(|i| i.minor).count();
    let below = format!(
        "{again} {} · {past} {} · {minor} {}",
        t("tekrarlayan", "repeating"),
        t("geçmiş", "past"),
        t("önemsiz", "unimportant")
    );
    let failed = (state.all().iter())
        .filter(|i| !i.minor && i.unrecovered && i.state != incidents::State::Ongoing)
        .count();
    let unread = state.data.as_ref().is_some_and(|d| d.log.is_some());
    let level = match now.iter().map(|i| severity(i)).max() {
        Some(v) => v,
        // Not measured now, but the last word of this start is a failure.
        None if failed > 0 => 1,
        None if unread || again + past > 0 => -1,
        None => 0,
    };
    let headline = match now.len() {
        0 if failed > 0 => format!(
            "{failed} {}",
            t(
                "donanım olayı kurtarılamadı; düzeldiğini gösteren kayıt yok",
                match failed {
                    1 =>
                        "event of a device was not recovered; no record shows that it worked later",
                    _ =>
                        "events of devices were not recovered; no record shows that they worked later",
                }
            )
        ),
        0 => t(
            "Şu anda sürdüğü doğrulanan hata yok",
            "No error is confirmed to go on now",
        )
        .into(),
        1 => format!("1 {}", t("hata şu anda sürüyor", "error goes on now")),
        n => format!("{n} {}", t("hata şu anda sürüyor", "errors go on now")),
    };
    (level, headline, below)
}

fn note(state: &State, shown: usize) -> String {
    let l = lang::current();
    let gaps = state.data.iter().flat_map(|d| &d.gaps);
    let missing: Vec<Text> = gaps.map(|g| texts::gap(*g)).collect();
    match &state.data {
        Some(Data { log: Some(w), .. }) => format!(
            "{} {}",
            t("Günlük okunamadı:", "The log could not be read:"),
            w.text(l)
        ),
        Some(Data {
            kernel: Some(w), ..
        }) => format!(
            "{} {}",
            t(
                "Çekirdeğin kayıtları okunamadı; donanım ve sürücü hataları burada eksik:",
                "The kernel's records could not be read; errors of hardware and drivers are missing here:"
            ),
            w.text(l)
        ),
        Some(_) => {
            let none = (shown == 0).then(|| {
                t(
                    "Bu seçimde önemli bir hata kaydı yok.",
                    "No error that matters in this selection.",
                )
            });
            // What is missing counts most where nothing is shown.
            let all: Vec<&str> = (none.into_iter())
                .chain(missing.iter().map(|m| m.get(l)))
                .collect();
            all.join(" ")
        }
        None => String::new(),
    }
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn apply(window: &MainWindow, state: &mut State) {
    let l = lang::current();
    window.set_error_period(state.period);
    window.set_error_loading(state.task.is_some());
    if state.data.is_none() || state.shown == Some(l) {
        return;
    }
    state.shown = Some(l);
    let (level, headline, below) = overall(state);
    window.set_error_level(level);
    window.set_error_headline(headline.into());
    window.set_error_subline(below.into());

    let areas = state.areas();
    let total: usize = areas.iter().map(|(_, n)| n).sum();
    let mut names: Vec<SharedString> = vec![format!("{} ({total})", t("Tümü", "All")).into()];
    names.extend((areas.iter()).map(|(a, n)| format!("{} ({n})", a.text(l)).into()));
    let chosen = areas.iter().position(|(a, _)| Some(*a) == state.area);
    let more = names.split_off(names.len().min(FIRST_ROW));
    window.set_error_areas(model(names));
    window.set_error_more_areas(model(more));
    window.set_error_area(chosen.map_or(0, |i| i as i32 + 1));

    let list = state.visible();
    window.set_error_note(note(state, list.len()).into());
    window.set_error_items(model(items(&list)));
    window.set_error_minor(state.in_area().filter(|i| i.minor).count() as i32);
    window.set_error_minor_shown(state.minor);
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod tests;
