//! Passwords, keys and tokens, by the words before them and by their shape.
//! Rather one harmless value too many than one password in a report.

use std::ops::Range;

/// Words that announce a secret, alone or as the end of a longer one such as
/// `PGPASSWORD`.
const LONG: [&str; 14] = [
    "password",
    "passwd",
    "passphrase",
    "passwort",
    "parola",
    "parolasi",
    "sifre",
    "şifre",
    "secret",
    "token",
    "apikey",
    "credential",
    "credentials",
    "authorization",
];
/// These announce one only when they stand alone.
const SHORT: [&str; 12] = [
    "pass",
    "pwd",
    "pw",
    "psk",
    "auth",
    "cookie",
    "bearer",
    "jwt",
    "otp",
    "pin",
    "sig",
    "signature",
];
/// `api key`, `private-key` and the like.
const BEFORE_KEY: [&str; 13] = [
    "api",
    "access",
    "secret",
    "private",
    "auth",
    "encryption",
    "signing",
    "master",
    "license",
    "session",
    "account",
    "client",
    "service",
];
/// How well-known services begin their keys, and how long these are at least.
const SHAPES: [(&str, usize); 32] = [
    ("ghp_", 20),
    ("gho_", 20),
    ("ghu_", 20),
    ("ghs_", 20),
    ("ghr_", 20),
    ("github_pat_", 20),
    ("glpat-", 16),
    ("sk-", 20),
    ("sk_live_", 16),
    ("sk_test_", 16),
    ("pk_live_", 16),
    ("rk_live_", 16),
    ("whsec_", 16),
    ("xoxb-", 16),
    ("xoxp-", 16),
    ("xoxa-", 16),
    ("xoxs-", 16),
    ("xapp-", 16),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 30),
    ("ya29.", 20),
    ("eyJ", 20),
    ("hf_", 20),
    ("npm_", 20),
    ("pypi-", 20),
    ("dop_v1_", 20),
    ("SG.", 20),
    ("shpat_", 20),
    ("tskey-", 12),
    ("AGE-SECRET-KEY-", 20),
    ("age1", 40),
];

pub fn find(s: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    blocks(s, &mut out);
    announced(s, &mut out);
    in_links(s, &mut out);
    shaped(s, &mut out);
    options(s, &mut out);
    out.retain(|r| !r.is_empty());
    out.sort_by_key(|r| r.start);
    // Several rules can see the same one.
    let mut joined: Vec<Range<usize>> = Vec::new();
    for r in out {
        match joined.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => joined.push(r),
        }
    }
    joined
}

