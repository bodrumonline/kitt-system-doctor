use ksd_olcum::reading::Why;
use ksd_teshis::crash::example;

use super::*;

/// A folder of its own that goes with the test.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ksd-history-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join("deep/setups.json")
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn notes() -> Notes {
    Notes {
        saved: vec![example::setup("1.A82", "6000", "auto", 5000.0)],
        told: vec![Told {
            at: 6000.0,
            key: Key::RuntimeControl,
            device: Some(((0x1b21, 0x2421), "device 2421".into())),
            before: "auto".into(),
            after: "on".into(),
        }],
    }
}

#[test]
fn what_was_noted_comes_back_without_the_gaps() {
    let p = Place::new("back");
    assert_eq!(load(&p.file()).unwrap(), Notes::default());
    store(&p.file(), &notes()).unwrap();
    let back = load(&p.file()).unwrap();
    assert_eq!(back.told, notes().told);
    let (old, new) = (&notes().saved[0], &back.saved[0]);
    let gaps = old
        .items
        .iter()
        .filter(|i| i.value == Err(Why::PermissionDenied));
    assert_eq!(new.items.len(), old.items.len() - gaps.count());
    let equal = |i: &Item| {
        let mut all = old.items.iter();
        all.any(|o| (o.key, &o.part, &o.value) == (i.key, &i.part, &i.value))
    };
    assert!(new.items.iter().all(equal));
}

#[test]
fn a_damaged_file_is_not_written_over() {
    let p = Place::new("damaged");
    store(&p.file(), &notes()).unwrap();
    for bad in ["{\"format\":", "{\"format\":\"other\"}", ""] {
        fs::write(p.file(), bad).unwrap();
        assert!(change(&p.file(), |n| n.told.clear()).is_err());
        assert_eq!(fs::read_to_string(p.file()).unwrap(), bad);
    }
}

#[test]
fn foreign_entries_are_dropped_and_the_file_stays_small() {
    let p = Place::new("small");
    let mut many = notes();
    many.told = (0..300)
        .map(|i| Told {
            at: f64::from(i),
            ..many.told[0].clone()
        })
        .collect();
    many.told.push(Told {
        after: "x".repeat(LONGEST + 1),
        ..many.told[0].clone()
    });
    store(&p.file(), &many).unwrap();
    let back = load(&p.file()).unwrap();
    assert_eq!(back.told.len(), TOLD - 1);
    assert_eq!(back.told.last().unwrap().at, 299.0);
    let s = fs::read_to_string(p.file()).unwrap();
    fs::write(
        p.file(),
        s.replace("\"runtime-control\"", "\"run-a-command\""),
    )
    .unwrap();
    let back = load(&p.file()).unwrap();
    assert!(back.told.is_empty() && back.saved.len() == 1);
}
