use super::*;
use crate::crashes::Process;
use crate::crashes::desktop::{Desktop, Omen, Role};
use crate::faults::{find_on, from_case};

const TWO: &str = "a 5 1000 kernel: Linux version 7
a 6 1000 kernel: pci 0000:a3:00.0: [1002:73bf] type 00 class 0x030000 PCIe Legacy Endpoint
a 6 1000 kernel: pci 0000:a7:00.0: [8086:56a0] type 00 class 0x030000 PCIe Legacy Endpoint
a 6 1005 kernel: [drm] Initialized amdgpu 3.64.0 for 0000:a3:00.0 on minor 1
a 6 1005 kernel: [drm] Initialized xe 1.1.0 for 0000:a7:00.0 on minor 2
a 6 1006 kernel: amdgpu 0000:a3:00.0: [drm] Cannot find any crtc or sizes
a 6 1007 kernel: xe 0000:a7:00.0: [drm] fb0: xedrmfb frame buffer device
";

fn complaint(card: Option<u32>) -> Record {
    Record {
        at: 1500.0,
        boot: "a".into(),
        program: "gnome-shell".into(),
        process: Some(Process {
            desktop: Some(Box::new(Desktop {
                role: Role::Screen,
                before: vec![Omen {
                    at: 1400.0,
                    text: String::new(),
                    card,
                }],
                omens: 1,
                ended: vec![],
                closing: false,
                units: vec![],
            })),
            ..Process::default()
        }),
        ..Record::default()
    }
}

#[test]
fn the_card_that_shows_the_picture_and_the_one_a_program_named_are_told_apart() {
    let mut log = from_case(TWO);
    log.records.push(complaint(Some(1)));
    let found = find_on(&log, &Host::none());
    let b = &found.boots[0];
    let named = b.card(1).unwrap();
    assert_eq!(named.hardware.address, "0000:a3:00.0");
    assert_eq!(named.hardware.matched, Match::Exact);
    assert!(named.dark && !named.shown);
    assert!(b.card(2).unwrap().shown);
    // A number of this start that no driver gave out.
    assert_eq!(b.card(0), None);
}

#[test]
fn without_anything_to_tell_no_card_is_looked_up() {
    let mut log = from_case(TWO);
    log.records.push(complaint(None));
    assert!(find_on(&log, &Host::none()).boots[0].cards.is_empty());
}
