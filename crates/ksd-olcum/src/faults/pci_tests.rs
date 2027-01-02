use super::*;

const DB: &str = "\
# list
1002  Advanced Micro Devices, Inc. [AMD/ATI]
\t13c0  Granite Ridge [Radeon Graphics]
\t\t1002 13c0  A board
\t73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]
10de  NVIDIA Corporation
\t13c0  GM204 [GeForce GTX 980]
1b21  ASMedia Technology Inc.
\t2421  ASM4242 PCIe Switch Upstream Port
C 03  Display controller
\t00  VGA compatible controller
";

#[test]
fn a_line_of_the_start_names_the_device() {
    let m = "pci 0000:0f:00.0: [1b21:2421] type 01 class 0x060400 PCIe Switch Upstream Port";
    let id = Id {
        vendor: 0x1b21,
        device: 0x2421,
        class: 0x0604,
    };
    assert_eq!(from_log(m), Some(("0000:0f:00.0", id)));
    for m in [
        "pci 0000:0f:00.0: PCI bridge to [bus 10-72]",
        "pci 0000:0f:00.0: [1b21:2421] type 01",
        "pci x: [1b21:2421] type 01 class 0x060400",
    ] {
        assert_eq!(from_log(m), None, "{m}");
    }
}

#[test]
fn the_same_number_of_another_maker_is_another_device() {
    let id = |vendor, device| Id {
        vendor,
        device,
        class: 0,
    };
    let ids = [id(0x1002, 0x13c0), id(0x1b21, 0x2421), id(0x1002, 0x0001)];
    let keys: Vec<_> = ids.iter().map(|i| (i.vendor, i.device)).collect();
    let names = called(&ids, &names::in_ids(DB, &keys));
    assert_eq!(names[&ids[0]], "AMD/ATI Granite Ridge [Radeon Graphics]");
    assert_eq!(names[&ids[1]], "ASMedia ASM4242 PCIe Switch Upstream Port");
    assert_eq!(names.get(&ids[2]), None);
}

#[test]
fn a_counter_the_kernel_does_not_keep_is_not_zero() {
    assert_eq!(counted("Undefined 0\nTOTAL_ERR_NONFATAL 3\n"), Some(3));
    assert_eq!(counted(""), None);
    assert_eq!(errors("../../../etc"), None);
}
