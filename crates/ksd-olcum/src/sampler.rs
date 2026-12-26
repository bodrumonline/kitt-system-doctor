use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{MemoryRefreshKind, System};

use super::cpu_temp::CpuTemp;
use super::disks::DiskCollector;
use super::reading::Why;
use super::{
    attribution, battery, cpu_info, gpu, gpu_attribution, gpu_users, interfaces, links, network,
    processes, route, system, udp, wifi,
};

pub const MIN_REFRESH_MS: u64 = 100;
pub const MAX_REFRESH_MS: u64 = 30_000;

/// Reading all connections costs the kernel several milliseconds, so it is
/// done less often than the rest, and rarely while nobody looks at the
/// result. The rates always cover the whole time in between.
const NET_REFRESH: Duration = Duration::from_secs(2);
/// The network page shows every connection; faster than this nobody reads it.
pub const NET_PAGE_REFRESH: Duration = Duration::from_secs(3);
const NET_IDLE_REFRESH: Duration = Duration::from_secs(30);

const HISTORY_LEN: usize = 60;
/// Sensors and Wi-Fi state change slowly and cost more to read than the
/// counters, so they are refreshed at most this often.
const SLOW_REFRESH: Duration = Duration::from_secs(3);

#[derive(Clone, Default)]
pub struct Snapshot {
    pub ready: bool,
    /// Sampling period (ms) used when collecting the most recent samples.
    /// Consumed by plot widgets to render the X-axis time labels — without
    /// this the labels would always read "-Xs" assuming a 1 s tick, which
    /// is wrong when the user picks a faster/slower refresh rate.
    pub sample_interval_ms: u64,
    pub system: system::SystemSummary,
    pub history: History,
    pub processes: Arc<Vec<processes::ProcInfo>>,
    /// Load of the machine over exactly the time `processes` covers;
    /// `system.cpu_total` covers the last interval only.
    pub processes_load: Option<f32>,
    pub network: Arc<network::NetworkSample>,
    /// The interfaces over exactly the time `network` covers, so that both can
    /// be compared; `system.nets` covers the last interval only.
    pub link: Vec<system::NetInfo>,
    /// The same traffic by protocol.
    pub split: udp::Split,
    /// Every link, tunnels included, while the network page is showing.
    pub links: Arc<Vec<links::Link>>,
    pub gpus: Vec<gpu::GpuInfo>,
    /// Filled while the page of the graphics cards is showing.
    pub gpu_users: Arc<Vec<gpu_users::GpuUse>>,
    /// Clocks and heat limits, while the processor's page is showing.
    pub cpu: Arc<cpu_info::CpuState>,
    /// The kernel knows no way to the internet.
    pub offline: bool,
    /// `None` on battery-less machines (the Performance tab then has no card).
    pub battery: Option<battery::BatteryInfo>,
}

#[derive(Clone, Default)]
pub struct History {
    pub cpu_total: VecDeque<f32>,
    pub per_core_cpu: Vec<VecDeque<f32>>,
    pub ram_used_pct: VecDeque<f32>,
    /// Per-interface throughput history, keyed by interface name
    /// (e.g. `wlp4s0`, `enp0s31f6`).
    pub net_rx_bps: HashMap<String, VecDeque<f64>>,
    pub net_tx_bps: HashMap<String, VecDeque<f64>>,
    /// Per-interface wireless signal quality (0..100), keyed by interface name.
    /// Only populated for interfaces that report a wireless signal.
    pub wifi_quality: HashMap<String, VecDeque<f32>>,
    /// Per-physical-disk history, keyed by device path (e.g. `/dev/nvme0n1`).
    pub disk_read_bps: HashMap<String, VecDeque<f64>>,
    pub disk_write_bps: HashMap<String, VecDeque<f64>>,
    /// NaN marks samples that could not be measured (e.g. a sleeping card).
    pub gpu_util: Vec<VecDeque<f32>>,
    pub gpu_mem_pct: Vec<VecDeque<f32>>,
    pub battery_pct: VecDeque<f32>,
    /// Battery rate in W, signed: positive while discharging, negative while
    /// charging (0 when the driver reports none).
    pub battery_power_w: VecDeque<f32>,
    /// Optional per-sample top-N process attribution, aligned with the other
    /// series (newest on the right). Empty unless the attribution feature is
    /// enabled; never persisted to disk. See [`super::attribution`].
    pub attribution: VecDeque<super::attribution::Attribution>,
}

