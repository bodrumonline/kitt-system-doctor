use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use slint::{ComponentHandle, ModelRc, SharedString, TimerMode, VecModel};

use crate::files;
use crate::lang::{self, pct, t};
use crate::monitor::Sampler;
use crate::monitor::Snapshot;
use crate::monitor::processes::{ProcId, ProcInfo};
use crate::monitor::startup::StartupSource;
use crate::settings::{Line, Settings};
use crate::theme;
use crate::ui::context_menu::{self, Act, ContextMenu, Target};
use crate::ui::processes::RowRef;
use crate::ui::processes::properties::{
    ProcessPropertiesView, build_properties_view as proc_props,
};
use crate::ui::startup::properties::{
    StartupPropertiesView, build_properties_view as startup_props,
};
use crate::ui::widgets::{self, OpenTarget, format_bytes, format_duration};
use crate::ui::{
    confirm, crash, diagnosis, errors, fit, graph, home, jobs, network, performance, processes,
    repair, report, sensors, services, settings as settings_ui, setup, startup, support, tab, unit,
    usb,
};
use crate::{Lang as LangGlobal, MainWindow, MenuEntry, PathField, Plot, StatLine, Theme};
use ksd_cozum::engine::Choice;
use ksd_eylem::process::Signal;
use ksd_eylem::service::{Action, Request};
use ksd_olcum::automation;
use ksd_olcum::lineage;
use ksd_olcum::services::ServiceScope;
use ksd_olcum::sleep::Sleep;
use ksd_rapor::gather::Window;
use ksd_teshis::finding::Place;

/// The start page lists programs, but nobody watches single values there.
const OVERVIEW_LIST: Duration = Duration::from_secs(15);
/// Programs beside the live graph of a device.
const DEVICE_LIST: Duration = Duration::from_secs(5);
/// How often freed memory goes back to the system. Doing it with every sample
/// makes the next one fetch the same pages again.
const TRIM: Duration = Duration::from_secs(20);

/// Which entity the Properties modal is showing. Each holds the cached heavy
/// lookup so the modal doesn't re-walk `/proc` or re-spawn `systemctl` per tick.
/// Services have a panel of their own, see `ui::unit`.
enum PropEntity {
    Process(Box<ProcessPropertiesView>),
    Startup(Box<StartupPropertiesView>),
    /// A line of a crontab; systemd jobs open as units.
    Cron(Box<automation::Job>),
}

struct UiState {
    sampler: Sampler,
    settings: Settings,
    snapshot: Arc<Snapshot>,
    diag: diagnosis::State,
    home: home::State,
    confirm: confirm::State,
    unit: unit::State,
    jobs: jobs::State,
    perf: performance::State,
    net: network::State,
    proc: processes::State,
    services: services::State,
    startup: startup::State,
    sensors: sensors::State,
    usb: usb::State,
    errors: errors::State,
    crash: crash::State,
    report: report::State,
    repair: repair::State,
    support: support::State,
    dropped: Rc<RefCell<files::Dropped>>,
    prop: Option<PropEntity>,
    ctx: ContextMenu,
    /// The windowing system's native scale factor, captured once the event loop
    /// has set it. User-chosen interface scaling is applied on top of this.
    base_scale: Option<f32>,
    /// The window was compared with its screen; from then on the user sizes it.
    fitted: bool,
    trimmed: Instant,
    sleep: Sleep,
}

pub fn run(settings: Settings) -> anyhow::Result<()> {
    let window = MainWindow::new()?;
    // The desktop finds the name and the icon of the window through this id;
    // it is the file name of the launcher.
    slint::set_xdg_app_id("kitt-system-doctor")?;

    // Apply the persisted theme before the first render: the Slint
    // `Theme` global drives the `.slint` palette, the atomic drives the colors
    // the glue bakes into row/series data.
    let dark = theme::resolve_theme(settings.theme());
    theme::set_dark(dark);
    window.global::<Theme>().set_dark(dark);

    window
        .global::<Plot>()
        .on_draw(|v, c, w, h, thick, fill| graph::draw(&v, c, w, h, thick, fill));
    apply_language(&window, &settings);

    let sampler = Sampler::start(
        settings.refresh_handle(),
        settings.attribution_handle(),
        settings.gpu_handle(),
    );

    let state = Rc::new(RefCell::new(UiState {
        sampler,
        settings: settings.clone(),
        snapshot: Arc::new(Snapshot::default()),
        trimmed: Instant::now(),
        sleep: Sleep::default(),
        diag: diagnosis::State::default(),
        home: home::State::default(),
        confirm: confirm::State::default(),
        unit: unit::State::default(),
        jobs: jobs::State::default(),
        perf: performance::State::default(),
        net: network::State::default(),
        proc: processes::State::new(),
        services: services::State::default(),
        startup: startup::State::default(),
        sensors: sensors::State::default(),
        usb: usb::State::default(),
        errors: errors::State::default(),
        crash: crash::State::default(),
        report: report::State::default(),
        repair: repair::State::default(),
        support: support::State::default(),
        dropped: Rc::default(),
        prop: None,
        ctx: ContextMenu::default(),
        base_scale: None,
        fitted: false,
    }));

    // Optional: open straight onto a given tab (handy for measuring RAM of a
    // specific view). Defaults to the overview.
    if let Ok(t) = std::env::var("KSD_TAB")
        && let Ok(t) = t.parse::<i32>()
    {
        window.set_tab(t);
    }
    if let Ok(section) = std::env::var("KSD_NET")
        && let Ok(section) = section.parse()
    {
        state.borrow_mut().net.choose(section);
    }

    let line = settings.line();
    window.set_diag_down(network::field(line.down));
    window.set_diag_up(network::field(line.up));

    window.set_report_folder(ss(&ksd_rapor::save::folder().to_string_lossy()));

    install_callbacks(&window, &state);
    files::listen(&window, &state.borrow().dropped);

    {
        let mut st = state.borrow_mut();
        render(&window, &mut st);
        tick(&window, &mut st);
    }

    // The UI polls the published snapshot; the sampler runs on its own thread at
    // the configured cadence. 250 ms keeps plots animating without spinning.
    let timer = slint::Timer::default();
    {
        let w = window.as_weak();
        let st = state.clone();
        timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
            if let Some(window) = w.upgrade() {
                let mut s = st.borrow_mut();
                // Apply the saved interface scale once the backend has reported
                // the display's native factor (not yet known before run()).
                if s.base_scale.is_none() {
                    apply_ui_scale(&window, &mut s);
                }
                if !s.fitted {
                    s.fitted = fit::to_screen(&window);
                }
                tick(&window, &mut s);
            }
        });
    }

    #[cfg(debug_assertions)]
    let _pictures = pictures(&window, &state);

    let ran = window.run();
    state.borrow().dropped.borrow_mut().close();
    ran?;

    // Persist resolved icons on clean shutdown (see ui::icons::Resolver).
    state.borrow_mut().proc.save_icon_cache();
    Ok(())
}

