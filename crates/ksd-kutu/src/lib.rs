//! The black box: writes a few measurements to the disk every five seconds, so
//! that something is left to look at after a crash. It runs only when the user
//! starts it, needs no administrator, uses no network and wakes no device.

mod measure;
mod stop;
mod store;
mod worker;

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ksd_olcum::tape::{self, INTERVAL};

pub use stop::Stop;
pub use store::{LIMIT, running};

/// The systemd unit of the user that keeps it running without the window.
pub const UNIT: &str = "ksd-black-box.service";
/// Every second measurement is forced onto the disk: a crash costs ten seconds
/// at most, and the disk writes half as often.
const SYNC_EVERY: u64 = 2;

#[derive(Debug)]
pub enum Error {
    /// Another one writes already.
    Running,
    /// The folder or the file, and what was wrong.
    Disk(PathBuf, io::Error),
}

/// What became of a run.
#[derive(Debug, PartialEq)]
pub struct Done {
    pub file: PathBuf,
    pub samples: u64,
    /// Measurements the disk was too slow for.
    pub lost: u64,
}

/// Records until `wait` returns true. It is called with the time until the next
/// measurement.
pub fn record(folder: &Path, mut wait: impl FnMut(Duration) -> bool) -> Result<Done, Error> {
    let lock = store::lock(folder)?;
    let mut measure = measure::Measure::start();
    let head = measure.head();
    let store = store::Store::create(folder, &head, lock)?;
    let interval = Duration::from_secs(INTERVAL);
    let mut next = Instant::now();
    let (failed, samples) = loop {
        let (sample, events) = measure.take();
        let samples = sample.n + 1;
        // A fault may be the last thing that is heard of the computer.
        let sync = !events.is_empty() || samples.is_multiple_of(SYNC_EVERY);
        for e in events {
            store.put(e.slot());
        }
        store.put(sample.slot());
        if sync {
            store.sync();
        }
        if let Some(e) = store.failed() {
            break (Some(e), samples);
        }
        next += interval;
        let now = Instant::now();
        if next < now {
            next = now + interval;
        }
        if wait(next - now) {
            break (None, samples);
        }
    };
    let (at, up) = measure::clocks();
    if failed.is_none() {
        store.put(tape::end(at, up));
        store.sync();
    }
    let (file, lost, late) = store.close();
    match failed.or(late) {
        Some(e) => Err(Error::Disk(file, e)),
        None => Ok(Done {
            file,
            samples,
            lost,
        }),
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
