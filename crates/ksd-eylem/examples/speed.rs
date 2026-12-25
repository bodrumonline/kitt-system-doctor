//! The window's speed test on the command line, for a test line of one's own:
//! `speed http://10.99.0.2:8080 40000000`

use std::sync::atomic::AtomicBool;

use ksd_eylem::speed::{Direction, Plan, run};

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(server), Some(Ok(bytes))) = (args.next(), args.next().map(|b| b.parse())) else {
        eprintln!("speed SERVER BYTES");
        return;
    };
    match run(&Plan { server, bytes }, &AtomicBool::new(false)) {
        Ok(o) => {
            println!("idle {:?}", o.idle.server.map(|l| l.median_ms));
            for (name, d) in [("down", o.down), ("up", o.up)] {
                show(name, &d);
            }
        }
        Err(e) => eprintln!("{e:?}"),
    }
}

fn show(name: &str, d: &Direction) {
    let mbit = d.bps.map(|b| b * 8.0 / 1e6);
    let delay = d.delays.server.map(|l| (l.median_ms, l.max_ms));
    println!(
        "{name} {mbit:.2?} Mbit/s, delay {delay:.1?} ms, {} bytes in {:.1} s",
        d.bytes, d.secs
    );
}
