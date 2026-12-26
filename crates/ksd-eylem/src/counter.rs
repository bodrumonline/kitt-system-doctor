//! The only thing that ever runs with administrator rights: a counter of UDP
//! traffic per process, started on request and limited in time. The desktop
//! asks for the password; this program never sees it.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

use ksd_olcum::udp;

use crate::admin;
pub use crate::admin::Failure;

/// The command as it will be run, for the user to read first.
pub fn command_line(seconds: u32) -> String {
    let (program, args) = udp::counter_command(seconds);
    format!("pkexec {program} {}", args.join(" "))
}

/// Bytes `(received, sent)` per process within `seconds`. Blocks; `cancel`
/// ends the password question. A counter that already runs ends by itself.
pub fn count(seconds: u32, cancel: &AtomicBool) -> Result<HashMap<u32, (u64, u64)>, Failure> {
    let (program, args) = udp::counter_command(seconds);
    if !udp::counter_installed() {
        return Err(Failure::Missing);
    }

    admin::run(program, &args, cancel).map(|out| udp::parse_counter(&out))
}
