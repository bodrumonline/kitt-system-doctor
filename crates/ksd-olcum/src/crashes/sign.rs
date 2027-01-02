//! The signature of a crash: what it says of the place in the program where it
//! ended, without anything that differs from one time to the next. Two crashes
//! of a program with the same signature ended at the same place; that is not
//! yet the cause.
//!
//! Numbers of processes, addresses, line numbers, paths and quoted values never
//! get in: they would tear one matter apart, and values can be private.

/// How the program ended, as far as the record tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum How {
    /// A check of the program itself did not hold.
    Assertion,
    /// Rust: `panicked at`.
    Panic,
    /// C++: an exception nobody caught.
    Exception,
    /// The program wrote that it cannot go on (GLib, Qt, Chromium).
    Fatal,
    /// `int3`: programs are built to stop themselves with it. No bad access.
    Breakpoint,
    /// `ud2` and other commands the processor does not take. Compilers put
    /// them where a program must not get to.
    Opcode,
    /// An address the processor refuses.
    Protection,
    /// Memory that is not there or not allowed.
    Segfault,
    /// Division by zero and other traps of the processor.
    Trap,
}

impl How {
    /// Part of reports; never rename.
    pub fn id(self) -> &'static str {
        match self {
            How::Assertion => "assertion",
            How::Panic => "panic",
            How::Exception => "exception",
            How::Fatal => "fatal",
            How::Breakpoint => "breakpoint",
            How::Opcode => "opcode",
            How::Protection => "protection",
            How::Segfault => "segfault",
            How::Trap => "trap",
        }
    }

    /// The program ended itself on purpose, because it found something wrong.
    pub fn by_itself(self) -> bool {
        use How::*;
        matches!(self, Assertion | Panic | Exception | Fatal | Breakpoint)
    }
}

/// A place in a file of the program, the same in every process that runs it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Spot {
    /// Name of the program file or library, without its folder.
    pub module: String,
    pub offset: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub how: How,
    /// Function or, where the record names none, the source file.
    pub function: String,
    /// What did not hold, or what the program said.
    pub expression: String,
    /// `file.c:365`. It moves with every version and is no part of the key.
    pub source: String,
    pub spot: Option<Spot>,
    /// Functions on top of the stack, the innermost first.
    pub calls: Vec<String>,
}

impl Sign {
    fn new(how: How) -> Self {
        Self {
            how,
            function: String::new(),
            expression: String::new(),
            source: String::new(),
            spot: None,
            calls: vec![],
        }
    }

    /// The same for two crashes of one program at the same place. Empty when
    /// nothing tells the place, so that such crashes are not taken for one.
    pub fn key(&self) -> String {
        let id = self.how.id();
        if !self.expression.is_empty() || !self.function.is_empty() {
            return format!("{id}|{}|{}", self.function, self.expression);
        }
        if let Some(s) = &self.spot {
            return format!("{id}|{}+{:x}", s.module, s.offset);
        }
        if self.calls.is_empty() {
            return String::new();
        }
        format!("{id}|{}", self.calls.join("<"))
    }

    /// Takes what `o` knows of the same crash and this one does not.
    pub(super) fn complete(&mut self, o: &Sign) {
        // The program's own words say more than the signal it ended on.
        if self.expression.is_empty() && self.function.is_empty() && o.how.by_itself() {
            (self.how, self.source) = (o.how, o.source.clone());
            (self.function, self.expression) = (o.function.clone(), o.expression.clone());
        }
        if self.spot.is_none() {
            self.spot = o.spot.clone();
        }
        if self.calls.is_empty() {
            self.calls = o.calls.clone();
        }
    }

    pub(super) fn of_calls(signal: &str, calls: Vec<String>) -> Option<Self> {
        let how = match signal {
            "SIGABRT" => How::Fatal,
            "SIGTRAP" => How::Breakpoint,
            "SIGILL" => How::Opcode,
            "SIGSEGV" | "SIGBUS" => How::Segfault,
            _ => How::Trap,
        };
        (!calls.is_empty()).then(|| Self {
            calls,
            ..Self::new(how)
        })
    }
}

/// What the kernel wrote of a thread that fell.
#[derive(Clone, Debug, PartialEq)]
pub struct Fallen<'a> {
    /// Name of the thread, cut to fifteen characters.
    pub name: &'a str,
    pub thread: u32,
    pub how: How,
    /// Address of the command, different in every process.
    ip: u64,
    pub spot: Option<Spot>,
}

impl Fallen<'_> {
    pub fn sign(&self) -> Sign {
        Sign {
            spot: self.spot.clone(),
            ..Sign::new(self.how)
        }
    }
}

