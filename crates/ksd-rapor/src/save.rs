//! Puts a finished report where the user wants it.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::doc::Doc;
use crate::read::{self, Old, Wrong};
use crate::words::moment;
use crate::write::Format;

/// More than any report; other files are not read into memory.
const LARGEST: u64 = 32 << 20;
const LISTED: usize = 40;

/// The documents folder of the user, or the home folder.
pub fn folder() -> PathBuf {
    known("XDG_DOCUMENTS_DIR")
}

/// Where browsers put files.
pub fn downloads() -> PathBuf {
    known("XDG_DOWNLOAD_DIR")
}

fn known(name: &str) -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into()));
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("user-dirs.dirs");
    let text = fs::read_to_string(config).unwrap_or_default();
    directory(&text, &home, name)
        .filter(|p| p.is_dir())
        .unwrap_or(home)
}

fn directory(config: &str, home: &Path, name: &str) -> Option<PathBuf> {
    let line = config
        .lines()
        .find_map(|l| l.trim().strip_prefix(name)?.strip_prefix('='))?;
    let path = line.trim().trim_matches('"');
    match path.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => path.starts_with('/').then(|| path.into()),
    }
}

/// What the user typed as a folder or file.
pub fn typed(path: &str) -> PathBuf {
    let path = path.trim();
    match (path.strip_prefix('~'), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            PathBuf::from(home).join(rest.trim_start_matches('/'))
        }
        _ => path.into(),
    }
}

/// `ksd-full-20261225-140309.md`
pub fn name(doc: &Doc, format: Format) -> String {
    let at: String = (moment(doc.meta.created).chars())
        .filter(|c| *c != '-' && *c != ':')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect();
    format!("ksd-{}-{at}.{}", doc.kind.id(), format.extension())
}

/// Writes a new file that only the user can read; an existing one is never
/// replaced. Gives back where it went.
pub fn save(folder: &Path, name: &str, data: &[u8]) -> io::Result<PathBuf> {
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    for n in 1..1000 {
        let path = folder.join(match n {
            1 => name.to_string(),
            n => format!("{stem}-{n}.{end}"),
        });
        match create(&path, data) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done.map(|()| path),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// The same for a file the user named; `AlreadyExists` when there is one.
pub fn create(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    let done = file.write_all(data).and_then(|()| file.sync_all());
    if done.is_err() {
        // Half a report would look like a whole one.
        let _ = fs::remove_file(path);
    }
    done
}

/// Reports in the folder that could be compared, newest first.
pub fn found(folder: &Path) -> Vec<PathBuf> {
    newest(folder, |name| {
        name.starts_with("ksd-")
            && (name.ends_with(".json") || name.ends_with(".ksdreport"))
            && !name.starts_with("ksd-comparison-")
    })
}

/// Files whose name fits, newest first.
pub fn newest(folder: &Path, fits: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut all: Vec<(SystemTime, PathBuf)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| fits(&e.file_name().to_string_lossy()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    all.truncate(LISTED);
    all.into_iter().map(|(_, p)| p).collect()
}

pub fn load(path: &Path) -> Result<Old, Wrong> {
    let size = fs::metadata(path).map_err(|_| Wrong::Unreadable)?;
    if !size.is_file() || size.len() > LARGEST {
        return Err(Wrong::Unreadable);
    }
    let data = fs::read(path).map_err(|_| Wrong::Unreadable)?;
    read::report(std::str::from_utf8(&data).map_err(|_| Wrong::NotReport)?)
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
