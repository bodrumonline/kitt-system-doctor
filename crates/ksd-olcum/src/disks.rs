//! Local disks: traffic of each physical device and space of its mounts.
//!
//! Only block devices are touched. Network and cloud mounts (NFS, rclone, …)
//! are left alone: asking them for free space can block or cause traffic.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::pcie::{self, Link};
use crate::reading::{Reading, Why};

/// The kernel counts in 512-byte sectors regardless of the device.
const SECTOR: u64 = 512;
/// Space, mounts and temperature change slowly. Each NVMe temperature read is
/// a command to the drive that takes about 3 ms.
const SLOW_REFRESH: Duration = Duration::from_secs(10);

/// One physical disk with everything mounted from it.
#[derive(Clone, Debug, Default)]
pub struct DiskInfo {
    /// Device path, e.g. `/dev/nvme0n1`.
    pub name: String,
    pub mounts: Vec<String>,
    pub fs: String,
    pub partitions: usize,
    pub total: u64,
    pub used: u64,
    pub read_bps: Reading<f64>,
    pub write_bps: Reading<f64>,
    /// Mean time one request took, queueing included. Unmeasured without
    /// requests: an idle disk has no latency.
    pub latency_ms: Reading<f64>,
    /// Share of the time with at least one request in progress, 0..1. On
    /// drives that work in parallel, 1.0 does not mean "at its limit".
    pub busy_share: Reading<f64>,
    /// The same for reading and for writing alone.
    pub read_ms: Reading<f64>,
    pub write_ms: Reading<f64>,
    pub read_iops: Reading<f64>,
    pub write_iops: Reading<f64>,
    /// Requests waiting or in progress, averaged over the interval.
    pub queue: Reading<f64>,
    /// SATA drives need the kernel `drivetemp` module.
    pub temp_c: Reading<f32>,
    pub hardware: Hardware,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bus {
    Nvme,
    Sata,
    Usb,
    Card,
    Virtual,
    #[default]
    Other,
}

/// The device itself, whether anything is mounted from it or not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hardware {
    pub model: String,
    pub firmware: String,
    pub bus: Bus,
    pub size: u64,
    pub rotational: bool,
    pub removable: bool,
    /// Requests the device can take at once.
    pub queue_depth: Option<u32>,
    pub link: Option<(Link, Link)>,
    pub partitions: Vec<Partition>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Partition {
    pub name: String,
    pub size: u64,
    pub fs: String,
    pub mounts: Vec<String>,
    /// Total and used bytes of the mounted file system.
    pub space: Option<(u64, u64)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Counters {
    read: u64,
    written: u64,
    reads: u64,
    writes: u64,
    read_ms: u64,
    write_ms: u64,
    busy_ms: u64,
    queued_ms: u64,
}

#[derive(Default)]
pub struct DiskCollector {
    disks: BTreeMap<String, DiskInfo>,
    counters: HashMap<String, Counters>,
    counted: Option<Instant>,
    listed: Option<Instant>,
    /// Counters at the last listing.
    then: HashMap<String, Counters>,
}

impl DiskCollector {
    pub fn collect(&mut self) -> Vec<DiskInfo> {
        if self.listed.is_none_or(|t| t.elapsed() >= SLOW_REFRESH) {
            self.listed = Some(Instant::now());
            self.disks = fs::read_to_string("/proc/self/mountinfo")
                .map(|s| list(&s))
                .unwrap_or_default();
            let now = fs::read_to_string("/proc/diskstats")
                .map(|s| parse_diskstats(&s))
                .unwrap_or_default();
            for (name, d) in &mut self.disks {
                d.temp_c = if may_spin_down(&d.hardware, self.then.get(name), now.get(name)) {
                    Reading::Unmeasured(Why::Resting)
                } else {
                    temperature(name)
                };
            }
            self.then = now;
        }
        let stats = fs::read_to_string("/proc/diskstats");
        let now = Instant::now();
        let counters = stats.as_deref().map(parse_diskstats).unwrap_or_default();
        let secs = self.counted.map(|t| now.duration_since(t).as_secs_f64());
        self.counted = Some(now);
        for (name, d) in &mut self.disks {
            let rate = |pick: fn(&Counters) -> u64| match (
                counters.get(name),
                self.counters.get(name),
                secs,
            ) {
                (None, ..) => Reading::Unmeasured(Why::NotReported),
                (Some(new), Some(old), Some(s)) if s > 0.0 => {
                    let change = pick(new).saturating_sub(pick(old));
                    Reading::new(change as f64 / s, "/proc/diskstats")
                }
                _ => Reading::Unmeasured(Why::NoBaseline),
            };
            d.read_bps = rate(|c| c.read);
            d.write_bps = rate(|c| c.written);
            d.busy_share = rate(|c| c.busy_ms).map(|ms| (ms / 1000.0).min(1.0));
            d.queue = rate(|c| c.queued_ms).map(|ms| ms / 1000.0);
            d.read_iops = rate(|c| c.reads);
            d.write_iops = rate(|c| c.writes);
            let mean = |waited: Reading<f64>, requests: Reading<f64>| match requests.get() {
                Some(0.0) => Reading::Unmeasured(Why::NoTarget),
                Some(n) => waited.map(|ms| ms / n),
                None => waited,
            };
            d.latency_ms = mean(
                rate(|c| c.read_ms + c.write_ms),
                rate(|c| c.reads + c.writes),
            );
            d.read_ms = mean(rate(|c| c.read_ms), d.read_iops);
            d.write_ms = mean(rate(|c| c.write_ms), d.write_iops);
        }
        self.counters = counters;
        self.disks.values().cloned().collect()
    }
}

/// What passed through one disk between two looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traffic {
    /// Share of the time with a request on its way, 0..1.
    pub busy: f64,
    /// Mean milliseconds of a request; `None` without one.
    pub wait_ms: Option<f64>,
    /// Bytes per second.
    pub read: f64,
    pub written: f64,
}

/// Only the counters of the kernel: asks no disk for anything, so none is woken
/// and a disk that hangs cannot hold it up.
pub struct Meter {
    pub names: Vec<String>,
    before: HashMap<String, Counters>,
}

impl Meter {
    /// Real disks, neither parts of them nor what is built from them.
    pub fn find() -> Self {
        let entries = fs::read_dir("/sys/block").into_iter().flatten().flatten();
        let real = entries.filter(|e| {
            let sectors = fs::read_to_string(e.path().join("size")).unwrap_or_default();
            e.path().join("device").exists() && sectors.trim().parse::<u64>().unwrap_or(0) > 0
        });
        let mut names: Vec<String> = real
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with("sr"))
            .collect();
        names.sort();
        Self {
            names,
            before: HashMap::new(),
        }
    }

