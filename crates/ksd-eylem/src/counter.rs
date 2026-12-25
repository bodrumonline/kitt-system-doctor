//! The only thing that ever runs with administrator rights: a counter of UDP
//! traffic per process, started on request and limited in time. The desktop
//! asks for the password; this program never sees it.

use std::collections::HashMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ksd_olcum::udp;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The user closed the password question or is not allowed to.
    Declined,
    Cancelled,
    /// `pkexec` or `bpftrace` is not installed.
    Missing,
    Other(String),
}

/// The command as it will be run, for the user to read first.
pub fn command_line(seconds: u32) -> String {
    let (program, args) = udp::counter_command(seconds);
    format!("pkexec {program} {}", args.join(" "))
}

/// Bytes `(received, sent)` per process within `seconds`. Blocks; `cancel`
/// ends the password question. A counter that already runs ends by itself.
pub fn count(seconds: u32, cancel: &AtomicBool) -> Result<HashMap<u32, (u64, u64)>, Failure> {
    let (program, args) = udp::counter_command(seconds);
    let pkexec = std::env::var_os("PATH")
        .is_some_and(|v| std::env::split_paths(&v).any(|d| d.join("pkexec").is_file()));
    if !pkexec || !udp::counter_installed() {
        return Err(Failure::Missing);
    }
    let other = |e: std::io::Error| Failure::Other(e.to_string());
    let mut child = Command::new("pkexec")
        .arg(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(other)?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_string(&mut text);
            }
            text
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            // Refused once it runs as administrator; then its own limit ends it.
            if child.kill().is_ok() {
                let _ = child.wait();
            }
            return Err(Failure::Cancelled);
        }
        match child.try_wait().map_err(other)? {
            Some(s) => break s,
            None => thread::sleep(Duration::from_millis(50)),
        }
    };
    let text = |t: thread::JoinHandle<String>| t.join().unwrap_or_default();
    match status.code() {
        Some(0) => Ok(udp::parse_counter(&text(out))),
        Some(126 | 127) => Err(Failure::Declined),
        _ => Err(Failure::Other(
            text(err).lines().last().unwrap_or_default().to_string(),
        )),
    }
}
