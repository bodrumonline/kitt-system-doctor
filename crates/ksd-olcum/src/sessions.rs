//! The starts of the system the log still has, and what a crash may have left
//! outside of it.

use std::fs;
use std::path::Path;

use crate::faults;
use crate::journal;
use crate::reading::Why;

/// One start, as systemd lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub boot: String,
    /// Times of its first and last record; older versions of systemd tell them
    /// only as text in the local time.
    pub span: Option<(f64, f64)>,
}

/// Oldest first; the present one is the last.
pub fn list() -> Result<Vec<Session>, Why> {
    let text = journal::query(&["--list-boots", "-o", "json"])?;
    let all = parse(&text);
    if all.is_empty() {
        return Err(Why::PermissionDenied);
    }
    Ok(all)
}

fn parse(text: &str) -> Vec<Session> {
    if text.trim_start().starts_with('[') {
        // Flat objects with fixed keys, so the braces are enough.
        return (text.split('}'))
            .filter_map(|entry| {
                let value = |key: &str| {
                    let (_, rest) = entry.split_once(&format!("\"{key}\":"))?;
                    Some(rest.split(',').next()?.trim().trim_matches('"'))
                };
                let at = |key: &str| Some(value(key)?.parse::<f64>().ok()? / 1e6);
                Some(Session {
                    boot: value("boot_id").filter(|b| faults::is_boot(b))?.into(),
                    span: at("first_entry").zip(at("last_entry")),
                })
            })
            .collect();
    }
    (text.lines())
        .filter_map(|l| l.split_whitespace().nth(1))
        .filter(|b| faults::is_boot(b))
        .map(|b| Session {
            boot: b.into(),
            span: None,
        })
        .collect()
}

/// Memory the firmware keeps over a restart, where the kernel writes its last
/// words when it goes down.
#[derive(Clone, Debug, PartialEq)]
pub struct Dumps {
    /// What systemd moved out of it: name and time.
    pub kept: Result<Vec<(String, f64)>, Why>,
    /// What still lies there.
    pub waiting: Result<usize, Why>,
}

pub fn dumps() -> Dumps {
    dumps_in(
        Path::new("/var/lib/systemd/pstore"),
        Path::new("/sys/fs/pstore"),
    )
}

fn dumps_in(kept: &Path, waiting: &Path) -> Dumps {
    let entries = |dir: &Path| -> Result<Vec<fs::DirEntry>, Why> {
        let list = fs::read_dir(dir).map_err(|e| Why::from(&e))?;
        Ok(list.flatten().collect())
    };
    let time = |e: &fs::DirEntry| {
        let changed = e.metadata().ok()?.modified().ok()?;
        let since = changed.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some((e.file_name().into_string().ok()?, since.as_secs_f64()))
    };
    Dumps {
        kept: entries(kept).map(|l| l.iter().filter_map(time).collect()),
        waiting: entries(waiting).map(|l| l.len()),
    }
}

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
