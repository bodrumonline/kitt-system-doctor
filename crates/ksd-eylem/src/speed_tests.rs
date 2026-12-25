use super::*;

fn plan(server: &str) -> Plan {
    Plan {
        server: server.into(),
        bytes: 25_000_000,
    }
}

#[test]
fn only_plain_web_addresses_are_used() {
    assert!(plan(SERVER).is_valid());
    assert!(plan("http://127.0.0.1:8080").is_valid());
    for bad in [
        "",
        "ftp://x",
        "https://",
        "--output=/x",
        "https://a b",
        "file:///etc",
    ] {
        assert!(!plan(bad).is_valid(), "{bad}");
    }
    assert_eq!(plan("https://a.example/x").host(), "a.example");
    let p = plan(SERVER);
    assert_eq!(p.down() + p.up(), p.bytes);
}

#[test]
fn the_slow_start_and_the_tail_do_not_count() {
    // One second of nothing, then 100 bytes per second, then a slow tail.
    let mut seen = vec![(0.0, 0), (1.0, 0)];
    seen.extend((1..=95).map(|i| (1.0 + f64::from(i) / 10.0, 10 * i as u64)));
    seen.push((60.0, 1000));
    let r = steady_rate(&seen).unwrap();
    assert!((r - 100.0).abs() < 2.0, "{r}");
    assert_eq!(steady_rate(&[(0.0, 0), (3.0, 0)]), None);
}

#[test]
fn a_transfer_too_short_for_a_middle_still_has_a_rate() {
    assert_eq!(
        steady_rate(&[(0.0, 0), (0.5, 0), (0.52, 1000)]).map(f64::round),
        Some(50_000.0)
    );
}

#[test]
fn uploads_add_up_over_the_time_they_share() {
    let d = sent(&[
        "1000 0.1 1.1".into(),
        "1000 0.2 2.1".into(),
        "0 0 0".into(),
        "".into(),
    ]);
    assert_eq!((d.bytes, d.bps), (2000, Some(1000.0)));
    assert_eq!(sent(&["0 0.0 5.0".into()]).bps, None);
}

#[test]
fn only_the_ports_of_the_test_count_as_arrived() {
    let mut a = Arrived::new();
    a.seen = (1..=50)
        .map(|i| {
            let t = f64::from(i) / 5.0;
            (
                t,
                HashMap::from([(1000, t * 600.0), (1001, t * 400.0), (22, t * 9e6)]),
            )
        })
        .collect();
    let d = a.of(&[1000, 1001]);
    assert_eq!((d.bytes, d.secs), (10_000, 10.0));
    assert!((d.bps.unwrap() - 1000.0).abs() < 1.0, "{d:?}");
    assert_eq!(a.of(&[]).bps, None);
}

/// Hands out bytes no faster than `per_sec`, shared by all connections.
struct Tap {
    per_sec: f64,
    given: AtomicU64,
    since: std::sync::OnceLock<Instant>,
}

impl Tap {
    fn new(per_sec: f64) -> Self {
        Self {
            per_sec,
            given: AtomicU64::new(0),
            since: std::sync::OnceLock::new(),
        }
    }

    fn take(&self, bytes: usize) {
        let since = self.since.get_or_init(Instant::now);
        let all = self.given.fetch_add(bytes as u64, Ordering::Relaxed) + bytes as u64;
        let due = Duration::from_secs_f64(all as f64 / self.per_sec);
        thread::sleep(due.saturating_sub(since.elapsed()));
    }
}

/// A web server on this machine with known speeds; nothing leaves it.
fn serve(down: f64, up: f64) -> String {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let taps = Arc::new((Tap::new(down), Tap::new(up)));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let taps = taps.clone();
            thread::spawn(move || {
                let mut from = BufReader::new(stream.try_clone().unwrap());
                let mut to = stream;
                let (mut request, mut length) = (String::new(), 0usize);
                from.read_line(&mut request).unwrap();
                loop {
                    let mut line = String::new();
                    from.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut block = [0u8; 4096];
                if let Some((_, n)) = request.split_once("bytes=") {
                    let mut left: usize = n.split(' ').next().unwrap().parse().unwrap();
                    let _ = write!(to, "HTTP/1.1 200 OK\r\nContent-Length: {left}\r\n\r\n");
                    while left > 0 {
                        let n = left.min(block.len());
                        taps.0.take(n);
                        if to.write_all(&block[..n]).is_err() {
                            return;
                        }
                        left -= n;
                    }
                } else {
                    while length > 0 {
                        let n = from.read(&mut block).unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        taps.1.take(n);
                        length -= n;
                    }
                    let _ = write!(to, "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
                }
            });
        }
    });
    address
}

#[test]
fn a_line_of_known_speed_is_measured_right() {
    let (down, up) = (4e6, 1e6);
    let plan = Plan {
        server: serve(down, up),
        bytes: 5_000_000,
    };
    let got = match run(&plan, &AtomicBool::new(false)) {
        Ok(o) => o,
        Err(Failure::Missing) => return,
        Err(e) => panic!("{e:?}"),
    };
    let near = |got: Option<f64>, real: f64| got.is_some_and(|g| (g / real - 1.0).abs() < 0.1);
    assert!(near(got.down.bps, down), "{got:?}");
    assert!(near(got.up.bps, up), "{got:?}");
    assert_eq!((got.down.bytes, got.up.bytes), (plan.down(), plan.up()));
}

#[test]
fn a_test_that_is_stopped_ends_at_once() {
    let plan = Plan {
        server: serve(1e5, 1e5),
        bytes: 5_000_000,
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let soon = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1800));
        soon.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let r = run(&plan, &cancel);
    assert!(matches!(r, Err(Failure::Cancelled | Failure::Missing)));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_silent_server_gives_no_speed() {
    let plan = plan("http://127.0.0.1:1");
    let r = run(&plan, &AtomicBool::new(false));
    assert!(matches!(r, Err(Failure::NoAnswer | Failure::Missing)));
}

#[test]
fn a_server_that_refuses_gives_no_speed() {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let mut from = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while from.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let mut to = stream;
                let _ = write!(to, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                let _ = std::io::copy(&mut from, &mut std::io::sink());
            });
        }
    });
    let r = run(&plan(&address), &AtomicBool::new(false));
    assert!(
        matches!(r, Err(Failure::NoAnswer | Failure::Missing)),
        "{r:?}"
    );
}
