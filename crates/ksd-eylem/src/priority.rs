//! Disk priority of one process. It belongs to each thread on its own, so all
//! of them are changed and all of them are put back.

use std::collections::BTreeMap;
use std::fs;
use std::io;

use ksd_olcum::processes::ProcId;

use crate::process::open;

/// `class << 13 | level` as the kernel has it; 0 follows the processor
/// priority, which is what programs start with.
pub type Value = i32;

pub const NORMAL: Value = 0;
/// The last of the ordinary ones.
pub const LOW: Value = 2 << 13 | 7;
/// Only when nobody else needs the disk.
pub const IDLE: Value = 3 << 13;

const WHO_PROCESS: i32 = 1;

pub fn is_realtime(v: Value) -> bool {
    v >> 13 == 1
}

fn threads(pid: u32) -> io::Result<Vec<i32>> {
    let all = fs::read_dir(format!("/proc/{pid}/task"))?;
    let number = |e: fs::DirEntry| e.file_name().to_str()?.parse().ok();
    Ok(all.flatten().filter_map(number).collect())
}

fn get(thread: i32) -> io::Result<Value> {
    // SAFETY: the call takes integers only.
    match unsafe { libc::syscall(libc::SYS_ioprio_get, WHO_PROCESS, thread) } {
        v if v < 0 => Err(io::Error::last_os_error()),
        v => Ok(v as Value),
    }
}

fn set(thread: i32, v: Value) -> io::Result<()> {
    // SAFETY: the call takes integers only.
    match unsafe { libc::syscall(libc::SYS_ioprio_set, WHO_PROCESS, thread, v) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// A thread that ended meanwhile needs nothing more.
fn alive<T>(r: io::Result<T>) -> io::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.raw_os_error() == Some(libc::ESRCH) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Of every thread of exactly this process.
pub fn read(target: ProcId) -> io::Result<BTreeMap<i32, Value>> {
    let _pinned = open(target)?;
    let mut out = BTreeMap::new();
    for t in threads(target.pid)? {
        if let Some(v) = alive(get(t))? {
            out.insert(t, v);
        }
    }
    // The threads were still those of the process the user saw.
    open(target).map(|_| out)
}

/// Gives every thread the value `of` names. Threads that start meanwhile take
/// over the value of the one that started them, so a second look finds them.
pub fn change(target: ProcId, of: impl Fn(i32) -> Value) -> io::Result<()> {
    let _pinned = open(target)?;
    for _ in 0..5 {
        let mut all_right = true;
        for t in threads(target.pid)? {
            if alive(get(t))?.is_some_and(|v| v != of(t)) {
                all_right = false;
                alive(set(t, of(t)))?;
            }
        }
        if all_right {
            return Ok(());
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}

#[cfg(test)]
#[path = "priority_tests.rs"]
mod tests;
