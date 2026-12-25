use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{self, t};
use crate::monitor::services::{self, ServiceInfo, ServiceScope};
use crate::monitor::units;
use crate::theme;
use crate::ui::task::Task;
use crate::ui::widgets::{format_bytes, format_duration};
use crate::{MainWindow, ServiceRow};

/// Reading the list starts `systemctl`, so it is repeated only this often
/// while it is on screen.
const REFRESH: Duration = Duration::from_secs(10);

/// Memory and processor time in microseconds; missing when not running or
/// not counted.
#[derive(Clone, Copy, Default)]
struct Use {
    memory: Option<u64>,
    cpu_us: Option<u64>,
}

type Loaded = Vec<(ServiceInfo, Use)>;

pub struct State {
    pub entries: Vec<ServiceInfo>,
    uses: Vec<Use>,
    loading: Option<Task<Loaded>>,
    loaded_at: Option<Instant>,
    pub filter: String,
    pub show_only_running: bool,
    /// 0 name, 1 memory, 2 processor time.
    pub sort: i32,
    rows_model: Rc<VecModel<ServiceRow>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            uses: Vec::new(),
            loading: None,
            loaded_at: None,
            filter: String::new(),
            show_only_running: true,
            sort: 0,
            rows_model: Rc::new(VecModel::default()),
        }
    }
}

fn load() -> Loaded {
    let uses: HashMap<(String, bool), Use> = units::scan()
        .into_iter()
        .map(|u| {
            (
                (u.name.clone(), u.is_user()),
                Use {
                    memory: u.memory,
                    cpu_us: u.cpu_us,
                },
            )
        })
        .collect();
    services::list()
        .into_iter()
        .map(|s| {
            let key = (s.name.clone(), s.scope == ServiceScope::User);
            let used = uses.get(&key).copied().unwrap_or_default();
            (s, used)
        })
        .collect()
}

impl State {
    pub fn refresh(&mut self) {
        self.loading = Some(Task::run(load));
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
        (self.entries, self.uses) = all.into_iter().unzip();
        true
    }
}

fn ss(s: &str) -> SharedString {
    s.into()
}

pub fn scope_str(s: &ServiceScope) -> &'static str {
    match s {
        ServiceScope::System => t("sistem", "system"),
        ServiceScope::User => t("kullanıcı", "user"),
    }
}

fn active_color(s: &str) -> slint::Color {
    match s {
        "active" => theme::ok(),
        "activating" | "reloading" => theme::warn(),
        "failed" => theme::err(),
        _ => theme::text_dim(),
    }
}

fn cpu_time(us: u64) -> String {
    match us {
        0..10_000_000 => format!(
            "{} {}",
            lang::num(format!("{:.1}", us as f64 / 1e6)),
            t("sn", "s")
        ),
        _ => format_duration(us / 1_000_000),
    }
}

/// Indexes into the entries, largest first; what was not measured comes last.
fn order(state: &State) -> Vec<usize> {
    let mut all: Vec<usize> = (0..state.entries.len()).collect();
    match state.sort {
        1 => all.sort_by_key(|i| std::cmp::Reverse(state.uses[*i].memory)),
        2 => all.sort_by_key(|i| std::cmp::Reverse(state.uses[*i].cpu_us)),
        _ => {}
    }
    all
}

pub fn apply(window: &MainWindow, state: &State) {
    let filter = state.filter.to_lowercase();
    let mut rows: Vec<ServiceRow> = Vec::new();
    for i in order(state) {
        let (s, used) = (&state.entries[i], state.uses[i]);
        if state.show_only_running && !(s.active == "active" && s.sub != "exited") {
            continue;
        }
        if !filter.is_empty()
            && !s.name.to_lowercase().contains(&filter)
            && !s.description.to_lowercase().contains(&filter)
        {
            continue;
        }
        // "exited" is active too, but nothing runs any more.
        let shown = if s.sub == "exited" { &s.sub } else { &s.active };
        rows.push(ServiceRow {
            index: i as i32,
            name: ss(&s.name),
            scope: ss(scope_str(&s.scope)),
            active: ss(lang::state(shown)),
            active_color: active_color(&s.active),
            description: ss(&s.description),
            running: matches!(s.active.as_str(), "active" | "activating" | "reloading"),
            memory: used.memory.map_or("—".into(), |b| format_bytes(b).into()),
            cpu_time: used.cpu_us.map_or("—".into(), |us| cpu_time(us).into()),
        });
    }
    let shown = rows.len();
    crate::ui::model::sync(&state.rows_model, rows);
    window.set_svc_rows(ModelRc::from(state.rows_model.clone()));
    window.set_svc_count_label(ss(&if state.loaded_at.is_none() {
        t("Okunuyor…", "Reading…").to_string()
    } else {
        format!("{shown} {}", t("birim gösteriliyor", "units shown"))
    }));
    window.set_svc_running_only(state.show_only_running);
    window.set_svc_sort_key(state.sort);
}

#[cfg(test)]
#[path = "services_tests.rs"]
mod tests;
