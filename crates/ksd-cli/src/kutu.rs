//! `ksd-cli black-box`: the recorder itself, and what is known of it.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use ksd_eylem::service::{Action, Request};
use ksd_kutu::{Error, Stop, UNIT};
use ksd_olcum::reading::Lang;
use ksd_olcum::services::ServiceScope;
use ksd_olcum::tape;
use ksd_teshis::crash::span;

use crate::pick;

#[derive(Debug, PartialEq)]
pub enum Order {
    Record {
        folder: PathBuf,
        /// `None` until it is stopped.
        time: Option<Duration>,
    },
    Status(PathBuf),
    Service(Action),
}

pub fn order(args: &[String]) -> Option<Order> {
    let (what, rest) = args.split_first()?;
    let mut folder = tape::folder();
    let mut time = None;
    let mut rest = rest.iter();
    while let Some(name) = rest.next() {
        let v = rest.next()?;
        match name.as_str() {
            "--klasor" | "--folder" => folder = v.into(),
            "--sure" | "--seconds" => {
                time = Some(Duration::from_secs(v.parse().ok().filter(|s| *s > 0)?))
            }
            _ => return None,
        }
    }
    let plain = args.len() == 1;
    match what.as_str() {
        "calis" | "run" => Some(Order::Record { folder, time }),
        "durum" | "status" if time.is_none() => Some(Order::Status(folder)),
        "baslat" | "start" if plain => Some(Order::Service(Action::Start)),
        "durdur" | "stop" if plain => Some(Order::Service(Action::Stop)),
        "otomatik-ac" | "enable" if plain => Some(Order::Service(Action::Enable)),
        "otomatik-kapat" | "disable" if plain => Some(Order::Service(Action::Disable)),
        _ => None,
    }
}

pub fn run(lang: Lang, order: &Order) -> ExitCode {
    match order {
        Order::Record { folder, time } => {
            let stop = Stop::listen();
            println!(
                "{}: {}",
                pick(lang, "Kara kutu kaydediyor", "The black box records"),
                folder.display()
            );
            let mut left = *time;
            let done = ksd_kutu::record(folder, |wait| {
                let Some(l) = &mut left else {
                    return stop.wait(wait);
                };
                let now = wait.min(*l);
                *l -= now;
                stop.wait(now) || l.is_zero()
            });
            match done {
                Ok(d) => {
                    let (n, file) = (d.samples, d.file.display());
                    println!(
                        "{}: {n}, {file}",
                        pick(lang, "Durduruldu; ölçüm", "Stopped; measurements")
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{}", error(lang, &e));
                    ExitCode::FAILURE
                }
            }
        }
        Order::Status(folder) => status(lang, folder),
        Order::Service(action) => {
            let request = Request {
                name: UNIT.into(),
                scope: ServiceScope::User,
                action: *action,
            };
            println!("{}", request.command_line());
            match request.run() {
                Ok(()) => ExitCode::SUCCESS,
                Err(why) => {
                    eprintln!("{why}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

fn error(lang: Lang, e: &Error) -> String {
    match e {
        Error::Running => pick(
            lang,
            "Bu klasöre yazan bir kaydedici zaten çalışıyor.",
            "A recorder that writes into this folder is running already.",
        )
        .into(),
        Error::Disk(path, e) => format!(
            "{} ({}): {e}",
            pick(
                lang,
                "Kayıt diske yazılamadı",
                "The recording could not be written"
            ),
            path.display()
        ),
    }
}

fn status(lang: Lang, folder: &std::path::Path) -> ExitCode {
    let t = |tr, en| pick(lang, tr, en);
    let runs = ksd_kutu::running(folder);
    println!(
        "{}: {}",
        t("Kara kutu", "Black box"),
        if runs {
            t("çalışıyor", "running")
        } else {
            t("kapalı", "off")
        }
    );
    println!("{}: {}", t("Klasör", "Folder"), folder.display());
    let (files, all) = match (tape::files(folder), tape::all(folder)) {
        (Ok(f), Ok(a)) => (f, a),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let size: u64 = files.iter().map(|f| f.1).sum();
    println!(
        "{}: {} ({:.1} MB)",
        t("Kayıt dosyası", "Recordings"),
        files.len(),
        size as f64 / 1e6
    );
    let (tapes, lost) = all;
    if lost > 0 {
        println!("{}: {lost}", t("Okunamayan dosya", "Files not readable"));
    }
    for tape in tapes.iter().rev().take(10) {
        let end = match tape.ended {
            Some(_) => t("düzgün durduruldu", "stopped in order"),
            None if runs && tape.head.boot == ksd_olcum::faults::current_boot() => {
                t("sürüyor ya da yarıda kaldı", "running or cut short")
            }
            None => t("yarıda kaldı", "cut short"),
        };
        println!(
            "  {}  {:.8}  {}: {}, {}: {}, {}: {}, {end}",
            ksd_teshis::incidents::moment(tape.head.at),
            tape.head.boot,
            t("süre", "time"),
            span(lang, (tape.last() - tape.head.up).max(0.0)),
            t("ölçüm", "measurements"),
            tape.samples.len(),
            t("çekirdek olayı", "kernel events"),
            tape.events.len(),
        );
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
#[path = "kutu_tests.rs"]
mod tests;
