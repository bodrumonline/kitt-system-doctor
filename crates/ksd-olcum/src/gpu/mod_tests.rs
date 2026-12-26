use super::*;

fn found(address: &str, vendor: u32, driver: &str) -> Found {
    Found {
        device: PathBuf::from(format!("/nonexistent/{address}")),
        vendor,
        driver: driver.into(),
    }
}

fn collector(found: Vec<Found>) -> GpuCollector {
    let mut c = GpuCollector {
        nvml: None,
        nvml_missing: true,
        cards: Vec::new(),
        scanned: Instant::now(),
        ram_total: 0,
        only: None,
    };
    c.update(found);
    c.nvml_missing = true;
    c
}

#[test]
fn a_card_without_a_usable_driver_is_listed_without_numbers() {
    let mut c = collector(vec![
        found("a", scan::NVIDIA, ""),
        found("b", scan::NVIDIA, "nvidia"),
        found("c", 0x1af4, "virtio-pci"),
        found("d", scan::AMD, "vfio-pci"),
    ]);
    let cards = c.sample(&Vec::new, Depth::Sensors);
    assert_eq!(cards.len(), 4);
    for g in &cards {
        assert_eq!(g.util_pct.why(), Some(Why::NotReported), "{g:?}");
        assert_eq!(g.mem_used.why(), Some(Why::NotReported));
        assert_eq!(g.temp_c.why(), Some(Why::NotReported));
    }
    assert_eq!(cards[0].vendor, "NVIDIA");
    assert_eq!(cards[0].driver, "");
}

#[test]
fn a_supported_driver_without_files_reports_no_zeroes() {
    let mut c = collector(vec![
        found("a", scan::AMD, "radeon"),
        found("b", scan::INTEL, "xe"),
    ]);
    for g in c.sample(&Vec::new, Depth::Limits) {
        for v in [g.util_pct, g.temp_c, g.power_w, g.fan_pct] {
            assert!(v.get().is_none(), "{g:?}");
        }
        assert!(g.mem_used.get().is_none() && g.clock_mhz.get().is_none());
    }
}

#[test]
fn cards_come_and_go_without_losing_the_others() {
    let mut c = collector(vec![found("a", scan::AMD, "amdgpu")]);
    if let Kind::Amd(rest) = &mut c.cards[0].kind {
        let past = Instant::now() - Duration::from_secs(10);
        rest.after_read(past, true, Some(Duration::from_secs(60)));
        rest.after_read(Instant::now(), true, Some(Duration::from_secs(60)));
    }
    let resting = |c: &GpuCollector| {
        c.cards.iter().any(|c| match &c.kind {
            Kind::Amd(r) => r.is_resting(Instant::now()),
            _ => false,
        })
    };
    assert!(resting(&c));
    c.update(vec![
        found("a", scan::AMD, "amdgpu"),
        found("b", scan::NVIDIA, ""),
    ]);
    assert_eq!(c.cards.len(), 2);
    assert!(resting(&c), "the first card's state was lost");
    // The same card with a driver is a new start.
    c.update(vec![found("b", scan::NVIDIA, "nvidia")]);
    assert!(matches!(
        c.cards[..],
        [Card {
            kind: Kind::Nvidia(_),
            ..
        }]
    ));
}
