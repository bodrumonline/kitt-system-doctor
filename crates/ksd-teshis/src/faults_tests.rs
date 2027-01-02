use super::*;

#[test]
fn every_class_is_explained_in_both_languages() {
    for c in Class::ALL {
        let a = about(c);
        let all = [&a.title, &a.meaning]
            .into_iter()
            .chain(&a.causes)
            .chain(a.remedies.iter().map(|r| &r.step));
        for t in all {
            assert!(!t.tr.is_empty() && !t.en.is_empty(), "{c:?}");
        }
        assert!(!a.causes.is_empty() && !a.remedies.is_empty(), "{c:?}");
    }
}

#[test]
fn titles_differ() {
    let mut all: Vec<String> = Class::ALL.iter().map(|c| about(*c).title.en).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), Class::ALL.len());
}

#[test]
fn a_step_that_failed_is_not_told_as_a_recovery() {
    let log = ksd_olcum::faults::from_case(
        "one 5 1000.0 kernel: Linux version 7
one 3 2000.0 kernel: hid-generic 0003:045E:0745.0002: probe with driver hid-generic failed with error -22
one 3 2100.0 kernel: usb usb3-port1: unable to enumerate USB device
one 4 2200.0 kernel: demo 0000:a9:00.0: PM: failed to suspend: error -5
one 4 2300.0 kernel: ACPI: \\_SB.PCI0: Cannot transition to power state D3hot
one 4 2350.0 kernel: demo 0000:aa:00.0: Runtime PM usage count underflow!
one 3 2400.0 kernel: demo 0000:ab:00.0: Unable to change power state from D3cold to D0, device inaccessible
",
    );
    let all = ksd_olcum::faults::find_on(&log, &ksd_olcum::faults::Host::none()).all;
    let of = |c: Class, place: &str| {
        let hit = |f: &&Fault| f.class == c && f.raw.iter().any(|(_, t)| t.contains(place));
        all.iter().find(hit).unwrap_or_else(|| panic!("{c:?}"))
    };
    for f in [
        of(Class::Hid, ""),
        of(Class::UsbSetup, ""),
        of(Class::RuntimePm, "a9:"),
        of(Class::RuntimePm, "aa:"),
        of(Class::Acpi, ""),
    ] {
        assert!(!recovering(f), "{:?}", f.class);
        for t in [pattern(f.pattern), ended(f), line(f)] {
            assert!(!t.en.contains("ecover"), "{}", t.en);
            assert!(!t.tr.to_lowercase().contains("kurtar"), "{}", t.tr);
        }
    }
    assert_eq!(of(Class::Hid, "").outcome, Outcome::Undone);
    assert_eq!(of(Class::RuntimePm, "aa:").outcome, Outcome::Unknown);
    // The look-alike: the kernel could not bring the device back.
    let lost = of(Class::PcieResume, "");
    assert!(recovering(lost));
    assert_eq!(ended(lost).en, "Recovery failed");
}
