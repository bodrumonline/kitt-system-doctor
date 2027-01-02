use super::*;

const CASE: &str = include_str!("case.txt");

fn on_none(log: &Log) -> Faults {
    find_on(log, &Host::none())
}

fn case() -> Faults {
    on_none(&from_case(CASE))
}

fn one<'a>(f: &'a Faults, boot: &str, class: Class) -> &'a Fault {
    let mut all = f.all.iter().filter(|x| x.boot == boot && x.class == class);
    let found = all
        .next()
        .unwrap_or_else(|| panic!("no {class:?} in {boot}: {:#?}", f.all));
    assert!(all.next().is_none(), "{class:?} is there twice");
    found
}

#[test]
fn the_switch_that_did_not_wake_is_a_failed_recovery() {
    let f = case();
    let p = one(&f, "one", Class::PcieResume);
    assert_eq!(p.level, Level::Serious);
    assert_eq!(p.pattern, Pattern::FailedRecovery);
    assert_eq!(p.outcome, Outcome::Failed);
    assert_eq!((p.records, p.times), (7, 1));
    let h = p.hardware.as_ref().unwrap();
    assert_eq!(h.address, "0000:0f:00.0");
    assert_eq!(h.id.unwrap().device, 0x2421);
    assert_eq!(h.matched, Match::Exact);
}

#[test]
fn the_fences_belong_to_the_graphics_of_the_processor() {
    let f = case();
    let g = one(&f, "one", Class::GpuFence);
    let h = g.hardware.as_ref().unwrap();
    assert_eq!(
        (h.address.as_str(), h.id.unwrap().device),
        ("0000:73:00.0", 0x13c0)
    );
    assert_eq!(g.parts, ["comp_1.1.1", "sdma0", "comp_1.0.1"]);
    assert_eq!((g.times, g.pattern), (3, Pattern::Repeated));
    assert_eq!(g.level, Level::Serious);
    // The card in the slot had no fault in this start.
    let card = |x: &&Fault| {
        x.boot == "one"
            && x.hardware
                .as_ref()
                .is_some_and(|h| h.address == "0000:03:00.0")
    };
    assert_eq!(f.all.iter().filter(card).count(), 0);
}

#[test]
fn an_address_means_what_it_meant_in_its_own_start() {
    let f = case();
    let g = one(&f, "three", Class::GpuFence);
    let h = g.hardware.as_ref().unwrap();
    // In the first start this address was the USB4 controller.
    assert_eq!(
        (h.address.as_str(), h.id.unwrap().device),
        ("0000:72:00.0", 0x13c0)
    );
    assert_eq!((g.level, g.pattern), (Level::Warning, Pattern::Repeated));
}

#[test]
fn the_end_without_a_shutdown_belongs_to_the_start_that_ended() {
    let f = case();
    let ends: Vec<End> = f.boots.iter().map(|b| b.ended).collect();
    assert_eq!(ends, [End::Unclean, End::Orderly, End::Unclean, End::Open]);
    let e = one(&f, "one", Class::UncleanEnd);
    assert_eq!(e.certainty, Certainty::Concluded);
    assert_eq!(e.level, Level::Warning);
    assert_eq!((e.first, e.raw[1].0), (99484.7, 99670.0));
    assert!(f.boots[0].damaged && !f.boots[1].damaged);
    // An ordinary reason of the reset is told, but is no fault.
    assert_eq!(f.boots[0].reset, ["ACPI power state transition occurred"]);
    assert!(!f.all.iter().any(|x| x.class == Class::Machine));
}

#[test]
fn what_every_start_writes_stays_a_note() {
    let f = case();
    for boot in ["one", "two"] {
        assert_eq!(one(&f, boot, Class::Display).level, Level::Note);
        assert_eq!(one(&f, boot, Class::DisplayLink).level, Level::Note);
    }
    assert!(f.grave().all(|x| x.boot != "two"));
}

#[test]
fn only_faults_of_the_same_time_and_start_are_related() {
    let f = case();
    let p = one(&f, "one", Class::PcieResume);
    let id = |boot, class| one(&f, boot, class).id.clone();
    assert!(p.related.contains(&id("one", Class::GpuFence)));
    assert!(!p.related.contains(&id("one", Class::Display)));
    assert!(!p.related.contains(&id("three", Class::GpuFence)));
}

#[test]
fn ids_stay_the_same_and_differ_from_each_other() {
    let (a, b) = (case(), case());
    let ids = |f: &Faults| f.all.iter().map(|x| x.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&a), ids(&b));
    let set: HashSet<String> = ids(&a).into_iter().collect();
    assert_eq!(set.len(), a.all.len());
}

