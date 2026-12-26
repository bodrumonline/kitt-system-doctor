use super::*;
use crate::tests::Folder;

fn head(at: f64) -> Head {
    Head {
        boot: "0123456789abcdef0123456789abcdef".into(),
        at,
        interval: 5,
        ..Head::default()
    }
}

/// A file of an earlier run; `ended` when it was stopped in order.
fn old(folder: &Path, at: f64, ended: bool) -> PathBuf {
    let mut bytes = head(at).file();
    if ended {
        let (to, line) = tape::end(at + 1.0, 1.0);
        bytes[to as usize..][..line.len()].copy_from_slice(&line);
    }
    let path = folder.join(format!("{:013.0}-old.{EXTENSION}", at * 1000.0));
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn old_files_go_before_the_limit_and_those_of_crashes_last() {
    let dir = Folder::new("room");
    fs::create_dir_all(&dir.0).unwrap();
    let crash = old(&dir.0, 1.0, false);
    let calm: Vec<PathBuf> = (2..6).map(|i| old(&dir.0, f64::from(i), true)).collect();
    let mine = dir.0.join("notes.txt");
    fs::write(&mine, vec![0; 3 * SIZE]).unwrap();
    make_room(&dir.0, LIMIT, 3).unwrap();
    assert!(!calm[0].exists() && calm[1].exists() && crash.exists());
    // Room for three with the new one: another orderly one has to go.
    make_room(&dir.0, 4 * SIZE as u64, 3).unwrap();
    assert!(!calm[1].exists() && calm[2].exists() && crash.exists());
    make_room(&dir.0, SIZE as u64, 3).unwrap();
    assert_eq!(tape::files(&dir.0).unwrap(), []);
    assert!(mine.exists(), "not a file of the recorder");
}

#[test]
fn many_crashes_stay_below_the_limit() {
    let dir = Folder::new("many");
    fs::create_dir_all(&dir.0).unwrap();
    for i in 0..125 {
        old(&dir.0, f64::from(i), false);
    }
    let store = Store::create(&dir.0, &head(1000.0), lock(&dir.0).unwrap()).unwrap();
    store.close();
    let files = tape::files(&dir.0).unwrap();
    let total: u64 = files.iter().map(|f| f.1).sum();
    assert!(total <= LIMIT && total > LIMIT - 2 * SIZE as u64);
    assert!(
        files
            .last()
            .unwrap()
            .0
            .ends_with("0000001000000-01234567.ksdbox")
    );
}

#[test]
fn a_file_of_its_own_and_only_for_the_user() {
    let dir = Folder::new("mode");
    let store = Store::create(&dir.0, &head(7.0), lock(&dir.0).unwrap()).unwrap();
    store.put(tape::end(9.0, 2.0));
    store.sync();
    assert!(matches!(lock(&dir.0), Err(Error::Running)));
    let (path, lost, error) = store.close();
    assert!(error.is_none() && lost == 0);
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(&dir.0).unwrap().mode() & 0o777, 0o700);
    assert_eq!(Tape::load(&path).unwrap().ended, Some((9.0, 2.0)));
    // The same moment again: nothing is written over.
    let again = Store::create(&dir.0, &head(7.0), lock(&dir.0).unwrap());
    assert!(matches!(again, Err(Error::Disk(..))));
}