impl History {
    /// Leaves one sample open, so that the graphs do not join what the
    /// computer's sleep lies between.
    fn gap(&mut self) {
        let single = [
            &mut self.cpu_total,
            &mut self.ram_used_pct,
            &mut self.battery_pct,
            &mut self.battery_power_w,
        ];
        let lists = self
            .per_core_cpu
            .iter_mut()
            .chain(self.gpu_util.iter_mut())
            .chain(self.gpu_mem_pct.iter_mut())
            .chain(self.wifi_quality.values_mut());
        for q in single.into_iter().chain(lists) {
            push_capped(q, f32::NAN, HISTORY_LEN);
        }
        let traffic = self
            .net_rx_bps
            .values_mut()
            .chain(self.net_tx_bps.values_mut())
            .chain(self.disk_read_bps.values_mut())
            .chain(self.disk_write_bps.values_mut());
        for q in traffic {
            push_capped(q, f64::NAN, HISTORY_LEN);
        }
        // Stays aligned with the others.
        if !self.attribution.is_empty() {
            push_capped(&mut self.attribution, Default::default(), HISTORY_LEN);
        }
    }
}

pub struct Sampler {
    // Published snapshot. We wrap a Mutex around `Arc<Snapshot>` instead of
    // `Snapshot` so the UI thread only clones the Arc pointer per frame (cheap)
    // rather than every `ProcInfo`/`History` field (~hundreds of allocations).
    // The sampler thread builds its working copy locally and only takes the
    // mutex briefly at the end of each tick to swap the published Arc.
    inner: Arc<Mutex<Arc<Snapshot>>>,
    // Set by the UI each frame: true only while the Processes tab is showing.
    // The full process table (name + exe + full cmdline + user, ×N hundred
    // PIDs) is only built while it's actually on screen — the app opens on the
    // Performance tab, so at startup this table is never collected at all.
    processes_active: Arc<AtomicBool>,
    // Per-process network traffic is on screen; see `NET_IDLE_REFRESH`.
    network_active: Arc<AtomicBool>,
    sensors_active: Arc<AtomicBool>,
    cpu_active: Arc<AtomicBool>,
    gpu_users_active: Arc<AtomicBool>,
    // How often a page needs the list of programs, in ms; 0 for not at all.
    list_ms: Arc<AtomicU64>,
    list_traffic: Arc<AtomicBool>,
    wake: Arc<Wake>,
    // User-requested pause: the loop stops collecting and publishing so the
    // last snapshot stays frozen for inspection.
    paused: Arc<AtomicBool>,
}

/// Ends the sampler's sleep early.
#[derive(Default)]
struct Wake {
    called: Mutex<bool>,
    bell: Condvar,
}

impl Wake {
    fn call(&self) {
        *self.called.lock().unwrap() = true;
        self.bell.notify_all();
    }

    /// Sleeps for `most`, or until called.
    fn sleep(&self, most: Duration) {
        let called = self.called.lock().unwrap();
        let (mut called, _) = self.bell.wait_timeout_while(called, most, |c| !*c).unwrap();
        *called = false;
    }
}

