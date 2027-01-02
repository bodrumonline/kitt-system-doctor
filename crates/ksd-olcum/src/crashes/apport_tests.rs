use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, SystemTime};

use super::*;

/// A folder of its own for each test, deleted at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ksd-apport-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("log")).unwrap();
        fs::create_dir_all(path.join("crash")).unwrap();
        Self(path)
    }

    fn log(&self, name: &str, text: &str) {
        fs::write(self.0.join("log").join(name), text).unwrap();
    }

    fn report(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join("crash").join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn read(&self, since: f64) -> (Vec<Told>, Vec<Gap>) {
        read(&self.0.join("log"), &self.0.join("crash"), since)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SECRET: &str = "GEHEIM";

/// One crash in the words of today's version.
fn run(apport: u32, second: u32, pid: u32, path: &str, end: &str) -> String {
    let at = format!("2026-06-01 12:00:{second:02}");
    format!(
        "INFO: apport (pid {apport}) {at},100: called for global pid {pid}, signal 6, core limit 0, dump mode 1\n\
         ERROR: apport (pid {apport}) {at},110: is_closing_session(): no DBUS_SESSION_BUS_ADDRESS in environment\n\
         INFO: apport (pid {apport}) {at},200: executable: {path} (command line \"{path} --token={SECRET}\")\n\
         {end}"
    )
}

fn wrote(apport: u32, second: u32, file: &str) -> String {
    format!(
        "INFO: apport (pid {apport}) 2026-06-01 12:00:{second:02},900: wrote report /var/crash/{file}\n"
    )
}

/// In the order Apport writes it, with everything that must not be kept.
fn report(date: &str, path: &str, pid: u32) -> String {
    format!(
        "ProblemType: Crash\nArchitecture: amd64\nDate: {date}\nDependencies:\n libc6 2\n\
         ExecutablePath: {path}\nExecutableTimestamp: 1\nProcCmdline: {path} --token={SECRET}\n\
         ProcCwd: /home/me/{SECRET}\nProcEnviron:\n TOKEN={SECRET}\n Pid: 1\nProcMaps:\n {SECRET}\n\
         ProcStatus:\n Name:\t{SECRET}\n Pid:\t{pid}\n PPid:\t1\nSignal: 11\nSignalName: SIGSEGV\n\
         UserGroups: {SECRET}\nCoreDump: base64\n {SECRET}\nTitle: {SECRET}\n"
    )
}

#[test]
fn the_log_tells_process_signal_program_and_what_became_of_the_report() {
    let f = Folder::new("log");
    let seen = "ERROR: apport (pid 12) 2026-06-01 12:00:10,300: report /var/crash/_opt_a.1000.crash already exists and unseen, skipping to avoid disk usage DoS\n";
    let foreign = "ERROR: apport (pid 13) 2026-06-01 12:00:20,300: executable does not belong to a package, ignoring\n";
    f.log(
        "apport.log",
        &[
            run(11, 1, 41001, "/opt/a", &wrote(11, 2, "_opt_a.1000.crash")),
            run(12, 10, 41002, "/opt/a", seen),
            run(13, 20, 41003, "/home/me/GEHEIM/bin/b", foreign),
            run(14, 30, 41004, "/opt/c", &wrote(14, 31, "_opt_c.1000.crash")),
        ]
        .concat(),
    );
    f.report("_opt_a.1000.crash", "x");
    let (all, gaps) = f.read(0.0);
    let short: Vec<_> = (all.iter())
        .map(|t| (t.pid, t.program.as_str(), t.report))
        .collect();
    assert_eq!(
        short,
        [
            (41001, "a", Report::Kept),
            (41002, "a", Report::Skipped),
            (41003, "b", Report::Refused),
            // Written, but no longer there.
            (41004, "c", Report::Gone),
        ]
    );
    assert!(all.iter().all(|t| t.signal == "SIGABRT"));
    assert_eq!((all[1].at - all[0].at).round(), 9.0);
    assert!(matches!(gaps[..], [Gap::LogBegins(_)]), "{gaps:?}");
}

#[test]
fn words_of_older_versions_are_understood() {
    let f = Folder::new("old");
    f.log(
        "apport.log",
        "ERROR: apport (pid 21) Mon Jun  1 12:00:01 2026: called for pid 41005, signal 11, core limit 0, dump mode 1\n\
         ERROR: apport (pid 21) Mon Jun  1 12:00:01 2026: executable: /usr/bin/d (command line \"/usr/bin/d x\")\n\
         ERROR: apport (pid 21) Mon Jun  1 12:00:02 2026: wrote report /var/crash/_usr_bin_d.1000.crash\n",
    );
    let (all, _) = f.read(0.0);
    assert_eq!(all.len(), 1);
    assert_eq!(
        (all[0].pid, all[0].program.as_str(), all[0].signal.as_str()),
        (41005, "d", "SIGSEGV")
    );
    assert_eq!(Some(all[0].at), numbers("2026-06-01 12:00:01,0"));
}

#[test]
fn nothing_private_is_kept() {
    let f = Folder::new("private");
    f.log("apport.log", &run(11, 1, 41001, "/home/me/GEHEIM/a", ""));
    f.report(
        "_opt_b.1000.crash",
        &report("Mon Jun  1 12:05:00 2026", "/home/me/GEHEIM/b", 41006),
    );
    let (all, gaps) = f.read(0.0);
    assert_eq!(all.len(), 2);
    let kept = format!("{all:?}{gaps:?}");
    for part in [SECRET, "home", "token", "/"] {
        assert!(!kept.contains(part), "{part}: {kept}");
    }
}

/// Fails as soon as something behind `allowed` is read.
struct Guarded<'a> {
    text: &'a [u8],
    allowed: usize,
    done: usize,
}

impl Read for Guarded<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        // A byte at a time, so that no buffer reads ahead.
        let Some(b) = self.text.get(self.done) else {
            return Ok(0);
        };
        assert!(self.done < self.allowed, "read past what is needed");
        out[0] = *b;
        self.done += 1;
        Ok(1)
    }
}

