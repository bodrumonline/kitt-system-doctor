use super::*;

const MUTTER: &str = "libmutter:ERROR:../src/backends/native/meta-kms-update.c:365:meta_kms_update_mode_set: assertion failed: (meta_kms_crtc_get_device (crtc) == update->device)";

fn read(lines: &[&str]) -> Sign {
    said(lines).unwrap_or_else(|| panic!("not understood: {lines:?}"))
}

fn parts(lines: &[&str]) -> (How, String, String, String) {
    let s = read(lines);
    (s.how, s.function, s.expression, s.source)
}

#[test]
fn every_way_to_write_an_assertion_gives_function_and_expression() {
    for (lines, how, function, expression, source) in [
        (
            vec![MUTTER],
            How::Assertion,
            "meta_kms_update_mode_set",
            "meta_kms_crtc_get_device (crtc) == update->device",
            "meta-kms-update.c:365",
        ),
        (
            vec!["ERROR:x.c:9:f: assertion failed (a == b): (1 == 2)"],
            How::Assertion,
            "f",
            "a == b",
            "x.c:9",
        ),
        (
            vec!["Demo:ERROR:x.c:9:f: code should not be reached"],
            How::Assertion,
            "f",
            "code should not be reached",
            "x.c:9",
        ),
        (
            vec![
                "demo: ../src/x.cpp:12: void a::B::f(int, char*) const: Assertion `n > 0 && p' failed.",
            ],
            How::Assertion,
            "a::B::f",
            "n > 0 && p",
            "x.cpp:12",
        ),
        (
            vec!["Assertion failed: n > 0 (src/x.c: f: 12)"],
            How::Assertion,
            "f",
            "n > 0",
            "x.c:12",
        ),
        (
            vec![
                "thread 'main' (41001) panicked at src/main.rs:10:5:",
                "index out of bounds: the len is 3 but the index is 7",
            ],
            How::Panic,
            "main.rs",
            "index out of bounds: the len is # but the index is #",
            "main.rs:10",
        ),
        (
            vec!["thread 'io' panicked at 'no reply', src/net.rs:7:1"],
            How::Panic,
            "net.rs",
            "no reply",
            "net.rs:7",
        ),
        (
            vec![
                "terminate called after throwing an instance of 'std::runtime_error'",
                "  what():  cannot open \"/home/me/secret\"",
            ],
            How::Exception,
            "",
            "std::runtime_error: cannot open \"…\"",
            "",
        ),
        (
            vec!["terminate called without an active exception"],
            How::Exception,
            "",
            "std::terminate",
            "",
        ),
        (
            vec!["ASSERT: \"!isEmpty()\" in file ../qlist.h, line 320"],
            How::Assertion,
            "",
            "!isEmpty()",
            "qlist.h:320",
        ),
        (
            vec!["ASSERT failure in QList<T>::at: \"index out of range\", file qlist.h, line 412"],
            How::Assertion,
            "QList<T>::at",
            "index out of range",
            "qlist.h:412",
        ),
        (
            vec!["[41001:41002:0101/120000.123456:FATAL:base/x.cc(77)] Check failed: a == b. "],
            How::Assertion,
            "x.cc",
            "a == b",
            "x.cc:77",
        ),
        (
            vec!["(demo:41001): Gtk-ERROR **: 12:00:00.123: no display at 0x7ffd1234abcd"],
            How::Fatal,
            "Gtk",
            "no display at #",
            "",
        ),
    ] {
        let want = (
            how,
            function.to_string(),
            expression.to_string(),
            source.to_string(),
        );
        assert_eq!(parts(&lines), want, "{lines:?}");
    }
}

#[test]
fn line_numbers_processes_and_addresses_do_not_change_the_signature() {
    let key = |l: &[&str]| read(l).key();
    assert_eq!(key(&[MUTTER]), key(&[&MUTTER.replace(":365:", ":371:")]));
    assert_eq!(key(&[MUTTER]), key(&[&format!("Bail out! {MUTTER}")]));
    let panic = |pid: u32, n: u32| {
        let head = format!("thread 'main' ({pid}) panicked at src/main.rs:{n}:5:");
        key(&[&head, &format!("no entry {n} at 0x7f00{pid}")])
    };
    assert_eq!(panic(41001, 10), panic(41002, 22));
    // What did not hold is another matter.
    assert_ne!(key(&[MUTTER]), key(&[&MUTTER.replace("==", "!=")]));
    assert_ne!(key(&[MUTTER]), key(&[&MUTTER.replace("mode_set", "flush")]));
}

#[test]
fn ordinary_messages_are_no_last_words() {
    for l in [
        "assertion failed",
        "g_object_unref: assertion 'G_IS_OBJECT (object)' failed",
        "ERROR: could not open the file",
        "demo:ERROR: nothing here",
        "the thread panicked",
        "test passed: Assertion is fine",
        "[1:2:0101/1.1:ERROR:x.cc(1)] GPU process exited",
        "",
    ] {
        assert_eq!(said(&[l]), None, "{l}");
    }
}