fn blocks(s: &str, out: &mut Vec<Range<usize>>) {
    let mut at = 0;
    while let Some(i) = s[at..].find("-----BEGIN ") {
        let start = at + i;
        let rest = &s[start..];
        let end = (rest.find("-----END "))
            .and_then(|e| Some(e + 9 + rest[e + 9..].find("-----")? + 5))
            .unwrap_or(rest.len());
        // Certificates are public, but keys often stand beside them.
        out.push(start..start + end);
        at = start + end;
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == '.'
}

/// Words with their place; a dot ends a word only at the end of a sentence.
fn words(s: &str) -> impl Iterator<Item = Range<usize>> {
    let mut start = None;
    let mut out = Vec::new();
    for (i, c) in s.char_indices() {
        match (is_word(c), start) {
            (true, None) => start = Some(i),
            (false, Some(b)) => {
                out.push(b..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(b) = start {
        out.push(b..s.len());
    }
    out.into_iter()
}

fn announces(word: &str) -> bool {
    let mut parts: Vec<String> = Vec::new();
    let mut last_small = false;
    for c in word.chars() {
        // `accessToken` is two words.
        if matches!(c, '_' | '-' | '.') || c.is_uppercase() && last_small {
            parts.push(String::new());
        }
        last_small = c.is_lowercase();
        if !matches!(c, '_' | '-' | '.') {
            if parts.is_empty() {
                parts.push(String::new());
            }
            if let Some(p) = parts.last_mut() {
                p.extend(c.to_lowercase());
            }
        }
    }
    parts.retain(|p| !p.is_empty());
    parts
        .iter()
        .any(|p| LONG.iter().any(|w| p.ends_with(w)) || SHORT.contains(&p.as_str()))
        || parts
            .windows(2)
            .any(|w| w[1].starts_with("key") && BEFORE_KEY.contains(&w[0].as_str()))
        || parts.iter().any(|p| {
            p.strip_suffix("key")
                .is_some_and(|b| BEFORE_KEY.contains(&b))
        })
}

fn announced(s: &str, out: &mut Vec<Range<usize>>) {
    for w in words(s) {
        let word = &s[w.clone()];
        let rest = &s[w.end..];
        if !announces(word) {
            // `KEY=` stands before keys of the keyboard and of tables too.
            let end = word.to_ascii_lowercase().ends_with("key");
            if let Some(v) = rest.strip_prefix(['=', ':']).filter(|_| end) {
                let value = &v[..value_len(v, false)];
                if looks_secret(value.trim_matches(['"', '\''])) {
                    out.push(w.end + 1..w.end + 1 + value.len());
                }
            }
            continue;
        }
        let after_quote = rest.trim_start_matches(['"', '\'', '\\', ']']);
        let spaced = after_quote.trim_start_matches([' ', '\t']);
        let value = if let Some(v) = spaced.strip_prefix(['=', ':']) {
            // `=>`, `==` and `:=` occur too.
            v.trim_start_matches(['=', '>', ' ', '\t'])
        } else if word.starts_with('-') && spaced.len() < after_quote.len() {
            if spaced.starts_with('-') {
                continue;
            }
            spaced
        } else if word.eq_ignore_ascii_case("bearer") && spaced.len() < after_quote.len() {
            spaced
        } else {
            out.extend(told(s, w.end));
            continue;
        };
        let start = s.len() - value.len();
        // A header holds the kind of the secret before the secret itself.
        let whole = word.to_ascii_lowercase().ends_with("authorization")
            || word.to_ascii_lowercase().ends_with("cookie");
        out.push(start..start + value_len(value, whole));
    }
}

/// `password is hunter2`, `password hunter2 rejected`: only what cannot be an
/// ordinary word, or "password is wrong" would lose its meaning.
fn told(s: &str, from: usize) -> Option<Range<usize>> {
    let mut rest = s[from..].split_inclusive([' ', '\t']);
    let mut at = from + rest.next().filter(|gap| gap.trim().is_empty())?.len();
    for part in rest.take(4) {
        let word = part.trim_end();
        let bare = word.trim_matches(['"', '\'', ',', ';', '.', ')', '(']);
        if looks_secret(bare) {
            return Some(at..at + word.len());
        }
        if !matches!(word, "is" | "was" | "set" | "to" | "" | "olarak") {
            return None;
        }
        at += part.len();
    }
    None
}

/// Letters together with digits or signs, as no word and no number has them.
fn looks_secret(v: &str) -> bool {
    let letters = v.chars().any(char::is_alphabetic);
    let others = (v.chars()).any(|c| c.is_ascii_digit() || "!$%^*#@&+?".contains(c));
    v.chars().count() >= 6 && letters && others && !v.contains(['/', '=', ':', '['])
}

fn value_len(v: &str, whole_line: bool) -> usize {
    let escaped = v.strip_prefix('\\').map_or(0, |_| 1);
    if let Some(q) = v[escaped..].chars().next().filter(|c| "\"'`".contains(*c)) {
        let body = &v[escaped + 1..];
        let mut before = ' ';
        for (i, c) in body.char_indices() {
            if c == q && (escaped > 0 || before != '\\') {
                return escaped + 1 + i + 1;
            }
            before = c;
        }
        return v.len();
    }
    let ends = |c: char| {
        if whole_line {
            matches!(c, '\n' | '"' | '\'')
        } else {
            c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '&' | ')' | '}' | ']' | '|')
        }
    };
    v.find(ends).unwrap_or(v.len())
}

/// `scheme://name:password@server`
fn in_links(s: &str, out: &mut Vec<Range<usize>>) {
    for (i, _) in s.match_indices("://") {
        let start = i + 3;
        let rest = &s[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\''))
            .unwrap_or(rest.len());
        // A password may itself hold an unescaped slash.
        let long = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\''))
            .unwrap_or(rest.len());
        let at = rest[..end].rfind('@').or_else(|| {
            let at = rest[..long].rfind('@')?;
            let user = rest[..at].split('/').next()?;
            // `server:port/…@…` is no password.
            let port = user.split_once(':')?.1;
            (!port.bytes().all(|b| b.is_ascii_digit())).then_some(at)
        });
        if let Some(at) = at.filter(|at| rest[..*at].contains(':')) {
            out.push(start..start + at);
        }
    }
}

fn shaped(s: &str, out: &mut Vec<Range<usize>>) {
    for w in words(s) {
        let word = &s[w.clone()];
        for (begin, least) in SHAPES {
            if word.starts_with(begin) && word.len() >= begin.len() + least {
                out.push(w.clone());
            }
        }
        // Random letters, whatever they belong to.
        let mut at = w.start;
        for part in word.split(['-', '.']) {
            if is_random(part) {
                out.push(at..at + part.len());
            }
            at += part.len() + 1;
        }
    }
}

fn is_random(s: &str) -> bool {
    if s.len() < 24 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return false;
    }
    let kind = |b: u8| match b {
        b'0'..=b'9' => 0,
        b'a'..=b'z' => 1,
        _ => 2,
    };
    let kinds: Vec<u8> = s.bytes().map(kind).collect();
    let changes = kinds.windows(2).filter(|w| w[0] != w[1]).count();
    (0..3).all(|k| kinds.contains(&k)) && changes * 3 >= s.len()
}

