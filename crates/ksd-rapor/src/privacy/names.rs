//! What names a person, a computer or a network: known names of this computer,
//! and what can be told by its form.

use std::collections::HashSet;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::ops::Range;

use ksd_olcum::{route, wifi};

use super::Class;

/// Names of this computer that are looked for in every text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    /// Accounts of people, not of services.
    pub users: Vec<String>,
    pub full_names: Vec<String>,
    /// Folders of these accounts, wherever they are.
    pub homes: Vec<String>,
    pub hosts: Vec<String>,
    pub wifi: Vec<String>,
    pub serials: Vec<String>,
    /// Other devices of the user's own network.
    pub peers: Vec<String>,
}

impl Identity {
    /// Reads names only to be able to leave them out; they are part of no
    /// report.
    pub fn read(peers: Vec<String>) -> Self {
        let text = |p: &str| fs::read_to_string(p).unwrap_or_default();
        let mut me = people(&text("/etc/passwd"));
        if let Ok(user) = std::env::var("USER")
            && user != "root"
            && !me.users.contains(&user)
        {
            me.users.push(user);
        }
        if let Ok(home) = std::env::var("HOME")
            && home.len() > 1
            && !me.homes.contains(&home)
        {
            me.homes.push(home);
        }
        me.hosts = [
            text("/etc/hostname"),
            text("/proc/sys/kernel/hostname"),
            value(&text("/etc/machine-info"), "PRETTY_HOSTNAME"),
        ]
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "localhost")
        .collect();
        // `name.domain.example` is also written as `name`.
        let short = me.hosts.iter().filter_map(|h| h.split_once('.'));
        let short: Vec<String> = short.map(|(s, _)| s.to_string()).collect();
        me.hosts.extend(short);
        me.hosts.sort();
        me.hosts.dedup();
        me.wifi = wifi::network_names();
        me.serials = serials();
        me.peers = peers;
        me
    }

    pub(super) fn known(&self) -> Vec<Known> {
        let of = |class, names: &[String]| {
            (names.iter())
                .filter(|n| !n.trim().is_empty())
                .map(|n| Known::new(class, n.trim()))
                .collect::<Vec<_>>()
        };
        let parts: Vec<String> = (self.full_names.iter())
            .flat_map(|n| n.split_whitespace())
            .filter(|p| p.chars().count() >= 4)
            .map(str::to_string)
            .collect();
        let mut out = [
            of(Class::User, &self.full_names),
            of(Class::User, &self.users),
            of(Class::User, &parts),
            of(Class::Host, &self.hosts),
            of(Class::Wifi, &self.wifi),
            of(Class::Serial, &self.serials),
            of(Class::Device, &self.peers),
        ]
        .concat();
        let mut seen = HashSet::new();
        out.retain(|k| seen.insert(k.word.to_lowercase()));
        out
    }
}

/// Accounts a person signs in with.
fn people(passwd: &str) -> Identity {
    let mut me = Identity::default();
    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        let [name, _, uid, _, about, home, ..] = f[..] else {
            continue;
        };
        if !uid
            .parse::<u32>()
            .is_ok_and(|u| (1000..60_000).contains(&u))
        {
            continue;
        }
        me.users.push(name.to_string());
        if home.len() > 1 {
            me.homes.push(home.to_string());
        }
        let full = about.split(',').next().unwrap_or_default().trim();
        if !full.is_empty() && !full.eq_ignore_ascii_case(name) {
            me.full_names.push(full.to_string());
        }
    }
    me
}

fn value(text: &str, key: &str) -> String {
    (text.lines())
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        .unwrap_or_default()
        .trim_matches('"')
        .to_string()
}