#[test]
fn a_report_is_read_only_as_far_as_it_is_needed() {
    let text = report("Mon Jun  1 12:05:00 2026", "/opt/b", 41006);
    let guarded = |mark: &str| {
        let line = text.find(mark).unwrap();
        BufReader::new(Guarded {
            text: text.as_bytes(),
            allowed: line + text[line..].find('\n').unwrap() + 1,
            done: 0,
        })
    };
    // Known from the log: nothing of the process itself is looked at.
    assert_eq!(head(guarded("ExecutablePath:"), |_, p| p == "b"), None);
    // Not known: up to the signal, never the memory.
    let t = head(guarded("Signal:"), |_, _| false).unwrap();
    assert_eq!((t.pid, t.signal.as_str()), (41006, "SIGSEGV"));
}

#[test]
fn a_report_the_log_names_is_not_opened_and_one_crash_stays_one() {
    let f = Folder::new("twice");
    f.log(
        "apport.log",
        &run(11, 1, 41001, "/opt/a", &wrote(11, 2, "_opt_a.1000.crash")),
    );
    let date = "Mon Jun  1 12:00:01 2026";
    f.report("_opt_a.1000.crash", &report(date, "/opt/a", 41001));
    // The same crash under a name the log does not have.
    f.report("_opt_a.0.crash", &report(date, "/opt/a", 41001));
    assert_eq!(f.read(0.0).0.len(), 1);
}

#[test]
fn reading_does_not_mark_a_report_as_seen() {
    let f = Folder::new("seen");
    let path = f.report(
        "_opt_b.1000.crash",
        &report("Mon Jun  1 12:05:00 2026", "/opt/b", 41006),
    );
    // Never looked at: the access lies before the change.
    let now = SystemTime::now();
    let times = fs::FileTimes::new()
        .set_accessed(now - Duration::from_secs(9000))
        .set_modified(now - Duration::from_secs(5000));
    let file = OpenOptions::new().append(true).open(&path).unwrap();
    file.set_times(times).unwrap();
    drop(file);
    let state = || {
        let m = fs::metadata(&path).unwrap();
        (
            m.atime(),
            m.atime_nsec(),
            m.mtime(),
            m.mtime_nsec(),
            m.len(),
        )
    };
    // The rule of Apport's own `seen_report`.
    let seen = || (state().0, state().1) > (state().2, state().3);
    let before = state();
    assert!(!seen());
    assert_eq!(f.read(0.0).0.len(), 1);
    assert_eq!(state(), before);
    assert!(!seen());
}

