//! Prints the incidents of the last days from the log of this computer:
//! `cargo run --release -p ksd-teshis --example incidents -- 7 en`

use std::time::Instant;

use ksd_olcum::{faults, journal, records, services};
use ksd_teshis::incidents;
use ksd_teshis::text::Lang;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let days: f64 = args.first().and_then(|d| d.parse().ok()).unwrap_or(7.0);
    let l = if args.iter().any(|a| a == "en") {
        Lang::En
    } else {
        Lang::Tr
    };
    let (now, started) = (journal::now(), Instant::now());
    let log = records::read(now - days * 86_400.0).unwrap_or_default();
    let read = started.elapsed();
    let all = incidents::find(
        &log,
        &faults::find(&log),
        &services::list(),
        &records::present(),
        now,
    );
    println!(
        "{} records, {} incidents; read {read:.2?}, all {:.2?}",
        log.records.len(),
        all.len(),
        started.elapsed()
    );
    for i in &all {
        let minor = if i.minor { "minor · " } else { "" };
        println!(
            "\n[{minor}{} · {}] {}",
            i.state.text(l),
            i.area.text(l),
            i.problem.get(l)
        );
        for (label, lines) in i.parts(l) {
            for line in lines {
                println!("  {label:<14} {line}");
            }
        }
    }
}
