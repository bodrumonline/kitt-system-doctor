//! Which processes are connected to the desktop. Without such a connection a
//! process cannot have a window. With one it may still have none: Wayland does
//! not tell other programs about windows.

use std::collections::HashSet;
use std::fs;
use std::time::Duration;

use crate::reading::Why;
use crate::run;

const LIMIT: Duration = Duration::from_secs(3);

pub fn connected(pids: &[u32]) -> Result<HashSet<u32>, Why> {
    let clients = client_sockets(&run::output("ss", &["-xH"], LIMIT)?);
    Ok(pids
        .iter()
        .copied()
        .filter(|pid| holds(*pid, &clients))
        .collect())
}

/// Socket numbers at the program's end of every connection to a display.
fn client_sockets(ss: &str) -> HashSet<u64> {
    ss.lines()
        .filter_map(|line| {
            // netid state recv-q send-q path inode peer-path peer-inode
            let f: Vec<&str> = line.split_whitespace().collect();
            let path = f.get(4)?;
            (path.contains("wayland") || path.contains(".X11-unix/"))
                .then(|| f.get(7)?.parse().ok())?
        })
        .collect()
}

/// A process whose files may not be read counts as connected: nothing may be
/// concluded about it.
fn holds(pid: u32, sockets: &HashSet<u64>) -> bool {
    let Ok(files) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return fs::exists(format!("/proc/{pid}")).unwrap_or(false);
    };
    files.flatten().any(|f| {
        fs::read_link(f.path()).is_ok_and(|to| {
            to.to_str()
                .and_then(|s| s.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok())
                .is_some_and(|inode: u64| sockets.contains(&inode))
        })
    })
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;