    /// For each name what passed since the last call, `secs` ago.
    pub fn read(&mut self, secs: f64) -> Vec<Result<Traffic, Why>> {
        let now = match fs::read_to_string("/proc/diskstats") {
            Ok(s) => parse_diskstats(&s),
            Err(e) => return vec![Err(Why::from(&e)); self.names.len()],
        };
        let one = |n: &String| match (now.get(n), self.before.get(n)) {
            (None, _) => Err(Why::NotReported),
            (Some(new), Some(old)) if secs > 0.0 => Ok(traffic(new, old, secs)),
            _ => Err(Why::NoBaseline),
        };
        let out = self.names.iter().map(one).collect();
        self.before = now;
        out
    }
}

fn traffic(new: &Counters, old: &Counters, secs: f64) -> Traffic {
    let since = |f: fn(&Counters) -> u64| f(new).saturating_sub(f(old)) as f64;
    let requests = since(|c| c.reads + c.writes);
    Traffic {
        busy: (since(|c| c.busy_ms) / 1000.0 / secs).min(1.0),
        wait_ms: (requests > 0.0).then(|| since(|c| c.read_ms + c.write_ms) / requests),
        read: since(|c| c.read) / secs,
        written: since(|c| c.written) / secs,
    }
}

/// Counters since boot, by kernel device name.
fn parse_diskstats(text: &str) -> HashMap<String, Counters> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_ascii_whitespace().collect();
            let n = |i: usize| f.get(i)?.parse::<u64>().ok();
            Some((
                f.get(2)?.to_string(),
                Counters {
                    read: n(5)? * SECTOR,
                    written: n(9)? * SECTOR,
                    reads: n(3)?,
                    writes: n(7)?,
                    read_ms: n(6)?,
                    write_ms: n(10)?,
                    busy_ms: n(12)?,
                    queued_ms: n(13)?,
                },
            ))
        })
        .collect()
}

struct Mount {
    point: String,
    fs: String,
    device: String,
}

fn parse_mounts(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|l| {
            let (left, right) = l.split_once(" - ")?;
            let point = unescape(left.split(' ').nth(4)?);
            let mut r = right.split(' ');
            let fs = r.next()?.to_string();
            let device = unescape(r.next()?);
            // Snap images are loops. A disc or an installation stick is written
            // once and always full.
            let image = matches!(fs.as_str(), "squashfs" | "erofs" | "iso9660")
                || device.starts_with("/dev/loop");
            (device.starts_with("/dev/") && !image).then_some(Mount { point, fs, device })
        })
        .collect()
}