/// `NAME[NUMBER]: segfault at …` and `traps: NAME[NUMBER] trap int3 ip:…`.
pub fn fallen(m: &str) -> Option<Fallen<'_>> {
    let (trap, m) = match m.strip_prefix("traps: ") {
        Some(rest) => (true, rest),
        None => (false, m.contains("]: segfault at ").then_some(m)?),
    };
    // A name may hold brackets itself; the number stands in the last ones
    // before the words.
    let words = [
        "] trap ",
        "] general protection",
        "]: segfault at ",
        "] bad ",
    ];
    let end = words.iter().filter_map(|w| m.find(w)).min();
    let end = end.or_else(|| trap.then(|| m.find("] ")).flatten())?;
    let (name, thread) = m[..end].rsplit_once('[')?;
    let rest = &m[end + 1..];
    let how = if !trap {
        How::Segfault
    } else if rest.starts_with(" trap int3") {
        How::Breakpoint
    } else if rest.starts_with(" trap invalid opcode") {
        How::Opcode
    } else if rest.starts_with(" general protection") {
        How::Protection
    } else {
        How::Trap
    };
    let ip = [" ip:", " ip "]
        .iter()
        .find_map(|w| rest.split_once(w))
        .and_then(|(_, r)| hex(r.split(' ').next()?))
        .unwrap_or(0);
    let spot = (rest.rsplit_once(" in ")).and_then(|(_, r)| place(r, ip));
    Some(Fallen {
        name,
        thread: thread.parse().ok()?,
        how,
        ip,
        spot,
    })
}

