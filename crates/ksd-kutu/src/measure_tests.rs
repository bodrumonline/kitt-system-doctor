use super::*;

fn record(up: f64, text: &str) -> Record {
    Record {
        at: 1000.0 + up,
        up,
        text: text.into(),
        ..Record::default()
    }
}

#[test]
fn a_fault_is_noted_once_a_minute_and_for_each_card() {
    let mut n = Noted::since(10.0);
    let fence = |up, bdf: &str| {
        record(
            up,
            &format!("amdgpu {bdf}: Fence fallback timer expired on ring sdma0"),
        )
    };
    let first = n.pick(vec![
        fence(9.0, "0000:73:00.0"),
        fence(11.0, "0000:73:00.0"),
        fence(11.5, "0000:73:00.0"),
        fence(12.0, "0000:03:00.0"),
    ]);
    let ups: Vec<f64> = first.iter().map(|e| e.up).collect();
    assert_eq!(ups, [11.0, 12.0], "nothing from before, nothing twice");
    // The next look overlaps with the last one.
    let again = n.pick(vec![
        fence(12.0, "0000:03:00.0"),
        fence(20.0, "0000:73:00.0"),
    ]);
    assert_eq!(again, []);
    let later = n.pick(vec![fence(80.0, "0000:73:00.0")]);
    assert_eq!((later.len(), later[0].n), (1, 2));
}

#[test]
fn a_flood_cannot_push_everything_else_out() {
    let mut n = Noted::since(0.0);
    let name = |i: u8| ((b'a' + i) as char).to_string().repeat(4);
    let many = (0..26).map(|i| record(1.0 + f64::from(i), &name(i)));
    assert_eq!(n.pick(many.collect()).len(), MOST_EVENTS);
}

#[test]
fn what_is_left_out_is_not_shown_as_nothing() {
    let g = |vendor: &str, driver: &str, load| GpuInfo {
        vendor: vendor.into(),
        driver: driver.into(),
        util_pct: load,
        temp_c: Reading::new(50.0, "test"),
        ..GpuInfo::default()
    };
    let intel = shown(&g("Intel", "xe", Reading::new(0.0, "test")));
    assert_eq!(intel.load, Err(Why::NotAsked));
    assert_eq!(intel.celsius, Ok(50.0));
    let nvidia = shown(&g(
        "NVIDIA",
        "nvidia",
        Reading::Unmeasured(Why::NotReported),
    ));
    assert_eq!(nvidia, all(Err(Why::NotAsked)));
    let asleep = shown(&g("NVIDIA", "nvidia", Reading::Unmeasured(Why::Asleep)));
    assert_eq!(asleep, all(Err(Why::Asleep)));
}
