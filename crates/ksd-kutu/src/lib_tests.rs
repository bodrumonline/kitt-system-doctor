use std::fs;
use std::path::PathBuf;

use ksd_olcum::tape::{SIZE, Tape};

use super::*;

pub(crate) struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ksd-kutu-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_run_leaves_one_file_of_fixed_size_with_an_end() {
    let dir = Folder::new("run");
    assert!(!running(&dir.0));
    let mut waits = 0;
    let done = record(&dir.0, |_| {
        assert!(running(&dir.0));
        assert!(matches!(record(&dir.0, |_| true), Err(Error::Running)));
        waits += 1;
        waits == 3
    })
    .unwrap();
    assert!(!running(&dir.0));
    assert_eq!((done.samples, done.lost), (3, 0));
    assert_eq!(fs::metadata(&done.file).unwrap().len(), SIZE as u64);
    let t = Tape::load(&done.file).unwrap();
    assert_eq!((t.samples.len(), t.damaged), (3, 0));
    assert!(t.ended.is_some());
    assert_eq!(t.head.boot.len(), 32);
    assert!(t.samples[1].free.unwrap() > 0.0);
    assert!(t.samples[1].waits.memory.is_ok() || t.samples[0].waits.memory.is_err());
    assert_eq!(t.samples[1].cards.len(), t.head.cards.len());
    assert_eq!(t.samples[1].power.len(), t.head.sleepers.len());
}

#[test]
fn a_folder_that_cannot_be_written_is_an_error_not_a_quiet_nothing() {
    let dir = Folder::new("file");
    fs::write(&dir.0, "in the way").unwrap();
    assert!(matches!(record(&dir.0, |_| true), Err(Error::Disk(..))));
    fs::remove_file(&dir.0).unwrap();
}
