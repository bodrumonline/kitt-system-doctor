//! Resolves the cgroup ids the kernel attaches to sockets into cgroup paths.
//! A cgroup v2 id is the inode number of its directory.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::DirEntryExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ROOT: &str = "/sys/fs/cgroup";
const MIN_RESCAN: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct CgroupIndex {
    paths: HashMap<u64, String>,
    scanned: Option<Instant>,
}

impl CgroupIndex {
    /// Path relative to the cgroup root, e.g. `/system.slice/ssh.service`.
    pub fn path(&mut self, id: u64) -> Option<&str> {
        if !self.paths.contains_key(&id) && self.scanned.is_none_or(|t| t.elapsed() >= MIN_RESCAN) {
            self.paths.clear();
            walk(Path::new(ROOT), &mut self.paths);
            self.scanned = Some(Instant::now());
        }
        self.paths.get(&id).map(String::as_str)
    }
}

pub fn pids(cgroup: &str) -> Vec<u32> {
    fs::read_to_string(format!("{ROOT}{cgroup}/cgroup.procs"))
        .map(|s| s.lines().filter_map(|l| l.parse().ok()).collect())
        .unwrap_or_default()
}

fn walk(dir: &Path, out: &mut HashMap<u64, String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            let path: PathBuf = e.path();
            let rel = path.to_string_lossy()[ROOT.len()..].to_string();
            out.insert(e.ino(), rel);
            walk(&path, out);
        }
    }
}
