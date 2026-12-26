//! `plan`: checks a repair plan and shows what it would do here. Applying is
//! left to the window, where every step is chosen and approved.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ksd_cozum::catalog::Risk;
use ksd_cozum::engine::{Preview, Reversal};
use ksd_cozum::plan::{self, Step};
use ksd_cozum::schema;
use ksd_cozum_linux::{Refused, SECONDS, Session};
use ksd_olcum::reading::Lang;
use ksd_rapor::gather::Progress;
use ksd_rapor::save;

use crate::pick;

#[derive(Debug, PartialEq)]
pub enum Order {
    /// `-` reads from the input.
    Check(PathBuf),
    Schema,
    Example,
    Request {
        anonymous: bool,
        file: Option<PathBuf>,
    },
}

pub fn order(args: &[String]) -> Option<Order> {
    let (first, rest) = args.split_first()?;
    let alone = |o| rest.is_empty().then_some(o);
    match first.as_str() {
        "--sema" | "--schema" => alone(Order::Schema),
        "--ornek" | "--example" => alone(Order::Example),
        "--talep" | "--request" => {
            let (mut anonymous, mut file) = (true, None);
            let mut rest = rest.iter();
            while let Some(a) = rest.next() {
                match a.as_str() {
                    "--anonim-degil" | "--not-anonymous" => anonymous = false,
                    "--dosya" | "--file" => file = Some(rest.next()?.into()),
                    _ => return None,
                }
            }
            Some(Order::Request { anonymous, file })
        }
        a if a.starts_with("--") => None,
        a => alone(Order::Check(a.into())),
    }
}

pub fn run(l: Lang, o: &Order) -> ExitCode {
    match o {
        Order::Check(file) => check(l, file),
        Order::Schema => put(l, None, &schema::text(&schema::repair())),
        Order::Example => put(l, None, schema::EXAMPLE),
        Order::Request { anonymous, file } => request(l, *anonymous, file.as_deref()),
    }
}

fn put(l: Lang, file: Option<&Path>, text: &str) -> ExitCode {
    let done = match file {
        Some(f) => save::create(f, text.as_bytes()),
        None => std::io::stdout().write_all(text.as_bytes()),
    };
    if let Err(e) = done {
        eprintln!("{}: {e}", pick(l, "Yazılamadı", "Could not be written"));
        return ExitCode::FAILURE;
    }
    if let Some(f) = file {
        eprintln!("{}: {}", pick(l, "Kaydedildi", "Saved"), f.display());
    }
    ExitCode::SUCCESS
}

fn measuring(l: Lang) {
    eprintln!(
        "{} ({SECONDS} {})",
        pick(l, "Ölçülüyor…", "Measuring…"),
        pick(l, "sn", "s")
    );
}

fn request(l: Lang, anonymous: bool, file: Option<&Path>) -> ExitCode {
    measuring(l);
    match ksd_cozum_linux::request(l, anonymous, &Progress::default()) {
        Ok(Some(text)) => put(l, file, &text),
        Ok(None) => {
            eprintln!(
                "{}",
                pick(
                    l,
                    "Bu bilgisayarda bir planın kullanabileceği hedef bulunamadı.",
                    "No target a plan could use was found on this computer."
                )
            );
            ExitCode::FAILURE
        }
        Err(stop) => refused(l, stop.into()),
    }
}

fn refused(l: Lang, why: Refused) -> ExitCode {
    let t = |tr, en| pick(l, tr, en);
    match why {
        Refused::Faults(f) => {
            eprintln!("{}", t("Geçerli bir plan değil:", "Not a valid plan:"));
            for line in f.lines(l == Lang::Tr) {
                eprintln!("  {line}");
            }
            return ExitCode::from(2);
        }
        Refused::NoFile => {
            eprintln!("{}", t("Bu bir dosya değil.", "This is not a file."));
            return ExitCode::from(2);
        }
        Refused::Unreadable(e) => {
            eprintln!("{}: {e}", t("Dosya okunamadı", "The file cannot be read"));
            return ExitCode::from(2);
        }
        Refused::Cancelled => eprintln!("{}", t("İptal edildi.", "Cancelled.")),
        Refused::Slept => eprintln!(
            "{}",
            t(
                "Bilgisayar ölçüm sırasında uyudu; yeniden deneyin.",
                "The computer slept during the measurement; try again."
            )
        ),
    }
    ExitCode::FAILURE
}

fn check(l: Lang, file: &Path) -> ExitCode {
    let read = if file == Path::new("-") {
        let mut data = Vec::new();
        match (std::io::stdin().take(plan::LARGEST as u64 + 1)).read_to_end(&mut data) {
            Ok(_) => ksd_cozum_linux::read(&data),
            Err(e) => Err(Refused::Unreadable(e.to_string())),
        }
    } else {
        ksd_cozum_linux::load(file)
    };
    let plan = match read {
        Ok(p) => p,
        Err(why) => return refused(l, why),
    };
    measuring(l);
    let s = match Session::prepare(plan, l, true, &Progress::default()) {
        Ok(s) => s,
        Err(why) => return refused(l, why),
    };
    let tr = l == Lang::Tr;
    println!("{}\n{}\n", s.plan.title, s.plan.summary);
    for n in &s.notices {
        println!("! {}", n.text.get(tr));
    }
    for (i, (step, p)) in s.plan.steps.iter().zip(&s.previews).enumerate() {
        println!("{}. {}", i + 1, describe(l, step, p));
    }
    println!(
        "{}",
        pick(
            l,
            "Hiçbir şey değiştirilmedi. Adımları Çözüm Merkezi'nde seçip onaylayabilirsiniz.",
            "Nothing was changed. You can choose and approve steps in the Repair Center."
        )
    );
    if s.previews.iter().all(|p| p.blocked.is_none()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn describe(l: Lang, step: &Step, p: &Preview) -> String {
    let t = |tr, en| pick(l, tr, en);
    let tr = l == Lang::Tr;
    let mut out = step.action.title().get(tr).to_string();
    if !p.target.is_empty() {
        out += &format!(" · {}", p.target);
    }
    out.push('\n');
    let mut add = |label: &str, text: &str| {
        if !text.is_empty() {
            out += &format!("   {label}: {text}\n");
        }
    };
    add(t("Amaç", "Purpose"), &step.purpose);
    if let Some(why) = &p.blocked {
        add(t("Uygulanamaz", "Cannot be used"), why.get(tr));
        return out;
    }
    add("Risk", p.risk.text().get(tr));
    if let Some(said) = step.claimed.filter(|c| *c < p.risk && *c != Risk::None) {
        add(
            t("Planın söylediği risk", "Risk the plan names"),
            said.text().get(tr),
        );
    }
    if p.admin {
        add(
            t("Yönetici yetkisi", "Administrator"),
            t("gerekli", "needed"),
        );
    }
    if step.action.changes() {
        let change = format!("{} → {}", p.before.get(tr), p.after.get(tr));
        add(t("Değişiklik", "Change"), &change);
    }
    for e in &p.effects {
        add(t("Etki", "Effect"), e.text.get(tr));
    }
    add(t("Komut", "Command"), &p.command.replace('\n', "\n      "));
    match &p.reversal {
        Reversal::NotNeeded => {}
        Reversal::Possible(how) => add(t("Geri alma", "Undoing"), how.get(tr)),
        Reversal::Impossible(why) => add(t("Geri alınamaz", "Cannot be undone"), why.get(tr)),
    }
    out
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