fn serials() -> Vec<String> {
    let mut out = Vec::new();
    for (class, file) in [
        ("/sys/block", "device/serial"),
        ("/sys/bus/usb/devices", "serial"),
        ("/sys/class/power_supply", "serial_number"),
    ] {
        for e in fs::read_dir(class).into_iter().flatten().flatten() {
            out.extend(fs::read_to_string(e.path().join(file)));
        }
    }
    out.extend(fs::read_to_string("/etc/machine-id"));
    out.into_iter()
        .map(|s| s.trim().to_string())
        // A USB controller has its PCI address there, others only zeros.
        .filter(|s| s.len() >= 5 && !s.contains(':') && s.chars().any(|c| c != '0'))
        .collect()
}

#[derive(Clone, Debug)]
pub(super) struct Known {
    pub class: Class,
    pub word: String,
    /// Also an ordinary word: only taken for a name where a name stands.
    ordinary: bool,
}

/// Names of people and computers that are words of Turkish, English or of the
/// system. "Can" must not empty every English sentence.
const ORDINARY: [&str; 74] = [
    "can",
    "will",
    "mark",
    "max",
    "may",
    "art",
    "bill",
    "grace",
    "hope",
    "faith",
    "joy",
    "june",
    "april",
    "august",
    "rose",
    "dean",
    "frank",
    "guy",
    "jack",
    "pat",
    "rob",
    "sue",
    "chase",
    "deniz",
    "su",
    "ay",
    "nur",
    "ada",
    "eren",
    "umut",
    "kaya",
    "son",
    "var",
    "bir",
    "ali",
    "alp",
    "ipek",
    "onur",
    "savaş",
    "barış",
    "toprak",
    "yaz",
    "user",
    "test",
    "demo",
    "guest",
    "admin",
    "home",
    "local",
    "linux",
    "ubuntu",
    "debian",
    "kali",
    "fedora",
    "arch",
    "mint",
    "suse",
    "pi",
    "pc",
    "desktop",
    "laptop",
    "server",
    "computer",
    "workstation",
    "system",
    "service",
    "disk",
    "network",
    "memory",
    "intel",
    "amd",
    "nvidia",
    "process",
    "driver",
];

impl Known {
    pub fn new(class: Class, word: &str) -> Self {
        let low = word.to_lowercase();
        Self {
            class,
            word: word.to_string(),
            ordinary: low.chars().count() < 3 || ORDINARY.contains(&low.as_str()),
        }
    }
}

pub(super) struct Hit {
    pub range: Range<usize>,
    pub class: Class,
    /// What stays beside the placeholder.
    pub before: &'static str,
    pub after: &'static str,
}

fn hit(range: Range<usize>, class: Class) -> Hit {
    Hit {
        range,
        class,
        before: "",
        after: "",
    }
}

/// Words the log has before the name of a Wi-Fi network.
const NETWORK: [&str; 8] = [
    "ssid",
    "wi-fi network",
    "wifi network",
    "wireless network",
    "access point",
    "auto-activating connection",
    "(wifi) connection",
    "essid",
];

/// Names of Wi-Fi networks in a log line.
pub(super) fn networks(s: &str) -> Vec<Range<usize>> {
    let low = s.to_ascii_lowercase();
    let mut out = Vec::new();
    for word in NETWORK {
        for (i, _) in low.match_indices(word) {
            let at = i + word.len();
            // `bssid` announces a hardware address.
            if word == "ssid" && low[..i].ends_with(|c: char| c.is_alphanumeric()) {
                continue;
            }
            let rest = &s[at..];
            let value = rest.trim_start_matches([' ', '=', ':']);
            let start = s.len() - value.len();
            let quote = value.chars().next().filter(|c| "\"'“".contains(*c));
            let range = match quote {
                Some(q) => {
                    let close = if q == '“' { '”' } else { q };
                    let from = start + q.len_utf8();
                    match s[from..].find(close) {
                        Some(n) => from..from + n,
                        None => continue,
                    }
                }
                // Without quotes only `SSID=name` is certain to be a name.
                None if word.ends_with("ssid") && rest.trim_start().starts_with(['=', ':']) => {
                    let end = value
                        .find(|c: char| c.is_whitespace() || c == ',')
                        .unwrap_or(value.len());
                    start..start + end
                }
                None => continue,
            };
            if !range.is_empty() && !out.contains(&range) {
                out.push(range);
            }
        }
    }
    out
}

