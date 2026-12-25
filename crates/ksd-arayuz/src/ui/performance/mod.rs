use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use ksd_olcum::health::{self, Health};
use ksd_olcum::reading::Why;

use slint::{Model, ModelRc, SharedString, VecModel};

use crate::lang::{num, pct, t};
use crate::monitor::Snapshot;
use crate::monitor::battery;
use crate::theme;
use crate::ui::groups::Groups;
use crate::ui::task::Task;
use crate::ui::widgets::{self, HISTORY_LEN, format_pct_value, format_time_ago};
use crate::ui::{attribution, graph, tab};
use crate::{AttribRow, CardData, CoreCell, GraphSeries, MainWindow, UserRow};

/// UDisks2 itself asks a drive only every ten minutes.
const HEALTH_EVERY: Duration = Duration::from_secs(120);

mod detail;
pub mod format;

pub use format::iface_label;
use format::{combined_disk, short_disk_name, temp_label};

#[derive(Default, PartialEq, Copy, Clone)]
pub enum Section {
    #[default]
    Cpu,
    Memory,
    Disk(usize),
    Network(usize),
    Gpu(usize),
    Battery,
}

pub struct State {
    pub section: Section,
    /// Snapped plot-x the pointer is hovering over the detail graph (0..59).
    pub hover: Option<f64>,
    /// Persistent model for the left-hand cards so clicks aren't dropped when a
    /// refresh tick lands between a card's press and release.
    cards: Rc<VecModel<CardData>>,
    groups: Groups,
    series: Rc<VecModel<GraphSeries>>,
    aux: Rc<VecModel<GraphSeries>>,
    cores: Rc<VecModel<CoreCell>>,
    users: Rc<VecModel<UserRow>>,
    /// What each disk said about itself, by device path, and when.
    health: HashMap<String, (Result<Health, Why>, Instant)>,
    asking: Option<(String, Task<Result<Health, Why>>)>,
}

impl Section {
    pub fn tab(self) -> i32 {
        match self {
            Section::Cpu => tab::CPU,
            Section::Memory => tab::MEMORY,
            Section::Disk(_) => tab::DISKS,
            Section::Network(_) => tab::NETWORK,
            Section::Gpu(_) => tab::GPU,
            Section::Battery => tab::BATTERY,
        }
    }

    /// The first device of a page; `None` for pages without one.
    fn first(page: i32) -> Option<Self> {
        Some(match page {
            tab::CPU => Section::Cpu,
            tab::MEMORY => Section::Memory,
            tab::DISKS => Section::Disk(0),
            tab::NETWORK => Section::Network(0),
            tab::GPU => Section::Gpu(0),
            tab::BATTERY => Section::Battery,
            _ => return None,
        })
    }
}

/// Whether the page shows live values of one kind of hardware.
/// Counters give the average since the last look; everything else is the value
/// of that moment.
fn note(section: Section, every_ms: u64) -> String {
    let secs = num(format!("{}", every_ms as f64 / 1000.0));
    let what = match section {
        Section::Memory | Section::Battery => t(
            "{} saniyede bir okunan anlık değer",
            "values of the moment, read every {} s",
        ),
        Section::Gpu(_) => t(
            "yük ve VRAM {} saniyede bir, sıcaklık ve güç 3 saniyede bir okunan anlık değer",
            "values of the moment; load and VRAM read every {} s, temperature and power every 3 s",
        ),
        Section::Cpu | Section::Disk(_) | Section::Network(_) => t(
            "her örnek {} saniyelik ortalamadır",
            "each sample is the average of {} s",
        ),
    };
    let what = what.replace("{}", &secs);
    format!("{} · {what}", t("Canlı ölçüm", "Live measurement"))
}

pub fn is_hardware(page: i32) -> bool {
    Section::first(page).is_some()
}

impl Default for State {
    fn default() -> Self {
        Self {
            section: Section::default(),
            hover: None,
            cards: Rc::new(VecModel::default()),
            groups: Groups::default(),
            series: Rc::default(),
            aux: Rc::default(),
            cores: Rc::default(),
            users: Rc::default(),
            health: HashMap::new(),
            asking: None,
        }
    }
}