/// mountinfo writes space, tab, newline and backslash as `\ooo`.
fn unescape(s: &str) -> String {
    [
        ("\\040", " "),
        ("\\011", "\t"),
        ("\\012", "\n"),
        ("\\134", "\\"),
    ]
    .iter()
    .fold(s.to_string(), |s, (from, to)| s.replace(from, to))
}

fn list(mountinfo: &str) -> BTreeMap<String, DiskInfo> {
    let mut out: BTreeMap<String, DiskInfo> = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut on = Mounted::new();
    for m in parse_mounts(mountinfo) {
        let Some(kernel_name) = fs::canonicalize(&m.device)
            .ok()
            .and_then(|p| Some(p.file_name()?.to_str()?.to_string()))
        else {
            continue;
        };
        let disk = physical_disk(Path::new("/sys/class/block"), &kernel_name);
        let d = out.entry(disk.clone()).or_insert_with(|| DiskInfo {
            name: format!("/dev/{disk}"),
            ..Default::default()
        });
        // One partition can be mounted many times (btrfs subvolumes, bind
        // mounts); its space counts once.
        let kernel = kernel_name.clone();
        if seen.insert(kernel_name) {
            d.partitions += 1;
            if let Some((total, available)) = space(&m.point) {
                d.total += total;
                d.used += total.saturating_sub(available);
            }
        }
        if !d.fs.split(", ").any(|f| f == m.fs) {
            if !d.fs.is_empty() {
                d.fs.push_str(", ");
            }
            d.fs.push_str(&m.fs);
        }
        let below = partition_below(Path::new("/sys/class/block"), &kernel);
        on.entry(below).or_default().push((m.point.clone(), m.fs));
        d.mounts.push(m.point);
    }
    for (disk, dir) in physical() {
        let d = out.entry(disk.clone()).or_insert_with(|| DiskInfo {
            name: format!("/dev/{disk}"),
            ..Default::default()
        });
        d.hardware = hardware(&dir, &disk, &on);
    }
    out
}

/// Real devices with a medium; loops, RAM disks and layers have no `device`.
fn physical() -> Vec<(String, PathBuf)> {
    fs::read_dir("/sys/block")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, dir)| {
            dir.join("device").exists() && !name.starts_with("sr") && sectors(dir) > 0
        })
        .collect()
}

fn text(p: &Path) -> String {
    fs::read_to_string(p).map_or(String::new(), |s| s.trim().to_string())
}

fn sectors(dir: &Path) -> u64 {
    text(&dir.join("size")).parse().unwrap_or(0)
}

type Mounted = HashMap<String, Vec<(String, String)>>;

fn hardware(dir: &Path, disk: &str, on: &Mounted) -> Hardware {
    let path = fs::canonicalize(dir).unwrap_or_default();
    let path = path.to_string_lossy();
    let has = |s: &str| path.contains(s);
    // Drives that can be reached over several paths sit under a virtual one.
    let bus = if has("/nvme/") || disk.starts_with("nvme") {
        Bus::Nvme
    } else if has("/usb") {
        Bus::Usb
    } else if has("/ata") {
        Bus::Sata
    } else if has("/mmc") {
        Bus::Card
    } else if ["/virtio", "/vbd-", "/VMBUS", "/vmbus"]
        .iter()
        .any(|s| has(s))
    {
        Bus::Virtual
    } else {
        Bus::Other
    };
    let model = [
        text(&dir.join("device/vendor")),
        text(&dir.join("device/model")),
    ];
    // SATA drives all carry the vendor "ATA", NVMe a PCI number.
    let model = match &model {
        [v, m] if v.is_empty() || v == "ATA" || v.starts_with("0x") => m.clone(),
        [v, m] => format!("{v} {m}"),
    };
    let firmware = [
        text(&dir.join("device/firmware_rev")),
        text(&dir.join("device/rev")),
    ];
    let mut partitions: Vec<(u32, Partition)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let number = text(&e.path().join("partition")).parse().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            Some((number, partition(&e.path(), name, on)))
        })
        .collect();
    partitions.sort_by_key(|(n, _)| *n);
    // A file system can fill the disk without any partition.
    if partitions.is_empty() && on.contains_key(disk) {
        partitions.push((0, partition(dir, disk.to_string(), on)));
    }
    Hardware {
        model,
        firmware: firmware
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        bus,
        size: sectors(dir) * SECTOR,
        rotational: text(&dir.join("queue/rotational")) == "1",
        removable: text(&dir.join("removable")) == "1",
        queue_depth: text(&dir.join("queue/nr_requests")).parse().ok(),
        link: (bus == Bus::Nvme)
            .then(|| pcie::link(&controller(dir).join("device")))
            .flatten(),
        partitions: partitions.into_iter().map(|(_, p)| p).collect(),
    }
}