#[test]
fn values_and_paths_stay_out_of_the_signature() {
    for (m, want) in [
        ("cannot read /home/me/a.txt", "cannot read …"),
        ("bad url https://host/x?token=1", "bad url …"),
        ("mail me@host now", "mail … now"),
        ("can't open 'my letter.txt'", "can't open '…'"),
        ("id 1b4e28ba-2fa1-11d2-883f-0016d3cca427", "id #"),
        ("unclosed \"secret", "unclosed \"…"),
    ] {
        assert_eq!(plain(m), want);
    }
}

#[test]
fn the_kernel_tells_a_stop_a_bad_command_and_a_bad_address_apart() {
    let of = |m: &str| {
        let f = fallen(m).unwrap_or_else(|| panic!("{m}"));
        let spot = f.spot.clone().map(|s| (s.module, s.offset));
        (f.name.to_string(), f.thread, f.how, spot)
    };
    let at = |m: &str, o| Some((m.to_string(), o));
    for (m, name, how, spot) in [
        (
            "traps: chrome[41001] trap int3 ip:55556f073c2a sp:7fff39de00d0 error:0 in chrome[c6cac2a,555565ddf000+e7fa000]",
            "chrome",
            How::Breakpoint,
            at("chrome", 0xc6c_ac2a),
        ),
        (
            "traps: chrome[41001] trap invalid opcode ip:58a1abdd4793 sp:7ffdee7acfe0 error:0 in chrome[5863793,58a1a99a7000+e7fa000]",
            "chrome",
            How::Opcode,
            at("chrome", 0x586_3793),
        ),
        (
            "traps: demo[41001] general protection fault ip:7f0000001234 sp:7ffd0000 error:0 in libx.so.1[7f0000000000+2000]",
            "demo",
            How::Protection,
            at("libx.so.1", 0x1234),
        ),
        (
            "traps: demo[41001] trap divide error ip:401234 sp:7ffd0000 error:0 in demo[400000+2000]",
            "demo",
            How::Trap,
            at("demo", 0x1234),
        ),
        (
            ".NET TP Worker[41001]: segfault at 74 ip 00007fce41dbdfa6 sp 00007fce60ff73c0 error 6 in liby.so[39efa6,7fce41cc7000+22b000] likely on CPU 2 (core 2, socket 0)",
            ".NET TP Worker",
            How::Segfault,
            at("liby.so", 0x39_efa6),
        ),
        // Jumped to nowhere: there is no file to name.
        (
            "demo[41001]: segfault at 0 ip 0000000000000000 sp 00007ffd error 14",
            "demo",
            How::Segfault,
            None,
        ),
    ] {
        assert_eq!(of(m), (name.to_string(), 41001, how, spot), "{m}");
    }
}

#[test]
fn faults_of_the_kernel_itself_are_no_crash_of_a_program() {
    for m in [
        "general protection fault, probably for non-canonical address 0xdead: 0000 [#1]",
        "Oops: general protection fault, 0000 [#1] PREEMPT SMP",
        "BUG: unable to handle page fault for address: ffff",
        "traps: PANIC: double fault, error_code: 0x0",
        "usb 1-3: New USB device found",
    ] {
        assert_eq!(fallen(m), None, "{m}");
    }
}

#[test]
fn the_torn_rest_of_a_line_belongs_to_the_address_it_holds() {
    let a = fallen("traps: chrome[41001] trap int3 ip:651f8e9dac2a sp:1 error:0").unwrap();
    let b = fallen("traps: chrome[41002] trap int3 ip:6498abc5ac2a sp:1 error:0").unwrap();
    let rest = "in chrome[c6cac2a,651f85746000+e7fa000]";
    assert!(is_torn(rest));
    assert_eq!(torn(&a, rest).unwrap().offset, 0xc6c_ac2a);
    assert_eq!(torn(&b, rest), None);
    assert!(!is_torn("in the end [1]"));
}

#[test]
fn a_stack_gives_its_upper_functions_without_arguments() {
    let dump = [
        "#0  0x00007f12 __pthread_kill_implementation (libc.so.6 + 0x9c)",
        "#1  0x00007f12 raise (libc.so.6 + 0x45)",
        "#2  0x00007f12 draw_window (libx.so.1 + 0x10)",
        "#3  0x00007f12 n/a (/usr/lib/liby.so + 0xabc)",
        "#4  0x00005612 main (demo + 0x12)",
        "#5  0x00005612 _start (demo + 0x1)",
    ];
    assert_eq!(
        calls(dump.into_iter()),
        ["draw_window", "liby.so+abc", "main"]
    );
    let debugger = "#3  0x00007f12 in open_file (name=0x1 \"/home/me\") at x.c:12";
    assert_eq!(calls([debugger].into_iter()), ["open_file"]);
}

#[test]
fn a_stack_decides_only_where_nothing_else_does() {
    let calls = |c: &str| Sign::of_calls("SIGABRT", vec![c.to_string()]).unwrap();
    assert_ne!(calls("a").key(), calls("b").key());
    let mut one = calls("a");
    one.complete(&read(&[MUTTER]));
    assert_eq!(
        (one.key(), &one.calls[..]),
        (read(&[MUTTER]).key(), &["a".to_string()][..])
    );
    assert_eq!(Sign::new(How::Fatal).key(), "");
}