pub(super) fn networks_found(s: &str) -> Vec<Hit> {
    let found = networks(s).into_iter();
    found.map(|r| hit(r, Class::Wifi)).collect()
}

/// Network interfaces named after their hardware address: `enx0011…`.
pub(super) fn interfaces(s: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    for kind in ["enx", "wlx", "wwx"] {
        for (i, _) in s.match_indices(kind) {
            let begins = !s[..i].ends_with(char::is_alphanumeric);
            let rest = &s[i + 3..];
            let n = rest
                .find(|c: char| !c.is_ascii_hexdigit())
                .unwrap_or(rest.len());
            if begins && n == 12 {
                out.push(hit(i + 3..i + 15, Class::Mac));
            }
        }
    }
    out
}

/// Folders below which names are given by the user.
const PERSONAL: [&str; 9] = [
    "/home/",
    "/root/",
    "/run/media/",
    "/media/",
    "/mnt/",
    "/var/home/",
    "/tmp/",
    "/var/tmp/",
    "/run/user/",
];
/// Units named after a folder.
const MOUNTS: [&str; 5] = ["home-", "media-", "run-media-", "mnt-", "run-user-"];
const UNITS: [&str; 11] = [
    "service",
    "socket",
    "timer",
    "slice",
    "scope",
    "mount",
    "automount",
    "target",
    "device",
    "path",
    "swap",
];
/// Endings by which a name with dots is taken for one of a server.
const DOMAINS: [&str; 40] = [
    "com", "net", "org", "io", "dev", "app", "cloud", "info", "biz", "edu", "gov", "mil", "eu",
    "de", "tr", "uk", "us", "fr", "nl", "it", "es", "pl", "ru", "cn", "jp", "in", "br", "ca", "au",
    "ch", "at", "se", "me", "co", "ai", "xyz", "local", "lan", "internal", "arpa",
];

/// Links, e-mail addresses, paths and names of servers.
pub(super) fn places(s: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    let quoted =
        |start: usize| (s[..start].chars().next_back()).filter(|c| matches!(c, '"' | '\'' | '`'));
    let mut at = 0;
    while at < s.len() {
        let rest = &s[at..];
        let Some(c) = rest.chars().next() else { break };
        let begins = !s[..at]
            .chars()
            .next_back()
            .is_some_and(|p| p.is_alphanumeric() || matches!(p, '_' | '/' | '.' | '-'));
        if !begins {
            at += c.len_utf8();
            continue;
        }
        let word = rest
            .find(|c: char| c.is_whitespace() || "\"'`<>|,;()[]{}".contains(c))
            .map_or(rest, |n| &rest[..n]);
        if let Some(i) = word.find("://").filter(|i| *i > 1) {
            let from = at + i + 3;
            let to = at + word.trim_end_matches(['.', ':']).len();
            if to > from && !is_this_computer(&s[from..to]) {
                out.push(hit(from..to, Class::Address));
            }
            at += word.len();
            continue;
        }
        if let Some(end) = path_end(s, at, quoted(at)) {
            out.push(hit(at..end, Class::Path));
            at = end;
            continue;
        }
        // `--file=/home/…`, `KEY=/home/…` and the like begin inside the word.
        let head = word.find(['=', ':', '/']).map_or(word, |n| &word[..n]);
        if head.is_empty() {
            at += c.len_utf8();
            continue;
        }
        if let Some(h) = named(head, at) {
            out.push(h);
        }
        at += head.len();
    }
    out
}

fn is_this_computer(address: &str) -> bool {
    let host = address.split(['/', '?']).next().unwrap_or_default();
    host.starts_with("127.") || host.starts_with("localhost") || host.starts_with("[::1]")
}

