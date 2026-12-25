//! Minimal netlink client: request/dump, multicast receive, attribute walk.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

const HDR: usize = 16;
const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
pub const NLM_F_REQUEST: u16 = 1;
pub const NLM_F_DUMP: u16 = 0x300;

pub struct Socket {
    fd: OwnedFd,
    seq: u32,
    buf: Vec<u8>,
}

impl Socket {
    pub fn open(protocol: i32) -> io::Result<Self> {
        // SAFETY: plain syscall without pointers; the result is checked below.
        let fd = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                protocol,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `fd` was just returned by socket() and has no other owner.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let s = Self {
            fd,
            seq: 0,
            buf: vec![0; 64 * 1024],
        };
        // The kernel skips unbound sockets when multicasting.
        // SAFETY: sockaddr_nl is plain data; all-zero means "kernel picks".
        let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        addr.nl_family = libc::AF_NETLINK as u16;
        // SAFETY: `addr` outlives the call and the length matches its type.
        let r = unsafe {
            libc::bind(
                s.fd.as_raw_fd(),
                (&raw const addr).cast(),
                size_of::<libc::sockaddr_nl>() as u32,
            )
        };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        // A lost reply must not hang the sampler thread.
        s.set_opt(
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            &libc::timeval {
                tv_sec: 0,
                tv_usec: 500_000,
            },
        )?;
        Ok(s)
    }

    pub fn join(&self, group: u32) -> io::Result<()> {
        const NETLINK_ADD_MEMBERSHIP: i32 = 1;
        self.set_opt(libc::SOL_NETLINK, NETLINK_ADD_MEMBERSHIP, &group)
    }

    pub fn set_receive_buffer(&self, bytes: i32) -> io::Result<()> {
        self.set_opt(libc::SOL_SOCKET, libc::SO_RCVBUF, &bytes)
    }

    fn set_opt<T>(&self, level: i32, name: i32, value: &T) -> io::Result<()> {
        // SAFETY: `value` outlives the call and the length matches its type.
        let r = unsafe {
            libc::setsockopt(
                self.fd.as_raw_fd(),
                level,
                name,
                (value as *const T).cast(),
                size_of::<T>() as u32,
            )
        };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Send one request and hand every reply payload to `each` until the
    /// kernel signals the end.
    pub fn request(
        &mut self,
        kind: u16,
        flags: u16,
        payload: &[u8],
        mut each: impl FnMut(u16, &[u8]),
    ) -> io::Result<()> {
        self.seq = self.seq.wrapping_add(1);
        let mut msg = Vec::with_capacity(HDR + payload.len());
        msg.extend(((HDR + payload.len()) as u32).to_ne_bytes());
        msg.extend(kind.to_ne_bytes());
        msg.extend((NLM_F_REQUEST | flags).to_ne_bytes());
        msg.extend(self.seq.to_ne_bytes());
        msg.extend(0u32.to_ne_bytes());
        msg.extend(payload);
        // SAFETY: `msg` is valid for `msg.len()` bytes during the call.
        let sent = unsafe { libc::send(self.fd.as_raw_fd(), msg.as_ptr().cast(), msg.len(), 0) };
        if sent < 0 {
            return Err(io::Error::last_os_error());
        }
        let dump = flags & NLM_F_DUMP != 0;
        loop {
            let n = self.receive(0)?;
            let mut done = false;
            let mut result = Ok(());
            for (t, seq, body) in messages(&self.buf[..n]) {
                if seq != self.seq {
                    continue;
                }
                match t {
                    NLMSG_DONE => done = true,
                    NLMSG_ERROR => {
                        done = true;
                        let code = body.get(..4).map_or(0, |b| i32_at(b, 0));
                        if code != 0 {
                            result = Err(io::Error::from_raw_os_error(-code));
                        }
                    }
                    _ => {
                        each(t, body);
                        done |= !dump;
                    }
                }
            }
            if done {
                return result;
            }
        }
    }

    /// Drain queued multicast messages without blocking. `Ok(true)` means the
    /// kernel dropped some because the queue was full.
    pub fn drain(&mut self, mut each: impl FnMut(&[u8])) -> io::Result<bool> {
        let mut lost = false;
        loop {
            match self.receive(libc::MSG_DONTWAIT) {
                Ok(n) => messages(&self.buf[..n]).for_each(|(_, _, body)| each(body)),
                Err(e) if e.raw_os_error() == Some(libc::ENOBUFS) => lost = true,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(lost),
                Err(e) => return Err(e),
            }
        }
    }

    fn receive(&mut self, flags: i32) -> io::Result<usize> {
        // SAFETY: the kernel writes at most `buf.len()` bytes into `buf`.
        let n = unsafe {
            libc::recv(
                self.fd.as_raw_fd(),
                self.buf.as_mut_ptr().cast(),
                self.buf.len(),
                flags,
            )
        };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(n as usize)
    }
}

fn messages(mut data: &[u8]) -> impl Iterator<Item = (u16, u32, &[u8])> {
    std::iter::from_fn(move || {
        let len = data.get(..HDR).map(|h| u32_at(h, 0) as usize)?;
        if len < HDR || len > data.len() {
            return None;
        }
        let item = (u16_at(data, 4), u32_at(data, 8), &data[HDR..len]);
        data = &data[align(len).min(data.len())..];
        Some(item)
    })
}

/// Walk `(type, payload)` attributes; nested/byte-order flag bits are masked.
pub fn attrs(mut data: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    std::iter::from_fn(move || {
        let len = data.get(..4).map(|h| u16_at(h, 0) as usize)?;
        if len < 4 || len > data.len() {
            return None;
        }
        let item = (u16_at(data, 2) & 0x3fff, &data[4..len]);
        data = &data[align(len).min(data.len())..];
        Some(item)
    })
}

pub fn put_attr(out: &mut Vec<u8>, kind: u16, payload: &[u8]) {
    out.extend(((4 + payload.len()) as u16).to_ne_bytes());
    out.extend(kind.to_ne_bytes());
    out.extend(payload);
    out.resize(align(out.len()), 0);
}

fn align(n: usize) -> usize {
    (n + 3) & !3
}

// Out-of-range reads yield 0: callers check lengths where that matters.
fn bytes_at<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
    b.get(at..at + N)
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0; N])
}

pub fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_ne_bytes(bytes_at(b, at))
}

pub fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes(bytes_at(b, at))
}

pub fn i32_at(b: &[u8], at: usize) -> i32 {
    i32::from_ne_bytes(bytes_at(b, at))
}

pub fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_ne_bytes(bytes_at(b, at))
}

#[cfg(test)]
#[path = "netlink_tests.rs"]
mod tests;
