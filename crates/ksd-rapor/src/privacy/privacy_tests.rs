use super::*;
use crate::fixture::identity;

/// Addresses and keys are put together here, so that no scanner takes this file
/// for a leak.
fn whole(s: &str) -> String {
    s.replace("<at>", "@").replace("<key>", "PRIVATE KEY")
}

fn anon(s: &str) -> String {
    Scrub::new(true, &identity()).clean(&whole(s))
}

fn open(s: &str) -> String {
    Scrub::new(false, &identity()).clean(&whole(s))
}

#[test]
fn secrets_go_even_without_anonymising() {
    for s in [
        "password=hunter2",
        "db_password: hunter2",
        "PGPASSWORD=hunter2 psql",
        "tool --password hunter2",
        "tool --password=hunter2 --x",
        "tool --api-key 'hunter2 more'",
        "{\"accessToken\": \"hunter2\"}",
        "{\\\"token\\\":\\\"hunter2\\\"}",
        "Authorization: Basic hunter2==",
        "authorization: Bearer hunter2",
        "sent bearer hunter2 again",
        "Cookie: a=1; sid=hunter2",
        "https://bob:hunter2<at>example.com/x",
        "https://bob:hun/ter2<at>example.com/x",
        "https://example.com/?a=1&token=hunter2&b=2",
        "mysqldump -u root -phunter2 shop",
        "sshpass -p hunter2 ssh host",
        "curl -u bob:hunter2 example.com",
        "redis-cli -a hunter2 ping",
        "şifre=hunter2",
        "parola: hunter2",
        "passphrase='hunter2 hunter2'",
        "secret_key=hunter2",
        "password is hunter2",
        "password hunter2 rejected",
        "the password was set to hunter2.",
        "wpa-psk hunter2",
        "PASS hunter2",
        "aws_secret_access_key hunter2",
        "KEY=hunter2",
        "tool --pw hunter2",
        "tool -phunter2",
        "tool -P hunter2",
        "zip -P hunter2 a.zip",
        "7z x -phunter2 a.7z",
        "mosquitto_pub -u bob -P hunter2",
        "sqlplus bob/hunter2@shop",
        "-----BEGIN <key>-----\nhunter2\n-----END <key>-----",
        "-----BEGIN <key>----- hunter2 cut off",
    ] {
        for out in [open(s), anon(s)] {
            assert!(!out.contains("hunter2"), "{s} → {out}");
            assert!(!out.contains("ter2@"), "{s} → {out}");
            assert!(out.contains(SECRET), "{s} → {out}");
        }
    }
}

#[test]
fn keys_are_known_by_their_form() {
    let tail = "aB3dE5gH7jK9mN1pQ3sT5vW7";
    for head in [
        "ghp_",
        "github_pat_",
        "sk-",
        "glpat-",
        "AKIA",
        "eyJ",
        "hf_",
        "npm_",
        "",
    ] {
        let s = format!("key {head}{tail}{tail} end");
        let out = open(&s);
        assert!(!out.contains(tail), "{out}");
        assert!(out.starts_with("key ") && out.ends_with(" end"), "{out}");
    }
}

#[test]
fn ordinary_words_are_no_secrets() {
    for s in [
        "Failed password for invalid user",
        "The token expired",
        "The password is wrong",
        "Failed password for root from port 22",
        "systemd-run -p MemoryMax=40M -p Nice=5",
        "docker run -d web",
        "server -p 8080 -phost",
        "PASS 12 of 14",
        "key=Escape",
        "gnome-keyring-daemon.service: Failed with result 'exit-code'.",
        "pin the program to the taskbar",
        "key was pressed: no",
        "xdg-desktop-portal-gtk.service",
        "https://example.com:8080/a@b",
        "app-com.example.Viewer-12345.scope",
        "Passwords and keys always go",
    ] {
        assert_eq!(open(s), s);
    }
}