/// End of a personal path that starts at `at`.
fn path_end(s: &str, at: usize, quote: Option<char>) -> Option<usize> {
    let rest = &s[at..];
    let start = if let Some(r) = rest.strip_prefix("~/") {
        rest.len() - r.len()
    } else {
        (PERSONAL.iter()).find_map(|p| rest.starts_with(p).then_some(p.len()))?
    };
    if let Some(q) = quote
        && let Some(n) = rest.find(q)
    {
        return (n > start).then_some(at + n);
    }
    let stop = |c: char| c.is_whitespace() || "\"'`<>|,;()[]{}".contains(c);
    let mut end = rest.find(stop).unwrap_or(rest.len());
    // `path: message` and the end of a sentence.
    end = rest[..end].trim_end_matches([':', '.']).len();
    if let Some(i) = rest[..end].find(':') {
        end = i;
    }
    // "My Files/x" goes on after the space.
    while let Some(next) = rest[end..].strip_prefix(' ') {
        let word = next.split(stop).next().unwrap_or_default();
        let goes_on = word.contains('/')
            && !word.starts_with(['/', '-', '~', '.'])
            && !word.contains("://")
            && !word.contains('=');
        if !goes_on {
            break;
        }
        end += 1 + word.len();
    }
    (end > start).then_some(at + end)
}

/// Addresses of accounts, servers and folders inside one word.
fn named(word: &str, at: usize) -> Option<Hit> {
    let trimmed = word.trim_end_matches('.');
    let range = at..at + trimmed.len();
    let last = trimmed.rsplit('.').next()?;
    let is_unit = trimmed.contains('.') && UNITS.contains(&last);
    if is_unit {
        let prefix = MOUNTS.iter().find(|m| trimmed.starts_with(**m))?;
        let end = trimmed.len() - last.len() - 1;
        return (end > prefix.len()).then(|| hit(at..at + end, Class::Path));
    }
    if let Some((name, server)) = trimmed.split_once('@') {
        // An `@` before a number is a version.
        let version =
            server.starts_with(|c: char| c.is_ascii_digit()) && server.parse::<Ipv4Addr>().is_err();
        let sane = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_alphanumeric() || "._%+-".contains(c))
        };
        return (sane(name) && sane(server) && !version).then(|| hit(range, Class::Email));
    }
    let labels: Vec<&str> = trimmed.split('.').collect();
    let server = labels.len() >= 2
        && DOMAINS.contains(&last)
        // `org.gnome.…` is the name of an application.
        && !["com", "org", "net", "io", "de"].contains(&labels[0])
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && labels[..labels.len() - 1]
            .iter()
            .any(|l| l.bytes().any(|b| b.is_ascii_lowercase()));
    server.then(|| hit(range, Class::Address))
}

/// Network addresses and long numbers that belong to one device.
pub(super) fn numbers(s: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    let part = |c: char| c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '-' | '_');
    let mut at = 0;
    while at < s.len() {
        let rest = &s[at..];
        let Some(c) = rest.chars().next() else { break };
        let before = s[..at].chars().next_back();
        let begins = !before.is_some_and(|p| p.is_alphanumeric());
        if !begins || !(c.is_ascii_hexdigit() || c == ':') {
            at += c.len_utf8();
            continue;
        }
        let run = rest.find(|c| !part(c)).map_or(rest, |n| &rest[..n]);
        let cut = rest[run.len()..].starts_with(char::is_alphanumeric);
        match number(run, cut) {
            Some((len, class)) => {
                if let Some(class) = class {
                    out.push(hit(at..at + len, class));
                }
                at += len;
            }
            // `dev_AA_BB…` begins with letters that look like numbers.
            None => {
                let n = run
                    .find(['.', ':', '-', '_'])
                    .map_or(run.len(), |n| n.max(1));
                at += n;
            }
        }
    }
    out
}

