use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use ksd_olcum::processes::ProcessScanner;
use ksd_olcum::reading::Lang;
use ksd_olcum::{journal, run, udp};
use ksd_teshis::observe::parse_speed;
use ksd_teshis::{Options, Symptom, diagnose, observe};

use crate::{mbit, pick};

/// `None` when an option is unknown or its value makes no sense.
pub fn options(args: &[String]) -> Option<Options> {
    let mut o = Options::default();
    let mut args = args.iter();
    while let Some(name) = args.next() {
        let value = args.next()?;
        match name.as_str() {
            "--belirti" | "--symptom" => {
                o.symptom = match value.as_str() {
                    "internet" => Symptom::SlowInternet,
                    "fare" | "mouse" => Symptom::MouseLost,
                    "donma" | "freeze" => Symptom::Freeze,
                    _ => return None,
                }
            }
            "--saat" | "--time" => o.period = Some(journal::parse_period(value)?),
            "--hiz-testi-inen" | "--speed-down" => {
                o.speed_test.down_bps = Some(parse_speed(value)?);
            }
            "--hiz-testi-giden" | "--speed-up" => {
                o.speed_test.up_bps = Some(parse_speed(value)?);
            }
            "--sure" | "--seconds" => {
                o.seconds = value.parse().ok().filter(|s| (2..=120).contains(s))?;
            }
            "--hedef" | "--target" => o.target = Some(value.parse().ok()?),
            _ => return None,
        }
    }
    Some(o)
}

pub fn run(lang: Lang, o: &Options) -> ExitCode {
    eprintln!("{}", pick(lang, "Ölçülüyor…", "Measuring…"));
    // Ctrl+C ends the whole process, so nothing here needs to be cancelled.
    let Some(e) = observe(o, &AtomicBool::new(false)) else {
        return ExitCode::FAILURE;
    };
    println!("{}", diagnose(&e).to_text(lang));
    ExitCode::SUCCESS
}

pub fn udp(lang: Lang, seconds: u32) -> ExitCode {
    // SAFETY: no arguments, cannot fail.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!(
            "{}\n  sudo {} udp {seconds}",
            pick(
                lang,
                "Çekirdek UDP baytlarını süreç bazında yalnızca yöneticiye saydırır. Şu komutu kendiniz çalıştırın; süre bitince sayaç kendiliğinden kalkar:",
                "The kernel lets only an administrator count UDP bytes by process. Run this yourself; the counter removes itself when the time is up:"
            ),
            std::env::current_exe().map_or("ksd-cli".into(), |p| p.display().to_string()),
        );
        return ExitCode::FAILURE;
    }
    let (program, args) = udp::counter_command(seconds);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let limit = Duration::from_secs(u64::from(seconds) + 20);
    let json = match run::output(program, &args, limit) {
        Ok(j) => j,
        Err(why) => {
            eprintln!("{program}: {}", why.text(lang));
            return ExitCode::FAILURE;
        }
    };
    let procs = ProcessScanner::new().scan(false);
    let mut rows: Vec<_> = udp::parse_counter(&json).into_iter().collect();
    rows.sort_by_key(|(_, (rx, tx))| std::cmp::Reverse(rx + tx));
    if rows.is_empty() {
        println!(
            "{}",
            pick(
                lang,
                "Bu sürede UDP trafiği görülmedi.",
                "No UDP traffic in this time."
            )
        );
    }
    for (pid, (rx, tx)) in rows {
        let name = procs.iter().find(|p| p.pid == pid).map_or("?", |p| &p.name);
        let rate = |b: u64| mbit(b as f64 / f64::from(seconds));
        println!("  ↓ {:>14}  ↑ {:>14}  {name} ({pid})", rate(rx), rate(tx));
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
#[path = "teshis_tests.rs"]
mod tests;
