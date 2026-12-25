//! The page with everything that starts work by itself.

use std::rc::Rc;
use std::time::{Duration, Instant};

use ksd_olcum::automation::{self, Job, Kind};
use ksd_olcum::journal;
use ksd_olcum::schedule::local_time;
use slint::{ModelRc, VecModel};

use crate::lang::{self, t};
use crate::ui::services::scope_str;
use crate::ui::task::Task;
use crate::{JobRow, MainWindow};

/// The times until the next runs are read again this often.
const REFRESH: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct State {
    pub entries: Vec<Job>,
    /// 0 all, then in the order of [`Kind`].
    pub kind: i32,
    pub filter: String,
    loading: Option<Task<Vec<Job>>>,
    loaded_at: Option<Instant>,
    rows: Rc<VecModel<JobRow>>,
}

impl State {
    pub fn refresh(&mut self) {
        self.loading = Some(Task::run(|| automation::list(journal::now())));
    }

    /// Call while the page is on screen; says whether there is news to show.
    pub fn poll(&mut self) -> bool {
        if self.loading.is_none() && self.loaded_at.is_none_or(|at| at.elapsed() >= REFRESH) {
            self.refresh();
        }
        let Some(all) = Task::take(&mut self.loading) else {
            return false;
        };
        self.loaded_at = Some(Instant::now());
        self.entries = all;
        true
    }
}

fn shown(j: &Job, kind: i32, filter: &str) -> bool {
    let of_kind = match j.kind {
        Kind::Timer => 1,
        Kind::Cron => 2,
        Kind::Path => 3,
        Kind::Socket => 4,
    };
    let has = |s: &str| s.to_lowercase().contains(filter);
    (kind == 0 || kind == of_kind) && (has(&j.name) || has(&j.runs) || has(&j.description))
}

pub fn schedule(j: &Job) -> String {
    let l = lang::current();
    j.schedule
        .iter()
        .map(|s| s.text(l))
        .collect::<Vec<_>>()
        .join("; ")
}

/// `26.12 03:00 (5 sa sonra)`; dates of today are left out.
pub fn when(at: f64, now: f64) -> String {
    let (Some((y, mo, d, h, mi, _)), Some(today)) = (local_time(at), local_time(now)) else {
        return "—".into();
    };
    let day = if (y, mo, d) == (today.0, today.1, today.2) {
        String::new()
    } else {
        format!("{d:02}.{mo:02} ")
    };
    let mins = ((at - now).abs() / 60.0).round() as u64;
    let span = match mins {
        0..60 => format!("{mins} {}", t("dk", "min")),
        60..2880 => format!("{} {}", mins / 60, t("sa", "h")),
        _ => format!("{} {}", mins / 1440, t("gün", "days")),
    };
    let side = if at >= now {
        t("sonra", "from now")
    } else {
        t("önce", "ago")
    };
    format!("{day}{h:02}:{mi:02} ({span} {side})")
}

pub fn next_text(j: &Job, now: f64) -> String {
    match (j.next, j.kind) {
        (Some(at), _) => when(at, now),
        (None, Kind::Path) => t("Dosya değişince", "When a file changes").into(),
        (None, Kind::Socket) => t("Bağlantı gelince", "On a connection").into(),
        (None, _) if !j.active => t("Planlı değil", "Not planned").into(),
        (None, _) => t("Önceden bilinemez", "Not known in advance").into(),
    }
}

pub fn last_text(j: &Job, now: f64) -> String {
    match (j.last, j.kind) {
        (Some(at), _) => when(at, now),
        (None, Kind::Timer) => t("Kayıt yok", "No record").into(),
        // Neither cron nor systemd says it for these.
        (None, _) => "—".into(),
    }
}

pub fn owner(j: &Job) -> String {
    match j.kind {
        Kind::Cron => format!("Cron · {}", j.user),
        _ => format!("systemd · {}", scope_str(&j.scope)),
    }
}

pub fn apply(window: &MainWindow, state: &State) {
    let (now, filter) = (journal::now(), state.filter.trim().to_lowercase());
    let rows: Vec<JobRow> = state
        .entries
        .iter()
        .enumerate()
        .filter(|(_, j)| shown(j, state.kind, &filter))
        .map(|(i, j)| JobRow {
            index: i as i32,
            name: j.name.as_str().into(),
            scope: owner(j).into(),
            schedule: schedule(j).into(),
            next: next_text(j, now).into(),
            last: last_text(j, now).into(),
            runs: j.runs.as_str().into(),
            description: j.description.as_str().into(),
            state: if j.active {
                t("Etkin", "Active")
            } else {
                t("Kapalı", "Off")
            }
            .into(),
            active: j.active,
        })
        .collect();
    let count = match state.loaded_at {
        None => t("Okunuyor…", "Reading…").to_string(),
        Some(_) => format!("{} {}", rows.len(), t("görev gösteriliyor", "jobs shown")),
    };
    crate::ui::model::sync(&state.rows, rows);
    window.set_job_rows(ModelRc::from(state.rows.clone()));
    window.set_job_count_label(count.into());
    window.set_job_kind(state.kind);
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