fn hex(s: &str) -> Option<u64> {
    u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

/// `chrome[c6cac2a,555565ddf000+e7fa000]`, before kernel 6.10 without the
/// offset. `None` when `ip` does not lie in it.
fn place(s: &str, ip: u64) -> Option<Spot> {
    let (head, _) = s.trim_start().split_once(']')?;
    let (module, numbers) = head.rsplit_once('[')?;
    let (offset, range) = match numbers.split_once(',') {
        Some((o, r)) => (Some(hex(o)?), r),
        None => (None, numbers),
    };
    let (base, size) = range.split_once('+')?;
    let (base, size) = (hex(base)?, hex(size)?);
    let inside = ip.checked_sub(base).filter(|d| *d < size)?;
    Some(Spot {
        module: module.to_string(),
        offset: offset.unwrap_or(inside),
    })
}

/// Two threads that fall at once tear each other's line apart; the kernel then
/// writes the place as a message of its own: `in chrome[…]`.
pub(super) fn torn(f: &Fallen, m: &str) -> Option<Spot> {
    let rest = m.trim_start().strip_prefix("in ")?;
    f.spot.is_none().then(|| place(rest, f.ip)).flatten()
}

pub fn is_torn(m: &str) -> bool {
    let rest = m.trim_start().strip_prefix("in ");
    rest.is_some_and(|r| r.ends_with(']') && r.contains('[') && r.contains('+'))
}

/// The last thing a program said before it ended, from its lines in order.
pub fn said(lines: &[&str]) -> Option<Sign> {
    let each = lines.iter().enumerate().rev();
    each.filter_map(|(i, l)| one(l, lines.get(i + 1).copied().unwrap_or("")))
        .next()
}

fn one(l: &str, next: &str) -> Option<Sign> {
    glib(l)
        .or_else(|| glibc(l))
        .or_else(|| musl(l))
        .or_else(|| rust(l, next))
        .or_else(|| cpp(l, next))
        .or_else(|| qt(l))
        .or_else(|| chromium(l))
        .or_else(|| glib_error(l))
}

fn sign(how: How, function: &str, expression: &str, source: String) -> Option<Sign> {
    Some(Sign {
        function: short(function),
        expression: short(expression),
        source,
        ..Sign::new(how)
    })
}

/// A record is no place for pages.
fn short(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    words.join(" ").chars().take(200).collect()
}

fn file(path: &str) -> &str {
    path.trim().rsplit(['/', '\\']).next().unwrap_or(path)
}

/// `FILE:LINE:` at the start of `s`; the file, its place and the rest.
fn position(s: &str) -> Option<(&str, String, &str)> {
    let mut from = 0;
    while let Some(i) = s[from..].find(':').map(|i| i + from) {
        let rest = &s[i + 1..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 && rest[digits..].starts_with(':') {
            let name = file(&s[..i]);
            return Some((
                name,
                format!("{name}:{}", &rest[..digits]),
                &rest[digits + 1..],
            ));
        }
        from = i + 1;
    }
    None
}

/// `libmutter:ERROR:../src/x.c:365:function: assertion failed: (a == b)`
fn glib(l: &str) -> Option<Sign> {
    let l = l.trim_start_matches("Bail out! ");
    let rest = match l.strip_prefix("ERROR:") {
        Some(r) => r,
        None => {
            let (domain, r) = l.split_once(":ERROR:")?;
            (!domain.contains(' ')).then_some(r)?
        }
    };
    let (_, source, rest) = position(rest)?;
    let (function, message) = rest.split_once(": ")?;
    let Some(rest) = message.strip_prefix("assertion failed") else {
        return sign(How::Assertion, function, &plain(message), source);
    };
    // `(a == b): (1 == 2)`: what was compared, then the values.
    let rest = rest.trim_start_matches([':', ' ']);
    sign(How::Assertion, function, group(rest), source)
}

/// What stands in the brackets `s` begins with, or all of `s`.
fn group(s: &str) -> &str {
    let Some(body) = s.strip_prefix('(') else {
        return s;
    };
    let mut depth = 1;
    for (i, c) in body.char_indices() {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        if depth == 0 {
            return &body[..i];
        }
    }
    s
}

/// ``demo: src/x.c:12: void f(int): Assertion `a == b' failed.``
fn glibc(l: &str) -> Option<Sign> {
    let (head, rest) = l.split_once(": Assertion `")?;
    let (expression, _) = rest.rsplit_once("' failed")?;
    let (_, head) = head.split_once(": ").unwrap_or(("", head));
    let (_, source, function) = position(head)?;
    sign(How::Assertion, named(function), expression, source)
}

/// `Assertion failed: a == b (src/x.c: f: 12)`
fn musl(l: &str) -> Option<Sign> {
    let rest = l.strip_prefix("Assertion failed: ")?;
    let (expression, place) = rest.strip_suffix(')')?.rsplit_once(" (")?;
    let mut parts = place.split(": ");
    let (path, function, line) = (parts.next()?, parts.next()?, parts.next()?);
    let source = format!("{}:{line}", file(path));
    sign(How::Assertion, function, expression, source)
}

/// `void Screen::draw(int) const` is `Screen::draw`.
fn named(function: &str) -> &str {
    let head = function.trim().split('(').next().unwrap_or("");
    let name = head.rsplit(' ').next().unwrap_or(head);
    name.trim_start_matches(['*', '&'])
}

/// `thread 'main' panicked at src/main.rs:10:5:` and the message in the next
/// line; until Rust 1.72 `panicked at 'message', src/main.rs:10:5`.
fn rust(l: &str, next: &str) -> Option<Sign> {
    let (head, rest) = l.split_once(" panicked at ")?;
    if !head.contains("thread ") {
        return None;
    }
    let (place, message) = match rest.strip_prefix('\'').and_then(|r| r.rsplit_once("', ")) {
        Some((message, place)) => (place, message),
        None => (rest, next),
    };
    let place = format!("{}:", place.trim_end_matches(':'));
    let (name, source, _) = position(&place)?;
    sign(How::Panic, name, &plain(message), source)
}

fn cpp(l: &str, next: &str) -> Option<Sign> {
    let uncaught = |name: &str, what: &str| {
        let what = what.trim().strip_prefix("what():").map(plain);
        let text = what.map_or(name.to_string(), |w| format!("{name}: {w}"));
        sign(How::Exception, "", &text, String::new())
    };
    if let Some(rest) = l.strip_prefix("terminate called after throwing an instance of '") {
        return uncaught(rest.split('\'').next()?, next);
    }
    if l.starts_with("terminate called") {
        return uncaught("std::terminate", "");
    }
    let (_, rest) = l.split_once("libc++abi: terminating due to uncaught exception of type ")?;
    let (name, what) = rest.split_once(": ").unwrap_or((rest, ""));
    uncaught(name, &format!("what(): {what}"))
}

/// `ASSERT: "a == b" in file x.cpp, line 12`, and with a place named
/// `ASSERT failure in f: "message", file x.cpp, line 12`.
fn qt(l: &str) -> Option<Sign> {
    let (_, rest) = l.split_once("ASSERT")?;
    let (function, rest) = match rest.strip_prefix(" failure in ") {
        Some(r) => r.split_once(": ")?,
        None => ("", rest.strip_prefix(": ")?),
    };
    let (head, line) = rest.rsplit_once(", line ")?;
    let (said, path) = head.rsplit_once("file ")?;
    let said = said.trim_end_matches([',', ' ']).trim_end_matches(" in");
    let source = format!("{}:{line}", file(path));
    let said = said.trim().trim_matches('"');
    sign(How::Assertion, named(function), said, source)
}

/// `[12:34:0101/120000.1:FATAL:x.cc(12)] Check failed: a == b.`
fn chromium(l: &str) -> Option<Sign> {
    let (_, rest) = l.split_once(":FATAL:")?;
    let (place, message) = rest.split_once("] ")?;
    let (name, line) = place.trim_end_matches(')').split_once('(')?;
    let name = file(name);
    let (how, said) = match message.strip_prefix("Check failed: ") {
        Some(m) => (How::Assertion, m.trim_end_matches([' ', '.']).to_string()),
        None => (How::Fatal, plain(message)),
    };
    sign(how, name, &said, format!("{name}:{line}"))
}

/// `(demo:41001): Gtk-ERROR **: 12:00:00.000: message`
fn glib_error(l: &str) -> Option<Sign> {
    let (head, rest) = l.split_once("ERROR **: ")?;
    let domain = head.rsplit(' ').next().unwrap_or("").trim_end_matches('-');
    let clock = |w: &str| w.starts_with(|c: char| c.is_ascii_digit()) && w.contains(':');
    let message = match rest.split_once(": ") {
        Some((first, m)) if clock(first) => m,
        _ => rest,
    };
    sign(How::Fatal, domain, &plain(message), String::new())
}

/// The last words of a program that wrote them as fatal without a known form.
pub(super) fn fatal(message: &str) -> Option<Sign> {
    let text = plain(message.lines().next().unwrap_or(""));
    (!text.is_empty()).then(|| sign(How::Fatal, "", &text, String::new()))?
}

/// A sentence without its values: what stands in quotes, numbers and folders
/// differ from one time to the next and can be private.
fn plain(message: &str) -> String {
    let mut out = String::new();
    let mut quoted: Option<char> = None;
    let mut before = ' ';
    for c in message.trim().chars() {
        match quoted {
            Some(q) if c == q => {
                out.push('…');
                out.push(c);
                quoted = None;
            }
            Some(_) => {}
            // An apostrophe inside a word opens nothing.
            None if c == '"' || (c == '\'' && !before.is_alphanumeric()) => {
                out.push(c);
                quoted = Some(c);
            }
            None => out.push(c),
        }
        before = c;
    }
    if quoted.is_some() {
        out.push('…');
    }
    let words = out.split_whitespace().map(|w| {
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '/' && c != '~');
        let path = (bare.starts_with(['/', '~']) && bare.len() > 1) || bare.contains("://");
        if path {
            return w.replace(bare, "…");
        }
        if bare.contains('@') {
            return "…".into();
        }
        let hex = bare.strip_prefix("0x").unwrap_or(bare);
        let long = hex.len() >= 8 && hex.contains(|c: char| c.is_ascii_digit());
        if long && hex.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return w.replace(bare, "#");
        }
        numbers(w)
    });
    words.collect::<Vec<String>>().join(" ")
}