/// What the run begins with: its length and class, or no class for what may
/// stay. `cut`: a letter follows, so the last part of the run is none.
fn number(run: &str, cut: bool) -> Option<(usize, Option<Class>)> {
    if let Some(n) = hardware(run) {
        let same = run[..n].bytes().filter(u8::is_ascii_hexdigit);
        let empty = same.clone().all(|b| b == b'0') || same.clone().all(|b| b == b'f' || b == b'F');
        return Some((n, (!empty).then_some(Class::Mac)));
    }
    if let Some(n) = uuid(run) {
        return Some((n, Some(Class::Id)));
    }
    let hex = run
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(run.len());
    let digits = run[..hex].bytes().filter(u8::is_ascii_digit).count();
    if (hex >= 32 || hex >= 16 && digits > 0 && digits < hex) && !(cut && hex == run.len()) {
        // The kernel writes its own memory addresses this way.
        let memory = hex == 16 && (run.starts_with("ffff") || run.starts_with("0000"));
        return Some((hex, (!memory).then_some(Class::Id)));
    }
    if cut {
        return None;
    }
    let run = run.trim_end_matches(['.', '-', '_']);
    let four = run.find(['-', '_', ':']).map_or(run, |n| &run[..n]);
    if let Ok(ip) = four.trim_end_matches('.').parse::<Ipv4Addr>() {
        let stays =
            ip.is_loopback() || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast();
        let class = if route::is_public(ip) {
            Class::PublicIp
        } else {
            Class::PrivateIp
        };
        return Some((four.trim_end_matches('.').len(), (!stays).then_some(class)));
    }
    let six = run.trim_end_matches(|c| c != ':' && !char::is_ascii_hexdigit(&c));
    // `fe80::1:` before a message, but `fe80::` itself ends with colons.
    for six in [six, six.strip_suffix(':').unwrap_or(six)] {
        if six.matches(':').count() >= 2
            && let Ok(ip) = six.parse::<Ipv6Addr>()
        {
            let stays = ip.is_loopback() || ip.is_unspecified() || ip.is_multicast();
            let own =
                matches!(ip.segments()[0] & 0xfe00, 0xfc00) || ip.segments()[0] & 0xffc0 == 0xfe80;
            let class = if own {
                Class::PrivateIp
            } else {
                Class::PublicIp
            };
            return Some((six.len(), (!stays).then_some(class)));
        }
    }
    None
}

/// Six or more pairs of digits: Ethernet, Wi-Fi and Bluetooth addresses, and
/// the row of them a firewall writes.
fn hardware(run: &str) -> Option<usize> {
    let b = run.as_bytes();
    let sep = *b.get(2)?;
    if !matches!(sep, b':' | b'-' | b'_') {
        return None;
    }
    let mut pairs = 0;
    loop {
        let i = 3 * pairs;
        let pair = b.get(i..i + 2)?;
        if !pair.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        pairs += 1;
        match b.get(i + 2) {
            Some(s) if *s == sep && b.get(i + 3).is_some_and(u8::is_ascii_hexdigit) => {}
            Some(c) if c.is_ascii_hexdigit() => return None,
            _ => return (pairs >= 6).then_some(i + 2),
        }
    }
}

fn uuid(run: &str) -> Option<usize> {
    let word = run.get(..36)?;
    let sizes = word.split('-').map(str::len);
    let whole = !run[36..].starts_with(|c: char| c.is_ascii_hexdigit());
    (whole
        && sizes.eq([8, 4, 4, 4, 12])
        && word.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
    .then_some(36)
}

/// The name of the program itself, which can hold that of a user.
const OWN: [&str; 3] = [
    "kitt system doctor",
    "kitt-system-doctor",
    // As systemd writes it in the name of a unit.
    "kitt\\x2dsystem\\x2ddoctor",
];

/// Known names with word boundaries on both sides, whatever their case.
pub(super) fn known<'a>(s: &str, names: &'a [Known]) -> Vec<(Range<usize>, &'a Known)> {
    let mut out: Vec<(Range<usize>, &Known)> = Vec::new();
    let low = s.to_ascii_lowercase();
    let own: Vec<Range<usize>> = (OWN.iter())
        .flat_map(|o| low.match_indices(o).map(|(i, m)| i..i + m.len()))
        .collect();
    for k in names {
        for (at, _) in s.char_indices() {
            let Some(len) = begins_with(&s[at..], &k.word) else {
                continue;
            };
            let end = at + len;
            let before = s[..at].chars().next_back();
            let after = s[end..].chars().next();
            let inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            if inside(before)
                || inside(after)
                || own.iter().any(|o| o.start <= at && end <= o.end)
                || k.ordinary && !stands_as_name(s, at..end)
            {
                continue;
            }
            out.push((at..end, k));
        }
    }
    // The longer name first, where one holds the other.
    out.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
    out
}