#[test]
fn what_cannot_be_read_without_a_trace_is_not_read() {
    // Everybody may read it, but only its owner without leaving a trace.
    let foreign = Path::new("/etc/passwd");
    // SAFETY: `geteuid` has no arguments and cannot fail.
    if unsafe { libc::geteuid() } == fs::metadata(foreign).unwrap().uid() {
        return;
    }
    assert!(File::open(foreign).is_ok());
    let refused = open_report(foreign).unwrap_err();
    assert_eq!(refused.raw_os_error(), Some(libc::EPERM));
}

#[test]
fn what_cannot_be_read_is_told() {
    let f = Folder::new("closed");
    // A link stands for whatever may not be opened, even for root.
    let target = f.0.join("elsewhere");
    fs::write(&target, "x").unwrap();
    std::os::unix::fs::symlink(&target, f.0.join("log/apport.log")).unwrap();
    std::os::unix::fs::symlink(&target, f.0.join("crash/_opt_a.0.crash")).unwrap();
    let (all, gaps) = f.read(0.0);
    assert!(all.is_empty());
    assert_eq!(gaps, [Gap::LogClosed, Gap::ReportsClosed(1)]);
}

#[test]
fn a_folder_that_does_not_open_is_told_and_a_missing_one_is_not() {
    let f = Folder::new("shut");
    fs::remove_dir(f.0.join("crash")).unwrap();
    assert_eq!(f.read(0.0), (vec![], vec![]));
    // A file in its place cannot be opened as a folder, even by root.
    fs::write(f.0.join("crash"), "x").unwrap();
    assert_eq!(f.read(0.0), (vec![], vec![Gap::FolderClosed]));
}

#[test]
fn damaged_or_foreign_files_are_no_crash() {
    let f = Folder::new("damaged");
    let good = report("Mon Jun  1 12:05:00 2026", "/opt/b", 41006);
    f.report("a.crash", &good[..good.find("ProcStatus").unwrap()]);
    f.report("b.crash", &good.replace("Mon Jun  1", "Mon Foo 99"));
    f.report("c.crash", &good.replace("Type: Crash", "Type: Package"));
    f.report("d.crash", "");
    f.report("e.upload", &good);
    f.log(
        "apport.log",
        "\0\u{1}\nINFO: apport (pid x) y: called for\n",
    );
    assert_eq!(f.read(0.0), (vec![], vec![]));
}

#[test]
fn a_crash_without_a_program_is_counted_as_missing() {
    let f = Folder::new("unnamed");
    let line = "2026-06-01 12:00:01,100: ";
    f.log(
        "apport.log",
        &format!(
            "ERROR: apport (pid 5) {line}host pid 41007 crashed in a container without apport support\n\
             INFO: apport (pid 6) {line}called for global pid 41008, signal 6, core limit 0, dump mode 1\n"
        ),
    );
    let (all, gaps) = f.read(0.0);
    assert!(all.is_empty());
    assert!(gaps.contains(&Gap::Unnamed(2)), "{gaps:?}");
}

#[test]
fn packed_logs_count_and_only_the_period_asked_for() {
    let f = Folder::new("packed");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(run(11, 1, 41001, "/opt/a", "").as_bytes())
        .unwrap();
    fs::write(f.0.join("log/apport.log.2.gz"), gz.finish().unwrap()).unwrap();
    f.log("apport.log.1", "");
    f.log("apport.log", &run(12, 40, 41002, "/opt/a", ""));
    let pids = |since: f64| f.read(since).0.iter().map(|t| t.pid).collect::<Vec<_>>();
    assert_eq!(pids(0.0), [41001, 41002]);
    assert_eq!(pids(numbers("2026-06-01 12:00:30,0").unwrap()), [41002]);
}

#[test]
fn the_kind_of_the_process_and_an_assertion_are_kept_without_the_rest() {
    let f = Folder::new("sign");
    let path = "/opt/chrome";
    let log = run(11, 1, 41001, path, "").replace(
        &format!("--token={SECRET}"),
        &format!("--type=gpu-process --token={SECRET}"),
    );
    f.log("apport.log", &log);
    let (all, _) = f.read(0.0);
    assert_eq!(all[0].kind, Some("gpu-process"));
    assert!(!format!("{all:?}").contains(SECRET));

    let text = report("Mon Jun  1 12:00:01 2026", "/opt/demo", 41002).replace(
        "Date:",
        "AssertionMessage: demo: x.c:12: f: Assertion `a == b' failed.\nDate:",
    );
    let t = head(text.as_bytes(), |_, _| false).unwrap();
    assert_eq!(t.sign.unwrap().key(), "assertion|f|a == b");
}
