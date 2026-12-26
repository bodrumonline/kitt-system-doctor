use super::*;

fn part(bdf: &str, name: &str) -> Part {
    Part {
        bdf: bdf.into(),
        id: Id {
            vendor: 0x1b21,
            device: 0x2421,
            class: 0x0604,
        },
        name: name.into(),
    }
}

fn head() -> Head {
    Head {
        boot: "0123456789abcdef0123456789abcdef".into(),
        at: 1000.5,
        up: 50.0,
        interval: INTERVAL,
        memory: 64_000,
        disks: vec!["nvme0n1".into(), "sda".into()],
        cards: vec![part("0000:03:00.0", "A | card")],
        sleepers: vec![part("0000:0f:00.0", ""), part("0000:03:00.0", "Card\tx")],
        log: None,
    }
}

fn sample(n: u64) -> Sample {
    let disk = Disk {
        busy: Ok(12.5),
        wait: Err(Why::NoTarget),
        read: Ok(0.0),
        written: Ok(3.0),
    };
    Sample {
        n,
        at: 1000.0 + n as f64 * 5.0,
        up: 50.0 + n as f64 * 5.0,
        slept: n == 3,
        cpu: Ok(7.3),
        celsius: Err(Why::NotReported),
        free: Ok(31_000.0),
        swap: Ok(0.0),
        waits: Waits {
            cpu: Ok(1.0),
            memory: Ok(0.0),
            memory_all: Ok(0.0),
            io: Err(Why::NoBaseline),
            io_all: Err(Why::TimedOut),
        },
        disks: vec![disk, disk],
        cards: vec![Card {
            load: Err(Why::Asleep),
            memory: Err(Why::Asleep),
            celsius: Err(Why::Resting),
            watts: Err(Why::PermissionDenied),
        }],
        power: "SA".into(),
    }
}

fn put(file: &mut [u8], (at, line): (u64, Vec<u8>)) {
    file[at as usize..][..line.len()].copy_from_slice(&line);
}

#[test]
fn what_was_recorded_comes_back_with_the_reasons_for_gaps() {
    let mut file = head().file();
    assert_eq!(file.len(), SIZE);
    for n in 0..4 {
        put(&mut file, sample(n).slot());
    }
    let e = Event::new(0, 1003.25, 53.25, "pcieport 0000:0f:00.0:\tnot ready\n");
    put(&mut file, e.slot());
    let t = Tape::parse(&file).unwrap();
    assert_eq!(t.samples, (0..4).map(sample).collect::<Vec<_>>());
    assert_eq!(t.events[0].text, "pcieport 0000:0f:00.0: not ready ");
    assert_eq!((t.ended, t.damaged), (None, 0));
    assert_eq!(t.head.disks, head().disks);
    assert_eq!(t.head.cards, head().cards);
    assert_eq!(t.head.sleepers[1].name, "Card x");
    put(&mut file, end(1020.0, 70.0));
    let t = Tape::parse(&file).unwrap();
    assert_eq!(t.ended, Some((1020.0, 70.0)));
}

#[test]
fn the_ring_keeps_the_newest_and_never_grows() {
    let mut file = head().file();
    let last = SLOTS as u64 * 2 + 7;
    for n in 0..=last {
        put(&mut file, sample(n).slot());
        put(&mut file, Event::new(n, 1.0, 1.0, "x").slot());
    }
    let t = Tape::parse(&file).unwrap();
    assert_eq!(file.len(), SIZE);
    assert_eq!((t.samples.len(), t.events.len()), (SLOTS, EVENTS));
    assert_eq!(t.samples[0].n, last + 1 - SLOTS as u64);
    assert_eq!(t.samples.last().unwrap().n, last);
}

#[test]
fn a_torn_line_is_lost_alone_and_counted() {
    let mut file = head().file();
    for n in 0..3 {
        put(&mut file, sample(n).slot());
    }
    let (at, line) = sample(1).slot();
    file[at as usize + 20..][..line.len() - 20].fill(0);
    let t = Tape::parse(&file).unwrap();
    let left: Vec<u64> = t.samples.iter().map(|s| s.n).collect();
    assert_eq!((left, t.damaged), (vec![0, 2], 1));
    // One digit changed.
    let at = sample(2).slot().0 as usize;
    file[at + 2] = b'9';
    assert_eq!(Tape::parse(&file).unwrap().damaged, 2);
}

#[test]
fn a_file_that_was_cut_or_is_no_tape_is_handled() {
    let mut file = head().file();
    put(&mut file, sample(0).slot());
    let short = &file[..HEAD + END + SLOT + 100];
    assert_eq!(Tape::parse(short).unwrap().samples.len(), 1);
    assert!(Tape::parse(&file[..HEAD - 1]).is_none());
    assert!(Tape::parse(b"").is_none());
    assert!(Tape::parse(&vec![0xff; SIZE]).is_none());
    file[5] = b'X';
    assert!(Tape::parse(&file).is_none(), "whose start it is stays open");
}

#[test]
fn the_largest_line_fits_its_place() {
    let long = "ş".repeat(200);
    let full = Head {
        disks: vec![long.clone(); 9],
        cards: vec![part("0000:03:00.0", &long); 9],
        sleepers: vec![part("0000:03:00.0", &long); 40],
        ..head()
    };
    let t = Tape::parse(&full.file()).unwrap();
    assert_eq!(t.head.sleepers.len(), SLEEPERS);
    let big = Ok(-123_456.7);
    let disk = Disk {
        busy: big,
        wait: big,
        read: big,
        written: big,
    };
    let card = Card {
        load: big,
        memory: big,
        celsius: big,
        watts: big,
    };
    let s = Sample {
        n: u64::MAX,
        disks: vec![disk; 9],
        cards: vec![card; 9],
        power: "A".repeat(40),
        ..sample(0)
    };
    let mut file = full.file();
    put(&mut file, s.slot());
    put(
        &mut file,
        Event::new(1, 1e10, 1e8, &"ş\u{1F600}".repeat(400)).slot(),
    );
    let t = Tape::parse(&file).unwrap();
    assert_eq!((t.samples.len(), t.events.len(), t.damaged), (1, 1, 0));
    assert_eq!(t.samples[0].disks.len(), DISKS);
}

#[test]
fn a_folder_with_foreign_and_broken_files_is_read() {
    let dir = std::env::temp_dir().join(format!("ksd-tape-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(all(&dir).unwrap(), (vec![], 0), "nothing was recorded");
    fs::create_dir_all(dir.join("folder.ksdbox")).unwrap();
    fs::write(dir.join("b.ksdbox"), head().file()).unwrap();
    fs::write(dir.join("a.ksdbox"), "nothing").unwrap();
    fs::write(dir.join("notes.txt"), "mine").unwrap();
    let mut long = head().file();
    long.push(b'\n');
    fs::write(dir.join("c.ksdbox"), long).unwrap();
    std::os::unix::fs::symlink(dir.join("b.ksdbox"), dir.join("d.ksdbox")).unwrap();
    let (tapes, lost) = all(&dir).unwrap();
    assert_eq!(tapes.len(), 1);
    assert_eq!(lost, 2, "the short and the long one");
    fs::remove_dir_all(&dir).unwrap();
}
