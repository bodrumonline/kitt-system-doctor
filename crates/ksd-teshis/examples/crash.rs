//! Prints the analysis of earlier starts from the log of this computer:
//! `cargo run --release -p ksd-teshis --example crash -- en`

use std::time::Instant;

use ksd_teshis::crash;
use ksd_teshis::text::{Lang, Text};

fn main() {
    let l = match std::env::args().nth(1).as_deref() {
        Some("en") => Lang::En,
        _ => Lang::Tr,
    };
    let started = Instant::now();
    let input = crash::read();
    let read = started.elapsed();
    let a = crash::analyse(input);
    println!("read {read:.2?}, all {:.2?}", started.elapsed());
    let list = |head: &str, all: &[Text]| {
        for t in all {
            println!("    {head} {}", t.get(l));
        }
    };
    list("limit:", &a.limits);
    for s in &a.sessions {
        println!(
            "\n{} {} – {} · {} · {} · {:?}",
            &s.boot[..8],
            crash::short(s.first),
            crash::short(s.last),
            crash::span(l, s.ran),
            s.ended.text().get(l),
            s.counts
        );
        if !s.ended.is_crash() {
            continue;
        }
        list("+", &s.proof);
        list("?", &s.open);
        for g in &s.gear {
            println!(
                "    device {} {} · {} · today {:?} · below {:?}",
                g.hardware.address,
                g.hardware.name,
                crash::role(g.role).get(l),
                g.today,
                g.below
            );
        }
        for x in &s.steps {
            println!(
                "    -{:<12} {} · {} · {:?} {:?} ×{} · {}",
                crash::span(l, x.apart),
                x.title.get(l),
                x.subject,
                x.level,
                x.outcome,
                x.records,
                x.text
            );
        }
        println!(
            "    more {}, after {}, tail {}",
            s.more,
            s.after.len(),
            s.tail.len()
        );
        for x in &s.suspects {
            println!(
                "    > {} · {} · {}",
                x.title.get(l),
                x.subject,
                x.certainty.text(l)
            );
            list("      for:", &x.reasons);
            list("      against:", &x.doubts);
        }
    }
    for c in &a.common {
        println!(
            "common: {} · {} · {}/{} crashes in the last hour, {} at all, {}/{} orderly",
            c.title.get(l),
            c.subject,
            c.near,
            a.crashes,
            c.crashes,
            c.orderly,
            a.orderly
        );
    }
}
