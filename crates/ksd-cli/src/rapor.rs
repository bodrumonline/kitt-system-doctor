//! `rapor` / `report`: writes a report to a file or to the terminal.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use ksd_olcum::reading::Lang;
use ksd_rapor::build::{self, Area, Choice};
use ksd_rapor::doc::{Doc, Kind};
use ksd_rapor::gather::{self, Plan, Progress, Stop};
use ksd_rapor::privacy::Identity;
use ksd_rapor::read::Wrong;
use ksd_rapor::save;
use ksd_rapor::write::{self, Format};

use crate::pick;

#[derive(Debug, PartialEq)]
pub struct Order {
    kind: Kind,
    areas: Vec<Area>,
    format: Option<Format>,
    seconds: Option<u32>,
    log_hours: u32,
    latency: bool,
    anonymous: bool,
    for_ai: bool,
    file: Option<PathBuf>,
    compare: Option<(PathBuf, PathBuf)>,
}

impl Order {
    /// As asked for, or by the name of the file.
    fn format(&self) -> Option<Format> {
        let named = || Format::from_extension(self.file.as_ref()?.extension()?.to_str()?);
        self.format.or_else(named)
    }
}

pub fn order(args: &[String]) -> Option<Order> {
    let mut o = Order {
        kind: Kind::Full,
        areas: vec![],
        format: None,
        seconds: None,
        log_hours: 24,
        latency: false,
        anonymous: true,
        for_ai: false,
        file: None,
        compare: None,
    };
    let mut args = args.iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tur" | "--kind" => {
                o.kind = match args.next()?.as_str() {
                    "tam" | "full" => Kind::Full,
                    "sorunlar" | "problems" => Kind::Problems,
                    "ag" | "network" => Kind::Network,
                    "donanim" | "hardware" => Kind::Hardware,
                    "hatalar" | "errors" => Kind::Errors,
                    "cokus" | "crash" => Kind::Crash,
                    "surecler" | "software" => Kind::Software,
                    _ => return None,
                }
            }
            "--bolumler" | "--sections" => {
                o.kind = Kind::Custom;
                o.areas = (args.next()?.split(','))
                    .map(|s| Area::ALL.into_iter().find(|a| a.id() == s))
                    .collect::<Option<_>>()?;
            }
            "--bicim" | "--format" => o.format = Some(Format::from_extension(args.next()?)?),
            "--sure" | "--seconds" => {
                let s = args.next()?.parse().ok()?;
                o.seconds = Some(s).filter(|s| (gather::BRIEF..=600).contains(s));
                o.seconds?;
            }
            "--gunluk" | "--log" => {
                o.log_hours = args.next()?.parse().ok()?;
                if !(1..=24 * 90).contains(&o.log_hours) {
                    return None;
                }
            }
            "--gecikme" | "--latency" => o.latency = true,
            "--anonim-degil" | "--not-anonymous" => o.anonymous = false,
            "--yapay-zeka" | "--for-ai" => o.for_ai = true,
            "--dosya" | "--file" => o.file = Some(args.next()?.into()),
            "--karsilastir" | "--compare" => {
                o.compare = Some((args.next()?.into(), args.next()?.into()));
            }
            _ => return None,
        }
    }
    // The request and the report are one text to paste.
    if o.for_ai
        && o.format()
            .is_some_and(|f| !matches!(f, Format::Markdown | Format::Text))
    {
        return None;
    }
    Some(o)
}

pub fn run(l: Lang, o: &Order) -> ExitCode {
    let t = |tr, en| pick(l, tr, en);
    let format = o.format().unwrap_or(if o.file.is_some() {
        Format::Text
    } else {
        Format::Markdown
    });
    let binary = matches!(format, Format::Pdf | Format::Xlsx);
    if binary && o.file.is_none() && std::io::stdout().is_terminal() {
        eprintln!(
            "{}",
            t(
                "Bu biçim için --dosya ile bir dosya adı verin.",
                "Name a file with --file for this format."
            )
        );
        return ExitCode::from(2);
    }
    let doc = match make(l, o) {
        Ok(d) => d,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let data = if o.for_ai {
        write::for_ai(&doc).into_bytes()
    } else {
        write::write(&doc, format)
    };
    let done = match &o.file {
        Some(f) => save::create(f, &data),
        None => std::io::stdout().write_all(&data),
    };
    match (done, &o.file) {
        (Ok(()), Some(f)) => eprintln!("{}: {}", t("Kaydedildi", "Saved"), f.display()),
        (Ok(()), None) => {}
        (Err(e), _) => {
            eprintln!("{}: {e}", t("Yazılamadı", "Could not be written"));
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn make(l: Lang, o: &Order) -> Result<Doc, String> {
    let t = |tr, en| pick(l, tr, en);
    if let Some((a, b)) = &o.compare {
        let load = |p: &PathBuf| {
            save::load(p).map_err(|why| format!("{}: {}", p.display(), wrong(l, why)))
        };
        let (a, b) = (load(a)?, load(b)?);
        let identity = Identity::read(vec![]);
        return Ok(ksd_rapor::compare::compare(
            &a,
            &b,
            l,
            o.anonymous,
            &identity,
        ));
    }
    let seconds = o.seconds.unwrap_or(gather::BRIEF);
    eprintln!(
        "{} ({seconds} {})",
        t("Ölçülüyor…", "Measuring…"),
        t("sn", "s")
    );
    let plan = Plan {
        seconds: Some(seconds),
        latency: o.latency,
        log_secs: f64::from(o.log_hours) * 3600.0,
        gpu: true,
        window: None,
    };
    let raw = gather::gather(plan, &Progress::default()).map_err(|stop| {
        match stop {
            Stop::Cancelled => t("İptal edildi.", "Cancelled."),
            Stop::Slept => t(
                "Bilgisayar ölçüm sırasında uyudu; rapor oluşturulmadı.",
                "The computer slept during the measurement; no report was made.",
            ),
        }
        .to_string()
    })?;
    let choice = Choice {
        kind: o.kind,
        areas: o.areas.clone(),
        lang: l,
        anonymous: o.anonymous,
    };
    Ok(build::build(&raw, &choice))
}

fn wrong(l: Lang, why: Wrong) -> &'static str {
    ksd_rapor::read::explain(l, why)
}

#[cfg(test)]
#[path = "rapor_tests.rs"]
mod tests;