fn numbers(w: &str) -> String {
    let mut out = String::new();
    for c in w.chars() {
        match c {
            '0'..='9' if out.ends_with('#') => {}
            '0'..='9' => out.push('#'),
            c => out.push(c),
        }
    }
    out
}

/// Every program that ends itself passes through these.
const WAY_OUT: [&str; 24] = [
    "raise",
    "abort",
    "gsignal",
    "kill",
    "__pthread_kill_implementation",
    "__pthread_kill_internal",
    "pthread_kill",
    "__pthread_kill",
    "__assert_fail_base",
    "__assert_fail",
    "__libc_message",
    "__libc_message_impl",
    "__fortify_fail",
    "g_assertion_message",
    "g_assertion_message_expr",
    "g_assertion_message_cmpnum",
    "g_logv",
    "g_log",
    "g_log_structured",
    "g_log_structured_array",
    "g_log_writer_default",
    "_ZSt9terminatev",
    "__cxa_throw",
    "__gnu_cxx::__verbose_terminate_handler",
];
/// So many functions tell one place from another.
const CALLS: usize = 3;

/// The function of one line of a stack, `#1  0x00007f… f (libx.so + 0x12)`, or
/// of a debugger, `f (a=1) at x.c:12`. Arguments are values and stay out.
fn call(l: &str) -> Option<String> {
    let l = l.trim();
    let l = match l.strip_prefix('#') {
        Some(r) => {
            let r = r.trim_start_matches(|c: char| c.is_ascii_digit()).trim();
            match r.strip_prefix("0x") {
                Some(a) => a.split_once(' ')?.1.trim_start_matches("in ").trim(),
                None => r,
            }
        }
        None => l,
    };
    let (name, rest) = l.split_once(" (")?;
    if ["n/a", "??", ""].contains(&name) {
        let (module, offset) = rest.trim_end_matches(')').split_once(" + 0x")?;
        return Some(format!("{}+{offset}", file(module)));
    }
    let name = name.trim_start_matches("__GI_");
    (!WAY_OUT.contains(&name)).then(|| short(name))
}

/// The uppermost functions of the thread that fell, which is written first.
pub(super) fn calls<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    lines.filter_map(call).take(CALLS).collect()
}

#[cfg(test)]
#[path = "sign_tests.rs"]
mod tests;
