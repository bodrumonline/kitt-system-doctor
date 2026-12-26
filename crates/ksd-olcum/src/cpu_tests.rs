use super::*;

#[test]
fn waiting_for_the_disk_is_not_load() {
    let a = parse("cpu  9 9 9 9\ncpu0 100 0 0 100 0 0 0 0 0 0\ncpu1 0 0 0 0 0 0 0 0 0 0\nintr 5\n");
    let b =
        parse("cpu  9 9 9 9\ncpu0 125 0 0 150 25 0 0 0 0 0\ncpu1 90 0 5 5 0 0 0 0 0 0\nintr 6\n");
    assert_eq!(b.since(&a), [25.0, 95.0]);
}

/// The share is compared with what the kernel gave the thread, as other work on
/// the computer may leave it less than a whole core.
#[test]
fn sees_a_busy_thread() {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s = stop.clone();
    let worker = thread::spawn(move || {
        let ran = || {
            let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
            let ns = text.split(' ').next().unwrap();
            ns.parse::<f64>().unwrap() / 1e9
        };
        let (began, before) = (std::time::Instant::now(), ran());
        while !s.load(std::sync::atomic::Ordering::Relaxed) {
            std::hint::spin_loop();
        }
        100.0 * (ran() - before) / began.elapsed().as_secs_f64()
    });
    let load = busiest_thread(std::process::id(), Duration::from_millis(400));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let given = worker.join().unwrap() as f32;
    assert!(load.unwrap() > given / 2.0, "{load:?} of {given}");
}
