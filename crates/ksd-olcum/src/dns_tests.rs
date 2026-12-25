use std::thread;

use super::*;

const LIMIT: Duration = Duration::from_millis(200);

#[test]
fn reads_name_servers_only() {
    let s = "# not\nnameserver 192.0.2.1\nsearch example.org\nnameserver 2001:db8::1\n";
    assert_eq!(
        parse_servers(s),
        [
            "192.0.2.1".parse::<IpAddr>().unwrap(),
            "2001:db8::1".parse().unwrap()
        ]
    );
}

/// Answers every query after `delay`, dropping the first `drop`.
fn server(delay: Duration, drop: u32, code: u8) -> SocketAddr {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    let at = s.local_addr().unwrap();
    thread::spawn(move || {
        let mut buf = [0u8; 512];
        for n in 0.. {
            let Ok((len, from)) = s.recv_from(&mut buf) else {
                return;
            };
            if n >= drop {
                thread::sleep(delay);
                buf[3] = code;
                let _ = s.send_to(&buf[..len.max(12)], from);
            }
        }
    });
    at
}

#[test]
fn measures_the_response_time() {
    let r = ask_at(server(Duration::from_millis(20), 0, 0), 3, LIMIT).unwrap();
    assert_eq!((r.answered, r.refused), (3, 0));
    assert!((20.0..60.0).contains(&r.median_ms.unwrap()), "{r:?}");
}

#[test]
fn counts_silence_and_errors_separately() {
    let r = ask_at(server(Duration::ZERO, 1, 2), 3, LIMIT).unwrap();
    assert_eq!((r.answered, r.refused), (2, 2));
}

#[test]
fn no_answer_has_no_time() {
    let r = ask_at(server(Duration::ZERO, 9, 0), 2, Duration::from_millis(30)).unwrap();
    assert_eq!((r.answered, r.median_ms), (0, None));
}

#[test]
fn this_machine_has_a_name() {
    // From /etc/hosts, so nothing is asked outside.
    let name = name_of(IpAddr::from([127, 0, 0, 1]));
    assert!(name.is_none_or(|n| n.contains("localhost")));
}