fn partition(dir: &Path, name: String, on: &Mounted) -> Partition {
    let mounted = on.get(&name).map(Vec::as_slice).unwrap_or_default();
    // udev has already looked at what is on the partition.
    let udev = format!("/run/udev/data/b{}", text(&dir.join("dev")));
    let udev = text(Path::new(&udev));
    let known = udev
        .lines()
        .find_map(|l| l.strip_prefix("E:ID_FS_TYPE="))
        .unwrap_or_default();
    Partition {
        size: sectors(dir) * SECTOR,
        fs: mounted.first().map_or(known, |m| &m.1).to_string(),
        mounts: mounted.iter().map(|m| m.0.clone()).collect(),
        space: mounted
            .first()
            .and_then(|m| space(&m.0))
            .map(|(total, free)| (total, total.saturating_sub(free))),
        name,
    }
}

/// The partition or disk that LUKS or LVM layers rest on.
fn partition_below(class: &Path, name: &str) -> String {
    let mut below = fs::read_dir(class.join(name).join("slaves"))
        .into_iter()
        .flatten()
        .flatten();
    match (below.next(), below.next()) {
        (Some(only), None) => partition_below(class, &only.file_name().to_string_lossy()),
        _ => name.to_string(),
    }
}

/// Follow partitions and device-mapper layers (LUKS, LVM) down to the disk.
fn physical_disk(class: &Path, name: &str) -> String {
    let dir = class.join(name);
    if dir.join("partition").exists()
        && let Some(parent) = fs::canonicalize(&dir)
            .ok()
            .and_then(|p| Some(p.parent()?.file_name()?.to_str()?.to_string()))
    {
        return parent;
    }
    let mut below = fs::read_dir(dir.join("slaves"))
        .into_iter()
        .flatten()
        .flatten();
    match (below.next(), below.next()) {
        (Some(only), None) => physical_disk(class, &only.file_name().to_string_lossy()),
        // Built from several disks (RAID): the array is what gets used.
        _ => name.to_string(),
    }
}

fn space(mount: &str) -> Option<(u64, u64)> {
    let path = CString::new(mount).ok()?;
    let mut st = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is NUL-terminated and `st` is large enough; it is read
    // only after the call reported success.
    let st = unsafe {
        if libc::statvfs(path.as_ptr(), st.as_mut_ptr()) != 0 {
            return None;
        }
        st.assume_init()
    };
    Some((st.f_frsize * st.f_blocks, st.f_frsize * st.f_bavail))
}

/// A spinning disk nobody has used since the last look. Asking some of them
/// for their temperature starts their sleep timer anew.
fn may_spin_down(h: &Hardware, before: Option<&Counters>, now: Option<&Counters>) -> bool {
    h.rotational && h.bus != Bus::Virtual && (before.is_none() || before == now)
}

/// What the disk hangs on. With several paths to an NVMe drive `device` is
/// only the group of its controllers; the first of them stands for it.
fn controller(dir: &Path) -> PathBuf {
    let device = dir.join("device");
    let member = fs::read_dir(&device)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| device.join("subsysnqn").exists() && e.path().join("transport").exists())
        .map(|e| e.path())
        .min();
    member.unwrap_or(device)
}

/// Composite NVMe or `drivetemp` sensor of the disk's controller.
fn temperature(disk: &str) -> Reading<f32> {
    let dir = PathBuf::from(format!("/sys/block/{disk}"));
    let sensor = fs::read_dir(controller(&dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("hwmon"))
        .find_map(|e| {
            let text = fs::read_to_string(e.path().join("temp1_input")).ok()?;
            text.trim().parse::<f32>().ok()
        });
    Reading::from_option(sensor.map(|t| t / 1000.0), "hwmon")
}

/// Disks whose scheduler looks at the priority of a request. With others, or
/// none, changing it would have no effect.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Priorities {
    /// Every level counts.
    pub all: Vec<String>,
    /// Only the class counts, so of the lower ones just "idle" does something.
    pub classes: Vec<String>,
}

pub fn priorities() -> Priorities {
    let mut out = Priorities::default();
    let disks = fs::read_dir("/sys/block").into_iter().flatten().flatten();
    for d in disks {
        let s = fs::read_to_string(d.path().join("queue/scheduler")).unwrap_or_default();
        let name = d.file_name().to_string_lossy().into_owned();
        if s.contains("[bfq]") {
            out.all.push(name);
        } else if s.contains("[mq-deadline]") {
            out.classes.push(name);
        }
    }
    out.all.sort();
    out.classes.sort();
    out
}

#[cfg(test)]
#[path = "disks_tests.rs"]
mod tests;
