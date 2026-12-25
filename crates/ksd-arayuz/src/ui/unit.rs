//! One systemd unit in full: state, neighbours, limits and records. Also shows
//! the kernel's own warnings, which belong to no unit.

use ksd_eylem::service::{Action, Request};
use ksd_olcum::reading::Why;
use ksd_olcum::schedule::local_time;
use ksd_olcum::service_detail::{self, Detail, Record};
use ksd_olcum::services::{self, ServiceProperties, ServiceScope};
use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{self, pct, t};
use crate::ui::services::scope_str;
use crate::ui::task::Task;
use crate::ui::widgets::format_bytes;
use crate::{FindingPart, MainWindow, StatLine, UnitLink};

#[derive(Clone, PartialEq)]
enum What {
    Unit(String, ServiceScope),
    Kernel,
    /// Records already at hand: title and what they are.
    Records(String, String),
}

struct Loaded {
    props: ServiceProperties,
    detail: Result<Detail, Why>,
    records: Result<Vec<Record>, Why>,
}

struct Open {
    what: What,
    data: Option<Loaded>,
    task: Option<Task<Loaded>>,
}

#[derive(Default)]
pub struct State {
    open: Option<Open>,
}

fn load(what: &What) -> Loaded {
    match what {
        What::Records(..) => at_hand(vec![]),
        What::Unit(name, scope) => Loaded {
            props: services::show_properties(name, scope),
            detail: service_detail::read(name, scope),
            records: service_detail::errors(name, scope),
        },
        What::Kernel => Loaded {
            props: ServiceProperties::default(),
            detail: Err(Why::NotAsked),
            records: service_detail::kernel_log(),
        },
    }
}

fn at_hand(records: Vec<Record>) -> Loaded {
    Loaded {
        props: ServiceProperties::default(),
        detail: Err(Why::NotAsked),
        records: Ok(records),
    }
}

impl State {
    pub fn show_records(&mut self, title: String, below: String, records: Vec<Record>) {
        self.open = Some(Open {
            what: What::Records(title, below),
            data: Some(at_hand(records)),
            task: None,
        });
    }

    pub fn show(&mut self, name: &str, scope: ServiceScope) {
        self.start(What::Unit(name.into(), scope));
    }

    pub fn show_kernel(&mut self) {
        self.start(What::Kernel);
    }

    fn start(&mut self, what: What) {
        // The same unit keeps its values until the new ones are there.
        let data = self
            .open
            .take()
            .filter(|o| o.what == what)
            .and_then(|o| o.data);
        let asked = what.clone();
        self.open = Some(Open {
            what,
            data,
            task: Some(Task::run(move || load(&asked))),
        });
    }