impl Sampler {
    pub fn start(
        refresh_ms: Arc<AtomicU64>,
        attribution_enabled: Arc<AtomicBool>,
        gpu_enabled: Arc<AtomicBool>,
    ) -> Self {
        // Default off: the app opens on Performance, so the process table stays
        // empty until the user first visits the Processes tab.
        let processes_active = Arc::new(AtomicBool::new(false));
        let inner = Arc::new(Mutex::new(Arc::new(Snapshot::default())));

        let paused = Arc::new(AtomicBool::new(false));
        let network_active = Arc::new(AtomicBool::new(false));
        let sensors_active = Arc::new(AtomicBool::new(false));
        let cpu_active = Arc::new(AtomicBool::new(false));
        let gpu_users_active = Arc::new(AtomicBool::new(false));
        let list_ms = Arc::new(AtomicU64::new(0));
        let list_traffic = Arc::new(AtomicBool::new(false));
        let wake = Arc::new(Wake::default());

        let inner_t = inner.clone();
        let switches = Switches {
            processes_active: processes_active.clone(),
            network_active: network_active.clone(),
            sensors_active: sensors_active.clone(),
            cpu_active: cpu_active.clone(),
            gpu_users_active: gpu_users_active.clone(),
            list_ms: list_ms.clone(),
            list_traffic: list_traffic.clone(),
            wake: wake.clone(),
            attribution_enabled,
            gpu_enabled,
            paused: paused.clone(),
        };
        thread::Builder::new()
            .name("ksd-sampler".into())
            .spawn(move || sampler_loop(inner_t, refresh_ms, switches))
            .expect("spawn sampler");
        Self {
            inner,
            processes_active,
            network_active,
            sensors_active,
            cpu_active,
            gpu_users_active,
            list_ms,
            list_traffic,
            wake,
            paused,
        }
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.inner.lock().unwrap().clone()
    }

    /// Tell the sampler whether the process table is currently on screen.
    /// When false, the next tick skips the per-PID refresh; the last collected
    /// list is retained so reopening the tab shows it immediately.
    pub fn set_processes_active(&self, on: bool) {
        if !self.processes_active.swap(on, Ordering::Relaxed) && on {
            self.wake.call();
        }
    }

    /// Tell the sampler whether per-process or per-service traffic is on
    /// screen. When false it is sampled less often, never less accurately:
    /// rates always cover the full time since the previous sample.
    pub fn set_network_active(&self, on: bool) {
        self.network_active.store(on, Ordering::Relaxed);
    }

    /// Tell the sampler whether the graphics card's sensors are on screen.
    pub fn set_sensors_active(&self, on: bool) {
        self.sensors_active.store(on, Ordering::Relaxed);
    }

    /// Tell the sampler whether the clocks of all cores are on screen.
    pub fn set_cpu_active(&self, on: bool) {
        self.cpu_active.store(on, Ordering::Relaxed);
    }

    /// Tell the sampler whether the programs on each card are on screen.
    pub fn set_gpu_users_active(&self, on: bool) {
        self.gpu_users_active.store(on, Ordering::Relaxed);
    }

    /// Tell the sampler how often the page on screen needs the programs that
    /// use the machine, if at all, and whether with their network traffic.
    pub fn set_list_every(&self, every: Option<Duration>, traffic: bool) {
        self.list_traffic.store(traffic, Ordering::Relaxed);
        let ms = every.map_or(0, |d| d.as_millis() as u64);
        self.list_ms.store(ms, Ordering::Relaxed);
    }

    /// Freeze or resume sampling. While paused the loop sleeps without
    /// collecting or publishing, so the last snapshot stays untouched.
    pub fn set_paused(&self, on: bool) {
        if self.paused.swap(on, Ordering::Relaxed) && !on {
            self.wake.call();
        }
    }
}