#[test]
fn names_and_addresses_become_placeholders() {
    for (s, wanted) in [
        (
            "session opened for user alice(uid=1000)",
            "session opened for user [user-1](uid=1000)",
        ),
        ("Alice Testperson logged in", "[user-1] logged in"),
        ("atlas-box kernel", "[host-1] kernel"),
        ("from 10.0.0.3 port 22", "from [private-ip-1] port 22"),
        ("to 203.0.113.7:443.", "to [private-ip-1]:443."),
        ("to 8.8.8.8.", "to [public-ip-1]."),
        ("fe80::1c2d:3e4f:5a6b:7c8d dev", "[private-ip-1] dev"),
        (
            "at 2a00:1450:4001:81b::200e: refused",
            "at [public-ip-1]: refused",
        ),
        ("02:00:00:00:00:0f left", "[mac-1] left"),
        ("dev_02_00_00_00_00_0F", "dev_[mac-1]"),
        ("mail bob<at>example.com now", "mail [email-1] now"),
        (
            "open /home/me/My Files/a.txt failed",
            "open [path-1] failed",
        ),
        (
            "read '/home/me/Secret Plan.odt' twice",
            "read '[path-1]' twice",
        ),
        ("run-media-bob-Stick.mount", "[path-1].mount"),
        ("--file=/home/me/x", "--file=[path-1]"),
        ("serial SN12345XYZ", "serial [serial-1]"),
        ("bobs-phone is online", "[device-1] is online"),
        (
            "get https://example.com/a?b=c done",
            "get https://[address-1] done",
        ),
        (
            "lookup files.example.com: timeout",
            "lookup [address-1]: timeout",
        ),
        ("disk 0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0", "disk [id-1]"),
        ("SSID='Cafe Blue' found", "SSID='[wifi-1]' found"),
        ("Alice Home 5G", "[wifi-1]"),
        ("enx001122aabbcc up", "enx[mac-1] up"),
    ] {
        assert_eq!(anon(s), wanted, "{s}");
    }
}

#[test]
fn technical_text_stays() {
    for s in [
        "KITT System Doctor 0.6.0",
        "listening on 127.0.0.1:8080 and ::1",
        "kernel 7.0.0-56-generic at 14:03:09",
        "nvme0n1p2 on / type ext4",
        "org.gnome.Shell@ubuntu.service",
        "systemd-resolved.service: main process exited, code=exited",
        "pci 0000:03:00.0: AER error",
        "RIP: 0010:ffffffff81234567",
        "/usr/lib/systemd/systemd --user",
        "Error 0x80070005 at offset 4096",
        "std::io::Error",
        "libfoo.so.1.2.3",
        "enx is short",
        "24 sa 0 dk · %25,5",
    ] {
        assert_eq!(anon(s), s);
    }
}

#[test]
fn the_name_of_the_program_survives_a_user_called_kitt() {
    let me = Identity {
        users: vec!["kitt".into()],
        ..Identity::default()
    };
    let mut s = Scrub::new(true, &me);
    assert_eq!(
        s.clean("KITT System Doctor of kitt"),
        "KITT System Doctor of [user-1]"
    );
    assert_eq!(
        s.clean(r"app-gnome-kitt\x2dsystem\x2ddoctor-9.scope"),
        r"app-gnome-kitt\x2dsystem\x2ddoctor-9.scope"
    );
}

#[test]
fn a_name_that_is_a_word_is_replaced_only_as_a_name() {
    let me = Identity {
        users: vec!["can".into()],
        ..Identity::default()
    };
    let mut s = Scrub::new(true, &me);
    assert_eq!(s.clean("Nothing can be read"), "Nothing can be read");
    assert_eq!(s.clean("can"), "[user-1]");
    assert_eq!(s.clean("session for user can"), "session for user [user-1]");
    assert_eq!(s.clean("USER=can"), "USER=[user-1]");
}

#[test]
fn the_same_thing_keeps_its_placeholder() {
    let mut s = Scrub::new(true, &identity());
    assert_eq!(
        s.clean("10.0.0.1 10.0.0.2 10.0.0.1"),
        "[private-ip-1] [private-ip-2] [private-ip-1]"
    );
    assert_eq!(s.clean("10.0.0.2"), "[private-ip-2]");
    let replaced = s.replaced(Lang::En);
    assert_eq!(replaced.len(), 1);
    assert_eq!(
        (replaced[0].0.as_str(), replaced[0].2),
        ("[private-ip-N]", 2)
    );
}

