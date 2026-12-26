//! What was changed and how to put it back, kept on this computer only. Each
//! note is on the disk before the change it belongs to.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use ksd_cozum::Say;
use ksd_cozum::engine::Undo;
use ksd_cozum::json::{Value, map, parse_strict};
use ksd_cozum::schema::text;

const FORMAT: &str = "kitt-system-doctor-changes";
const KEPT: usize = 50;
const LARGEST: u64 = 4 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    path: PathBuf,
    /// SHA-256 of the plan.
    pub sum: String,
    pub title: String,
    pub started: u64,
    pub notes: Vec<Undo>,
}

pub struct Diary(PathBuf);

impl Default for Diary {
    fn default() -> Self {
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
        let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let state = state.unwrap_or_else(|| home().join(".local/state"));
        Self(state.join("kitt-system-doctor/changes"))
    }
}

impl Diary {
    #[cfg(test)]
    pub(crate) fn at(dir: PathBuf) -> Self {
        Self(dir)
    }

    pub fn begin(&self, sum: &str, title: &str, started: u64) -> Entry {
        let name = format!("{started}-{}.json", sum.get(..12).unwrap_or(sum));
        Entry {
            path: self.0.join(name),
            sum: sum.into(),
            title: title.into(),
            started,
            notes: vec![],
        }
    }

    /// All that is kept, newest first. A file that is not whole is left out.
    pub fn all(&self) -> Vec<Entry> {
        let files = fs::read_dir(&self.0).into_iter().flatten().flatten();
        let mut all: Vec<Entry> = files.filter_map(|f| Entry::load(&f.path())).collect();
        all.sort_by_key(|e| std::cmp::Reverse(e.started));
        all
    }

    /// When this very plan was applied before.
    pub fn applied(&self, sum: &str) -> Option<u64> {
        let all = self.all();
        let done = all.iter().find(|e| e.sum == sum && !e.notes.is_empty());
        done.map(|e| e.started)
    }

    /// Removes the oldest of its own files.
    fn tidy(&self) {
        for e in self.all().iter().skip(KEPT) {
            let _ = fs::remove_file(&e.path);
        }
    }
}

impl Entry {
    fn load(path: &Path) -> Option<Self> {
        let size = fs::symlink_metadata(path).ok()?;
        if !size.is_file() || size.len() > LARGEST || path.extension()? != "json" {
            return None;
        }
        let v = parse_strict(&fs::read_to_string(path).ok()?).ok()?;
        if v.get("format").text() != FORMAT {
            return None;
        }
        let notes = v.get("changes").list().iter().map(Undo::from);
        Some(Self {
            path: path.into(),
            sum: v.get("plan").text().into(),
            title: v.get("title").text().into(),
            started: v.get("started_unix").number()? as u64,
            notes: notes.collect::<Option<_>>()?,
        })
    }

    pub fn add(&mut self, note: &Undo) -> Result<(), Say> {
        self.notes.push(note.clone());
        self.store()
    }

    /// Only what really changed stays.
    pub fn keep(&mut self, notes: Vec<Undo>) -> Result<(), Say> {
        self.notes = notes;
        if self.notes.is_empty() {
            let _ = fs::remove_file(&self.path);
            return Ok(());
        }
        let done = self.store();
        if let Some(dir) = self.path.parent() {
            Diary(dir.into()).tidy();
        }
        done
    }

    pub fn undone(&mut self, step: &str) -> Result<(), Say> {
        for n in self.notes.iter_mut().filter(|n| n.step == step) {
            n.done = true;
        }
        self.store()
    }

    fn store(&self) -> Result<(), Say> {
        self.write().map_err(|e| {
            Say::new(
                format!("Geri alma kaydı yazılamadı, bu yüzden değişiklik yapılmadı: {e}"),
                format!("The note for undoing could not be written, so nothing was changed: {e}"),
            )
        })
    }

    fn write(&self) -> io::Result<()> {
        let notes = self.notes.iter().map(Undo::value).collect();
        let v = map([
            ("format", FORMAT.into()),
            ("plan", self.sum.as_str().into()),
            ("title", self.title.as_str().into()),
            ("started_unix", (self.started as f64).into()),
            ("changes", Value::List(notes)),
        ]);
        let dir = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        let part = self.path.with_extension("part");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&part)?;
        file.write_all(text(&v).as_bytes())?;
        file.sync_all()?;
        fs::rename(&part, &self.path)?;
        fs::File::open(dir)?.sync_all()
    }
}

#[cfg(test)]
#[path = "diary_tests.rs"]
mod tests;