/// Debug builds only: `KSD_PICTURE=file.png` saves what the window shows after
/// `KSD_PICTURE_AFTER` seconds and quits; `KSD_START=1` starts a diagnosis,
/// `KSD_UNIT=NAME` opens a user unit, `KSD_ASK=stop` asks to stop it, `KSD_APPROVE=1` approves
/// that for a unit named `ksd-test-…`, and
/// `KSD_TREE=1` shows the process tree. `KSD_SIZE=900x700` sets the size of
/// the window. `KSD_NET_ACT=measure|pick|speed` uses the section of the
/// network page that `KSD_NET` opened; a speed test is approved only for
/// a server on this machine. `KSD_REPORT=0` begins a report of that kind after
/// four seconds, `KSD_COMPARE=a.json,b.json` compares two. `KSD_CRASH=3` opens
/// that part of the page of crash analysis.
#[cfg(debug_assertions)]
fn pictures(window: &MainWindow, st: &RefCell<UiState>) -> Option<slint::Timer> {
    let path = std::env::var_os("KSD_PICTURE")?;
    let after = std::env::var("KSD_PICTURE_AFTER")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4.0);
    if std::env::var_os("KSD_START").is_some() {
        window.invoke_diag_start();
    }
    if let Ok(name) = std::env::var("KSD_UNIT") {
        st.borrow_mut().unit.show(&name, ServiceScope::User);
        if let Ok(act) = std::env::var("KSD_ASK") {
            window.invoke_unit_act(act.into());
        }
        // Only ever approves what a test started.
        if std::env::var_os("KSD_APPROVE").is_some() && name.starts_with("ksd-test-") {
            let w = window.as_weak();
            slint::Timer::single_shot(Duration::from_secs(2), move || {
                if let Some(w) = w.upgrade() {
                    w.invoke_ask_confirm();
                }
            });
        }
    }
    if std::env::var_os("KSD_TREE").is_some() {
        window.invoke_proc_tree_toggled();
    }
    let size = std::env::var("KSD_SIZE").unwrap_or_default();
    if let Some((Ok(x), Ok(y))) = size.split_once('x').map(|(x, y)| (x.parse(), y.parse())) {
        window.window().set_size(slint::LogicalSize::new(x, y));
    }
    if std::env::var_os("KSD_NET_ACT").is_some() {
        try_network(window, st.borrow().settings.speed_server());
    }
    if let Ok(part) = std::env::var("KSD_CRASH").unwrap_or_default().parse() {
        st.borrow_mut().crash.choose_section(part);
    }
    if let Ok(kind) = std::env::var("KSD_REPORT").unwrap_or_default().parse() {
        let w = window.as_weak();
        slint::Timer::single_shot(Duration::from_secs(4), move || {
            if let Some(w) = w.upgrade() {
                w.invoke_report_pick_kind(kind);
                w.invoke_report_begin();
            }
        });
    }
    let files = std::env::var("KSD_COMPARE").unwrap_or_default();
    if let Some((a, b)) = files.split_once(',') {
        window.invoke_report_show_compare(true);
        window.set_report_before(a.into());
        window.set_report_after(b.into());
        window.invoke_report_begin();
    }
    let w = window.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        TimerMode::SingleShot,
        Duration::from_secs_f64(after),
        move || {
            if let Some(b) = w.upgrade().and_then(|w| w.window().take_snapshot().ok()) {
                // The renderer leaves the alpha channel empty.
                let rgb: Vec<u8> = b
                    .as_bytes()
                    .chunks(4)
                    .flat_map(|p| [p[0], p[1], p[2]])
                    .collect();
                let saved = image::save_buffer(
                    &path,
                    &rgb,
                    b.width(),
                    b.height(),
                    image::ExtendedColorType::Rgb8,
                );
                if let Err(e) = saved {
                    eprintln!("{e}");
                }
            }
            let _ = slint::quit_event_loop();
        },
    );
    Some(timer)
}

#[cfg(debug_assertions)]
fn try_network(window: &MainWindow, server: Option<String>) {
    let act = std::env::var("KSD_NET_ACT").unwrap_or_default();
    let local = server.is_some_and(|s| s.starts_with("http://127.0.0.1:"));
    let w = window.as_weak();
    // Late enough for two samples of the connections.
    slint::Timer::single_shot(Duration::from_secs(4), move || {
        let Some(w) = w.upgrade() else { return };
        match act.as_str() {
            "measure" => w.invoke_net_measure(),
            "pick" => {
                w.invoke_net_open_connection(0);
                w.invoke_net_walk();
            }
            "ask" => w.invoke_net_test_speed(),
            "speed" if local => {
                w.invoke_net_test_speed();
                w.invoke_ask_confirm();
            }
            _ => {}
        }
    });
}

/// Scale the whole UI by the user's chosen percentage on top of the display's
/// native factor. Slint has no content-zoom, so we drive the window's scale
/// factor directly — pairing it with a Resized event (as the windowing system
/// does) so the layout and software-renderer buffer track the new scale.
fn apply_ui_scale(window: &MainWindow, st: &mut UiState) {
    let win = window.window();
    let base = *st.base_scale.get_or_insert_with(|| win.scale_factor());
    let target = base * st.settings.ui_scale_pct() as f32 / 100.0;
    let phys = win.size();
    win.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
        scale_factor: target,
    });
    win.dispatch_event(slint::platform::WindowEvent::Resized {
        size: slint::LogicalSize::new(phys.width as f32 / target, phys.height as f32 / target),
    });
}

fn apply_language(window: &MainWindow, settings: &Settings) {
    let l = lang::resolve(settings.language_index());
    lang::set(l);
    window.global::<LangGlobal>().set_tr(l == lang::Lang::Tr);
}

