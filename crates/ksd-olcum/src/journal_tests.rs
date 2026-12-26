use super::*;

fn kinds(text: &str) -> Vec<(Kind, String)> {
    parse(text)
        .into_iter()
        .map(|e| (e.kind, e.device))
        .collect()
}

#[test]
fn recognizes_real_records() {
    let text = "\
1.5 pc kernel: Linux version 7.0.0 (buildd@x) #1 SMP
2.0 pc kernel: hid-generic 0003:1234:0001.0003: input,hiddev0,hidraw2: USB HID v2.00 Mouse [ACME Wireless Device] on usb-0000:0d:00.0-2.4/input1
3.0 pc kernel: usb 5-2-port2: unable to enumerate USB device
4.0 pc kernel: usb 5-2.2: device not accepting address 10, error -71
5.0 pc kernel: usb 1-2.4: USB disconnect, device number 4
6.0 pc kernel: usb 1-2.4: Product: Wireless Receiver
7.0 pc kernel: wlan0: deauthenticated from 02:00:00:00:00:01 (Reason: 34=DISASSOC_LOW_ACK)
8.0 pc systemd-journald[519]: Received SIGTERM from PID 1 (systemd-shutdow).
9.0 pc kernel: Out of memory: Killed process 77 (llama-server) total-vm:1kB
";
    let want = [
        (Kind::Boot, ""),
        (Kind::MouseFound, "2.4"),
        (Kind::UsbError, "5-2"),
        (Kind::UsbError, "5-2.2"),
        (Kind::UsbGone, "1-2.4"),
        (Kind::UsbFound, "1-2.4"),
        (Kind::WifiDropped(34), "wlan0"),
        (Kind::ShutdownBegun, ""),
        (Kind::OutOfMemory, "Out"),
    ];
    assert_eq!(kinds(text), want.map(|(k, d)| (k, d.to_string())));
    assert_eq!(parse(text)[1].text, "ACME Wireless Device");
}

/// Lines a healthy machine writes at every start.
#[test]
fn harmless_records_are_not_faults() {
    let text = "\
1.0 pc kernel: amdgpu 0000:73:00.0: [drm] REG_WAIT timeout 1us * 100000 tries - optc31_disable_crtc line:145
1.1 pc kernel: amdgpu 0000:03:00.0: ring jpeg_dec uses VM inv eng 8 on hub 8
1.2 pc kernel: wlan0: deauthenticating from 02:00:00:00:00:01 by local choice (Reason: 3=DEAUTH_LEAVING)
1.3 pc kernel: EXT4-fs (nvme0n1p2): mounted filesystem ro with ordered data mode. Quota mode: none.
1.4 pc kernel: nvme 0000:04:00.0: platform quirk: setting simple suspend
1.5 pc kernel: usbhid 5-2.1:1.4: couldn't find an input interrupt endpoint
1.6 pc systemd-journald[224]: Received SIGTERM from PID 1 (systemd).
1.7 pc kernel: pcieport 0000:00:02.1: AER: enabled with IRQ 40
1.8 pc kernel: mce: [Hardware Error]: placeholder
";
    let found = parse(text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, Kind::Fault(Class::Machine));
}

#[test]
fn activity_includes_the_silence_at_both_ends() {
    let text = "110.0 pc kernel: a: b\n111.0 pc cron[5]: x\n140.0 pc cron[6]: y\n";
    let a = parse_activity(text, 100.0, 200.0);
    assert_eq!(
        a,
        Activity {
            records: 3,
            programs: 2,
            longest_gap: 60.0
        }
    );
    assert_eq!(parse_activity("", 100.0, 200.0).longest_gap, 100.0);
}

#[test]
fn a_period_lies_in_the_past_and_may_cross_midnight() {
    let (from, to) = parse_period("19:40-19:51").unwrap();
    assert_eq!(to - from, 720.0);
    assert!(from <= now() && now() - from < 86_400.0 + 1.0);
    let (from, to) = parse_period("23:50 - 00:10").unwrap();
    assert_eq!(to - from, 1260.0);
    for bad in ["", "19:40", "24:00-24:10", "a:b-c:d", "19-20"] {
        assert_eq!(parse_period(bad), None, "{bad}");
    }
}

#[test]
fn a_log_that_may_not_be_opened_is_a_missing_right() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("ksd-journal-{}", std::process::id()));
    let log = root.join("machine/system.journal");
    let roots = [root.to_str().unwrap()];
    assert!(!closed(&roots), "no log at all");
    fs::create_dir_all(log.parent().unwrap()).unwrap();
    assert!(!closed(&roots), "a machine without a log");
    fs::write(&log, "").unwrap();
    assert!(!closed(&roots), "readable");
    fs::set_permissions(&log, fs::Permissions::from_mode(0o000)).unwrap();
    // SAFETY: no arguments, cannot fail.
    let root_user = unsafe { libc::geteuid() } == 0;
    assert_eq!(closed(&roots), !root_user);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_period_until_now_is_asked_without_an_end() {
    // With a clock that was set back, an end finds nothing at all.
    assert_eq!(span(100.0, 1000.0, 1000.4), ["--since=@100"]);
    assert_eq!(span(100.0, 500.0, 1000.0), ["--since=@100", "--until=@500"]);
}
