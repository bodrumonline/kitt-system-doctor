use super::*;
use ksd_olcum::gpu::GpuInfo;
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::sensors::Fan;

fn chip(part: Part, temps: Vec<Temp>, fans: Vec<Fan>) -> Chip {
    Chip {
        part,
        driver: "x".into(),
        device: String::new(),
        temps,
        fans,
    }
}

fn temp(v: f32, warm: Option<f32>) -> Temp {
    Temp {
        label: String::new(),
        celsius: Reading::new(v, "hwmon"),
        warm,
        critical: None,
    }
}

#[test]
fn missing_board_fans_are_explained_not_shown_as_zero() {
    let card = GpuInfo {
        name: "Card".into(),
        fan_rpm: Reading::new(900, "hwmon"),
        ..GpuInfo::default()
    };
    let asleep = GpuInfo {
        fan_rpm: Reading::Unmeasured(Why::Asleep),
        ..GpuInfo::default()
    };
    let snap = Snapshot {
        gpus: vec![card, asleep],
        ..Snapshot::default()
    };
    let mut shown = Groups::default();
    let chips = [
        chip(Part::Memory, vec![temp(40.0, Some(55.0))], vec![]),
        chip(Part::Memory, vec![temp(60.0, Some(55.0))], vec![]),
    ];
    let (left, right) = shown.show(groups(&chips, &snap));
    use slint::Model;
    let all: Vec<_> = left.iter().chain(right.iter()).collect();
    let fans = all.iter().find(|g| !g.note.is_empty()).unwrap();
    assert_eq!(fans.rows.row_count(), 1);
    let modules = all
        .iter()
        .find(|g| g.rows.row_count() == 2)
        .expect("both modules in one group");
    assert_eq!(modules.rows.row_data(0).unwrap().level, 0);
    assert_eq!(modules.rows.row_data(1).unwrap().level, 2);
}
