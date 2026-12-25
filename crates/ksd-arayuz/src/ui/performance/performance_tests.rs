use super::*;

#[test]
fn every_device_opens_its_own_page() {
    let mut s = State::default();
    for (id, page) in [
        ("cpu", tab::CPU),
        ("mem", tab::MEMORY),
        ("gpu1", tab::GPU),
        ("disk0", tab::DISKS),
        ("net2", tab::NETWORK),
        ("battery", tab::BATTERY),
    ] {
        s.select(id);
        assert_eq!(s.section.tab(), page, "{id}");
        assert!(is_hardware(page));
        // Opening its page keeps the chosen device.
        let chosen = s.section;
        s.enter(page);
        assert!(s.section == chosen);
    }
    assert!(!is_hardware(tab::PROCESSES));
    s.enter(tab::GPU);
    assert!(s.section == Section::Gpu(0));
}
