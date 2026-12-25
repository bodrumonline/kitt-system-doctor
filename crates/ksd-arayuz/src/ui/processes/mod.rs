use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use slint::{Image, ModelRc, SharedString, VecModel};

use crate::lang::{self, pct, t};
use crate::monitor::processes::{ProcId, ProcInfo};
use crate::monitor::reading::{Reading, Total};
use crate::monitor::{Snapshot, lineage};
use crate::theme;
use crate::ui::icons;
use crate::ui::widgets;
use crate::{MainWindow, ProcRow};

mod actions;
mod grouping;
pub mod properties;
mod sort;

pub(crate) use actions::{copy_to_clipboard, open_in_file_manager};
use grouping::{
    Group, Row, append_section, build_groups, compare, disk_total, net_total, sort_children,
    sort_groups,
};
use sort::{SortKey, load_sort_prefs, save_sort_prefs};

/// Pixel size icons are rasterized to. Rows render them at ~16 px; a touch more
/// keeps them crisp without bloating the cache.
const ICON_PX: u32 = 20;

/// What a visible row points at, so a click by model index can resolve to a
/// selection without re-deriving the table.
#[derive(Clone)]
pub enum RowRef {
    Section,
    Group(String),
    Proc(ProcId),
}

pub struct State {
    sort: SortKey,
    descending: bool,
    /// Show who started whom instead of applications and background.
    pub tree: bool,
    pub selected: Option<ProcId>,
    pub selected_group: Option<String>,
    expanded: HashSet<String>,
    pub filter: String,
    icons: icons::Resolver,
    images: HashMap<String, Image>,
    row_refs: Vec<RowRef>,
    /// Persistent row model — updated in place so clicks aren't dropped when a
    /// refresh tick lands between a row's press and release.
    rows_model: Rc<VecModel<ProcRow>>,
}

impl State {
    pub fn new() -> Self {
        let (sort, descending) = load_sort_prefs().unwrap_or((SortKey::Cpu, true));
        Self {
            sort,
            descending,
            tree: false,
            selected: None,
            selected_group: None,
            expanded: HashSet::new(),
            filter: String::new(),
            icons: icons::Resolver::new(),
            images: HashMap::new(),
            row_refs: Vec::new(),
            rows_model: Rc::new(VecModel::default()),
        }
    }

    pub fn save_icon_cache(&mut self) {
        self.icons.save_persistent();
    }

    pub fn flush_icon_cache_if_due(&mut self) {
        self.icons.flush_if_due();
    }

    pub fn toggle_sort(&mut self, key: i32) {
        let key = key_from_int(key);
        if self.sort == key {
            self.descending = !self.descending;
        } else {
            self.sort = key;
            self.descending = matches!(
                key,
                SortKey::Cpu | SortKey::Mem | SortKey::Disk | SortKey::Net
            );
        }
        save_sort_prefs(self.sort, self.descending);
    }

    pub fn toggle_group(&mut self, name: &str) {
        if !self.expanded.remove(name) {
            self.expanded.insert(name.to_string());
        }
    }

    /// Narrow the list to one process and what shares its name.
    pub fn show(&mut self, name: &str, id: ProcId) {
        self.filter = name.to_string();
        self.selected = Some(id);
        self.selected_group = None;
    }

    pub fn row_ref(&self, index: usize) -> Option<RowRef> {
        self.row_refs.get(index).cloned()
    }

    pub fn row_clicked(&mut self, index: usize) {
        match self.row_refs.get(index).cloned() {
            Some(RowRef::Proc(id)) => {
                self.selected = Some(id);
                self.selected_group = None;
            }
            Some(RowRef::Group(name)) => {
                self.selected_group = Some(name);
                self.selected = None;
            }
            _ => {}
        }
    }