    pub fn reload(&mut self) {
        if let Some(o) = &self.open
            && !matches!(o.what, What::Records(..))
        {
            self.start(o.what.clone());
        }
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn poll(&mut self) -> bool {
        let Some(o) = &mut self.open else {
            return false;
        };
        let Some(data) = Task::take(&mut o.task) else {
            return false;
        };
        o.data = Some(data);
        true
    }

    pub fn scope(&self) -> Option<ServiceScope> {
        match &self.open.as_ref()?.what {
            What::Unit(_, scope) => Some(scope.clone()),
            What::Kernel | What::Records(..) => None,
        }
    }

    pub fn request(&self, action: Action) -> Option<Request> {
        match &self.open.as_ref()?.what {
            What::Unit(name, scope) => Some(Request {
                name: name.clone(),
                scope: scope.clone(),
                action,
            }),
            What::Kernel | What::Records(..) => None,
        }
    }

    pub fn log(&self) -> String {
        self.open
            .as_ref()
            .and_then(|o| o.data.as_ref()?.records.as_ref().ok())
            .map(|r| r.iter().map(line).collect::<Vec<_>>().join("\n"))
            .unwrap_or_default()
    }
}

fn line(r: &Record) -> String {
    let at = local_time(r.at).map_or(String::new(), |(_, mo, d, h, mi, s)| {
        format!("{d:02}.{mo:02} {h:02}:{mi:02}:{s:02}  ")
    });
    format!("{at}{}", r.text)
}

/// What the two fields ask for; `None` when one of them is no usable number.
pub fn parse_limit(cpu: &str, memory_mb: &str) -> Option<Action> {
    let field = |s: &str| match s.trim().trim_matches('%').trim() {
        "" => Some(None),
        s => s.parse::<u32>().ok().filter(|v| *v > 0).map(Some),
    };
    let (cpu_pct, memory) = (field(cpu)?, field(memory_mb)?);
    (cpu_pct.is_some() || memory.is_some()).then(|| Action::Limit {
        cpu_pct,
        memory_high: memory.map(|m| u64::from(m) << 20),
    })
}

fn running(p: &ServiceProperties) -> bool {
    matches!(
        p.active_state.as_str(),
        "active" | "activating" | "reloading"
    )
}

fn stats(p: &ServiceProperties, scope: &ServiceScope, d: Option<&Detail>) -> Vec<StatLine> {
    let mut out: Vec<StatLine> = Vec::new();
    let mut add = |label: &str, value: String| {
        if !value.is_empty() && value != "[not set]" {
            out.push(StatLine {
                label: label.into(),
                value: value.into(),
                separator: false,
                level: 0,
            });
        }
    };
    let state = match (lang::state(&p.active_state), lang::state(&p.sub_state)) {
        (a, s) if a == s || s.is_empty() => a.to_string(),
        (a, s) => format!("{a} ({s})"),
    };
    add(t("Durum", "State"), state);
    add(t("Kapsam", "Scope"), scope_str(scope).into());
    add(
        t("Otomatik başlatma", "Automatic start"),
        lang::state(&p.unit_file_state).into(),
    );
    add(
        t("Ana PID", "Main PID"),
        if p.main_pid == "0" {
            String::new()
        } else {
            p.main_pid.clone()
        },
    );
    add(t("Kullanıcı", "User"), p.user.clone());
    let bytes = p.memory_current.parse::<u64>().ok();
    add(
        t("Bellek (dosya önbelleğiyle)", "Memory (with file cache)"),
        bytes.map(format_bytes).unwrap_or_default(),
    );
    add(t("Görev sayısı", "Tasks"), p.tasks_current.clone());
    if let Some(d) = d {
        add(
            t("İşlemci sınırı", "Processor limit"),
            d.cpu_quota_pct
                .map(|v| format!("{} {}", pct(v, 0), t("(tek çekirdek)", "(of one core)")))
                .unwrap_or_default(),
        );
        add(
            t("Bellek sınırı (yavaşlatır)", "Memory limit (slows down)"),
            d.memory_high.map(format_bytes).unwrap_or_default(),
        );
        add(
            t("Bellek sınırı (kapatır)", "Memory limit (ends it)"),
            d.memory_max.map(format_bytes).unwrap_or_default(),
        );
        if d.restarts {
            add(
                t("Kapanınca", "When it ends"),
                t("systemd yeniden başlatır", "systemd starts it again").into(),
            );
        }
    }
    add(t("Birim dosyası", "Unit file"), p.fragment_path.clone());
    add(t("Komut", "Command"), argv(&p.exec_start).to_string());
    out
}

/// The command in `{ path=… ; argv[]=/usr/bin/x -y ; ignore_errors=no ; … }`.
fn argv(exec: &str) -> &str {
    let Some((_, rest)) = exec.split_once("argv[]=") else {
        return exec;
    };
    rest.split(" ; ").next().unwrap_or(rest)
}

fn relations(d: &Detail) -> Vec<FindingPart> {
    [
        (t("Gerek duyduğu", "Needs"), &d.needs),
        (t("Birlikte istediği", "Wants"), &d.wants),
        (t("Buna gerek duyan", "Needed by"), &d.needed_by),
        (t("Bunu isteyen", "Wanted by"), &d.wanted_by),
    ]
    .into_iter()
    .filter(|(_, names)| !names.is_empty())
    .map(|(label, names)| FindingPart {
        label: label.into(),
        text: names.join(", ").into(),
    })
    .collect()
}

fn links(d: &Detail) -> Vec<UnitLink> {
    let row = |label: &'static str| {
        move |name: &String| UnitLink {
            label: label.into(),
            name: name.as_str().into(),
        }
    };
    let mut out: Vec<UnitLink> = d
        .triggered_by
        .iter()
        .map(row(t("Başlatan", "Started by")))
        .collect();
    out.extend(d.triggers.iter().map(row(t("Başlattığı", "Starts"))));
    out
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn apply(window: &MainWindow, state: &State) {
    let Some(o) = &state.open else {
        window.set_unit_open(false);
        return;
    };
    window.set_unit_loading(o.data.is_none());
    let (title, scope): (SharedString, _) = match &o.what {
        What::Unit(name, scope) => (name.as_str().into(), scope.clone()),
        What::Kernel => (
            t("Çekirdek uyarıları", "Kernel warnings").into(),
            ServiceScope::System,
        ),
        What::Records(title, _) => (title.as_str().into(), ServiceScope::System),
    };
    window.set_unit_kind(match o.what {
        What::Unit(..) => 0,
        What::Kernel => 1,
        What::Records(..) => 2,
    });
    window.set_unit_title(title);
    if let Some(data) = &o.data {
        let kernel = !matches!(o.what, What::Unit(..));
        let p = &data.props;
        let d = data.detail.as_ref().ok();
        let subtitle = match (&data.detail, &o.what) {
            (_, What::Records(_, below)) => below.clone(),
            (_, What::Kernel) => t(
                "Son 7 günde donanım ve sürücülerden gelen uyarılar.",
                "Warnings from hardware and drivers in the last 7 days.",
            )
            .into(),
            (Err(w), _) => format!(
                "{} {}",
                t("Ayrıntılar okunamadı:", "The details could not be read:"),
                w.text(lang::current())
            ),
            _ => p.description.clone(),
        };
        window.set_unit_subtitle(subtitle.into());
        window.set_unit_stats(model(if kernel { vec![] } else { stats(p, &scope, d) }));
        window.set_unit_relations(model(d.map(relations).unwrap_or_default()));
        window.set_unit_links(model(d.map(links).unwrap_or_default()));
        let on = running(p);
        window.set_unit_running(on);
        window.set_unit_can_start(d.is_some_and(|d| d.may_start));
        window.set_unit_can_stop(d.is_some_and(|d| d.may_stop));
        window.set_unit_autostart(match p.unit_file_state.as_str() {
            "enabled" | "enabled-runtime" => 1,
            "disabled" => 2,
            _ => 0,
        });
        let limits =
            matches!(&o.what, What::Unit(n, _) if n.ends_with(".service") || n.ends_with(".scope"));
        window.set_unit_can_limit(limits && on && d.is_some());
        window.set_unit_limited(
            d.is_some_and(|d| d.cpu_quota_pct.is_some() || d.memory_high.is_some()),
        );
        let title = match &data.records {
            Ok(r) if matches!(o.what, What::Records(..)) => {
                format!("{} ({})", t("Ham kayıtlar", "Raw records"), r.len())
            }
            Ok(r) if r.is_empty() => t(
                "Son 7 günde uyarı ya da hata kaydı yok",
                "No warnings or errors in the last 7 days",
            )
            .to_string(),
            Ok(r) => format!(
                "{} ({})",
                t(
                    "Uyarı ve hata kayıtları, son 7 gün",
                    "Warnings and errors, last 7 days"
                ),
                r.len()
            ),
            Err(w) => format!(
                "{} {}",
                t("Kayıtlar okunamadı:", "The records could not be read:"),
                w.text(lang::current())
            ),
        };
        window.set_unit_log_title(title.into());
        window.set_unit_log(state.log().into());
    }
    window.set_unit_open(true);
}

#[cfg(test)]
#[path = "unit_tests.rs"]
mod tests;