const RING: &str =
    "a 3 10 kernel: amdgpu 0000:03:00.0: ring gfx_0.0.0 timeout, signaled seq=1, emitted seq=2\n";

fn with(more: &str) -> Faults {
    on_none(&from_case(&format!("{RING}{more}")))
}

#[test]
fn a_reset_that_worked_and_one_that_did_not() {
    let good = with(
        "a 6 11 kernel: amdgpu 0000:03:00.0: GPU reset begin!\n\
         a 6 14 kernel: amdgpu 0000:03:00.0: GPU reset(1) succeeded!\n",
    );
    let r = one(&good, "a", Class::GpuReset);
    assert_eq!((r.outcome, r.level), (Outcome::Recovered, Level::Warning));
    let hung = one(&good, "a", Class::GpuRing);
    assert_eq!(
        (hung.outcome, hung.level),
        (Outcome::Recovered, Level::Warning)
    );

    let bad = with(
        "a 6 11 kernel: amdgpu 0000:03:00.0: GPU reset begin!\n\
         a 3 14 kernel: amdgpu 0000:03:00.0: GPU reset(1) failed\n",
    );
    let r = one(&bad, "a", Class::GpuReset);
    assert_eq!((r.outcome, r.level), (Outcome::Failed, Level::Critical));
    assert_eq!(r.pattern, Pattern::FailedRecovery);
    assert_eq!(one(&bad, "a", Class::GpuRing).outcome, Outcome::Failed);

    // Nothing says how it went on: that is not a success.
    let open = with("");
    let hung = one(&open, "a", Class::GpuRing);
    assert_eq!(
        (hung.outcome, hung.level),
        (Outcome::Unknown, Level::Serious)
    );
}

#[test]
fn a_reset_of_another_card_answers_nothing() {
    let f = with("a 6 14 kernel: amdgpu 0000:73:00.0: GPU reset(1) succeeded!\n");
    assert_eq!(one(&f, "a", Class::GpuRing).outcome, Outcome::Unknown);
}

#[test]
fn a_kernel_job_never_becomes_grave_by_repetition() {
    let line =
        |t: u32| format!("a 4 {t} kernel: workqueue: f [amdgpu] hogged CPU for >10000us 4 times\n");
    let text: String = (0..20).map(|i| line(i * 100)).collect();
    let f = on_none(&from_case(&text));
    assert_eq!((f.all[0].times, f.all[0].level), (20, Level::Note));
    assert_eq!(f.all[0].certainty, Certainty::Unnamed);
}

#[test]
fn errors_without_a_rule_are_counted_not_dropped() {
    let f = on_none(&from_case(
        "a 3 1 kernel: snd_hda_intel 0000:73:00.1: no codecs found!\n\
         a 3 2 kernel:  Process game pid 1 thread game pid 1\n\
         a 4 3 kernel: a warning\n",
    ));
    assert!(f.all.is_empty());
    assert_eq!(f.unsorted.len(), 1);
}

#[test]
fn a_reset_the_hardware_explains_is_a_crash() {
    let f = on_none(&from_case(
        "a 5 1 kernel: Linux version 7\n\
         b 5 90 kernel: Linux version 7\n\
         b 6 90 kernel: x86/amd: Previous system reset reason [0x08000800]: an uncorrected error caused a data fabric sync flood event\n",
    ));
    let m = one(&f, "a", Class::Machine);
    assert_eq!((m.level, m.pattern), (Level::Critical, Pattern::Crash));
}

#[test]
fn a_clock_set_back_does_not_mix_the_starts() {
    let mut log = from_case(
        "a 5 5000 kernel: Linux version 7\n\
         a 4 5100 kernel: pcieport 0000:0f:00.0: not ready 65535ms after resume; giving up\n\
         b 5 2000 kernel: Linux version 7\n\
         b 4 2010 kernel: amdgpu 0000:73:00.0: Fence fallback timer expired on ring sdma0\n",
    );
    log.order = vec!["a".into(), "b".into()];
    // Sorted by the clock, as the records of all programs are.
    log.records.sort_by(|a, b| a.at.total_cmp(&b.at));
    let f = on_none(&log);
    assert_eq!(f.boots[0].id, "a");
    assert_eq!(f.boots[0].ended, End::Unclean);
    assert_eq!(f.boots[1].ended, End::Open);
    assert!(
        one(&f, "a", Class::PcieResume)
            .related
            .iter()
            .all(|r| *r != one(&f, "b", Class::GpuFence).id)
    );
}

#[test]
fn many_records_keep_the_first_and_the_newest() {
    let line = |t: usize| {
        format!("a 4 {t} kernel: amdgpu 0000:73:00.0: Fence fallback timer expired on ring sdma0\n")
    };
    let text: String = (0..500).map(line).collect();
    let f = on_none(&from_case(&text));
    assert_eq!((f.all[0].records, f.all[0].raw.len()), (500, RAW));
    assert_eq!((f.all[0].raw[0].0, f.all[0].raw[RAW - 1].0), (0.0, 499.0));
}

