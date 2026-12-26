use super::*;

fn value(items: &[Item], key: Key) -> Result<&str, Why> {
    let i = items.iter().find(|i| i.key == key).unwrap();
    i.value.as_deref().map_err(|w| *w)
}

#[test]
fn ids_are_unique() {
    let mut ids: Vec<&str> = Key::ALL.iter().map(|k| k.id()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), Key::ALL.len());
}

const MEMORY: &str = "E:MEMORY_ARRAY_MAX_CAPACITY=137438953472
E:MEMORY_DEVICE_0_PRESENT=0
E:MEMORY_DEVICE_0_PART_NUMBER=Unknown
E:MEMORY_DEVICE_1_SIZE=34359738368
E:MEMORY_DEVICE_1_LOCATOR=DIMMA2
E:MEMORY_DEVICE_1_SPEED_MTS=6000
E:MEMORY_DEVICE_1_PART_NUMBER=EXAMPLE-6000
E:MEMORY_DEVICE_1_SERIAL_NUMBER=SN12345XYZ
E:MEMORY_DEVICE_1_CONFIGURED_SPEED_MTS=4800
E:MEMORY_DEVICE_3_SIZE=34359738368
E:MEMORY_DEVICE_3_LOCATOR=DIMMB2
E:MEMORY_DEVICE_3_SPEED_MTS=6000
E:MEMORY_DEVICE_3_PART_NUMBER=EXAMPLE-6000
E:MEMORY_DEVICE_3_CONFIGURED_SPEED_MTS=4800
";

#[test]
fn memory_runs_at_the_configured_speed_not_at_the_rated_one() {
    let m = memory(Ok(MEMORY));
    assert_eq!(value(&m, Key::MemorySpeed), Ok("4800"));
    assert_eq!(value(&m, Key::MemoryRated), Ok("6000"));
    assert_eq!(value(&m, Key::MemorySize), Ok("68719476736"));
    let modules = value(&m, Key::MemoryModules).unwrap();
    assert_eq!(modules, "DIMMA2: EXAMPLE-6000, DIMMB2: EXAMPLE-6000");
    assert!(
        !format!("{m:?}").contains("SN12345XYZ"),
        "no serial numbers"
    );
}

#[test]
fn what_cannot_be_read_is_no_value() {
    let none = memory(Err(&Why::PermissionDenied));
    assert_eq!(value(&none, Key::MemorySpeed), Err(Why::PermissionDenied));
    let silent = memory(Ok("E:MEMORY_DEVICE_0_SIZE=1024\n"));
    assert_eq!(value(&silent, Key::MemorySpeed), Err(Why::NotReported));
    // A virtual machine lists no modules at all.
    assert_eq!(
        value(&memory(Ok("")), Key::MemorySize),
        Err(Why::NotReported)
    );
}

#[test]
fn agesa_is_the_text_behind_its_mark() {
    let table = b"\x0b\0American\0AGESA!V9\0ComboAm5PI 1.3.0.1f\0\0more";
    assert_eq!(agesa(table).as_deref(), Some("ComboAm5PI 1.3.0.1f"));
    assert_eq!(agesa(b"no such mark\0x\0"), None);
    assert_eq!(agesa(b"AGESA!V9"), None);
}

#[test]
fn only_options_about_devices_are_kept() {
    let line =
        "BOOT_IMAGE=/boot/x root=UUID=1234 ro quiet pcie_aspm=off amdgpu.runpm=0 luks.name=a=me";
    assert_eq!(options(line), "pcie_aspm=off amdgpu.runpm=0");
}

#[test]
fn the_log_names_firmware_and_kernel_of_an_earlier_start() {
    let log = "Linux version 7.0.0-56-generic (builder) (gcc) #56 SMP
DMI: Example Co., Ltd. EX-1/BOARD X (EX-1), BIOS 1.A82 03/19/2026
DMI: Memory slots populated: 2/4
microcode: Current revision: 0x0b404035
";
    let p = from_log(log);
    assert_eq!(value(&p, Key::Kernel), Ok("7.0.0-56-generic"));
    assert_eq!(value(&p, Key::Bios), Ok("1.A82"));
    assert_eq!(value(&p, Key::BiosDate), Ok("03/19/2026"));
    assert_eq!(value(&p, Key::Microcode), Ok("0xb404035"));
    assert!(from_log("").is_empty());
}

#[test]
fn this_computer_answers_without_waking_anything() {
    let sleeps = |d: &Device| d.power.status.as_deref() == Some("suspended");
    // Others wake devices as well, but not in every round.
    let woken = || {
        let before = devices::list();
        assert!(read_with(&before).get(Key::Kernel).is_some());
        let after = devices::list();
        let pairs = before.iter().zip(&after);
        let woken = pairs.filter(|(a, b)| a.bdf == b.bdf && sleeps(a) && !sleeps(b));
        woken.map(|(a, _)| a.bdf.clone()).collect::<Vec<_>>()
    };
    let rounds: Vec<_> = (0..5).map(|_| woken()).collect();
    for bdf in &rounds[0] {
        assert!(rounds.iter().any(|r| !r.contains(bdf)), "{bdf}");
    }
}
