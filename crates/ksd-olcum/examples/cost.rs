//! CPU time of every collector, in microseconds per call.
use std::time::Duration;
fn cpu() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` is a valid timespec for the call to fill in.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    t.tv_sec as f64 * 1e6 + t.tv_nsec as f64 / 1e3
}
fn m(name: &str, mut f: impl FnMut()) {
    for _ in 0..3 {
        f();
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut v: Vec<f64> = (0..20)
        .map(|_| {
            std::thread::sleep(Duration::from_millis(100));
            let a = cpu();
            f();
            cpu() - a
        })
        .collect();
    v.sort_by(f64::total_cmp);
    println!(
        "{name:<16} median {:>7.0} us  worst {:>7.0} us",
        v[10], v[19]
    );
}
fn main() {
    use ksd_olcum::*;
    let mut s = sysinfo::System::new();
    m("sysinfo cpu", || s.refresh_cpu_usage());
    m("sysinfo memory", || {
        s.refresh_memory_specifics(sysinfo::MemoryRefreshKind::everything())
    });
    let mut i = interfaces::Interfaces::default();
    m("interfaces", || {
        i.collect();
    });
    let mut d = disks::DiskCollector::default();
    m("disks", || {
        d.collect();
    });
    let mut n = network::NetworkCollector::new();
    m("sockets", || {
        n.sample();
    });
    let mut p = udp::PacketCounter::default();
    m("packets", || {
        p.collect();
    });
    m("addresses", || {
        route::addresses();
    });
    let mut l = links::Links::default();
    m("links", || {
        l.collect();
    });
    let mut w = wifi::WifiCollector::new();
    m("wifi", || {
        w.collect();
    });
    m("battery", || {
        battery::collect();
    });
    let mut g = gpu::GpuCollector::init();
    m("gpu load", || {
        g.sample(&network::all_pids, gpu::Depth::Load);
    });
    m("gpu sensors", || {
        g.sample(&network::all_pids, gpu::Depth::Sensors);
    });
    let mut u = gpu_users::GpuUsers::default();
    m("gpu users", || {
        u.sample(&network::all_pids(), None);
    });
    let c = cpu_info::read(16, None);
    m("cpu quick", || {
        cpu_info::read(16, Some(c.info.clone()));
    });
    m("cpu full", || {
        cpu_info::read(16, None);
    });
    let t = cpu_temp::CpuTemp::find();
    m("cpu heat", || {
        t.read();
    });
    let mut sc = processes::ProcessScanner::new();
    m("processes", || {
        sc.scan(true);
    });
    let temp = t.read();
    m("summary", || {
        system::SystemSummary::collect(&s, vec![], (temp, None), Default::default(), vec![]);
    });
}