/// What the window asks the loop to measure, or to leave out.
struct Switches {
    processes_active: Arc<AtomicBool>,
    network_active: Arc<AtomicBool>,
    sensors_active: Arc<AtomicBool>,
    cpu_active: Arc<AtomicBool>,
    gpu_users_active: Arc<AtomicBool>,
    list_ms: Arc<AtomicU64>,
    list_traffic: Arc<AtomicBool>,
    wake: Arc<Wake>,
    attribution_enabled: Arc<AtomicBool>,
    gpu_enabled: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

fn sampler_loop(out: Arc<Mutex<Arc<Snapshot>>>, refresh_ms: Arc<AtomicU64>, switches: Switches) {
    let Switches {
        processes_active,
        network_active,
        sensors_active,
        cpu_active,
        gpu_users_active,
        list_ms,
        list_traffic,
        wake,
        attribution_enabled,
        gpu_enabled,
        paused,
    } = switches;
    // `System::new()` + a CPU refresh avoids `new_all()`'s upfront scan of
    // every PID's cmdline/exe/environ. The loop below repopulates the process
    // table each tick with a narrow `ProcessRefreshKind` (no environ), so the
    // full initial read was pure waste. The CPU refresh here is just to size
    // `per_core_cpu` correctly below; the delta-bearing refresh stays further down.
    let mut sys = System::new();
    sys.refresh_cpu_usage();
    let mut nets = interfaces::Interfaces::default();
    let mut disks = DiskCollector::default();
    let cpu_temp = CpuTemp::find();
    let mut cpu_temp_c = cpu_temp.read();
    let cpu_limit = cpu_temp.limit(&crate::cpu_temp::model());
    let mut scanner = processes::ProcessScanner::new();
    let mut network = network::NetworkCollector::new();
    let mut net_sample = Arc::new(network.sample());
    let mut link = interfaces::Interfaces::default();
    link.collect();
    let mut network_at: Option<Instant> = None;
    let mut links = links::Links::default();
    let mut packets = udp::PacketCounter::default();
    packets.collect();
    let mut wifi = wifi::WifiCollector::new();
    let mut wifi_state = wifi.collect();
    let mut slow_at = Instant::now();
    // Lazily initialized: keeping it `None` until GPU monitoring is actually on
    // means NVML/libcuda (~20 MB resident on NVIDIA) is never loaded when the
    // user has GPU monitoring disabled.
    let mut gpu_collector: Option<gpu::GpuCollector> = None;
    let mut gpu_attr = gpu_attribution::GpuAttribution::init();

    // Owned exclusively by this thread — no lock needed to mutate.
    let mut working = Snapshot::default();
    working.history.per_core_cpu = (0..sys.cpus().len())
        .map(|_| VecDeque::with_capacity(HISTORY_LEN))
        .collect();

    // sysinfo CPU usage requires two refreshes spaced apart to compute deltas.
    sys.refresh_cpu_usage();
    thread::sleep(Duration::from_millis(250));

    // Interval for the attribution of cumulative GPU engine time.
    let mut last_attr: Option<Instant> = None;
    let mut sensors_at: Option<Instant> = None;
    let mut list_at: Option<Instant> = None;
    let mut card_users = gpu_users::GpuUsers::default();
    let mut looks = 0;
    let mut sleep = crate::sleep::Sleep::default();

    loop {
        // The first sample after resume spans the whole pause, so rate counters
        // come out as a correct average rather than a spike.
        while paused.load(Ordering::Relaxed) {
            wake.sleep(Duration::from_secs(1));
        }

        if sleep.noticed() {
            working.history.gap();
        }
        let now = Instant::now();

        sys.refresh_cpu_usage();
        sys.refresh_memory_specifics(MemoryRefreshKind::everything());

        // The process scan is the most expensive step, so it runs only when
        // something on screen needs it: the Processes tab or the optional graph
        // attribution. When hidden, the previous list is kept for reopening.
        let slack = Duration::from_millis(refresh_ms.load(Ordering::Relaxed) / 2);
        let list_every = list_ms.load(Ordering::Relaxed);
        if list_every == 0 {
            looks = 0;
        }
        // Rates need two looks, so the first two follow each other directly.
        let every = if looks < 2 {
            Duration::ZERO
        } else {
            Duration::from_millis(list_every)
        };
        let list_due =
            list_every > 0 && list_at.is_none_or(|t| now.duration_since(t) + slack >= every);
        if list_due {
            list_at = Some(now);
            looks += 1;
        }
        let want_procs = processes_active.load(Ordering::Relaxed) || list_due;
        let want_attr = attribution_enabled.load(Ordering::Relaxed);
        // Init NVML on first enable; once off-at-launch it's simply never loaded.
        let want_gpu = gpu_enabled.load(Ordering::Relaxed);
        if want_gpu && gpu_collector.is_none() {
            gpu_collector = Some(gpu::GpuCollector::init());
        }
        let net_every = if processes_active.load(Ordering::Relaxed) || want_attr {
            NET_REFRESH
        } else if network_active.load(Ordering::Relaxed) {
            NET_PAGE_REFRESH
        } else {
            NET_IDLE_REFRESH
        };
        // Half a tick early is fine; a whole tick late would halve the rate.
        let with_list = list_due && list_traffic.load(Ordering::Relaxed);
        if with_list || network_at.is_none_or(|t| now.duration_since(t) + slack >= net_every) {
            network_at = Some(now);
            net_sample = Arc::new(network.sample());
            working.link = link.collect();
            working.split = traffic(&working.link, &net_sample, packets.collect());
            if network_active.load(Ordering::Relaxed) {
                working.links = Arc::new(links.collect());
            }
        }
        let mut attribution = attribution::Attribution::default();
        if want_procs || want_attr {
            let mut procs = scanner.scan(want_procs);
            for p in &mut procs {
                // The disk counters need the same access right as the sockets.
                let readable = p.disk_read_bps.why() != Some(Why::PermissionDenied);
                (p.net_rx_bps, p.net_tx_bps, p.net_partial) = net_sample.process(p.id(), readable);
            }
            if want_attr {
                attribution = attribution::collect(&procs, sys.total_memory());
                let secs = last_attr.map(|t| now.duration_since(t).as_secs_f64());
                last_attr = Some(now);
                let nvml = gpu_collector.as_ref().and_then(|c| c.nvml());
                attribution.gpu = gpu_attr.sample(&procs, nvml, secs.unwrap_or(f64::MAX));
            }
            if want_procs {
                working.processes = Arc::new(procs);
                working.processes_load = scanner.machine_load();
            }
        }

        let slow = slow_at.elapsed() >= SLOW_REFRESH;
        if slow {
            slow_at = Instant::now();
            cpu_temp_c = cpu_temp.read();
            wifi_state = wifi.collect();
        }

        let summary = system::SystemSummary::collect(
            &sys,
            nets.collect(),
            (cpu_temp_c, cpu_limit),
            wifi_state.clone(),
            disks.collect(),
        );
        let battery = battery::collect();
        // Per-process drain is an estimate (CPU share × measured discharge);
        // only meaningful while actually discharging.
        if want_attr
            && let Some(b) = &battery
            && b.status == battery::Status::Discharging
            && let Some(drain) = b.power_w.get()
        {
            attribution.battery = attribution::estimate_battery(&attribution.cpu, drain);
        }
        let want_sensors = sensors_active.load(Ordering::Relaxed);
        let sensors_due = sensors_at.is_none_or(|t| t.elapsed() >= SLOW_REFRESH);
        let depth = if want_sensors && sensors_due {
            sensors_at = Some(Instant::now());
            gpu::Depth::Sensors
        } else {
            gpu::Depth::Load
        };
        let mut gpus = if want_gpu {
            gpu_collector
                .as_mut()
                .map(|c| c.sample(&network::all_pids, depth))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if want_sensors && !sensors_due {
            keep_sensors(&mut gpus, &working.gpus);
        } else if !want_sensors {
            sensors_at = None;
        }

        if gpu_users_active.load(Ordering::Relaxed) && sensors_due && want_gpu {
            let nvml = gpu_collector.as_ref().and_then(|c| c.nvml());
            working.gpu_users = Arc::new(card_users.sample(&network::all_pids(), nvml));
        }
        if cpu_active.load(Ordering::Relaxed) {
            working.cpu = Arc::new(cpu_info::read(
                summary.per_core.len(),
                (!slow && !working.cpu.info.cores.is_empty()).then(|| working.cpu.info.clone()),
            ));
        }

        push_capped(
            &mut working.history.cpu_total,
            summary.cpu_total,
            HISTORY_LEN,
        );
        if working.history.per_core_cpu.len() != summary.per_core.len() {
            working.history.per_core_cpu = (0..summary.per_core.len())
                .map(|_| VecDeque::with_capacity(HISTORY_LEN))
                .collect();
        }
        for (i, c) in summary.per_core.iter().enumerate() {
            if let Some(q) = working.history.per_core_cpu.get_mut(i) {
                push_capped(q, *c, HISTORY_LEN);
            }
        }
        push_capped(
            &mut working.history.ram_used_pct,
            summary.ram_used_pct,
            HISTORY_LEN,
        );
        let mut net_present: HashSet<String> = HashSet::with_capacity(summary.nets.len());
        for n in &summary.nets {
            net_present.insert(n.name.clone());
            let r = working
                .history
                .net_rx_bps
                .entry(n.name.clone())
                .or_insert_with(|| VecDeque::with_capacity(HISTORY_LEN));
            push_capped(r, n.rx_bps, HISTORY_LEN);
            let w = working
                .history
                .net_tx_bps
                .entry(n.name.clone())
                .or_insert_with(|| VecDeque::with_capacity(HISTORY_LEN));
            push_capped(w, n.tx_bps, HISTORY_LEN);
            if let Some(s) = &n.wifi {
                let q = working
                    .history
                    .wifi_quality
                    .entry(n.name.clone())
                    .or_insert_with(|| VecDeque::with_capacity(HISTORY_LEN));
                push_capped(q, s.quality_pct.get().unwrap_or(f32::NAN), HISTORY_LEN);
            }
        }
        working
            .history
            .net_rx_bps
            .retain(|k, _| net_present.contains(k));
        working
            .history
            .net_tx_bps
            .retain(|k, _| net_present.contains(k));
        working
            .history
            .wifi_quality
            .retain(|k, _| net_present.contains(k));

        let mut present: HashSet<String> = HashSet::with_capacity(summary.disks.len());
        for d in &summary.disks {
            present.insert(d.name.clone());
            let r = working
                .history
                .disk_read_bps
                .entry(d.name.clone())
                .or_insert_with(|| VecDeque::with_capacity(HISTORY_LEN));
            push_capped(r, d.read_bps.get().unwrap_or(f64::NAN), HISTORY_LEN);
            let w = working
                .history
                .disk_write_bps
                .entry(d.name.clone())
                .or_insert_with(|| VecDeque::with_capacity(HISTORY_LEN));
            push_capped(w, d.write_bps.get().unwrap_or(f64::NAN), HISTORY_LEN);
        }
        working
            .history
            .disk_read_bps
            .retain(|k, _| present.contains(k));
        working
            .history
            .disk_write_bps
            .retain(|k, _| present.contains(k));

        if working.history.gpu_util.len() != gpus.len() {
            working.history.gpu_util = (0..gpus.len())
                .map(|_| VecDeque::with_capacity(HISTORY_LEN))
                .collect();
            working.history.gpu_mem_pct = (0..gpus.len())
                .map(|_| VecDeque::with_capacity(HISTORY_LEN))
                .collect();
        }
        for (i, g) in gpus.iter().enumerate() {
            if let Some(q) = working.history.gpu_util.get_mut(i) {
                push_capped(q, g.util_pct.get().unwrap_or(f32::NAN), HISTORY_LEN);
            }
            let mem_pct = g.mem_pct().get().unwrap_or(f32::NAN);
            if let Some(q) = working.history.gpu_mem_pct.get_mut(i) {
                push_capped(q, mem_pct, HISTORY_LEN);
            }
        }

        match &battery {
            Some(b) => {
                push_capped(
                    &mut working.history.battery_pct,
                    b.capacity_pct.get().unwrap_or(f32::NAN),
                    HISTORY_LEN,
                );
                // Signed so each historical sample keeps its direction: the UI
                // colors discharge and charge segments differently.
                let power = b.power_w.get().unwrap_or(f32::NAN);
                let signed = if b.status == battery::Status::Discharging {
                    power
                } else {
                    -power
                };
                push_capped(&mut working.history.battery_power_w, signed, HISTORY_LEN);
            }
            None => {
                working.history.battery_pct.clear();
                working.history.battery_power_w.clear();
            }
        }

        if want_attr {
            push_capped(&mut working.history.attribution, attribution, HISTORY_LEN);
        } else if !working.history.attribution.is_empty() {
            // Feature toggled off — drop accumulated shares so the hover overlay
            // stops surfacing stale attribution.
            working.history.attribution.clear();
        }

        working.system = summary;
        working.gpus = gpus;
        working.network = net_sample.clone();
        working.battery = battery;
        working.offline = matches!(route::out(), Err(Why::NoTarget));
        working.ready = true;
        // Surface the *current* sampling period so plot widgets can label
        // their X axis correctly. Read before the sleep so it reflects the
        // interval just used to space these samples.
        working.sample_interval_ms = refresh_ms
            .load(Ordering::Relaxed)
            .clamp(MIN_REFRESH_MS, MAX_REFRESH_MS);

        // Publish: one Snapshot clone per tick (≈1 Hz at default settings)
        // instead of one per UI frame.
        *out.lock().unwrap() = Arc::new(working.clone());
        // The UI polls the published snapshot on its own Slint timer, so there
        // is no UI handle to wake here — the next poll picks this up.

        let elapsed = now.elapsed();
        let target = Duration::from_millis(
            refresh_ms
                .load(Ordering::Relaxed)
                .clamp(MIN_REFRESH_MS, MAX_REFRESH_MS),
        );
        if elapsed < target {
            // Opening the process page ends the sleep, so that its list is not
            // up to a whole interval late.
            wake.sleep(target - elapsed);
        }
    }
}

/// Carries the last sensor values over to samples taken without them. A card
/// that cannot be read right now keeps its reason instead.
fn keep_sensors(now: &mut [gpu::GpuInfo], before: &[gpu::GpuInfo]) {
    for (n, b) in now.iter_mut().zip(before) {
        if n.address != b.address || n.temp_c.why() != Some(Why::NoBaseline) {
            continue;
        }
        n.temp_c = b.temp_c;
        n.hotspot_c = b.hotspot_c;
        n.mem_temp_c = b.mem_temp_c;
        n.fan_rpm = b.fan_rpm;
        n.fan_pct = b.fan_pct;
        n.power_w = b.power_w;
        n.power_cap_w = b.power_cap_w;
        n.link = b.link;
        n.clock_mhz = b.clock_mhz;
        n.mem_clock_mhz = b.mem_clock_mhz;
    }
}

/// Traffic of the real links by protocol. What runs inside a tunnel is left
/// out: on the link it is the tunnel's own packets.
pub fn traffic(
    link: &[system::NetInfo],
    sample: &network::NetworkSample,
    packets: Option<udp::Packets>,
) -> udp::Split {
    let addresses = route::addresses();
    let on_link: Vec<_> = sample
        .connections
        .iter()
        .filter(|c| !c.same_host)
        .filter(|c| {
            let on = addresses.get(&c.local.ip());
            link.iter().any(|l| on == Some(&l.name))
        })
        .collect();
    let tcp = on_link
        .iter()
        .fold(udp::Rates::default(), |r, c| udp::Rates {
            rx_bps: r.rx_bps + c.rx_wire_bps,
            tx_bps: r.tx_bps + c.tx_wire_bps,
        });
    let (rx, tx) = link
        .iter()
        .fold((0.0, 0.0), |(rx, tx), l| (rx + l.rx_bps, tx + l.tx_bps));
    udp::split(tcp, udp::not_tcp(rx, tx, on_link.into_iter()), packets)
}

fn push_capped<T>(q: &mut VecDeque<T>, v: T, cap: usize) {
    if q.len() == cap {
        q.pop_front();
    }
    q.push_back(v);
}

#[cfg(test)]
#[path = "sampler_tests.rs"]
mod tests;
