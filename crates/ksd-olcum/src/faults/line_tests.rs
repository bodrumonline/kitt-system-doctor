use super::*;

fn of(m: &str) -> (Class, Level, Step) {
    let l = line(m).unwrap_or_else(|| panic!("not recognised: {m}"));
    (l.class, l.level, l.step)
}

#[test]
fn a_healthy_start_has_no_faults() {
    for m in include_str!("healthy.txt").lines() {
        assert_eq!(line(m), None, "{m}");
    }
}

#[test]
fn an_address_is_found_wherever_it_stands() {
    for (m, want) in [
        ("amdgpu 0000:73:00.0: x", Some("0000:73:00.0")),
        ("NVRM: Xid (PCI:0000:01:00): 79, x", Some("0000:01:00")),
        ("at 12:30:45 of 0x00000083FEB00000", None),
        ("usb 1-2.4: x", None),
        ("wlan0: 02:00:00:00:00:01", None),
    ] {
        assert_eq!(bdf(m), want, "{m}");
    }
}

#[test]
fn the_field_case_is_recognised() {
    let m = "amdgpu 0000:73:00.0: Fence fallback timer expired on ring comp_1.0.1";
    let l = line(m).unwrap();
    assert_eq!((l.class, l.level), (Class::GpuFence, Level::Warning));
    assert_eq!(
        (l.bdf, l.driver, l.part),
        ("0000:73:00.0", "amdgpu", "comp_1.0.1")
    );
    let m = "pcieport 0000:0f:00.0: not ready 65535ms after resume; giving up";
    assert_eq!(of(m), (Class::PcieResume, Level::Serious, Step::Failed));
    assert_eq!(line(m).unwrap().driver, "pcieport");
    let m = "pcieport 0000:0f:00.0: not ready 1023ms after resume; waiting";
    assert_eq!(of(m), (Class::PcieResume, Level::Warning, Step::Waiting));
    let m = "amdgpu 0000:73:00.0: [drm] REG_WAIT timeout 1us * 100000 tries - optc31_disable_crtc line:145";
    let l = line(m).unwrap();
    assert_eq!((l.class, l.level), (Class::Display, Level::Note));
    assert_eq!(l.part, "optc31_disable_crtc");
    let m =
        "amdgpu 0000:73:00.0: [drm] Failed to setup vendor infoframe on connector HDMI-A-2: -22";
    let l = line(m).unwrap();
    assert_eq!((l.class, l.part), (Class::DisplayLink, "HDMI-A-2"));
    let m = "workqueue: amdgpu_device_delay_enable_gfx_off [amdgpu] hogged CPU for >10000us 4 times, consider switching to WQ_UNBOUND";
    let l = line(m).unwrap();
    assert_eq!((l.class, l.level, l.bdf), (Class::Worker, Level::Note, ""));
    assert_eq!(
        (l.driver, l.part),
        ("amdgpu", "amdgpu_device_delay_enable_gfx_off")
    );
}

#[test]
fn how_a_reset_ended_is_told_apart() {
    use Class::{GpuReset, GpuRing};
    use Step::*;
    for (m, class, step) in [
        ("amdgpu 0000:03:00.0: GPU reset begin!", GpuReset, Seen),
        ("amdgpu 0000:03:00.0: MODE1 reset", GpuReset, Seen),
        (
            "amdgpu 0000:03:00.0: GPU reset(2) succeeded!",
            GpuReset,
            Recovered,
        ),
        (
            "amdgpu 0000:03:00.0: GPU reset succeeded, trying to resume",
            GpuReset,
            Recovered,
        ),
        ("amdgpu 0000:03:00.0: GPU reset(1) failed", GpuReset, Failed),
        (
            "amdgpu 0000:03:00.0: GPU reset end with ret = -110",
            GpuReset,
            Failed,
        ),
        (
            "i915 0000:00:02.0: [drm] GT0: Resetting chip for stopped heartbeat on rcs0",
            GpuReset,
            Seen,
        ),
        (
            "xe 0000:03:00.0: [drm] GT0: reset done",
            GpuReset,
            Recovered,
        ),
        (
            "amdgpu 0000:03:00.0: [drm] device wedged, but recovered through reset",
            GpuReset,
            Recovered,
        ),
        (
            "amdgpu 0000:03:00.0: VRAM is lost due to GPU reset!",
            GpuReset,
            Detail,
        ),
        (
            "xe 0000:03:00.0: [drm] device wedged, needs recovery",
            GpuReset,
            Failed,
        ),
        (
            "amdgpu 0000:03:00.0: ring comp_1.0.1 timeout, signaled seq=5, emitted seq=7",
            GpuRing,
            Seen,
        ),
        (
            "amdgpu 0000:03:00.0: Starting comp_1.0.1 ring reset",
            GpuRing,
            Detail,
        ),
        (
            "amdgpu 0000:03:00.0: Ring comp_1.0.1 reset succeeded",
            GpuRing,
            Recovered,
        ),
        (
            "amdgpu 0000:03:00.0: Ring comp_1.0.1 reset failed",
            GpuRing,
            Failed,
        ),
        (
            "[drm:amdgpu_job_timedout [amdgpu]] *ERROR* ring gfx timeout, but soft recovered",
            GpuRing,
            Recovered,
        ),
    ] {
        let got = of(m);
        assert_eq!((got.0, got.2), (class, step), "{m}");
    }
}

