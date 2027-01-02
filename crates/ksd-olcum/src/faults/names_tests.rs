use super::*;

const USB: &str = "\
# list
1c4f  SiGma Micro
\t0002  Keyboard TRACER
\t\t01  An interface
046d  Logitech, Inc.
\tc542  A receiver
C 03  Human Interface Device
\t01  Boot Interface Subclass
";

const HWDB: &str = "\
# This file is part of systemd.

usb:v1C4F*
 ID_VENDOR_FROM_DATABASE=SiGma Micro

usb:v1C4Fp0002*
 ID_MODEL_FROM_DATABASE=Keyboard TRACER

pci:v00001002*
 ID_VENDOR_FROM_DATABASE=Advanced Micro Devices, Inc. [AMD/ATI]

pci:v00001002d000073BF*
 ID_MODEL_FROM_DATABASE=Navi 21

pci:v00001002d000073BFsv0000103Csd00001234*
 ID_MODEL_FROM_DATABASE=Navi 21 (a board)
";

#[test]
fn a_model_no_list_knows_leaves_its_maker() {
    let keys = [(0x1c4f, 0x0002), (0x1c4f, 0x0202), (0x046d, 0xc542), (1, 1)];
    let own = |maker: &str, model: &str| Some((maker.to_string(), model.to_string()));
    for all in [in_ids(USB, &keys), in_hwdb(HWDB, &keys)] {
        assert_eq!(
            all.get(&keys[0]).cloned(),
            own("SiGma Micro", "Keyboard TRACER")
        );
        assert_eq!(all.get(&keys[1]).cloned(), own("SiGma Micro", ""));
        assert_eq!(all.get(&keys[3]), None);
    }
    assert_eq!(in_ids(USB, &keys)[&keys[2]].1, "A receiver");
}

#[test]
fn the_database_of_systemd_names_pci_devices_too() {
    let all = in_hwdb(HWDB, &[(0x1002, 0x73bf)]);
    let (maker, model) = &all[&(0x1002, 0x73bf)];
    assert_eq!((short(maker), model.as_str()), ("AMD/ATI", "Navi 21"));
}

#[test]
fn a_short_first_word_is_not_the_whole_maker() {
    assert_eq!(short("Red Hat, Inc."), "Red Hat");
    assert_eq!(short("ASMedia Technology Inc."), "ASMedia");
    assert_eq!(short("NVIDIA Corporation"), "NVIDIA");
    assert_eq!(short("Advanced Micro Devices, Inc. [AMD/ATI]"), "AMD/ATI");
}