/// Options that carry a password only in certain programs.
fn options(s: &str, out: &mut Vec<Range<usize>>) {
    let tokens: Vec<Range<usize>> = (s.split_ascii_whitespace())
        .map(|w| {
            let at = w.as_ptr() as usize - s.as_ptr() as usize;
            at..at + w.len()
        })
        .collect();
    let mut program = "";
    for (i, r) in tokens.iter().enumerate() {
        let word = &s[r.clone()];
        let next = tokens.get(i + 1).cloned();
        let name = word.rsplit('/').next().unwrap_or(word);
        if !word.starts_with('-') {
            if [
                "mysql",
                "mariadb",
                "sshpass",
                "curl",
                "wget",
                "redis-cli",
                "docker",
                "podman",
                "smbclient",
                "ldapsearch",
                "xfreerdp",
                "zip",
                "unzip",
                "7z",
                "7za",
                "rar",
                "unrar",
                "mosquitto_",
                "sqlplus",
            ]
            .iter()
            .any(|p| name.starts_with(p))
            {
                program = name;
            } else if program.starts_with("sqlplus") && word.contains('/') {
                out.push(r.clone());
            }
            continue;
        }
        let is = |p: &str| program.starts_with(p);
        match word {
            "-p" if is("sshpass") || is("docker") || is("podman") => out.extend(next),
            "-w" if is("ldapsearch") => out.extend(next),
            "-P" if is("zip") || is("unzip") || is("mosquitto_") => out.extend(next),
            // `-p` names a port, a process or a package elsewhere.
            "-p" | "-P" | "-w" => out.extend(next.filter(|n| looks_secret(&s[n.clone()]))),
            "-a" if is("redis-cli") => out.extend(next),
            "-u" | "--user" | "-U" | "--proxy-user" if is("curl") || is("smbclient") => {
                // Without a colon it is the name alone.
                out.extend(next.filter(|n| s[n.clone()].contains([':', '%'])));
            }
            _ if word.starts_with("-p")
                && word.len() > 2
                && (["mysql", "mariadb", "sshpass", "7z", "rar", "unrar"].iter())
                    .any(|p| is(p)) =>
            {
                out.push(r.start + 2..r.end);
            }
            _ if word.starts_with("-p") && looks_secret(&word[2..]) => {
                out.push(r.start + 2..r.end);
            }
            _ if is("curl") && word.starts_with("-u") && word.contains(':') => {
                out.push(r.start + 2..r.end);
            }
            _ => {}
        }
    }
}
