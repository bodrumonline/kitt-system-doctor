use super::*;

const MOUNTS: &str = "\
44 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
56 44 7:1 / /snap/bare/5 ro shared:2 - squashfs /dev/loop1 ro
70 44 0:55 / /home/me/My\\040Cloud rw shared:3 - fuse.rclone remote:Vault rw
71 44 0:56 / /mnt/nas rw - nfs4 nas:/x rw
80 44 259:5 / /mnt/a\\040b rw - btrfs /dev/nvme1n1p1 rw
81 44 11:0 / /media/me/Install ro - iso9660 /dev/sr0 ro
82 44 8:17 / /media/me/Live ro - iso9660 /dev/sdb1 ro
";

#[test]
fn only_local_block_devices_are_considered() {
    let m = parse_mounts(MOUNTS);
    let points: Vec<&str> = m.iter().map(|m| m.point.as_str()).collect();
    assert_eq!(points, ["/", "/mnt/a b"]);
    assert_eq!(m[1].fs, "btrfs");
}

#[test]
fn diskstats_are_in_sectors() {
    let s = " 259 0 nvme0n1 10 0 2048 5 20 0 4096 9 0 1 1 0 0 0 0 0 0\n";
    let want = Counters {
        read: 2048 * 512,
        written: 4096 * 512,
        reads: 10,
        writes: 20,
        read_ms: 5,
        write_ms: 9,
        busy_ms: 1,
        queued_ms: 1,
    };
    assert_eq!(parse_diskstats(s)["nvme0n1"], want);
}

#[test]
fn first_sample_has_no_rate() {
    // Some machines have disks the kernel counts nothing for.
    let stats = parse_diskstats(&fs::read_to_string("/proc/diskstats").unwrap_or_default());
    let counted = |d: &DiskInfo| stats.contains_key(d.name.trim_start_matches("/dev/"));
    let mut c = DiskCollector::default();
    for d in c.collect() {
        let why = match counted(&d) {
            true => Why::NoBaseline,
            false => Why::NotReported,
        };
        assert_eq!(d.read_bps.why(), Some(why), "{}", d.name);
    }
    std::thread::sleep(Duration::from_millis(10));
    for d in c.collect() {
        assert_eq!(d.read_bps.get().is_some(), counted(&d), "{}", d.name);
    }
}

#[test]
fn partitions_and_single_layers_resolve_to_the_disk() {
    use std::os::unix::fs::symlink;
    let root = std::env::temp_dir().join(format!("ksd-disks-{}", std::process::id()));
    let class = root.join("class");
    let dev = root.join("devices/nvme9n1");
    fs::create_dir_all(dev.join("nvme9n1p1")).unwrap();
    fs::write(dev.join("nvme9n1p1/partition"), "1").unwrap();
    fs::create_dir_all(root.join("devices/dm-0/slaves/nvme9n1p1")).unwrap();
    fs::create_dir_all(root.join("devices/md0/slaves/sda1")).unwrap();
    fs::create_dir_all(root.join("devices/md0/slaves/sdb1")).unwrap();
    fs::create_dir_all(&class).unwrap();
    symlink(dev.join("nvme9n1p1"), class.join("nvme9n1p1")).unwrap();
    for d in ["dm-0", "md0"] {
        symlink(root.join("devices").join(d), class.join(d)).unwrap();
    }
    assert_eq!(physical_disk(&class, "nvme9n1p1"), "nvme9n1");
    assert_eq!(physical_disk(&class, "dm-0"), "nvme9n1");
    assert_eq!(physical_disk(&class, "md0"), "md0");
    assert_eq!(partition_below(&class, "dm-0"), "nvme9n1p1");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_unused_spinning_disk_is_left_alone() {
    let hdd = Hardware {
        rotational: true,
        bus: Bus::Sata,
        ..Default::default()
    };
    let old = Counters::default();
    let used = Counters {
        reads: 1,
        ..Default::default()
    };
    assert!(may_spin_down(&hdd, None, Some(&old)));
    assert!(may_spin_down(&hdd, Some(&old), Some(&old)));
    assert!(!may_spin_down(&hdd, Some(&old), Some(&used)));
    let ssd = Hardware::default();
    assert!(!may_spin_down(&ssd, Some(&old), Some(&old)));
}

#[test]
fn a_drive_with_several_paths_is_asked_through_its_first_controller() {
    let root = std::env::temp_dir().join(format!("ksd-paths-{}", std::process::id()));
    let group = root.join("nvme0n1/device");
    for c in ["nvme1", "nvme0"] {
        fs::create_dir_all(group.join(c)).unwrap();
        fs::write(group.join(c).join("transport"), "pcie").unwrap();
    }
    fs::write(group.join("subsysnqn"), "x").unwrap();
    let grouped = controller(&root.join("nvme0n1"));
    fs::remove_file(group.join("subsysnqn")).unwrap();
    let plain = controller(&root.join("nvme0n1"));
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(grouped, group.join("nvme0"));
    assert_eq!(plain, group);
}

#[test]
fn traffic_is_what_passed_between_two_looks() {
    let old = Counters {
        read: 1000,
        written: 0,
        reads: 10,
        writes: 0,
        read_ms: 50,
        write_ms: 0,
        busy_ms: 100,
        queued_ms: 0,
    };
    let new = Counters {
        read: 6000,
        writes: 10,
        write_ms: 200,
        busy_ms: 2600,
        ..old
    };
    let t = traffic(&new, &old, 5.0);
    assert_eq!((t.busy, t.wait_ms, t.read), (0.5, Some(20.0), 1000.0));
    assert_eq!(
        traffic(&old, &old, 5.0).wait_ms,
        None,
        "no request, no wait"
    );
    // A disk that was replaced starts at zero again.
    assert_eq!(traffic(&old, &new, 5.0).read, 0.0);
}
