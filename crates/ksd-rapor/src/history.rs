//! What is known of the setup beside the log: setups the user saved and changes
//! the user reported. One small file on this computer, written only on request.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use ksd_cozum::json::{Value, map, parse_strict};
use ksd_cozum::schema::text;
use ksd_olcum::faults::pci::Id;
use ksd_olcum::setup::{Item, Key, Part, Setup};
use ksd_teshis::setup::{Notes, Told};

const FORMAT: &str = "kitt-system-doctor-setups";
const LARGEST: u64 = 4 << 20;
const SAVED: usize = 40;
const TOLD: usize = 100;
/// Longer than any version or name, short enough for a line.
const LONGEST: usize = 400;

pub fn path() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    state
        .unwrap_or_else(|| home().join(".local/state"))
        .join("kitt-system-doctor/setups.json")
}

/// Nothing there is no error; a file that is not whole is one, so that it is
/// never written over.
pub fn load(path: &Path) -> io::Result<Notes> {
    let size = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Notes::default()),
        Err(e) => return Err(e),
    };
    let broken = || io::Error::from(io::ErrorKind::InvalidData);
    if !size.is_file() || size.len() > LARGEST {
        return Err(broken());
    }
    let v = parse_strict(&fs::read_to_string(path)?).map_err(|_| broken())?;
    if v.get("format").text() != FORMAT {
        return Err(broken());
    }
    let mut notes = Notes {
        saved: v.get("saved").list().iter().filter_map(setup).collect(),
        told: v.get("reported").list().iter().filter_map(told).collect(),
    };
    notes.saved.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(notes)
}

pub fn store(path: &Path, notes: &Notes) -> io::Result<()> {
    let recent = |all: usize, most: usize| all.saturating_sub(most);
    let saved = &notes.saved[recent(notes.saved.len(), SAVED)..];
    let told = &notes.told[recent(notes.told.len(), TOLD)..];
    let v = map([
        ("format", FORMAT.into()),
        (
            "saved",
            Value::List(saved.iter().map(setup_value).collect()),
        ),
        (
            "reported",
            Value::List(told.iter().map(told_value).collect()),
        ),
    ]);
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let part = path.with_extension("part");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&part)?;
    file.write_all(text(&v).as_bytes())?;
    file.sync_all()?;
    fs::rename(&part, path)?;
    fs::File::open(dir)?.sync_all()
}

/// Loads, changes and writes in one go.
pub fn change(path: &Path, what: impl FnOnce(&mut Notes)) -> io::Result<Notes> {
    let mut notes = load(path)?;
    what(&mut notes);
    store(path, &notes)?;
    Ok(notes)
}

fn plain(s: &str) -> Option<String> {
    let fits = s.len() <= LONGEST && !s.chars().any(char::is_control);
    fits.then(|| s.to_string())
}

fn key(v: &Value) -> Option<Key> {
    let id = v.get("key").text();
    Key::ALL.iter().copied().find(|k| k.id() == id)
}

fn number(v: &Value, name: &str) -> Option<u16> {
    let n = v.get(name).number()?;
    (n.fract() == 0.0 && (0.0..=65535.0).contains(&n)).then_some(n as u16)
}

fn setup(v: &Value) -> Option<Setup> {
    let item = |v: &Value| {
        let bdf = v.get("address").text();
        let part = match bdf {
            "" => None,
            _ => Some(Part {
                bdf: plain(bdf)?,
                id: Id {
                    vendor: number(v, "vendor")?,
                    device: number(v, "device")?,
                    class: number(v, "class")?,
                },
                name: plain(v.get("name").text())?,
            }),
        };
        Some(Item {
            key: key(v)?,
            part,
            value: Ok(plain(v.get("value").text())?),
            source: "saved",
        })
    };
    Some(Setup {
        at: v.get("at_unix").number()?,
        boot: plain(v.get("boot").text())?,
        items: v.get("items").list().iter().filter_map(item).collect(),
    })
}

/// Only what was measured; a gap is not kept as if it were a value.
fn setup_value(s: &Setup) -> Value {
    let item = |i: &Item| {
        let value = i.value.as_ref().ok()?;
        let mut all = vec![
            ("key".to_string(), i.key.id().into()),
            ("value".to_string(), value.as_str().into()),
        ];
        if let Some(p) = &i.part {
            let n = |v: u16| f64::from(v).into();
            all.extend([
                ("address".to_string(), p.bdf.as_str().into()),
                ("vendor".to_string(), n(p.id.vendor)),
                ("device".to_string(), n(p.id.device)),
                ("class".to_string(), n(p.id.class)),
                ("name".to_string(), p.name.as_str().into()),
            ]);
        }
        Some(Value::Map(all))
    };
    map([
        ("at_unix", s.at.into()),
        ("boot", s.boot.as_str().into()),
        (
            "items",
            Value::List(s.items.iter().filter_map(item).collect()),
        ),
    ])
}

fn told(v: &Value) -> Option<Told> {
    let device = match v.get("name").text() {
        "" => None,
        name => Some(((number(v, "vendor")?, number(v, "device")?), plain(name)?)),
    };
    Some(Told {
        at: v.get("at_unix").number()?,
        key: key(v)?,
        device,
        before: plain(v.get("before").text())?,
        after: plain(v.get("after").text())?,
    })
}

fn told_value(t: &Told) -> Value {
    let mut all = vec![
        ("at_unix".to_string(), t.at.into()),
        ("key".to_string(), t.key.id().into()),
        ("before".to_string(), t.before.as_str().into()),
        ("after".to_string(), t.after.as_str().into()),
    ];
    if let Some(((vendor, device), name)) = &t.device {
        all.extend([
            ("vendor".to_string(), f64::from(*vendor).into()),
            ("device".to_string(), f64::from(*device).into()),
            ("name".to_string(), name.as_str().into()),
        ]);
    }
    Value::Map(all)
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
