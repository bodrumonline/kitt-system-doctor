use std::os::unix::fs::PermissionsExt;

use super::*;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dir(name: &str) -> (Dir, Diary) {
    let d = std::env::temp_dir().join(format!("ksd-test-{name}-{}", std::process::id()));
    (Dir(d.clone()), Diary::at(d))
}

fn note(step: &str) -> Undo {
    Undo {
        step: step.into(),
        action: "service.stop".into(),
        target: "demo".into(),
        restore: "x".into(),
        done: false,
    }
}

#[test]
fn a_note_is_on_the_disk_at_once_and_only_for_the_user() {
    let (d, diary) = dir("diary");
    let mut e = diary.begin("abcdef0123456789", "Demo", 100);
    assert!(diary.all().is_empty());
    e.add(&note("a")).unwrap();
    assert_eq!(diary.all(), [e.clone()]);
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&d.0), mode(&e.path)), (0o700, 0o600));
    assert_eq!(diary.applied("abcdef0123456789"), Some(100));
    assert_eq!(diary.applied("other"), None);

    e.add(&note("b")).unwrap();
    e.undone("a").unwrap();
    let kept = diary.all().remove(0);
    assert!(kept.notes[0].done && !kept.notes[1].done);

    // Nothing changed in the end, so nothing is left behind.
    e.keep(vec![]).unwrap();
    assert!(diary.all().is_empty());
}

#[test]
fn broken_and_foreign_files_are_left_out_and_left_alone() {
    let (d, diary) = dir("broken");
    diary.begin("aa", "Demo", 1).add(&note("a")).unwrap();
    fs::write(d.0.join("2-half.json"), "{\"format\":\"kitt").unwrap();
    fs::write(d.0.join("3-other.json"), "{\"format\":\"other\"}").unwrap();
    assert_eq!(diary.all().len(), 1);
    assert!(d.0.join("2-half.json").exists());
}

#[test]
fn only_the_newest_are_kept() {
    let (_d, diary) = dir("many");
    for n in 0..KEPT as u64 + 3 {
        let mut e = diary.begin("aa", "Demo", n);
        e.add(&note("a")).unwrap();
        e.keep(vec![note("a")]).unwrap();
    }
    let all = diary.all();
    assert_eq!((all.len(), all.last().unwrap().started), (KEPT, 3));
}

#[test]
fn without_a_place_for_the_note_the_answer_is_no() {
    let (d, _) = dir("file");
    fs::write(&d.0, "a file where the folder should be").unwrap();
    let diary = Diary::at(d.0.join("changes"));
    let why = diary.begin("aa", "Demo", 1).add(&note("a")).unwrap_err();
    assert!(why.en.contains("nothing was changed"));
    fs::remove_file(&d.0).unwrap();
}