impl State {
    pub fn select(&mut self, id: &str) {
        let index = |kind: &str| {
            id.strip_prefix(kind)
                .map(|n| n.parse::<usize>().unwrap_or(0))
        };
        self.section = match id {
            "mem" => Section::Memory,
            "battery" => Section::Battery,
            _ => index("gpu")
                .map(Section::Gpu)
                .or(index("disk").map(Section::Disk))
                .or(index("net").map(Section::Network))
                .unwrap_or(Section::Cpu),
        };
        // A different section invalidates the hovered sample.
        self.hover = None;
    }

    /// Asks the shown disk for its condition when that is due. Call while the
    /// page is on screen; tells whether an answer came in.
    pub fn poll(&mut self, snap: &Snapshot) -> bool {
        let Section::Disk(i) = self.section else {
            return false;
        };
        if self.asking.is_none()
            && let Some(d) = snap.system.disks.get(i)
            && self
                .health
                .get(&d.name)
                .is_none_or(|(_, at)| at.elapsed() >= HEALTH_EVERY)
        {
            let disk = short_disk_name(&d.name);
            self.asking = Some((d.name.clone(), Task::run(move || health::read(&disk))));
        }
        let Some((name, task)) = self.asking.take() else {
            return false;
        };
        let mut slot = Some(task);
        let answer = Task::take(&mut slot);
        match (answer, slot) {
            (Some(h), _) => {
                self.health.insert(name, (h, Instant::now()));
                true
            }
            (None, Some(task)) => {
                self.asking = Some((name, task));
                false
            }
            (None, None) => false,
        }
    }

    /// Shows a device of the page that was opened, unless one already is.
    pub fn enter(&mut self, page: i32) {
        if self.section.tab() != page
            && let Some(first) = Section::first(page)
        {
            self.section = first;
            self.hover = None;
        }
    }
}

/// Name of a drive as its card shows it.
pub fn disk_label(name: &str) -> String {
    format!("Disk {}", short_disk_name(name))
}