#[test]
fn cleaning_twice_changes_nothing() {
    for s in [
        "user alice at 10.0.0.1 with token=abc",
        "/home/me/x and bob<at>example.com",
    ] {
        let once = anon(s);
        assert_eq!(anon(&once), once);
        assert_eq!(open(&once), once);
    }
}

#[test]
fn command_lines_keep_only_what_says_nothing() {
    let mut s = Scrub::new(true, &identity());
    assert_eq!(
        s.command("/usr/bin/tool --name=Bob --verbose -pabc /home/me/a letter to Bob"),
        "/usr/bin/tool --name=… --verbose -p… …"
    );
    assert_eq!(
        s.clean("[systemd-run] /usr/bin/tool --title Holiday"),
        "[systemd-run] /usr/bin/tool --title …"
    );
    for begin in [
        "Command run through systemd-run: ",
        "systemd-run ile çalıştırılan komut: ",
    ] {
        assert_eq!(
            s.clean(&format!("{begin}/usr/bin/tool --title Holiday")),
            format!("{begin}/usr/bin/tool --title …")
        );
    }
    let mut open = Scrub::new(false, &identity());
    assert_eq!(
        open.command("tool --name=Bob --password abc"),
        format!("tool --name=Bob --password {SECRET}")
    );
}

#[test]
fn names_learned_from_the_log_are_replaced_everywhere() {
    let mut s = Scrub::new(true, &Identity::default());
    s.learn("wpa: Trying to associate with SSID 'Blue Whale'");
    assert_eq!(
        s.clean("Connection to Blue Whale lost"),
        "Connection to [wifi-1] lost"
    );
}

#[test]
fn strange_text_does_no_harm() {
    for s in [
        "",
        " ",
        "://",
        "://@",
        "=",
        "[",
        "[]",
        "'",
        "::",
        "a@",
        "@",
        "-p",
        "İĞÜŞÖÇ ıİ 日本",
        "\u{0}\u{7}",
        "password=",
        "token: \"",
        "/home/",
        "~/",
        "02:00:00:00:00:",
        "SSID=",
    ] {
        anon(s);
        open(s);
    }
    let long = "x".repeat(200_000);
    assert_eq!(anon(&long).len(), long.len());
}

/// Every place in which words of programs and devices reach an error.
#[test]
fn what_crashes_and_devices_say_is_cleaned_everywhere() {
    use crate::build::{Choice, build};
    use crate::doc::Kind;
    use crate::write::{Format, write};
    use ksd_teshis::incidents::State;
    use ksd_teshis::remedy::Remedy;
    use ksd_teshis::text::{Lang, Text};

    let secret = |n: usize| {
        let t = format!("field {n}: /home/me/notes of alice on atlas-box, password=hunter2");
        Text {
            tr: t.clone(),
            en: t,
        }
    };
    let mut raw = crate::fixture::raw();
    let mut i = crate::fixture::incident("Crashed", "viewer", State::Past, 1e9);
    i.subject = "viewer of alice".into();
    i.sign = "assertion|/home/me/notes|alice".into();
    i.proven = vec![secret(1)];
    i.likely = vec![secret(2)];
    i.causes = vec![secret(3)];
    i.open = vec![secret(4)];
    i.harm = vec![secret(5)];
    i.gravity = vec![secret(6)];
    i.cards = vec![secret(7)];
    i.chain = vec![secret(8)];
    i.remedies = vec![Remedy::undoable(secret(9), secret(10), secret(11))];
    raw.incidents = vec![i];
    for lang in [Lang::Tr, Lang::En] {
        let choice = Choice {
            kind: Kind::Full,
            areas: vec![],
            lang,
            anonymous: true,
        };
        let doc = build(&raw, &choice);
        for f in [Format::Markdown, Format::Text, Format::Json] {
            let text = String::from_utf8(write(&doc, f)).unwrap();
            for n in 1..=11 {
                assert!(text.contains(&format!("field {n}")), "{f:?} {n}");
            }
            for private in ["/home/me", "alice", "atlas-box", "hunter2"] {
                assert!(!text.contains(private), "{f:?}: {private}");
            }
        }
    }
}