/// Every device is called by its number, two of a kind alike.
fn named(log: &Log) -> Faults {
    let host = Host {
        names: |ids| {
            ids.iter()
                .map(|i| (*i, format!("device {:04x}", i.device)))
                .collect()
        },
        ..Host::none()
    };
    find_on(log, &host)
}

#[test]
fn a_device_stays_the_same_when_its_address_changes() {
    let f = named(&from_case(CASE));
    let of = |boot| one(&f, boot, Class::GpuFence).subject();
    assert_eq!(of("one"), "device 13c0");
    assert_eq!(of("one"), of("three"));
    let r = line::line("amdgpu 0000:72:00.0: Fence fallback timer expired on ring sdma0").unwrap();
    assert_eq!(f.subject("three", &r), "device 13c0");
}

#[test]
fn two_of_a_kind_are_told_apart_by_address() {
    let f = named(&from_case(
        "a 6 1 kernel: pci 0000:03:00.0: [1002:73bf] type 00 class 0x030000 PCIe Legacy Endpoint\n\
         a 6 1 kernel: pci 0000:04:00.0: [1002:73bf] type 00 class 0x030000 PCIe Legacy Endpoint\n\
         a 4 5 kernel: amdgpu 0000:04:00.0: Fence fallback timer expired on ring sdma0\n",
    ));
    assert_eq!(f.all[0].subject(), "device 73bf (0000:04:00.0)");
}

#[test]
fn an_address_without_a_list_is_only_presumed() {
    let id = pci::Id {
        vendor: 0x1002,
        device: 0x73bf,
        class: 0x0300,
    };
    let host = Host {
        devices: HashMap::from([("0000:03:00.0".to_string(), id)]),
        ..Host::none()
    };
    let line = |bdf: &str| {
        format!("a 4 5 kernel: amdgpu {bdf}: Fence fallback timer expired on ring sdma0\n")
    };
    let f = find_on(&from_case(&line("0000:03:00.0")), &host);
    assert_eq!(f.all[0].hardware.as_ref().unwrap().matched, Match::Presumed);
    let f = find_on(&from_case(&line("0000:73:00.0")), &host);
    let h = f.all[0].hardware.as_ref().unwrap();
    assert_eq!((h.id, h.matched), (None, Match::Unknown));
}

#[test]
fn a_ring_that_was_reset_once_and_then_hung_again_did_not_recover() {
    let f = case();
    let r = one(&f, "three", Class::GpuRing);
    assert_eq!((r.outcome, r.level), (Outcome::Unknown, Level::Serious));
    // Only rings were reset: once with an answer, once without one. The words
    // "recovered through reset" do not make it a reset of the whole card.
    let g = r.gpu.as_ref().unwrap();
    assert_eq!((g.events, g.timeouts), (1, 2));
    let engine = gpu::Resets {
        worked: 1,
        failed: 0,
        open: 1,
    };
    assert_eq!((g.engine, g.full), (engine, gpu::Resets::default()));
    assert!(!f.all.iter().any(|x| x.class == Class::GpuReset));
    let p = one(&f, "three", Class::PcieResume);
    let h = p.hardware.as_ref().unwrap();
    assert_eq!(
        (h.address.as_str(), h.id.unwrap().device),
        ("0000:0e:00.0", 0x2421)
    );
    assert_eq!(p.outcome, Outcome::Failed);
}

#[test]
fn records_close_together_are_one_moment_and_the_last_word_counts() {
    let f = case();
    let r = one(&f, "one", Class::PcieResume);
    assert_eq!((r.times, r.moments.len()), (1, 1));
    let m = &r.moments[0];
    assert_eq!((m.records, m.outcome), (7, Outcome::Failed));
    assert!(m.text.contains("giving up"));
    assert_eq!(m.up, (98288.8, 98358.6));
    let g = one(&f, "one", Class::GpuFence);
    assert_eq!(g.moments.len(), g.times);
}

#[test]
fn a_clock_set_back_within_a_start_is_noticed() {
    let mut log = from_case(
        "a 5 5000 kernel: Linux version 7\n\
         a 4 5100 kernel: a warning\n\
         a 4 5200 kernel: a warning\n",
    );
    // The clock says an hour less than the time since the start.
    log.records[2].at -= 3600.0;
    assert_eq!(on_none(&log).boots[0].set_back, 3600.0);
    log.records[2].at += 3599.0;
    assert_eq!(on_none(&log).boots[0].set_back, 0.0, "a small correction");
}