/// Length in `s` of what equals `word` but for its case.
fn begins_with(s: &str, word: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    for w in word.chars() {
        let (_, c) = chars.next()?;
        if c != w && !c.to_lowercase().eq(w.to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(s.len(), |(i, _)| i))
}

fn stands_as_name(s: &str, r: Range<usize>) -> bool {
    let (before, after) = (&s[..r.start], &s[r.end..]);
    if before.trim().is_empty() && after.trim().is_empty() {
        return true;
    }
    let quotes = before.ends_with(['"', '\'', '(', '[', '`'])
        && after.starts_with(['"', '\'', ')', ']', '`']);
    let beside = before.ends_with(['/', '@', '=', '\\']) || after.starts_with(['@', '\\']);
    let low = before.trim_end().to_lowercase();
    let said = [
        "user",
        "for",
        "host",
        "kullanıcı",
        "username",
        "hostname",
        "logname",
        "uid",
    ]
    .iter()
    .any(|w| {
        low.strip_suffix(w)
            .is_some_and(|b| !b.ends_with(char::is_alphanumeric))
    });
    // "for" is as ordinary as the name, so there the name must end the thought.
    let after_for =
        low.ends_with(" for") && !after.is_empty() && !after.starts_with([',', '.', ':', ')']);
    quotes || beside || said && !after_for
}

/// Folders whose files belong to the system, not to the user.
const SYSTEM: [&str; 8] = [
    "/usr/", "/opt/", "/lib", "/bin/", "/sbin/", "/snap/", "/etc/", "/app/",
];

/// Where a text of the system goes on with a command line.
const COMMANDS: [&str; 6] = [
    "[systemd-run] ",
    "COMMAND=",
    "CMD (",
    "CMDEND (",
    // Texts of our own diagnosis.
    "systemd-run ile çalıştırılan komut: ",
    "Command run through systemd-run: ",
];

/// Begin of a command line within a longer text.
pub(super) fn command_in(s: &str) -> Option<usize> {
    let found = COMMANDS.iter().filter_map(|c| Some(s.find(c)? + c.len()));
    found.min()
}

/// A command line without the values of its arguments.
pub(super) fn command(s: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if s != "…" || out.last().is_none_or(|l| l != "…") {
            out.push(s);
        }
    };
    let plain = |s: &str| {
        s.len() <= 40
            && s.trim_start_matches('-')
                .starts_with(|c: char| c.is_ascii_alphabetic())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    for (i, word) in s.split_whitespace().enumerate() {
        if i == 0 {
            // Some programs write their state here: `sshd: name [priv]`.
            push(word.to_string());
        } else if SYSTEM.iter().any(|d| word.starts_with(d)) {
            push(word.to_string());
        } else if word.starts_with('-') {
            let (name, value) = word
                .split_once('=')
                .map_or((word, None), |(n, v)| (n, Some(v)));
            // A single letter may have its value attached: `-pSECRET`.
            let name = match name.as_bytes() {
                [b'-', letter, _, ..] if *letter != b'-' && value.is_none() && name.len() > 3 => {
                    format!("-{}…", *letter as char)
                }
                _ if plain(name) => name.to_string(),
                _ => "…".into(),
            };
            push(value.map_or(name.clone(), |_| format!("{name}=…")));
        } else {
            push("…".into());
        }
    }
    out.join(" ")
}