#[test]
fn every_kind_of_fault_has_a_rule() {
    use Class::*;
    use Level::*;
    for (m, class, level) in [
        (
            "Kernel panic - not syncing: Fatal exception",
            Panic,
            Critical,
        ),
        (
            "BUG: unable to handle page fault for address: ffffb1",
            Oops,
            Serious,
        ),
        (
            "watchdog: BUG: soft lockup - CPU#3 stuck for 26s! [kworker/3:1:123]",
            Lockup,
            Serious,
        ),
        (
            "watchdog: CPU5: Watchdog detected hard LOCKUP on cpu 5",
            Lockup,
            Serious,
        ),
        (
            "INFO: task kworker/u64:33:422226 blocked for more than 122 seconds.",
            Lockup,
            Serious,
        ),
        (
            "rcu: INFO: rcu_preempt detected stalls on CPUs/tasks:",
            Lockup,
            Serious,
        ),
        (
            "mce: [Hardware Error]: CPU 1: Machine Check: 0 Bank 5: bea0000000000108",
            Machine,
            Serious,
        ),
        (
            "mce: [Hardware Error]: CPU 1: Machine Check: 0 Bank 5: 9c20000000000108",
            Machine,
            Note,
        ),
        (
            "EDAC MC0: 1 CE on mc#0csrow#0channel#1",
            MemoryError,
            Warning,
        ),
        (
            "EDAC MC0: 1 UE on mc#0csrow#0channel#1",
            MemoryError,
            Serious,
        ),
        (
            "pcieport 0000:00:01.1: AER: Corrected error message received from 0000:01:00.0",
            PcieError,
            Note,
        ),
        (
            "pcieport 0000:00:01.1: PCIe Bus Error: severity=Uncorrected (Non-Fatal), type=Transaction Layer",
            PcieError,
            Serious,
        ),
        (
            "pcieport 0000:00:01.1: PCIe Bus Error: severity=Uncorrected (Fatal), type=Transaction Layer",
            PcieError,
            Critical,
        ),
        (
            "pcieport 0000:00:01.1: AER: device recovery failed",
            PcieError,
            Serious,
        ),
        (
            "pcieport 0000:10:00.0: Unable to change power state from D3cold to D0, device inaccessible",
            PcieResume,
            Serious,
        ),
        (
            "pcieport 0000:00:01.1: broken device, retraining failed",
            PcieLink,
            Serious,
        ),
        (
            "amdgpu 0000:03:00.0: [gfxhub] page fault (src_id:0 ring:24 vmid:3 pasid:32771)",
            GpuPageFault,
            Warning,
        ),
        (
            "amdgpu 0000:03:00.0: SMU: I'm not done with your previous command: SMN_C2PMSG_66:0x00000006",
            GpuFirmware,
            Warning,
        ),
        (
            "NVRM: Xid (PCI:0000:01:00): 79, pid=1, GPU has fallen off the bus.",
            GpuDriver,
            Serious,
        ),
        (
            "NVRM: Xid (PCI:0000:01:00): 31, pid=1, name=x, Ch 00000008",
            GpuDriver,
            Warning,
        ),
        (
            "i915 0000:00:02.0: [drm] GPU HANG: ecode 12:1:85dffffb, in game [1234]",
            GpuDriver,
            Serious,
        ),
        (
            "nouveau 0000:01:00.0: gr: firmware unavailable, failed to load",
            GpuFirmware,
            Warning,
        ),
        (
            "i915 0000:00:02.0: [drm] *ERROR* CPU pipe A FIFO underrun",
            Display,
            Warning,
        ),
        (
            "[drm:drm_atomic_helper_wait_for_flip_done [drm_kms_helper]] *ERROR* [CRTC:73:crtc-0] flip_done timed out",
            Display,
            Warning,
        ),
        (
            "amdgpu 0000:73:00.0: [drm] *ERROR* dc_dp_aux: AUX transfer timeout",
            DisplayLink,
            Note,
        ),
        (
            "thunderbolt 0000:72:00.0: failed to send driver ready to ICM",
            Usb4,
            Warning,
        ),
        (
            "nvme nvme0: I/O tag 12 (100c) opcode 0x2 (I/O Cmd) QID 3 timeout, aborting req_op:READ(0) size:4096",
            Nvme,
            Warning,
        ),
        (
            "nvme nvme0: controller is down; will reset: CSTS=0xffffffff, PCI_STATUS=0x10",
            Nvme,
            Serious,
        ),
        (
            "nvme nvme0: Disabling device after reset failure: -19",
            Nvme,
            Serious,
        ),
        (
            "ACPI BIOS Error (bug): Could not resolve symbol [\\_SB.PCI0], AE_NOT_FOUND",
            Acpi,
            Note,
        ),
        (
            "r8169 0000:0a:00.0: Runtime PM usage count underflow!",
            RuntimePm,
            Warning,
        ),
    ] {
        let got = of(m);
        assert_eq!((got.0, got.1), (class, level), "{m}");
    }
}

#[test]
fn a_disk_or_task_is_named() {
    let part = |m| line(m).unwrap().part;
    assert_eq!(part("nvme nvme0: controller is down; will reset"), "nvme0");
    assert_eq!(
        part("INFO: task kworker/u64:33:422226 blocked for more than 122 seconds."),
        "kworker/u64"
    );
    assert_eq!(
        part("watchdog: BUG: soft lockup - CPU#3 stuck for 26s! [worker:123]"),
        "worker"
    );
}
