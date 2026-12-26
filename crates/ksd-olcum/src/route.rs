//! Which way traffic leaves this machine, and whether through a tunnel.

use std::collections::HashMap;
use std::ffi::CStr;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::time::Duration;

use crate::netlink::{Socket, attrs, put_attr, u32_at};
use crate::reading::Why;
use crate::run;

const RTM_GETROUTE: u16 = 26;
const RTA_DST: u16 = 1;
const RTA_OIF: u16 = 4;
const RTA_GATEWAY: u16 = 5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    pub interface: String,
    /// `None` when the target is on the same network, behind a tunnel, or only
    /// reached over IPv6.
    pub gateway: Option<Ipv4Addr>,
    pub tunnel: bool,
}

/// The route the kernel would use for `target`, policy rules included.
pub fn to(target: Ipv4Addr) -> Result<Route, Why> {
    lookup(IpAddr::V4(target))
}

/// The way to the internet: `Err(Why::NoTarget)` when there is none. The
/// addresses are reserved ones that no computer has; the kernel is only asked,
/// nothing is sent.
pub fn out() -> Result<Route, Why> {
    to(Ipv4Addr::new(192, 0, 0, 8)).or_else(|why| {
        lookup(IpAddr::V6(Ipv6Addr::new(0x2001, 1, 0, 0, 0, 0, 0, 1)))
            .map_err(|other| if other == Why::NoTarget { why } else { other })
    })
}

fn lookup(target: IpAddr) -> Result<Route, Why> {
    let mut sock = Socket::open(libc::NETLINK_ROUTE).map_err(|e| Why::from(&e))?;
    let (family, address) = match target {
        IpAddr::V4(a) => (libc::AF_INET, a.octets().to_vec()),
        IpAddr::V6(a) => (libc::AF_INET6, a.octets().to_vec()),
    };
    let bits = address.len() as u8 * 8;
    let mut req = vec![family as u8, bits, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    put_attr(&mut req, RTA_DST, &address);
    let mut found = None;
    sock.request(RTM_GETROUTE, 0, &req, |_, b| found = parse(b))
        .map_err(|e| match e.raw_os_error() {
            Some(libc::ENETUNREACH | libc::EHOSTUNREACH) => Why::NoTarget,
            _ => Why::from(&e),
        })?;
    let (index, gateway) = found.ok_or(Why::NoTarget)?;
    let interface = interface_name(index).ok_or(Why::ReadFailed)?;
    Ok(Route {
        tunnel: is_tunnel(&interface),
        interface,
        gateway,
    })
}

fn parse(body: &[u8]) -> Option<(u32, Option<Ipv4Addr>)> {
    let mut out = None;
    let mut gateway = None;
    for (t, v) in attrs(body.get(12..)?) {
        match t {
            RTA_OIF => out = Some(u32_at(v, 0)),
            RTA_GATEWAY => gateway = <[u8; 4]>::try_from(v).ok().map(Ipv4Addr::from),
            _ => {}
        }
    }
    Some((out?, gateway))
}

fn interface_name(index: u32) -> Option<String> {
    let mut buf = [0u8; libc::IF_NAMESIZE];
    // SAFETY: the buffer has the size if_indextoname requires.
    let name = unsafe { libc::if_indextoname(index, buf.as_mut_ptr().cast()) };
    if name.is_null() {
        return None;
    }
    Some(
        CStr::from_bytes_until_nul(&buf)
            .ok()?
            .to_str()
            .ok()?
            .to_string(),
    )
}

/// TUN/TAP (Tailscale, OpenVPN) and kernel WireGuard interfaces.
pub fn is_tunnel(interface: &str) -> bool {
    let dir = Path::new("/sys/class/net").join(interface);
    dir.join("tun_flags").exists()
        || fs::read_to_string(dir.join("uevent")).is_ok_and(|s| s.contains("DEVTYPE=wireguard"))
}

/// Interface of every local address.
pub fn addresses() -> HashMap<IpAddr, String> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    let mut out = HashMap::new();
    // SAFETY: getifaddrs fills `list` on success; it is walked only while the
    // pointers are valid and freed exactly once afterwards.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return out;
        }
        let mut at = list;
        while let Some(a) = at.as_ref() {
            at = a.ifa_next;
            let Some(addr) = a.ifa_addr.as_ref() else {
                continue;
            };
            let ip = match i32::from(addr.sa_family) {
                libc::AF_INET => {
                    let v4 = &*a.ifa_addr.cast::<libc::sockaddr_in>();
                    IpAddr::from(v4.sin_addr.s_addr.to_ne_bytes())
                }
                libc::AF_INET6 => {
                    let v6 = &*a.ifa_addr.cast::<libc::sockaddr_in6>();
                    IpAddr::from(Ipv6Addr::from(v6.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            out.insert(
                ip,
                CStr::from_ptr(a.ifa_name).to_string_lossy().into_owned(),
            );
        }
        libc::freeifaddrs(list);
    }
    out
}

/// Addresses that belong to the internet rather than a home, office, carrier
/// or tunnel network.
pub fn is_public(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let carrier_nat = o[0] == 100 && (64..128).contains(&o[1]);
    let benchmark = o[0] == 198 && (o[1] == 18 || o[1] == 19);
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_documentation()
        || carrier_nat
        || benchmark
        || o[0] >= 240)
}

/// One device of the user's Tailscale network with traffic right now.
#[derive(Clone, Debug, PartialEq)]
pub struct TailscalePeer {
    pub name: String,
    /// Relay region when the traffic takes a detour over a relay server.
    pub relay: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tailscale {
    pub active: Vec<TailscalePeer>,
    /// Of every device, also of those that are switched off.
    pub names: Vec<String>,
    /// All internet traffic leaves through this device.
    pub exit_node: Option<String>,
}

/// Asks the local Tailscale program, when it is installed.
pub fn tailscale() -> Result<Tailscale, Why> {
    run::output("tailscale", &["status"], Duration::from_secs(3)).map(|s| parse_tailscale(&s))
}

fn parse_tailscale(text: &str) -> Tailscale {
    let mut out = Tailscale::default();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let mut words = line.split_whitespace();
        let (Some(_ip), Some(name)) = (words.next(), words.next()) else {
            continue;
        };
        out.names.push(name.to_string());
        let state = words.skip(2).collect::<Vec<_>>().join(" ");
        let mut parts = state.split(';').map(str::trim);
        if parts.clone().any(|p| p == "exit node") {
            out.exit_node = Some(name.to_string());
        }
        if parts.next() != Some("active") {
            continue;
        }
        let relay = parts.find_map(|p| p.strip_prefix("relay ")).map(|r| {
            r.split(',')
                .next()
                .unwrap_or(r)
                .trim_matches('"')
                .to_string()
        });
        out.active.push(TailscalePeer {
            name: name.to_string(),
            relay,
        });
    }
    out
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