fn tick(window: &MainWindow, st: &mut UiState) {
    let page_now = window.get_tab();
    if st.sleep.noticed() {
        st.diag.woke();
        diagnosis::apply(window, &mut st.diag);
    }
    if st.diag.poll() | st.diag.grow_old() {
        diagnosis::apply(window, &mut st.diag);
    }
    let (changed, done) = st.confirm.poll();
    if changed {
        if st.repair.running()
            && !st.confirm.repairs()
            && !matches!(done, Some(confirm::Done::Repaired(_)))
        {
            st.repair.ended(None);
        }
        if let Some(done) = done {
            after_action(window, st, done);
            render(window, st);
        }
        confirm::apply(window, &st.confirm);
    }
    let (over, file) = st.dropped.borrow_mut().poll(window);
    // Behind an open question nothing changes, or the answer would be given to
    // something else.
    let free = !st.confirm.asking();
    let (over, file) = (over && free, file.filter(|_| free));
    if window.get_repair_dragged() != over {
        window.set_repair_dragged(over);
    }
    match file {
        Some(files::Let::File(path)) => {
            let gpu = st.settings.gpu_enabled();
            window.set_repair_path(ss(&path.to_string_lossy()));
            window.set_tab(tab::REPAIR);
            st.repair.open(&path.to_string_lossy(), gpu);
            page(window, st);
        }
        Some(files::Let::Unnamed) => {
            let text = t(
                "Bırakılan dosyanın adı alınamadı; yeniden bırakın ya da yolunu yazın.",
                "The name of the dropped file did not arrive; drop it again or type its path.",
            );
            st.confirm.note(false, text.into());
            confirm::apply(window, &st.confirm);
        }
        None => {}
    }
    if st.unit.poll() {
        unit::apply(window, &st.unit);
    }
    let came = match page_now {
        tab::SERVICES => st.services.poll(),
        tab::JOBS => st.jobs.poll(),
        tab::USB => st.usb.poll(),
        tab::ERRORS => st.errors.poll(),
        tab::CRASH => st.crash.poll(),
        tab::SENSORS => st.sensors.poll(),
        tab::REPORT => st.report.poll(),
        tab::REPAIR => st.repair.poll(),
        tab::SUPPORT => st.support.poll(),
        tab::DISKS => st.perf.poll(&st.snapshot),
        tab::NETWORK => st.net.poll(),
        _ => false,
    };
    if came {
        page(window, st);
    }
    watch(st, page_now);
    let looks = matches!(page_now, tab::OVERVIEW | tab::DIAGNOSIS);
    if !looks {
        st.diag.stop_look();
    }
    if !looks || window.get_paused() {
        st.diag.paused();
    }
    // Paused: keep the displayed snapshot frozen and skip the periodic
    // re-render; interactions still render on demand via their callbacks.
    if window.get_paused() {
        return;
    }
    let latest = st.sampler.snapshot();
    // Rendering unchanged data would still dirty the layout and repaint.
    if Arc::ptr_eq(&latest, &st.snapshot) {
        return;
    }
    st.snapshot = latest;
    st.proc.flush_icon_cache_if_due();
    if looks {
        st.home.observe();
        if st.snapshot.ready {
            st.diag.look_if_due(st.home.alarms(&st.snapshot));
        }
    }
    if page_now == tab::NETWORK {
        st.net.observe(&st.snapshot);
    }
    window.set_has_battery(st.snapshot.battery.is_some());
    match page_now {
        tab::PROCESSES => page(window, st),
        p if performance::is_hardware(p) => page(window, st),
        tab::OVERVIEW => {
            home::apply(window, &mut st.home, &st.snapshot);
            diagnosis::apply_state(window, &st.diag);
        }
        tab::DIAGNOSIS => diagnosis::apply_state(window, &st.diag),
        // The other tabs show no samples and render from their callbacks.
        _ => apply_prop(window, st),
    }

    if st.trimmed.elapsed() < TRIM {
        return;
    }
    st.trimmed = Instant::now();
    // Hand freed heap back to the OS. Rebuilding the row models and
    // decoding icons allocates short-lived buffers; without this the glibc arena
    // keeps the high-water mark resident and RSS reads far above live data.
    #[cfg(target_os = "linux")]
    // SAFETY: malloc_trim takes no arguments referencing our memory and is
    // always safe to call; it only releases unused arena pages.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Has the sampler measure what the page shows, and nothing beyond it.
fn watch(st: &UiState, page: i32) {
    let s = &st.sampler;
    s.set_processes_active(page == tab::PROCESSES);
    let list = match page {
        // A report made at once takes what is known then.
        tab::OVERVIEW | tab::REPORT => Some(OVERVIEW_LIST),
        tab::CPU | tab::MEMORY | tab::GPU | tab::DISKS => Some(DEVICE_LIST),
        _ => None,
    };
    s.set_list_every(list, matches!(page, tab::OVERVIEW | tab::REPORT));
    s.set_sensors_active(matches!(page, tab::GPU | tab::SENSORS));
    s.set_gpu_users_active(page == tab::GPU);
    s.set_cpu_active(page == tab::CPU);
    s.set_network_active(page == tab::NETWORK);
}

fn render(window: &MainWindow, st: &mut UiState) {
    page(window, st);
    unit::apply(window, &st.unit);
    confirm::apply(window, &st.confirm);
}

/// The open page alone: the panels over it do not change with a sample.
fn page(window: &MainWindow, st: &mut UiState) {
    match window.get_tab() {
        tab::PROCESSES => processes::apply(window, &mut st.proc, &st.snapshot),
        p if performance::is_hardware(p) => {
            if p == tab::NETWORK && st.perf.section.tab() != p {
                st.net.linked = false;
            }
            st.perf.enter(p);
            if p == tab::NETWORK && !st.net.linked && !st.snapshot.system.nets.is_empty() {
                st.perf.select(&busiest_link(&st.snapshot));
                st.net.linked = true;
            }
            let attribution = st.settings.attribution_enabled();
            // Only the first section of the network page has a graph.
            if p != tab::NETWORK || st.net.section == 0 {
                performance::apply(window, &mut st.perf, &st.snapshot, attribution);
            }
            if p == tab::NETWORK {
                window.set_net_testing(st.confirm.tests_speed());
                network::apply(window, &mut st.net, &st.snapshot, &st.settings);
            }
        }
        tab::STARTUP => startup::apply(window, &st.startup),
        tab::SERVICES => services::apply(window, &st.services),
        tab::SETTINGS => settings_ui::apply(window, &st.settings),
        tab::OVERVIEW => {
            home::apply(window, &mut st.home, &st.snapshot);
            diagnosis::apply(window, &mut st.diag);
        }
        tab::DIAGNOSIS => diagnosis::apply(window, &mut st.diag),
        tab::JOBS => jobs::apply(window, &st.jobs),
        tab::SENSORS => sensors::apply(window, &mut st.sensors, &st.snapshot),
        tab::USB => usb::apply(window, &mut st.usb),
        tab::ERRORS => errors::apply(window, &mut st.errors),
        tab::CRASH => crash::apply(window, &mut st.crash),
        tab::REPORT => report::apply(window, &mut st.report),
        tab::REPAIR => repair::apply(window, &mut st.repair),
        tab::SUPPORT => support::apply(window, &st.support),
        _ => {}
    }
    apply_prop(window, st);
}

fn refresh_lists(st: &mut UiState) {
    st.unit.reload();
    st.services.refresh();
    st.jobs.refresh();
    st.startup.reload();
    st.crash.black_box.reload();
}

/// Shows what an approved action changed.
fn after_action(window: &MainWindow, st: &mut UiState, done: confirm::Done) {
    match done {
        confirm::Done::Changed | confirm::Done::StillRunning(_) => {
            refresh_lists(st);
        }
        confirm::Done::Counted(bytes) => {
            st.home.set_counted(&bytes, &st.snapshot.processes);
            st.net.set_counted(&bytes, confirm::COUNT_SECS.into());
        }
        confirm::Done::Repaired(run) => {
            st.repair.ended(Some(*run));
            refresh_lists(st);
        }
        confirm::Done::PutBack(entry, _) => {
            st.repair.took(*entry);
            refresh_lists(st);
        }
        confirm::Done::Speed(outcome) => {
            st.net.set_speed(*outcome);
            let line = st.settings.line();
            // What the user typed stays until they ask for the change.
            if line == Line::default() || line.measured_at.is_some() {
                adopt_speed(window, st);
            }
        }
    }
}

/// Stores the measured speed as that of the line.
fn adopt_speed(window: &MainWindow, st: &UiState) {
    if let Some(line) = st.net.measured(st.settings.line()) {
        window.set_diag_down(network::field(line.down));
        window.set_diag_up(network::field(line.up));
        st.settings.set_line(line);
    }
}

/// Opens the page a finding is about.
fn go_to(window: &MainWindow, st: &mut UiState, place: Place) {
    let index = |i: Option<usize>, kind: &str| i.map(|i| format!("{kind}{i}"));
    let s = &st.snapshot;
    let section = match place {
        Place::Process(pid) => {
            match s.processes.iter().find(|p| p.pid == pid) {
                Some(p) => st.proc.show(&p.name, p.id()),
                None => {
                    st.confirm.note(
                        false,
                        format!(
                            "PID {pid} · {}",
                            t("bu süreç artık çalışmıyor", "this process no longer runs")
                        ),
                    );
                    return;
                }
            }
            window.set_proc_filter(ss(&st.proc.filter));
            window.set_tab(tab::PROCESSES);
            return;
        }
        Place::Unit { name, user } => {
            window.set_tab(tab::SERVICES);
            st.unit.show(
                &name,
                if user {
                    ServiceScope::User
                } else {
                    ServiceScope::System
                },
            );
            return;
        }
        Place::Usb => return window.set_tab(tab::USB),
        Place::KernelLog => return window.set_tab(tab::ERRORS),
        Place::Cpu => Some("cpu".to_string()),
        Place::Memory => Some("mem".to_string()),
        Place::Disk(name) => index(s.system.disks.iter().position(|d| d.name == name), "disk"),
        Place::Gpu(address) => index(s.gpus.iter().position(|g| g.address == address), "gpu"),
        Place::Network(name) => index(s.system.nets.iter().position(|n| n.name == name), "net"),
    };
    match section {
        Some(id) => open_device(window, st, &id),
        None => st.confirm.note(
            false,
            t(
                "Bu aygıt şu anda bilgisayarda görünmüyor.",
                "This device is not visible on the computer now.",
            )
            .into(),
        ),
    }
}

/// The link that carried most since start-up: the one the machine lives on.
fn busiest_link(snap: &Snapshot) -> String {
    let nets = snap.system.nets.iter().enumerate();
    let most = nets.max_by_key(|(_, n)| n.rx_total + n.tx_total);
    format!("net{}", most.map_or(0, |(i, _)| i))
}

/// Opens the page of a device as its tile or finding names it.
fn open_device(window: &MainWindow, st: &mut UiState, id: &str) {
    st.perf.select(id);
    st.net.linked = true;
    window.set_tab(st.perf.section.tab());
}

fn ss(s: &str) -> SharedString {
    s.into()
}

fn install_callbacks(window: &MainWindow, state: &Rc<RefCell<UiState>>) {
    macro_rules! handler {
        (|$w:ident, $s:ident $(, $arg:ident : $ty:ty)*| $body:block) => {{
            let st = state.clone();
            let weak = window.as_weak();
            move |$($arg : $ty),*| {
                if let Some($w) = weak.upgrade() {
                    let mut $s = st.borrow_mut();
                    $body
                    render(&$w, &mut $s);
                }
            }
        }};
    }

    // --- Navigation ---
    window.on_select_tab(handler!(|w, s, t: i32| {
        w.set_tab(t);
        if t == tab::REPAIR {
            s.repair.reload();
        }
    }));
    window.on_toggle_pause(handler!(|w, s| {
        let paused = !w.get_paused();
        w.set_paused(paused);
        s.sampler.set_paused(paused);
    }));

    // --- Diagnosis ---
    window.on_diag_choose(handler!(|w, s, i: i32| {
        s.diag.symptom = i;
    }));
    window.on_diag_start(handler!(|w, s| {
        let (period, down, up) = (w.get_diag_period(), w.get_diag_down(), w.get_diag_up());
        s.diag.start(&period, &down, &up);
    }));
    window.on_diag_cancel(handler!(|w, s| {
        s.diag.cancel();
    }));
    window.on_diag_copy(handler!(|w, s| {
        if let Some(text) = s.diag.report_text() {
            processes::copy_to_clipboard(&text);
        }
    }));

    window.on_diag_back(handler!(|w, s| {
        s.diag.close_report();
    }));
    window.on_diag_go(handler!(|w, s, finding: i32, link: i32| {
        if let Some(place) = s.diag.place(finding as usize, link as usize) {
            go_to(&w, &mut s, place);
        }
    }));

    // --- Overview ---
    window.on_home_open_tile(handler!(|w, s, id: SharedString| {
        open_device(&w, &mut s, &id);
    }));
    window.on_home_open_app(handler!(|w, s, i: i32| {
        if let Some(id) = s.home.app(i as usize) {
            go_to(&w, &mut s, Place::Process(id.pid));
        }
    }));
    window.on_home_open_net(handler!(|w, s| {
        let id = busiest_link(&s.snapshot);
        open_device(&w, &mut s, &id);
    }));
    window.on_home_open_leftover(handler!(|w, s, i: i32| {
        if let Some(place) = s.diag.leftover(i as usize) {
            go_to(&w, &mut s, place);
        }
    }));
    window.on_home_sort(handler!(|w, s, key: i32| {
        s.home.sort = key;
    }));
    window.on_home_count_udp(handler!(|w, s| {
        s.confirm.ask_count();
    }));

    // --- Network ---
    window.on_net_choose(handler!(|w, s, section: i32| {
        s.net.choose(section);
    }));
    window.on_net_open_program(handler!(|w, s, i: i32| {
        if let Some(place) = s.net.program(i as usize) {
            go_to(&w, &mut s, place);
        }
    }));
    window.on_net_open_process(handler!(|w, s, i: i32| {
        // The list of programs is not kept while this page is open, so the
        // process cannot be looked up in it.
        if let Some((name, id)) = s.net.process(i as usize) {
            s.proc.show(&name, id);
            w.set_proc_filter(ss(&s.proc.filter));
            w.set_tab(tab::PROCESSES);
        }
    }));
    window.on_net_open_connection(handler!(|w, s, i: i32| {
        s.net.choose_connection(i as usize);
    }));
    window.on_net_walk(handler!(|w, s| {
        s.net.walk();
    }));
    window.on_net_measure(handler!(|w, s| {
        let snap = s.snapshot.clone();
        s.net.measure(&snap);
    }));
    window.on_net_save_line(handler!(|w, s| {
        let read = |text: SharedString| match text.trim() {
            "" => Some(None),
            v => ksd_teshis::observe::parse_speed(v).map(Some),
        };
        match (read(w.get_diag_down()), read(w.get_diag_up())) {
            (Some(down), Some(up)) => {
                s.settings.set_line(Line {
                    down,
                    up,
                    measured_at: None,
                });
                s.confirm.note(
                    true,
                    t("Hattın hızı kaydedildi", "Speed of the line saved").into(),
                );
            }
            _ => s.confirm.note(
                false,
                t(
                    "Hız, sıfırdan büyük bir sayı olmalı (Mbit/s).",
                    "The speed must be a number above zero (Mbit/s).",
                )
                .into(),
            ),
        }
    }));
    window.on_net_choose_quota(handler!(|w, s, i: i32| {
        s.net.quota = i;
    }));
    window.on_net_test_speed(handler!(|w, s| {
        let plan = s.net.plan(&s.settings);
        s.confirm.ask_speed(plan);
    }));
    window.on_net_cancel_speed(handler!(|w, s| {
        s.confirm.cancel_speed();
    }));
    window.on_net_adopt(handler!(|w, s| {
        adopt_speed(&w, &s);
    }));

    // --- Approval ---
    window.on_ask_agree(handler!(|w, s| {
        s.confirm.toggle_agreed();
    }));
    window.on_ask_confirm(handler!(|w, s| {
        s.confirm.confirm();
        if s.confirm.repairs() && !s.repair.running() {
            s.repair.started();
        }
    }));
    window.on_ask_dismiss(handler!(|w, s| {
        s.confirm.dismiss();
    }));
    window.on_notice_dismiss(handler!(|w, s| {
        s.confirm.dismiss_notice();
    }));

    // --- One unit ---
    window.on_unit_act(handler!(|w, s, act: SharedString| {
        if let Some(r) = action(&act).and_then(|a| s.unit.request(a)) {
            s.confirm.ask_unit(r);
        }
    }));
    window.on_unit_limit(handler!(|w, s| {
        match unit::parse_limit(&w.get_unit_cpu_limit(), &w.get_unit_memory_limit()) {
            Some(a) => {
                if let Some(r) = s.unit.request(a) {
                    s.confirm.ask_unit(r);
                }
            }
            None => s.confirm.note(
                false,
                t(
                    "En az bir sınır girin; değerler sıfırdan büyük tam sayı olmalı.",
                    "Enter at least one limit; values must be whole numbers above zero.",
                )
                .into(),
            ),
        }
    }));
    window.on_unit_link(handler!(|w, s, name: SharedString| {
        if let Some(scope) = s.unit.scope() {
            s.unit.show(&name, scope);
        }
    }));
    window.on_unit_reload(handler!(|w, s| {
        s.unit.reload();
    }));
    window.on_unit_copy_log(handler!(|w, s| {
        processes::copy_to_clipboard(&s.unit.log());
    }));
    window.on_unit_close(handler!(|w, s| {
        s.unit.close();
        w.set_unit_cpu_limit(ss(""));
        w.set_unit_memory_limit(ss(""));
    }));

    // --- Automatic jobs ---
    window.on_job_reload(handler!(|w, s| {
        s.jobs.refresh();
    }));
    window.on_job_choose(handler!(|w, s, kind: i32| {
        s.jobs.kind = kind;
    }));
    window.on_job_filter_changed(handler!(|w, s, t: SharedString| {
        s.jobs.filter = t.to_string();
    }));
    window.on_job_open(handler!(|w, s, i: i32| {
        if let Some(j) = s.jobs.entries.get(i as usize).cloned() {
            match j.kind {
                automation::Kind::Cron => s.prop = Some(PropEntity::Cron(Box::new(j))),
                _ => s.unit.show(&j.name, j.scope),
            }
        }
    }));

    // --- Performance ---
    window.on_perf_select(handler!(|w, s, id: SharedString| {
        s.perf.select(&id);
    }));
    window.on_perf_open_user(handler!(|w, s, pid: i32| {
        go_to(&w, &mut s, Place::Process(pid as u32));
    }));
    // Hover updates only the crosshair/readout overlay, so they bypass the full
    // `render()` the macro emits and refresh just the overlay — a full re-render
    // per pointer move recreated the detail delegates and could feed back into
    // `mouse-x changed`, stalling the UI.
    window.on_perf_hovered({
        let st = state.clone();
        let weak = window.as_weak();
        move |x: f32| {
            if let Some(w) = weak.upgrade() {
                let mut s = st.borrow_mut();
                let span = (widgets::HISTORY_LEN - 1) as f64;
                s.perf.hover = Some((x as f64 * span).round().clamp(0.0, span));
                let enabled = s.settings.attribution_enabled();
                performance::apply_hover(&w, &s.perf, &s.snapshot, enabled);
            }
        }
    });
    window.on_perf_hover_cleared({
        let st = state.clone();
        let weak = window.as_weak();
        move || {
            if let Some(w) = weak.upgrade() {
                let mut s = st.borrow_mut();
                s.perf.hover = None;
                let enabled = s.settings.attribution_enabled();
                performance::apply_hover(&w, &s.perf, &s.snapshot, enabled);
            }
        }
    });

    // --- Voluntary support ---
    window.on_support_choose(handler!(|w, s, i: i32| {
        s.support.choose(i as usize);
    }));
    window.on_support_open(handler!(|w, s| {
        s.support.press();
    }));
    window.on_support_copy(handler!(|w, s| {
        if let Some(page) = s.support.page() {
            processes::copy_to_clipboard(page.link.as_str());
        }
    }));

    // --- Peripherals and errors ---
    window.on_usb_reload(handler!(|w, s| {
        s.usb.reload();
    }));
    window.on_error_choose(handler!(|w, s, period: i32| {
        s.errors.period = period;
        s.errors.reload();
    }));
    window.on_error_reload(handler!(|w, s| {
        s.errors.reload();
    }));
    window.on_error_choose_area(handler!(|w, s, i: i32| {
        s.errors.choose_area(i as usize);
    }));
    window.on_error_show_minor(handler!(|w, s| {
        s.errors.toggle_minor();
    }));
    window.on_error_go(handler!(|w, s, i: i32, link: i32| {
        match s.errors.follow(i as usize, link as usize) {
            Some(errors::Link::Place(p)) => go_to(&w, &mut s, p),
            Some(errors::Link::Raw(title, below, records)) => {
                s.unit.show_records(title, below, records);
            }
            None => {}
        }
    }));
    window.on_error_open_log(handler!(|w, s| {
        s.unit.show_kernel();
    }));

    // --- Crash analysis ---
    window.on_crash_reload(handler!(|w, s| {
        s.crash.reload();
    }));
    window.on_crash_latest(handler!(|w, s| {
        s.crash.latest();
        w.set_tab(tab::CRASH);
    }));
    window.on_crash_choose_section(handler!(|w, s, i: i32| {
        s.crash.choose_section(i);
    }));
    window.on_crash_choose(handler!(|w, s, i: i32| {
        s.crash.choose(i as usize);
    }));
    window.on_crash_go(handler!(|w, s, i: i32, _link: i32| {
        if let Some((title, below, records)) = s.crash.follow(i as usize) {
            s.unit.show_records(title, below, records);
        }
    }));
    window.on_crash_open_records(handler!(|w, s| {
        if let Some((title, below, records)) = s.crash.records() {
            s.unit.show_records(title, below, records);
        }
    }));
    window.on_crash_pick_curves(handler!(|w, s, long: bool| {
        s.crash.pick_curves(long);
    }));
    window.on_box_act(handler!(|w, s, by_itself: bool| {
        if let Some(r) = s.crash.black_box.request(by_itself) {
            s.confirm.ask_unit(r);
        }
    }));
    window.on_setup_save(handler!(|w, s| {
        s.crash.with_setup(|own, a| own.save(a));
    }));
    window.on_setup_show_form(handler!(|w, s, on: bool| {
        s.crash.with_setup(|own, _| own.show_form(on));
        w.set_setup_now(setup::now().into());
    }));
    window.on_setup_pick_key(handler!(|w, s, i: i32| {
        s.crash.setup.pick_key(i as usize);
    }));
    window.on_setup_pick_device(handler!(|w, s, i: i32| {
        s.crash.setup.pick_device(i as usize);
    }));
    window.on_setup_add(handler!(
        |w, s, before: SharedString, after: SharedString, when: SharedString| {
            s.crash
                .with_setup(|own, a| own.add(a, &before, &after, &when));
        }
    ));
    window.on_setup_remove(handler!(|w, s, i: i32| {
        s.crash.setup.remove(i as usize);
    }));
    window.on_crash_report(handler!(|w, s| {
        s.report.choose_crash();
        w.set_tab(tab::REPORT);
    }));

    // --- Reports ---
    window.on_report_show_compare(handler!(|w, s, on: bool| {
        s.report.compare(on, &w.get_report_folder());
    }));
    window.on_report_pick_kind(handler!(|w, s, i: i32| {
        s.report.pick_kind(i as usize);
    }));
    window.on_report_toggle_part(handler!(|w, s, i: i32| {
        s.report.toggle_part(i as usize);
    }));
    window.on_report_pick_subject(handler!(|w, s, i: i32| {
        s.report.pick_subject(i as usize);
    }));
    window.on_report_pick_duration(handler!(|w, s, i: i32| {
        s.report.duration = i as usize;
    }));
    window.on_report_pick_period(handler!(|w, s, i: i32| {
        s.report.period = i as usize;
    }));
    window.on_report_toggle_latency(handler!(|w, s| {
        s.report.latency = !s.report.latency;
    }));
    window.on_report_toggle_anonymous(handler!(|w, s| {
        s.report.toggle_anonymous();
    }));
    window.on_report_answer(handler!(|w, s, open: bool| {
        s.report.answer(open);
    }));
    window.on_report_begin(handler!(|w, s| {
        let known = Window {
            snapshot: s.snapshot.clone(),
            report: s.diag.known(),
        };
        let gpu = s.settings.gpu_enabled();
        let files = (w.get_report_before(), w.get_report_after());
        s.report.begin(known, gpu, (&files.0, &files.1));
        w.set_report_reading(true);
    }));
    window.on_report_cancel(handler!(|w, s| {
        s.report.cancel();
    }));
    window.on_report_pick_format(handler!(|w, s, i: i32| {
        s.report.pick_format(i as usize);
    }));
    window.on_report_save(handler!(|w, s| {
        s.report.save(&w.get_report_folder());
    }));
    window.on_report_copy(handler!(|w, s| {
        if let Some(text) = s.report.for_ai() {
            w.invoke_copy_text(text.into());
        }
    }));
    window.on_report_open_folder(handler!(|w, s| {
        if let Some(path) = s.report.saved() {
            widgets::open_path(&path.to_string_lossy(), OpenTarget::Parent);
        }
    }));
    window.on_report_list_folder(handler!(|w, s| {
        s.report.list(&w.get_report_folder());
    }));
    window.on_report_use_before(handler!(|w, s, i: i32| {
        if let Some(p) = s.report.found(i as usize) {
            w.set_report_before(ss(&p.to_string_lossy()));
        }
    }));
    window.on_report_use_after(handler!(|w, s, i: i32| {
        if let Some(p) = s.report.found(i as usize) {
            w.set_report_after(ss(&p.to_string_lossy()));
        }
    }));

    window.on_report_request(handler!(|w, s, on: bool| {
        s.report.show_request(on);
    }));
    window.on_report_save_request(handler!(|w, s| {
        s.report.save_request(&w.get_report_folder());
    }));
    window.on_report_save_diagnosis(handler!(|w, s| {
        s.report.save_diagnosis(&w.get_report_folder());
    }));

    // --- Repair Center ---
    window.on_repair_show_history(handler!(|w, s, on: bool| {
        s.repair.show_history(on);
    }));
    window.on_repair_open_path(handler!(|w, s| {
        let gpu = s.settings.gpu_enabled();
        s.repair.open(&w.get_repair_path(), gpu);
    }));
    window.on_repair_open_found(handler!(|w, s, i: i32| {
        let path = s.repair.found(i as usize).map(|p| p.to_string_lossy());
        if let Some(path) = path.map(|p| p.into_owned()) {
            let gpu = s.settings.gpu_enabled();
            s.repair.open(&path, gpu);
        }
    }));
    window.on_repair_paste(handler!(|w, s| {
        let gpu = s.settings.gpu_enabled();
        s.repair.paste(w.invoke_pasted_text().into(), gpu);
    }));
    window.on_repair_reload(handler!(|w, s| {
        s.repair.reload();
    }));
    window.on_repair_cancel(handler!(|w, s| {
        s.repair.cancel();
    }));
    window.on_repair_close(handler!(|w, s| {
        s.repair.close();
        s.repair.reload();
    }));
    window.on_repair_take(handler!(|w, s, i: i32| {
        s.repair.choose(i as usize, Choice::Take);
    }));
    window.on_repair_refuse(handler!(|w, s, i: i32| {
        s.repair.choose(i as usize, Choice::Refuse);
    }));
    window.on_repair_take_all(handler!(|w, s| {
        s.repair.choose_all();
    }));
    window.on_repair_apply(handler!(|w, s| {
        if let Some((order, effects)) = s.repair.order() {
            s.confirm.ask_repair(order, effects);
        }
    }));
    window.on_repair_stop(handler!(|w, s| {
        s.confirm.stop_repair();
    }));
    window.on_repair_again(handler!(|w, s| {
        let gpu = s.settings.gpu_enabled();
        s.repair.check_again(gpu);
    }));
    window.on_repair_undo(handler!(|w, s, i: i32| {
        if let Some((entry, steps)) = s.repair.undo_here(Some(i as usize)) {
            s.confirm.ask_put_back(entry, steps);
        }
    }));
    window.on_repair_undo_all(handler!(|w, s| {
        if let Some((entry, steps)) = s.repair.undo_here(None) {
            s.confirm.ask_put_back(entry, steps);
        }
    }));
    window.on_repair_undo_earlier(handler!(|w, s, i: i32, j: i32| {
        if let Some((entry, steps)) = s.repair.undo_earlier(i as usize, j as usize) {
            s.confirm.ask_put_back(entry, steps);
        }
    }));
    window.on_repair_toggle_anonymous(handler!(|w, s| {
        s.repair.anonymous = !s.repair.anonymous;
    }));
    window.on_repair_save(handler!(|w, s| {
        s.repair.save(&w.get_report_folder());
    }));
    window.on_repair_open_folder(handler!(|w, s| {
        if let Some(path) = s.repair.saved() {
            widgets::open_path(&path.to_string_lossy(), OpenTarget::Parent);
        }
    }));

    // --- Processes ---
    window.on_proc_filter_changed(handler!(|w, s, t: SharedString| {
        s.proc.filter = t.to_string();
    }));
    window.on_proc_sort(handler!(|w, s, k: i32| {
        s.proc.toggle_sort(k);
    }));
    window.on_proc_row_clicked(handler!(|w, s, i: i32| {
        s.proc.row_clicked(i as usize);
    }));
    window.on_proc_toggle_group(handler!(|w, s, g: SharedString| {
        s.proc.toggle_group(&g);
    }));
    window.on_proc_end_task(handler!(|w, s| {
        if let Some(id) = s.proc.selected {
            ask_signal(&mut s, vec![id], Signal::Terminate);
        }
    }));
    window.on_proc_force_kill(handler!(|w, s| {
        if let Some(id) = s.proc.selected {
            ask_signal(&mut s, vec![id], Signal::Kill);
        }
    }));
    window.on_proc_suspend_resume(handler!(|w, s| {
        if let Some(id) = s.proc.selected {
            toggle_suspend(&mut s, vec![id]);
        }
    }));
    window.on_proc_properties(handler!(|w, s| {
        if let Some(id) = s.proc.selected {
            open_process_props(&mut s, id);
        }
    }));
    window.on_proc_open_location(handler!(|w, s| {
        if let Some(p) = s.proc.selected.and_then(|id| find_proc(&s, id)) {
            processes::open_in_file_manager(&p.exe);
        }
    }));
    window.on_proc_copy_pid(handler!(|w, s| {
        if let Some(id) = s.proc.selected {
            processes::copy_to_clipboard(&id.pid.to_string());
        }
    }));
    window.on_proc_end_all(handler!(|w, s| {
        if let Some(name) = s.proc.selected_group.clone() {
            let ids = group_ids(&s, &name);
            ask_signal(&mut s, ids, Signal::Terminate);
        }
    }));
    window.on_proc_force_kill_all(handler!(|w, s| {
        if let Some(name) = s.proc.selected_group.clone() {
            let ids = group_ids(&s, &name);
            ask_signal(&mut s, ids, Signal::Kill);
        }
    }));
    window.on_proc_group_properties(handler!(|w, s| {
        if let Some(name) = s.proc.selected_group.clone() {
            let main = s
                .snapshot
                .processes
                .iter()
                .filter(|p| p.name == name)
                .map(|p| p.id())
                .min();
            if let Some(id) = main {
                open_process_props(&mut s, id);
            }
        }
    }));

    window.on_proc_tree_toggled(handler!(|w, s| {
        s.proc.tree = !s.proc.tree;
    }));

    // --- Services ---
    window.on_svc_reload(handler!(|w, s| {
        s.services.refresh();
    }));
    window.on_svc_running_only_toggled(handler!(|w, s| {
        s.services.show_only_running = !s.services.show_only_running;
    }));
    window.on_svc_filter_changed(handler!(|w, s, t: SharedString| {
        s.services.filter = t.to_string();
    }));
    window.on_svc_action(handler!(|w, s, i: i32, a: SharedString| {
        ask_service(&mut s, i as usize, &a);
    }));
    window.on_svc_properties(handler!(|w, s, i: i32| {
        open_service(&mut s, i as usize);
    }));
    window.on_svc_sort(handler!(|w, s, key: i32| {
        s.services.sort = key;
    }));

    // --- Startup ---
    window.on_start_reload(handler!(|w, s| {
        s.startup.reload();
    }));
    window.on_start_filter_changed(handler!(|w, s, t: SharedString| {
        s.startup.filter = t.to_string();
    }));
    window.on_start_toggle(handler!(|w, s, i: i32, e: bool| {
        if let Some(entry) = s.startup.entries.get(i as usize).cloned() {
            s.confirm.ask_startup(entry, e);
        }
    }));
    window.on_start_properties(handler!(|w, s, i: i32| {
        let view = startup_props(&s.startup.entries, i as usize);
        s.prop = Some(PropEntity::Startup(Box::new(view)));
    }));
    window.on_start_open_desktop(handler!(|w, s, i: i32| {
        if let Some(e) = s.startup.entries.get(i as usize) {
            widgets::open_path(&e.path.to_string_lossy(), OpenTarget::Parent);
        }
    }));

    // --- Right-click context menu ---
    window.on_proc_row_context(handler!(|w, s, i: i32, x: f32, y: f32| {
        s.proc.row_clicked(i as usize);
        if let Some((target, built)) = proc_menu(&s, i as usize) {
            arm_ctx(&w, &mut s, target, built, x, y);
        }
    }));
    window.on_svc_row_context(handler!(|w, s, i: i32, x: f32, y: f32| {
        if let Some((target, built)) = svc_menu(&s, i as usize) {
            arm_ctx(&w, &mut s, target, built, x, y);
        }
    }));
    window.on_start_row_context(handler!(|w, s, i: i32, x: f32, y: f32| {
        if let Some((target, built)) = start_menu(&s, i as usize) {
            arm_ctx(&w, &mut s, target, built, x, y);
        }
    }));
    window.on_ctx_activate(handler!(|w, s, action: i32| {
        if let Some((target, act)) = s.ctx.resolve(action as usize) {
            context_dispatch(&mut s, target, act);
        }
        s.ctx.close();
        w.set_ctx_open(false);
    }));
    window.on_ctx_dismiss(handler!(|w, s| {
        s.ctx.close();
        w.set_ctx_open(false);
    }));

    // --- Settings ---
    window.on_cfg_set_refresh(handler!(|w, s, ms: i32| {
        s.settings.set_refresh_ms(ms as u64);
    }));
    window.on_cfg_attribution_toggled(handler!(|w, s, e: bool| {
        s.settings.set_attribution_enabled(e);
    }));
    window.on_cfg_gpu_toggled(handler!(|w, s, e: bool| {
        s.settings.set_gpu_enabled(e);
    }));
    window.on_cfg_theme_changed(handler!(|w, s, index: i32| {
        let t = match index {
            0 => theme::Theme::Dark,
            1 => theme::Theme::Light,
            _ => theme::Theme::System,
        };
        let dark = s.settings.set_theme(t);
        w.global::<Theme>().set_dark(dark);
    }));
    window.on_cfg_language_changed(handler!(|w, s, choice: i32| {
        s.settings.set_language(choice.max(0) as u8);
        apply_language(&w, &s.settings);
    }));
    window.on_cfg_set_ui_scale(handler!(|w, s, pct: i32| {
        s.settings.set_ui_scale_pct(pct.max(0) as u64);
        apply_ui_scale(&w, &mut s);
    }));

    // --- Properties modal ---
    window.on_prop_close(handler!(|w, s| {
        s.prop = None;
    }));
    window.on_prop_reload(handler!(|w, s| {
        reload_prop(&mut s);
    }));
    window.on_prop_open_unit(handler!(|w, s| {
        if let Some(PropEntity::Process(v)) = &s.prop
            && let Some((name, user)) = v.unit.clone()
        {
            s.prop = None;
            s.unit.show(
                &name,
                if user {
                    ServiceScope::User
                } else {
                    ServiceScope::System
                },
            );
        }
    }));
    window.on_open_path({
        // No state mutation / re-render needed — just launch the file manager.
        move |path: SharedString, parent: bool| {
            let target = if parent {
                OpenTarget::Parent
            } else {
                OpenTarget::Self_
            };
            widgets::open_path(&path, target);
        }
    });
}

fn find_proc(st: &UiState, id: ProcId) -> Option<&ProcInfo> {
    st.snapshot.processes.iter().find(|p| p.id() == id)
}

fn ask_signal(st: &mut UiState, ids: Vec<ProcId>, what: Signal) {
    let snapshot = st.snapshot.clone();
    st.confirm.ask_signal(ids, what, &snapshot.processes);
}

fn action(name: &str) -> Option<Action> {
    Some(match name {
        "start" => Action::Start,
        "stop" => Action::Stop,
        "restart" => Action::Restart,
        "enable" => Action::Enable,
        "disable" => Action::Disable,
        "unlimit" => Action::Unlimit,
        _ => return None,
    })
}

fn ask_service(st: &mut UiState, index: usize, act: &str) {
    if let (Some(s), Some(action)) = (st.services.entries.get(index), action(act)) {
        st.confirm.ask_unit(Request {
            name: s.name.clone(),
            scope: s.scope.clone(),
            action,
        });
    }
}

fn open_service(st: &mut UiState, index: usize) {
    if let Some(s) = st.services.entries.get(index) {
        st.unit.show(&s.name, s.scope.clone());
    }
}

fn group_ids(st: &UiState, name: &str) -> Vec<ProcId> {
    st.snapshot
        .processes
        .iter()
        .filter(|p| p.name == name)
        .map(|p| p.id())
        .collect()
}

/// Resumes when all of them are suspended.
fn toggle_suspend(st: &mut UiState, ids: Vec<ProcId>) {
    let stopped = ids
        .iter()
        .filter_map(|id| find_proc(st, *id))
        .all(|p| p.is_stopped());
    ask_signal(
        st,
        ids,
        if stopped {
            Signal::Resume
        } else {
            Signal::Suspend
        },
    );
}

fn open_process_props(st: &mut UiState, id: ProcId) {
    if let Some(p) = find_proc(st, id) {
        st.prop = Some(PropEntity::Process(Box::new(proc_props(p))));
    }
}

type Menu = (ModelRc<MenuEntry>, Vec<Act>);

fn arm_ctx(w: &MainWindow, st: &mut UiState, target: Target, menu: Menu, x: f32, y: f32) {
    let (items, acts) = menu;
    st.ctx.arm(target, acts);
    w.set_ctx_items(items);
    w.set_ctx_x(x);
    w.set_ctx_y(y);
    w.set_ctx_open(true);
}

fn proc_menu(st: &UiState, i: usize) -> Option<(Target, Menu)> {
    match st.proc.row_ref(i)? {
        RowRef::Proc(id) => {
            let p = find_proc(st, id)?;
            let stopped = p.is_stopped();
            let has_exe = !p.exe.is_empty() && std::path::Path::new(&p.exe).exists();
            let has_cmd = !p.cmd.is_empty();
            let mut b = context_menu::Builder::new();
            b.item(t("Görevi bitir", "End task"), Act::EndTask, true);
            b.item(t("Zorla kapat", "Force kill"), Act::ForceKill, true);
            b.item(
                if stopped {
                    t("Sürdür", "Resume")
                } else {
                    t("Askıya al", "Suspend")
                },
                Act::SuspendResume,
                true,
            );
            b.sep();
            b.item(
                t("Dosya konumunu aç", "Open file location"),
                Act::OpenLocation,
                has_exe,
            );
            b.sep();
            b.item(t("PID kopyala", "Copy PID"), Act::CopyPid, true);
            b.item(t("Adı kopyala", "Copy name"), Act::CopyName, true);
            b.item(
                t("Komut satırını kopyala", "Copy command line"),
                Act::CopyCmd,
                has_cmd,
            );
            b.sep();
            b.item(t("Özellikler", "Properties"), Act::Properties, true);
            Some((Target::Process(id), b.finish()))
        }
        RowRef::Group(name) => {
            let group: Vec<&_> = st
                .snapshot
                .processes
                .iter()
                .filter(|p| p.name == name)
                .collect();
            let n = group.len();
            let all_stopped = !group.is_empty() && group.iter().all(|p| p.is_stopped());
            let main_exe = group
                .iter()
                .min_by_key(|p| p.pid)
                .map(|p| p.exe.clone())
                .unwrap_or_default();
            let has_exe = !main_exe.is_empty() && std::path::Path::new(&main_exe).exists();
            let mut b = context_menu::Builder::new();
            b.item(
                format!("{} ({n})", t("Tümünü bitir", "End all")),
                Act::EndAll,
                true,
            );
            b.item(
                format!("{} ({n})", t("Tümünü zorla kapat", "Force kill all")),
                Act::ForceKillAll,
                true,
            );
            let suspend = if all_stopped {
                format!("{} ({n})", t("Tümünü sürdür", "Resume all"))
            } else {
                format!("{} ({n})", t("Tümünü askıya al", "Suspend all"))
            };
            b.item(suspend, Act::SuspendResumeAll, true);
            b.sep();
            b.item(
                t("Dosya konumunu aç", "Open file location"),
                Act::OpenLocation,
                has_exe,
            );
            b.sep();
            b.item(t("Adı kopyala", "Copy name"), Act::CopyName, true);
            b.item(
                t("Bütün PID'leri kopyala", "Copy all PIDs"),
                Act::CopyAllPids,
                true,
            );
            b.sep();
            b.item(t("Özellikler", "Properties"), Act::Properties, true);
            Some((Target::Group(name), b.finish()))
        }
        RowRef::Section => None,
    }
}

fn svc_menu(st: &UiState, i: usize) -> Option<(Target, Menu)> {
    st.services.entries.get(i)?;
    let mut b = context_menu::Builder::new();
    b.item(t("Başlat", "Start"), Act::SvcStart, true);
    b.item(t("Durdur", "Stop"), Act::SvcStop, true);
    b.item(t("Yeniden başlat", "Restart"), Act::SvcRestart, true);
    b.sep();
    b.item(
        t("Birim adını kopyala", "Copy unit name"),
        Act::CopyUnit,
        true,
    );
    b.sep();
    b.item(t("Özellikler", "Properties"), Act::Properties, true);
    Some((Target::Service(i), b.finish()))
}

fn start_menu(st: &UiState, i: usize) -> Option<(Target, Menu)> {
    let e = st.startup.entries.get(i)?;
    let is_desktop = matches!(
        e.source,
        StartupSource::UserAutostart | StartupSource::SystemAutostart
    );
    let mut b = context_menu::Builder::new();
    b.item(t("Adı kopyala", "Copy name"), Act::CopyName, true);
    if is_desktop {
        b.item(
            t(".desktop dosyasını aç", "Open .desktop file"),
            Act::OpenDesktop,
            true,
        );
    }
    b.sep();
    b.item(t("Özellikler", "Properties"), Act::Properties, true);
    Some((Target::Startup(i), b.finish()))
}

fn context_dispatch(st: &mut UiState, target: Target, act: Act) {
    match target {
        Target::Process(id) => match act {
            Act::EndTask => ask_signal(st, vec![id], Signal::Terminate),
            Act::ForceKill => ask_signal(st, vec![id], Signal::Kill),
            Act::SuspendResume => toggle_suspend(st, vec![id]),
            Act::OpenLocation => {
                if let Some(p) = find_proc(st, id) {
                    processes::open_in_file_manager(&p.exe);
                }
            }
            Act::CopyPid => processes::copy_to_clipboard(&id.pid.to_string()),
            Act::CopyName => {
                if let Some(p) = find_proc(st, id) {
                    processes::copy_to_clipboard(&p.name);
                }
            }
            Act::CopyCmd => {
                if let Some(p) = find_proc(st, id) {
                    processes::copy_to_clipboard(&p.cmd);
                }
            }
            Act::Properties => open_process_props(st, id),
            _ => {}
        },
        Target::Group(name) => dispatch_group(st, &name, act),
        Target::Service(i) => match act {
            Act::SvcStart => ask_service(st, i, "start"),
            Act::SvcStop => ask_service(st, i, "stop"),
            Act::SvcRestart => ask_service(st, i, "restart"),
            Act::CopyUnit => {
                if let Some(svc) = st.services.entries.get(i) {
                    processes::copy_to_clipboard(&svc.name.clone());
                }
            }
            Act::Properties => open_service(st, i),
            _ => {}
        },
        Target::Startup(i) => match act {
            Act::CopyName => {
                if let Some(e) = st.startup.entries.get(i) {
                    let copy = if e.name.is_empty() {
                        e.path
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    } else {
                        e.name.clone()
                    };
                    processes::copy_to_clipboard(&copy);
                }
            }
            Act::OpenDesktop => {
                if let Some(e) = st.startup.entries.get(i) {
                    widgets::open_path(&e.path.to_string_lossy(), OpenTarget::Parent);
                }
            }
            Act::Properties => {
                let view = startup_props(&st.startup.entries, i);
                st.prop = Some(PropEntity::Startup(Box::new(view)));
            }
            _ => {}
        },
    }
}

fn dispatch_group(st: &mut UiState, name: &str, act: Act) {
    let ids = group_ids(st, name);
    match act {
        Act::EndAll => ask_signal(st, ids, Signal::Terminate),
        Act::ForceKillAll => ask_signal(st, ids, Signal::Kill),
        Act::SuspendResumeAll => toggle_suspend(st, ids),
        Act::OpenLocation => {
            if let Some(p) = st
                .snapshot
                .processes
                .iter()
                .filter(|p| p.name == name)
                .min_by_key(|p| p.pid)
            {
                processes::open_in_file_manager(&p.exe);
            }
        }
        Act::CopyName => processes::copy_to_clipboard(name),
        Act::CopyAllPids => {
            let joined = ids
                .iter()
                .map(|id| id.pid.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            processes::copy_to_clipboard(&joined);
        }
        Act::Properties => {
            if let Some(id) = ids.iter().copied().min() {
                open_process_props(st, id);
            }
        }
        _ => {}
    }
}

fn reload_prop(st: &mut UiState) {
    match &st.prop {
        Some(PropEntity::Process(v)) => {
            let id = v.id;
            open_process_props(st, id);
        }
        Some(PropEntity::Startup(v)) => {
            let idx = v.idx;
            let view = startup_props(&st.startup.entries, idx);
            st.prop = Some(PropEntity::Startup(Box::new(view)));
        }
        Some(PropEntity::Cron(_)) | None => {}
    }
}

struct PropContent {
    title: String,
    stats: Vec<StatLine>,
    paths: Vec<PathField>,
    free_label: String,
    free_text: String,
    can_reload: bool,
    /// Who started a process, and the unit it runs in.
    origin: String,
    unit: String,
}

fn apply_prop(window: &MainWindow, st: &mut UiState) {
    let mut content: Option<PropContent> = None;
    let mut close = false;
    match &st.prop {
        Some(PropEntity::Process(v)) => match st.snapshot.processes.iter().find(|p| p.id() == v.id)
        {
            Some(p) => content = Some(process_content(v, p, &st.snapshot.processes)),
            None => close = true,
        },
        Some(PropEntity::Cron(j)) => content = Some(cron_content(j)),
        Some(PropEntity::Startup(v)) => content = Some(startup_content(v, &st.startup.entries)),
        None => {}
    }
    if close {
        st.prop = None;
    }
    match content {
        Some(c) => {
            window.set_prop_title(ss(&c.title));
            window.set_prop_stats(ModelRc::new(VecModel::from(c.stats)));
            window.set_prop_paths(ModelRc::new(VecModel::from(c.paths)));
            window.set_prop_free_label(ss(&c.free_label));
            window.set_prop_free_text(ss(&c.free_text));
            window.set_prop_can_reload(c.can_reload);
            window.set_prop_origin(ss(&c.origin));
            window.set_prop_unit(ss(&c.unit));
            window.set_prop_open(true);
        }
        None => window.set_prop_open(false),
    }
}

fn stat(label: &str, value: &str) -> StatLine {
    StatLine {
        label: ss(label),
        value: ss(value),
        separator: false,
        level: 0,
    }
}

fn separator() -> StatLine {
    StatLine {
        label: ss(""),
        value: ss(""),
        separator: true,
        level: 0,
    }
}

fn path_field(label: &str, path: &str, parent: bool, compact: bool) -> PathField {
    PathField {
        label: ss(label),
        path: ss(path),
        compact,
        open_parent: parent,
    }
}

fn process_content(view: &ProcessPropertiesView, p: &ProcInfo, all: &[ProcInfo]) -> PropContent {
    let uptime = SystemTime::now()
        .duration_since(UNIX_EPOCH + Duration::from_secs(p.start_time))
        .ok()
        .map(|d| format_duration(d.as_secs()));

    let rate = |r| processes::explain(r, widgets::format_bps);
    let mut stats = vec![
        stat("PID", &p.pid.to_string()),
        stat(
            t("Üst süreç PID", "Parent PID"),
            &p.parent
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
        ),
        stat(
            t("Kullanıcı", "User"),
            if p.user.is_empty() { "—" } else { &p.user },
        ),
        stat(t("Durum", "Status"), lang::state(&p.status)),
        separator(),
        stat("CPU", &processes::explain(&p.cpu_pct, |v| pct(v.into(), 1))),
        stat(t("Disk okuma", "Disk read"), &rate(&p.disk_read_bps)),
        stat(t("Disk yazma", "Disk write"), &rate(&p.disk_write_bps)),
        stat(t("İndirme (TCP)", "Download (TCP)"), &rate(&p.net_rx_bps)),
        stat(t("Yükleme (TCP)", "Upload (TCP)"), &rate(&p.net_tx_bps)),
        stat(
            t("Bellek (RSS)", "Memory (RSS)"),
            &format_bytes(p.mem_bytes),
        ),
        stat(
            t("Sanal bellek", "Virtual memory"),
            &format_bytes(p.virt_bytes),
        ),
        stat(t("İş parçacığı", "Threads"), &p.threads.to_string()),
    ];
    if let Some(fds) = view.fd_count {
        stats.push(stat(
            t("Açık dosya", "Open file descriptors"),
            &fds.to_string(),
        ));
    }
    if let Some(up) = &uptime {
        stats.push(stat(t("Çalışma süresi", "Running for"), up));
    }

    let mut paths = Vec::new();
    if !p.exe.is_empty() {
        paths.push(path_field(
            t("Program dosyası", "Executable"),
            &p.exe,
            true,
            false,
        ));
    }
    if let Some(cwd) = &view.cwd {
        paths.push(path_field(
            t("Çalışma dizini", "Working directory"),
            cwd,
            false,
            false,
        ));
    }
    for c in &view.configs {
        paths.push(path_field(
            t("Ayar dosyası", "Config"),
            &c.to_string_lossy(),
            false,
            true,
        ));
    }

    PropContent {
        title: format!("{}: {}", t("Özellikler", "Properties"), p.name),
        stats,
        paths,
        free_label: if p.cmd.is_empty() {
            String::new()
        } else {
            t("Komut satırı", "Command line").into()
        },
        free_text: p.cmd.clone(),
        can_reload: true,
        origin: lineage::ancestors(all, p.pid)
            .iter()
            .map(|a| format!("{} ({})", a.name, a.pid))
            .collect::<Vec<_>>()
            .join(" → "),
        unit: view.unit.as_ref().map(|u| u.0.clone()).unwrap_or_default(),
    }
}

fn cron_content(j: &automation::Job) -> PropContent {
    let now = ksd_olcum::journal::now();
    PropContent {
        title: t("Cron görevi", "Cron job").into(),
        stats: vec![
            stat(t("Ne sıklıkta", "How often"), &jobs::schedule(j)),
            stat(t("Sonraki çalışma", "Next run"), &jobs::next_text(j, now)),
            stat(t("Kullanıcı", "User"), &j.user),
        ],
        paths: vec![path_field(
            t("Tanımlandığı dosya", "Defined in"),
            &j.file,
            true,
            false,
        )],
        free_label: t("Komut", "Command").into(),
        free_text: j.runs.clone(),
        can_reload: false,
        origin: String::new(),
        unit: String::new(),
    }
}

fn startup_content(
    view: &StartupPropertiesView,
    entries: &[crate::monitor::startup::StartupEntry],
) -> PropContent {
    let Some(e) = entries.get(view.idx) else {
        return PropContent {
            title: t("Özellikler", "Properties").into(),
            stats: Vec::new(),
            paths: Vec::new(),
            free_label: String::new(),
            free_text: String::new(),
            can_reload: false,
            origin: String::new(),
            unit: String::new(),
        };
    };
    let title = startup::entry_name(e);
    let is_systemd = matches!(
        e.source,
        StartupSource::SystemdSystem | StartupSource::SystemdUser
    );

    let mut stats = vec![
        stat(t("Ad", "Name"), &title),
        stat(t("Kaynak", "Source"), startup::scope_badge(&e.source)),
    ];
    push_if(&mut stats, t("Açıklama", "Description"), &e.comment);
    stats.push(stat(
        t("Açılış süresi", "Boot time"),
        &crate::ui::startup::filter::format_boot_time(e.boot_time_ms),
    ));
    stats.push(stat(
        t("Durum", "State"),
        if e.critical {
            t(
                "Korumalı (systemd yönetiyor)",
                "Protected (managed by systemd)",
            )
        } else if e.enabled {
            t("Açık", "Enabled")
        } else {
            t("Kapalı", "Disabled")
        },
    ));
    stats.push(separator());

    let mut paths = Vec::new();
    let mut free_label = String::new();
    let mut free_text = String::new();

    if !is_systemd {
        paths.push(path_field(
            t(".desktop dosyası", ".desktop file"),
            &e.path.to_string_lossy(),
            true,
            false,
        ));
        if !e.exec.is_empty() {
            free_label = "Exec".into();
            free_text = e.exec.clone();
        }
        if !e.icon.is_empty() {
            stats.push(stat(t("Simge", "Icon"), &e.icon));
        }
    }

    if let Some(props) = &view.systemd {
        stats.push(stat(t("Birim", "Unit"), &e.exec));
        push_if(
            &mut stats,
            t("Birim dosyası", "Unit file state"),
            lang::state(&props.unit_file_state),
        );
        push_if(
            &mut stats,
            t("Etkinlik", "Active"),
            lang::state(&props.active_state),
        );
        push_if(
            &mut stats,
            t("Ayrıntı", "Sub"),
            lang::state(&props.sub_state),
        );
        if !props.main_pid.is_empty() && props.main_pid != "0" {
            stats.push(stat(t("Ana PID", "Main PID"), &props.main_pid));
        }
        push_if(&mut stats, t("Kullanıcı", "User"), &props.user);
        if !props.fragment_path.is_empty() {
            paths.push(path_field(
                t("Birim dosyası", "Unit file"),
                &props.fragment_path,
                true,
                false,
            ));
        }
        for p in &props.drop_in_paths {
            paths.push(path_field("Drop-in", p, false, true));
        }
        if !props.working_directory.is_empty() && props.working_directory != "[not set]" {
            paths.push(path_field(
                t("Çalışma dizini", "Working directory"),
                &props.working_directory,
                false,
                false,
            ));
        }
        if !props.exec_start.is_empty() {
            free_label = "ExecStart".into();
            free_text = props.exec_start.clone();
        }
    }

    PropContent {
        title: format!("{}: {title}", t("Özellikler", "Properties")),
        stats,
        paths,
        free_label,
        free_text,
        can_reload: is_systemd,
        origin: String::new(),
        unit: String::new(),
    }
}

fn push_if(stats: &mut Vec<StatLine>, label: &str, value: &str) {
    if !value.is_empty() {
        stats.push(stat(label, value));
    }
}