fn ss(s: &str) -> SharedString {
    s.into()
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn apply(window: &MainWindow, state: &mut State, snap: &Snapshot, attribution_enabled: bool) {
    // Update the persistent cards model in place (don't replace it) so a click
    // landing across a refresh tick isn't dropped.
    let mut cards = build_cards(state, snap);
    // A flat graph looks the same after each sample. Keeping its old model
    // makes the card compare equal, so it is not repainted.
    for (new, old) in cards.iter_mut().zip(state.cards.iter()) {
        if new.values.iter().eq(old.values.iter()) {
            new.values = old.values;
        }
    }
    crate::ui::model::sync(&state.cards, cards);
    window.set_perf_cards(ModelRc::from(state.cards.clone()));
    apply_detail(window, state, snap, attribution_enabled);
}

fn build_cards(state: &State, snap: &Snapshot) -> Vec<CardData> {
    match state.section {
        Section::Gpu(_) => gpu_cards(state, snap),
        Section::Disk(_) => disk_cards(state, snap),
        Section::Network(_) => net_cards(state, snap),
        // There is only one of each.
        Section::Cpu | Section::Memory | Section::Battery => Vec::new(),
    }
}

fn gpu_cards(state: &State, snap: &Snapshot) -> Vec<CardData> {
    let mut out = Vec::new();
    let empty_f32: VecDeque<f32> = VecDeque::new();
    for (i, gpu) in snap.gpus.iter().enumerate() {
        let hist = snap.history.gpu_util.get(i).unwrap_or(&empty_f32);
        out.push(card_pct(
            &format!("gpu{i}"),
            &format!("GPU {} ({})", i, gpu.vendor),
            &gpu.name,
            gpu.util_pct.get(),
            gpu.temp_c.get(),
            hist,
            theme::graph_gpu(),
            state.section == Section::Gpu(i),
        ));
    }
    out
}

fn disk_cards(state: &State, snap: &Snapshot) -> Vec<CardData> {
    let mut out = Vec::new();
    let empty_f64: VecDeque<f64> = VecDeque::new();
    for (i, d) in snap.system.disks.iter().enumerate() {
        let r = snap
            .history
            .disk_read_bps
            .get(&d.name)
            .unwrap_or(&empty_f64);
        let w = snap
            .history
            .disk_write_bps
            .get(&d.name)
            .unwrap_or(&empty_f64);
        out.push(card_bps(
            &format!("disk{i}"),
            &format!("Disk {}", short_disk_name(&d.name)),
            d.read_bps.get().zip(d.write_bps.get()).map(|(r, w)| r + w),
            d.temp_c.get(),
            &combined_disk(r, w),
            theme::graph_disk(),
            state.section == Section::Disk(i),
        ));
    }
    out
}

fn net_cards(state: &State, snap: &Snapshot) -> Vec<CardData> {
    let mut out = Vec::new();
    let empty_f64: VecDeque<f64> = VecDeque::new();
    for (i, n) in snap.system.nets.iter().enumerate() {
        let rx = snap.history.net_rx_bps.get(&n.name).unwrap_or(&empty_f64);
        let tx = snap.history.net_tx_bps.get(&n.name).unwrap_or(&empty_f64);
        out.push(card_bps(
            &format!("net{i}"),
            &iface_label(&snap.system.nets, i),
            Some(n.rx_bps + n.tx_bps),
            None,
            &combined_disk(rx, tx),
            theme::graph_net(),
            state.section == Section::Network(i),
        ));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn card_pct(
    id: &str,
    title: &str,
    subtitle: &str,
    value: Option<f32>,
    temp_c: Option<f32>,
    history: &VecDeque<f32>,
    color: slint::Color,
    selected: bool,
) -> CardData {
    let value_str = value.map_or_else(|| "—".to_string(), |v| pct(v.into(), 0));
    CardData {
        id: ss(id),
        title: ss(title),
        subtitle: ss(subtitle),
        value: ss(&value_str),
        temp: ss(&temp_label(temp_c)),
        color,
        values: graph::norm_f32(history, 100.0),
        selected,
    }
}

#[allow(clippy::too_many_arguments)]
fn card_bps(
    id: &str,
    title: &str,
    value: Option<f64>,
    temp_c: Option<f32>,
    history: &VecDeque<f64>,
    color: slint::Color,
    selected: bool,
) -> CardData {
    let max = widgets::max_in(history.iter().copied()).max(1.0);
    CardData {
        id: ss(id),
        title: ss(title),
        subtitle: ss(""),
        value: ss(&value.map_or_else(|| "—".into(), widgets::format_bps)),
        temp: ss(&temp_label(temp_c)),
        color,
        values: graph::norm_f64(history, max),
        selected,
    }
}

fn series_f32(history: &VecDeque<f32>, max: f32, color: slint::Color) -> GraphSeries {
    GraphSeries {
        color,
        values: graph::norm_f32(history, max),
    }
}

fn series_f64(history: &VecDeque<f64>, max: f64, color: slint::Color) -> GraphSeries {
    GraphSeries {
        color,
        values: graph::norm_f64(history, max),
    }
}

fn apply_detail(
    window: &MainWindow,
    state: &mut State,
    snap: &Snapshot,
    attribution_enabled: bool,
) {
    let health = match state.section {
        Section::Disk(i) => snap
            .system
            .disks
            .get(i)
            .and_then(|d| state.health.get(&d.name)),
        _ => None,
    };
    let d = detail::of(state.section, snap, health.map(|(h, _)| h));
    window.set_perf_heading(ss(match state.section {
        Section::Cpu => t("İşlemci", "Processor"),
        Section::Memory => t("Bellek", "Memory"),
        Section::Disk(_) => t("Diskler ve Depolama", "Disks and Storage"),
        Section::Network(_) => t("Ağ ve İnternet", "Network and Internet"),
        Section::Gpu(_) => t("GPU ve VRAM", "GPU and VRAM"),
        Section::Battery => t("Pil", "Battery"),
    }));
    window.set_perf_note(ss(&note(state.section, snap.sample_interval_ms)));
    window.set_perf_detail_title(ss(&d.title));
    window.set_perf_detail_subtitle(ss(&d.subtitle));
    window.set_perf_graph_title(ss(&d.graph_title));
    crate::ui::model::sync(&state.series, d.series);
    window.set_perf_detail_series(ModelRc::from(state.series.clone()));
    crate::ui::model::sync(&state.aux, d.aux);
    window.set_perf_aux_series(ModelRc::from(state.aux.clone()));
    window.set_perf_aux_title(ss(&d.aux_title));
    let (left, right) = state.groups.show(d.groups);
    window.set_perf_groups_left(left);
    window.set_perf_groups_right(right);
    crate::ui::model::sync(&state.cores, d.cores);
    window.set_perf_detail_cores(ModelRc::from(state.cores.clone()));
    window.set_perf_warning(ss(&d.warning));
    let users = d.users.unwrap_or_default();
    crate::ui::model::sync(&state.users, users.rows);
    window.set_perf_users(ModelRc::from(state.users.clone()));
    window.set_perf_users_title(ss(&users.title));
    window.set_perf_users_first(ss(&users.first));
    window.set_perf_users_second(ss(&users.second));
    window.set_perf_users_note(ss(&users.note));

    // Crosshair, readout and attribution depend only on the hovered sample, not
    // on the series/cores models built above. Refresh them in their own pass so
    // a pointer move can update just the overlay — replacing the detail models
    // here would recreate every delegate (and relayout) on each mouse move.
    apply_hover(window, state, snap, attribution_enabled);
}

/// Per-section series refs feeding the hover readout, plus the attribution kind
/// that section maps to. Read-only and allocation-light (no model building), so
/// it is cheap to recompute on every pointer move.
fn section_refs<'a>(
    section: Section,
    snap: &'a Snapshot,
    empty_f32: &'a VecDeque<f32>,
    empty_f64: &'a VecDeque<f64>,
) -> (Vec<(String, SeriesRef<'a>)>, Option<attribution::Kind>) {
    let mut data: Vec<(String, SeriesRef<'a>)> = Vec::new();
    let kind = match section {
        Section::Cpu => {
            data.push((String::new(), SeriesRef::Pct(&snap.history.cpu_total)));
            Some(attribution::Kind::Cpu)
        }
        Section::Memory => {
            data.push((String::new(), SeriesRef::Pct(&snap.history.ram_used_pct)));
            Some(attribution::Kind::Ram)
        }
        Section::Disk(i) => snap.system.disks.get(i).map(|d| {
            let r = snap.history.disk_read_bps.get(&d.name).unwrap_or(empty_f64);
            let w = snap
                .history
                .disk_write_bps
                .get(&d.name)
                .unwrap_or(empty_f64);
            data.push((t("okuma", "read").into(), SeriesRef::Bps(r)));
            data.push((t("yazma", "write").into(), SeriesRef::Bps(w)));
            attribution::Kind::Disk
        }),
        Section::Network(i) => {
            if let Some(n) = snap.system.nets.get(i) {
                let rx = snap.history.net_rx_bps.get(&n.name).unwrap_or(empty_f64);
                let tx = snap.history.net_tx_bps.get(&n.name).unwrap_or(empty_f64);
                data.push((t("alınan", "receive").into(), SeriesRef::Bps(rx)));
                data.push((t("gönderilen", "send").into(), SeriesRef::Bps(tx)));
            }
            Some(attribution::Kind::Net)
        }
        Section::Gpu(i) => snap.gpus.get(i).map(|g| {
            let util = snap.history.gpu_util.get(i).unwrap_or(empty_f32);
            data.push((t("yük", "util").into(), SeriesRef::Pct(util)));
            if g.mem_pct().get().is_some() {
                let mem = snap.history.gpu_mem_pct.get(i).unwrap_or(empty_f32);
                let name = if g.mem_shared {
                    t("bellek", "mem")
                } else {
                    "vram"
                };
                data.push((name.into(), SeriesRef::Pct(mem)));
            }
            attribution::Kind::Gpu
        }),
        Section::Battery => {
            // Mirror the plotted series: charge level leads when full,
            // power draw otherwise.
            if snap
                .battery
                .as_ref()
                .is_some_and(|b| b.status == battery::Status::Full)
            {
                data.push((String::new(), SeriesRef::Pct(&snap.history.battery_pct)));
                data.push((
                    t("güç", "power").into(),
                    SeriesRef::Watts(&snap.history.battery_power_w),
                ));
            } else {
                data.push((
                    String::new(),
                    SeriesRef::Watts(&snap.history.battery_power_w),
                ));
                data.push((
                    t("şarj", "charge").into(),
                    SeriesRef::Pct(&snap.history.battery_pct),
                ));
            }
            Some(attribution::Kind::Battery)
        }
    };
    (data, kind)
}

/// Updates only the hover crosshair, readout label and attribution rows for the
/// current section. Cheap enough to run on every pointer move — it never
/// rebuilds the detail series, per-core graphs or stat models.
pub fn apply_hover(window: &MainWindow, state: &State, snap: &Snapshot, attribution_enabled: bool) {
    let empty_f32: VecDeque<f32> = VecDeque::new();
    let empty_f64: VecDeque<f64> = VecDeque::new();
    let (series_data, attrib_kind) = section_refs(state.section, snap, &empty_f32, &empty_f64);

    let hover = state.hover;
    window.set_perf_hover_active(hover.is_some());
    if let Some(x) = hover {
        window.set_perf_hover_x((x / (HISTORY_LEN - 1) as f64) as f32);
        let samples_ago = (HISTORY_LEN - 1) as i64 - x.round() as i64;
        let mut label = format_time_ago(samples_ago, snap.sample_interval_ms);
        for (name, sref) in &series_data {
            let value = sref.value_at(x);
            let line = match (name.is_empty(), value) {
                (true, Some(v)) => v,
                (false, Some(v)) => format!("{name}  {v}"),
                (true, None) => "—".into(),
                (false, None) => format!("{name}  —"),
            };
            label.push('\n');
            label.push_str(&line);
        }
        window.set_perf_hover_label(ss(&label));
    } else {
        window.set_perf_hover_x(0.0);
        window.set_perf_hover_label(ss(""));
    }

    let history = &snap.history.attribution;
    let active = attribution_enabled && attrib_kind.is_some() && !history.is_empty();
    window.set_perf_attrib_active(active);
    if active {
        let kind = attrib_kind.unwrap();
        let shares = attribution::shares_at(history, kind, hover);
        match shares {
            Some(list) if !list.is_empty() => {
                window.set_perf_attrib_empty(false);
                let rows: Vec<AttribRow> = list
                    .iter()
                    .map(|s| AttribRow {
                        name: ss(&s.name),
                        pid: s.pid as i32,
                        value: ss(&attribution::format_value(kind, s)),
                    })
                    .collect();
                window.set_perf_attrib_rows(model(rows));
            }
            Some(_) => {
                window.set_perf_attrib_empty(true);
                window.set_perf_attrib_rows(model(Vec::new()));
            }
            None => {
                window.set_perf_attrib_empty(false);
                window.set_perf_attrib_rows(model(Vec::new()));
            }
        }
    } else {
        window.set_perf_attrib_empty(false);
        window.set_perf_attrib_rows(model(Vec::new()));
    }
}

/// Borrowed series used only to compute the hover readout value at a plot-x.
/// The variant picks the unit the value is formatted with.
enum SeriesRef<'a> {
    Pct(&'a VecDeque<f32>),
    Watts(&'a VecDeque<f32>),
    Bps(&'a VecDeque<f64>),
}

impl SeriesRef<'_> {
    fn value_at(&self, snapped_x: f64) -> Option<String> {
        match self {
            SeriesRef::Pct(d) => widgets::sample_for_plot_x(snapped_x, d.len())
                .and_then(|i| d.get(i))
                .filter(|v| !v.is_nan())
                .map(|v| format_pct_value(*v as f64)),
            // Signed watts (see History::battery_power_w): negative = charging.
            SeriesRef::Watts(d) => widgets::sample_for_plot_x(snapped_x, d.len())
                .and_then(|i| d.get(i))
                .filter(|v| !v.is_nan())
                .map(|v| {
                    if *v < 0.0 {
                        format!("{} W {}", num(format!("{:.1}", -v)), t("şarj", "charging"))
                    } else {
                        format!("{} W", num(format!("{v:.1}")))
                    }
                }),
            SeriesRef::Bps(d) => widgets::sample_for_plot_x(snapped_x, d.len())
                .and_then(|i| d.get(i))
                .filter(|v| !v.is_nan())
                .map(|v| widgets::format_bps(*v)),
        }
    }
}

#[cfg(test)]
#[path = "performance_tests.rs"]
mod tests;