    fn image_for(&mut self, name: &str, exe: &str) -> Image {
        match self.icons.icon_uri(name, exe) {
            Some(uri) => {
                if let Some(img) = self.images.get(&uri) {
                    return img.clone();
                }
                // Rasterize to display size (not native) so the cache stays tiny.
                let path = uri.strip_prefix("file://").unwrap_or(&uri);
                let img =
                    icons::decode_scaled(std::path::Path::new(path), ICON_PX).unwrap_or_default();
                self.images.insert(uri, img.clone());
                img
            }
            None => Image::default(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

fn ss(s: &str) -> SharedString {
    s.into()
}

pub fn apply(window: &MainWindow, state: &mut State, snap: &Snapshot) {
    state.icons.pump();

    let filter = state.filter.trim().to_lowercase();
    let filter_active = !filter.is_empty();
    let matches = |p: &ProcInfo| -> bool {
        if !filter_active {
            return true;
        }
        p.name.to_lowercase().contains(&filter) || p.pid.to_string().contains(&filter)
    };

    let (rows, refs) = if state.tree {
        tree_rows(state, &snap.processes, filter_active.then_some(&matches))
    } else {
        grouped_rows(state, snap, &matches, filter_active)
    };
    state.row_refs = refs;
    crate::ui::model::sync(&state.rows_model, rows);
    window.set_proc_tree(state.tree);
    window.set_proc_rows(ModelRc::from(state.rows_model.clone()));
    let ended = ended_share(&snap.processes, snap.processes_load).map_or(String::new(), |v| {
        format!(
            " · {} {}",
            t(
                "Satırlarda olmayan CPU payı (çoğu bu arada biten süreçler):",
                "CPU share missing from the rows (mostly processes that ended meanwhile):"
            ),
            pct(v.into(), 0)
        )
    });
    window.set_proc_count_label(ss(&format!(
        "{} {}{ended}",
        snap.processes.len(),
        t("süreç", "processes")
    )));
    window.set_proc_sampling(snap.ready);
    window.set_proc_sort_key(int_from_key(state.sort));
    window.set_proc_sort_desc(state.descending);
    window.set_proc_cpu_header(ss(&format!(
        "CPU  {}",
        pct(
            // Over the same time as the rows below it.
            snap.processes_load.unwrap_or(snap.system.cpu_total).into(),
            0
        )
    )));
    window.set_proc_mem_header(ss(&format!(
        "{}  {}",
        t("Bellek", "Memory"),
        pct(snap.system.ram_used_pct.into(), 0)
    )));

    // Drop a stale selection when its process / group is gone.
    if let Some(id) = state.selected
        && !snap.processes.iter().any(|p| p.id() == id)
    {
        state.selected = None;
    }
    if let Some(name) = state.selected_group.clone()
        && !snap.processes.iter().any(|p| p.name == name)
    {
        state.selected_group = None;
    }

    window.set_proc_selected_pid(state.selected.map(|id| id.pid as i32).unwrap_or(-1));
    window.set_proc_selected_group(ss(state.selected_group.as_deref().unwrap_or("")));
    let count = state
        .selected_group
        .as_deref()
        .map(|name| snap.processes.iter().filter(|p| p.name == name).count())
        .unwrap_or(0);
    window.set_proc_selected_count(count as i32);
    let suspend_label = state
        .selected
        .and_then(|id| snap.processes.iter().find(|p| p.id() == id))
        .map(|p| {
            if p.is_stopped() {
                t("Sürdür", "Resume")
            } else {
                t("Askıya al", "Suspend")
            }
        })
        .unwrap_or(t("Askıya al", "Suspend"));
    window.set_proc_suspend_label(ss(suspend_label));
}

/// Work of the machine that no listed process did. Processes that start and
/// end between two looks, as in a build, are in no list.
pub fn ended_share(procs: &[ProcInfo], machine: Option<f32>) -> Option<f32> {
    let listed: f32 = procs.iter().filter_map(|p| p.cpu_pct.get()).sum();
    machine.map(|m| m - listed).filter(|v| *v >= 5.0)
}

type Rows = (Vec<ProcRow>, Vec<RowRef>);

/// Everything as one tree. A filter keeps the ancestors of what it finds, as
/// they are what the tree is for.
fn tree_rows(
    state: &mut State,
    procs: &[ProcInfo],
    filter: Option<&dyn Fn(&ProcInfo) -> bool>,
) -> Rows {
    let keep: Option<HashSet<u32>> = filter.map(|f| {
        let found = procs.iter().filter(|p| f(p));
        found
            .flat_map(|p| lineage::ancestors(procs, p.pid))
            .map(|p| p.pid)
            .collect()
    });
    let (sort, desc, selected) = (state.sort, state.descending, state.selected);
    // A branch is as heavy as all of it, so that the busy ones come first.
    let value: Option<fn(&ProcInfo) -> f64> = match sort {
        SortKey::Cpu => Some(|p| p.cpu_pct.get().unwrap_or(0.0).into()),
        SortKey::Mem => Some(|p| p.mem_bytes as f64),
        SortKey::Disk => Some(|p| disk_total(p).sum.unwrap_or(0.0)),
        SortKey::Net => Some(|p| net_total(p).sum.unwrap_or(0.0)),
        _ => None,
    };
    let sums = value.map(|v| lineage::sums(procs, v));
    let order = |a: &ProcInfo, b: &ProcInfo| match &sums {
        Some(s) => {
            let of = |p: &ProcInfo| s.get(&p.pid).copied().unwrap_or(0.0);
            let ord = of(a).total_cmp(&of(b));
            // Equal branches, mostly idle ones, keep their places.
            (if desc { ord.reverse() } else { ord }).then(a.pid.cmp(&b.pid))
        }
        None => compare(a, b, sort, desc),
    };
    lineage::tree(procs, order)
        .into_iter()
        .map(|(i, depth)| (&procs[i], depth))
        .filter(|(p, _)| keep.as_ref().is_none_or(|k| k.contains(&p.pid)))
        .map(|(p, depth)| {
            let row = proc_row(state, p, false, selected);
            (
                ProcRow {
                    depth: depth as i32,
                    ..row
                },
                RowRef::Proc(p.id()),
            )
        })
        .unzip()
}

fn grouped_rows(
    state: &mut State,
    snap: &Snapshot,
    matches: &dyn Fn(&ProcInfo) -> bool,
    filter_active: bool,
) -> Rows {
    let groups: Vec<Group> = build_groups(&snap.processes, matches);
    // A group is an App if any of its processes was launched as one. The
    // systemd cgroup app id is the authoritative signal (and is inherited by an
    // app's children); the `.desktop` name/exe match is the fallback for
    // desktops that don't place apps in per-app `app.slice` scopes.
    let (mut apps, mut services): (Vec<Group>, Vec<Group>) = groups.into_iter().partition(|g| {
        g.procs
            .iter()
            .any(|p| p.app_id.is_some() || state.icons.has_desktop_entry(&p.name, &p.exe))
    });
    for section in [&mut apps, &mut services] {
        sort_groups(section, state.sort, state.descending);
        for g in section.iter_mut() {
            sort_children(&mut g.procs, state.sort, state.descending);
        }
    }

    let mut visible: Vec<Row> = Vec::with_capacity(snap.processes.len() + 2);
    append_section(
        &mut visible,
        t("UYGULAMALAR", "APPS"),
        &apps,
        filter_active,
        &state.expanded,
    );
    append_section(
        &mut visible,
        t("ARKA PLAN SÜREÇLERİ", "BACKGROUND PROCESSES"),
        &services,
        filter_active,
        &state.expanded,
    );

    let selected = state.selected;
    let selected_group = state.selected_group.clone();

    let mut rows: Vec<ProcRow> = Vec::with_capacity(visible.len());
    let mut refs: Vec<RowRef> = Vec::with_capacity(visible.len());

    for row in &visible {
        match row {
            Row::SectionHeader(title) => {
                rows.push(section_row(title));
                refs.push(RowRef::Section);
            }
            Row::GroupHeader { g, expanded } => {
                let (name, exe) = g
                    .procs
                    .first()
                    .map(|p| (p.name.clone(), p.exe.clone()))
                    .unwrap_or_default();
                let icon = state.image_for(&name, &exe);
                rows.push(ProcRow {
                    kind: 1,
                    label: ss(g.name),
                    pid: 0,
                    pid_text: ss(""),
                    user: ss(""),
                    cpu: ss(&format_total(g.cpu, |v| format_pct(v as f32))),
                    mem: ss(&widgets::format_bytes(g.mem_bytes)),
                    disk: ss(&format_total(g.disk, widgets::format_bps)),
                    net: ss(&format_total(g.net, widgets::format_bps)),
                    status: ss(""),
                    status_color: theme::text(),
                    icon,
                    expanded: *expanded,
                    selected: selected_group.as_deref() == Some(g.name),
                    group_key: ss(g.name),
                    count: g.procs.len() as i32,
                    indent: false,
                    depth: 0,
                });
                refs.push(RowRef::Group(g.name.to_string()));
            }
            Row::Single(p) => {
                rows.push(proc_row(state, p, false, selected));
                refs.push(RowRef::Proc(p.id()));
            }
            Row::Child(p) => {
                rows.push(proc_row(state, p, true, selected));
                refs.push(RowRef::Proc(p.id()));
            }
        }
    }
    (rows, refs)
}

/// One line of the start page's list of programs.
pub struct Top {
    pub id: ProcId,
    pub name: String,
    pub cpu: String,
    pub memory: String,
    pub disk: String,
}

/// The programs that use most of one resource: 0 processor, 1 memory, 2 disk.
pub fn top(procs: &[ProcInfo], by: i32, count: usize) -> Vec<Top> {
    let key = match by {
        1 => SortKey::Mem,
        2 => SortKey::Disk,
        _ => SortKey::Cpu,
    };
    let mut groups = build_groups(procs, &|_| true);
    sort_groups(&mut groups, key, true);
    groups
        .iter()
        .take(count)
        .filter_map(|g| {
            let main = g.procs.iter().min_by_key(|p| p.pid)?;
            Some(Top {
                id: main.id(),
                name: match g.procs.len() {
                    1 => g.name.to_string(),
                    n => format!("{} ({n})", g.name),
                },
                cpu: format_total(g.cpu, |v| format_pct(v as f32)),
                memory: widgets::format_bytes(g.mem_bytes),
                disk: format_total(g.disk, widgets::format_bps),
            })
        })
        .collect()
}

fn section_row(title: &str) -> ProcRow {
    ProcRow {
        kind: 0,
        label: ss(title),
        pid: 0,
        pid_text: ss(""),
        user: ss(""),
        cpu: ss(""),
        mem: ss(""),
        disk: ss(""),
        net: ss(""),
        status: ss(""),
        status_color: theme::text(),
        icon: Image::default(),
        expanded: false,
        selected: false,
        group_key: ss(""),
        count: 0,
        indent: false,
        depth: 0,
    }
}

fn proc_row(state: &mut State, p: &ProcInfo, indent: bool, selected: Option<ProcId>) -> ProcRow {
    let icon = state.image_for(&p.name, &p.exe);
    ProcRow {
        kind: if indent { 3 } else { 2 },
        label: ss(&p.name),
        pid: p.pid as i32,
        pid_text: ss(&p.pid.to_string()),
        user: ss(&p.user),
        cpu: ss(&reading_text(&p.cpu_pct, format_pct)),
        mem: ss(&widgets::format_bytes(p.mem_bytes)),
        disk: ss(&format_total(disk_total(p), widgets::format_bps)),
        net: ss(&format_total(net_total(p), widgets::format_bps)),
        status: ss(lang::state(&p.status)),
        status_color: status_color(&p.status),
        icon,
        expanded: false,
        selected: selected == Some(p.id()),
        group_key: ss(""),
        count: 0,
        indent,
        depth: 0,
    }
}

fn key_from_int(k: i32) -> SortKey {
    match k {
        0 => SortKey::Name,
        1 => SortKey::Pid,
        2 => SortKey::User,
        3 => SortKey::Cpu,
        4 => SortKey::Mem,
        5 => SortKey::Disk,
        6 => SortKey::Status,
        7 => SortKey::Net,
        _ => SortKey::Cpu,
    }
}

fn int_from_key(k: SortKey) -> i32 {
    match k {
        SortKey::Name => 0,
        SortKey::Pid => 1,
        SortKey::User => 2,
        SortKey::Cpu => 3,
        SortKey::Mem => 4,
        SortKey::Disk => 5,
        SortKey::Status => 6,
        SortKey::Net => 7,
    }
}

fn format_pct(v: f32) -> String {
    if v < 0.05 {
        pct(0.0, 0)
    } else if v < 10.0 {
        pct(v.into(), 1)
    } else {
        pct(v.into(), 0)
    }
}

/// Shown wherever a value could not be measured; never a number.
const UNMEASURED: &str = "—";

fn reading_text(r: &Reading<f32>, f: impl Fn(f32) -> String) -> String {
    r.get().map_or_else(|| UNMEASURED.into(), f)
}

/// "≥" marks a total with unmeasured parts. A zero with unmeasured parts says
/// nothing, so it is shown as unmeasured.
fn format_total(t: Total, f: impl Fn(f64) -> String) -> String {
    match t.sum {
        Some(v) if !t.partial => f(v),
        Some(v) if v > 0.0 => format!("≥ {}", f(v)),
        _ => UNMEASURED.into(),
    }
}

/// Value, or the reason there is none, for the properties panel.
pub(crate) fn explain<T: Copy>(r: &Reading<T>, f: impl Fn(T) -> String) -> String {
    match r {
        Reading::Value { value, .. } => f(*value),
        Reading::Unmeasured(w) => format!("{UNMEASURED} ({})", w.text(lang::current())),
    }
}

fn status_color(s: &str) -> slint::Color {
    match s {
        "Run" | "Running" => theme::ok(),
        "Sleep" | "Sleeping" | "Idle" => theme::text_dim(),
        "Waiting" | "Stop" | "Stopped" => theme::warn(),
        "Zombie" | "Dead" => theme::err(),
        _ => theme::text(),
    }
}

#[cfg(test)]
#[path = "processes_tests.rs"]
mod tests;
