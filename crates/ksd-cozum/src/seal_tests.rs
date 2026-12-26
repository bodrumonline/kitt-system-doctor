use super::*;

fn secrets(computer: &str, boot: &str) -> Secrets {
    Secrets {
        computer: computer.into(),
        boot: boot.into(),
    }
}

#[test]
fn only_the_same_computer_knows_its_report() {
    let here = secrets("a", "1");
    let o = Origin::new(&here, [7; 16], 1000);
    assert!(o.is_here(&here) && o.is_same_boot(&here));
    assert!(o.is_here(&secrets("a", "2")) && !o.is_same_boot(&secrets("a", "2")));
    assert!(!o.is_here(&secrets("b", "1")));
    // Without a secret of its own every computer would be the same.
    let none = secrets("", "1");
    assert!(!Origin::new(&none, [7; 16], 1000).is_here(&none));
}

#[test]
fn a_report_cannot_be_made_younger_or_be_exchanged() {
    let here = secrets("a", "1");
    let o = Origin::new(&here, [7; 16], 1000);
    let younger = Origin {
        created: 2000,
        ..o.clone()
    };
    let other = Origin {
        report: Origin::new(&here, [8; 16], 1000).report,
        ..o
    };
    assert!(!younger.is_here(&here) && !other.is_here(&here));
}

#[test]
fn two_reports_have_nothing_in_common() {
    let here = secrets("a", "1");
    let (x, y) = (
        Origin::new(&here, [1; 16], 1000),
        Origin::new(&here, [2; 16], 1000),
    );
    assert_ne!(x.computer, y.computer);
    assert_ne!(x.boot, y.boot);
    let id = |o: &Origin| o.target(&here, Kind::Service, "user\ndemo.service");
    assert_ne!(id(&x), id(&y));
}

#[test]
fn a_process_is_named_together_with_its_start() {
    let (one, two) = (secrets("a", "1"), secrets("a", "2"));
    let o = Origin::new(&one, [1; 16], 1000);
    let id = o.target(&one, Kind::Process, "42\n100");
    assert_eq!(id, o.target(&one, Kind::Process, "42\n100"));
    assert_ne!(id, o.target(&one, Kind::Process, "42\n101"));
    assert_ne!(id, o.target(&two, Kind::Process, "42\n100"));
    let service = |s| o.target(s, Kind::Service, "demo");
    assert_eq!(service(&one), service(&two));
    assert_eq!(Kind::of(&id), Some(Kind::Process));
    assert_eq!(Kind::of("process-42"), None);
    assert_eq!(Kind::of("file-0123456789abcdef"), None);
}
