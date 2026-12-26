//! The files: one for each run, of fixed size, and never more than fit.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ksd_olcum::tape::{self, EXTENSION, Head, SIZE, Tape};

use crate::Error;

/// Most that all files together take.
pub const LIMIT: u64 = 50 * 1000 * 1000;
/// Runs that were stopped in order and are kept; they tell of no crash.
const ORDERLY: usize = 10;
/// Orders that wait while the disk is busy; more than two minutes.
const QUEUE: usize = 64;
/// How long the last lines may take when it ends.
const LAST: Duration = Duration::from_secs(3);

fn lock_path(folder: &Path) -> PathBuf {
    folder.join("lock")
}

/// Holds as long as the file is open, so nothing is left after a crash.
pub fn lock(folder: &Path) -> Result<File, Error> {
    let disk = |e| Error::Disk(folder.into(), e);
    let mut dir = DirBuilder::new();
    dir.recursive(true).mode(0o700);
    dir.create(folder).map_err(disk)?;
    let mut open = OpenOptions::new();
    open.write(true).create(true).truncate(false).mode(0o600);
    let file = open.open(lock_path(folder)).map_err(disk)?;
    // Whoever looks whether one runs holds the lock for an instant.
    for _ in 0..20 {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(25)),
            Err(TryLockError::Error(e)) => return Err(disk(e)),
        }
    }
    Err(Error::Running)
}

/// Whether a recorder writes into `folder` now.
pub fn running(folder: &Path) -> bool {
    let Ok(file) = File::open(lock_path(folder)) else {
        return false;
    };
    matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
}

/// Deletes the oldest files until a new one fits. Those a crash left behind go
/// last.
fn make_room(folder: &Path, limit: u64, orderly: usize) -> io::Result<()> {
    let mut files = tape::files(folder)?;
    let ended = |p: &Path| Tape::load(p).is_ok_and(|t| t.ended.is_some());
    let calm: Vec<PathBuf> = (files.iter())
        .filter(|(p, _)| ended(p))
        .map(|(p, _)| p.clone())
        .collect();
    let spare = calm.len().saturating_sub(orderly);
    for p in &calm[..spare] {
        fs::remove_file(p)?;
        files.retain(|(f, _)| f != p);
    }
    let mut total: u64 = files.iter().map(|(_, size)| size).sum();
    // Orderly ones first, oldest first within each kind.
    files.sort_by_key(|(p, _)| !calm.contains(p));
    for (p, size) in &files {
        if total + SIZE as u64 <= limit {
            break;
        }
        fs::remove_file(p)?;
        total -= size;
    }
    Ok(())
}

enum Order {
    Put(u64, Vec<u8>),
    Sync,
}

pub struct Store {
    path: PathBuf,
    orders: SyncSender<Order>,
    lost: Arc<AtomicU64>,
    failure: Arc<Mutex<Option<io::Error>>>,
    done: Receiver<()>,
    /// Closed last, so that no other one starts before this one is done.
    _lock: File,
}

impl Store {
    pub fn create(folder: &Path, head: &Head, lock: File) -> Result<Self, Error> {
        make_room(folder, LIMIT, ORDERLY - 1).map_err(|e| Error::Disk(folder.into(), e))?;
        let boot = head.boot.get(..8).unwrap_or("unknown");
        let path = folder.join(format!("{:013.0}-{boot}.{EXTENSION}", head.at * 1000.0));
        let file = write_new(folder, &path, &head.file())
            .inspect_err(|_| {
                // Half a file is of no use and takes room on a full disk.
                let _ = fs::remove_file(&path);
            })
            .map_err(|e| Error::Disk(path.clone(), e))?;
        let (orders, queue) = sync_channel(QUEUE);
        let (end, done) = sync_channel::<()>(1);
        let failure = Arc::new(Mutex::new(None));
        let told = failure.clone();
        let work = move || {
            if let Err(e) = write_all(&file, &queue) {
                *told.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
            }
            drop(end);
        };
        (thread::Builder::new().stack_size(128 << 10).spawn(work))
            .map_err(|e| Error::Disk(path.clone(), e))?;
        Ok(Self {
            path,
            orders,
            lost: Arc::default(),
            failure,
            done,
            _lock: lock,
        })
    }

    pub fn put(&self, (at, line): (u64, Vec<u8>)) {
        if self.orders.try_send(Order::Put(at, line)).is_err() {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn sync(&self) {
        // One that finds no room is followed by the next.
        let _ = self.orders.try_send(Order::Sync);
    }

    pub fn failed(&self) -> Option<io::Error> {
        let mut e = self.failure.lock().unwrap_or_else(PoisonError::into_inner);
        e.take()
    }

    /// Waits for the last lines, but not for a disk that hangs.
    pub fn close(self) -> (PathBuf, u64, Option<io::Error>) {
        drop(self.orders);
        let late = match self.done.recv_timeout(LAST) {
            Err(RecvTimeoutError::Timeout) => Some(io::ErrorKind::TimedOut.into()),
            _ => None,
        };
        let mut e = self.failure.lock().unwrap_or_else(PoisonError::into_inner);
        let lost = self.lost.load(Ordering::Relaxed);
        (self.path, lost, e.take().or(late))
    }
}

fn write_new(folder: &Path, path: &Path, bytes: &[u8]) -> io::Result<File> {
    let mut open = OpenOptions::new();
    let mut file = open.write(true).create_new(true).mode(0o600).open(path)?;
    // The kernel keeps what is written at once as one piece, and would write
    // all of it again for each line that changes.
    for page in bytes.chunks(4096) {
        file.write_all(page)?;
    }
    file.sync_all()?;
    File::open(folder)?.sync_all()?;
    Ok(file)
}

fn write_all(file: &File, queue: &Receiver<Order>) -> io::Result<()> {
    let mut looked = Instant::now();
    for order in queue {
        match order {
            Order::Put(at, line) => file.write_all_at(&line, at)?,
            Order::Sync => file.sync_data()?,
        }
        // Lines written into a deleted file would be gone without a word.
        if looked.elapsed() > Duration::from_secs(60) {
            looked = Instant::now();
            if file.metadata()?.nlink() == 0 {
                return Err(io::ErrorKind::NotFound.into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
