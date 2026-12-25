use super::*;

const AMD: &str =
    "# comment\n1.0.0\n73BF,\tC0,\tAMD Radeon RX 6900 XT\n73BF,\tC1,\tAMD Radeon RX 6800 XT\n";
const PCI: &str = "1001  Other\n\t73bf  Wrong vendor\n1002  AMD/ATI\n\t13c0  Granite Ridge [Radeon Graphics]\n\t73bf  Navi 21\n\t\t1043 04f2  Subsystem\n10de  NVIDIA\n\t2684  AD102 [GeForce RTX 4090]\n";

#[test]
fn revision_selects_the_exact_amd_model() {
    let n = |rev| from_amd_ids(AMD, 0x73bf, rev);
    assert_eq!(n(0xc1).as_deref(), Some("AMD Radeon RX 6800 XT"));
    assert_eq!(n(0xc0).as_deref(), Some("AMD Radeon RX 6900 XT"));
    assert_eq!(n(0xff), None);
}

#[test]
fn pci_names_are_looked_up_within_the_vendor() {
    assert_eq!(
        from_pci_ids(PCI, 0x1002, 0x73bf).as_deref(),
        Some("Navi 21")
    );
    assert_eq!(
        from_pci_ids(PCI, 0x10de, 0x2684).as_deref(),
        Some("AD102 [GeForce RTX 4090]")
    );
    assert_eq!(from_pci_ids(PCI, 0x1002, 0x2684), None);
}
