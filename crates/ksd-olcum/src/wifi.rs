//! Wireless link state over nl80211: signal, channel, link rates, power save.
//!
//! `/proc/net/wireless` is not used: current drivers (e.g. ath12k) leave it
//! empty while nl80211 has the data.

use std::collections::HashMap;
use std::io;

use crate::netlink::{NLM_F_DUMP, Socket, attrs, put_attr, u16_at, u32_at, u64_at};
use crate::reading::{Reading, Why};

const SOURCE: &str = "nl80211";

const GENL_ID_CTRL: u16 = 16;
const CTRL_CMD_GETFAMILY: u8 = 3;
const CTRL_ATTR_FAMILY_ID: u16 = 1;
const CTRL_ATTR_FAMILY_NAME: u16 = 2;

const CMD_GET_INTERFACE: u8 = 5;
const CMD_GET_STATION: u8 = 17;
const CMD_GET_SURVEY: u8 = 50;
const CMD_GET_POWER_SAVE: u8 = 62;

const ATTR_IFINDEX: u16 = 3;
const ATTR_IFNAME: u16 = 4;
const ATTR_STA_INFO: u16 = 21;
const ATTR_WIPHY_FREQ: u16 = 38;
const ATTR_SSID: u16 = 52;
const ATTR_SURVEY_INFO: u16 = 84;
const ATTR_PS_STATE: u16 = 93;
const ATTR_CHANNEL_WIDTH: u16 = 159;
const ATTR_MLO_LINKS: u16 = 312;

const STA_SIGNAL: u16 = 7;
const STA_TX_BITRATE: u16 = 8;
const STA_TX_PACKETS: u16 = 10;
const STA_TX_RETRIES: u16 = 11;
const STA_TX_FAILED: u16 = 12;
const STA_RX_BITRATE: u16 = 14;
const STA_CONNECTED_SECS: u16 = 16;
const STA_BEACON_LOSS: u16 = 18;
const SURVEY_IN_USE: u16 = 3;
const SURVEY_ACTIVE_MS: u16 = 4;
const SURVEY_BUSY_MS: u16 = 5;
const RATE_BITRATE: u16 = 1;
const RATE_BITRATE32: u16 = 5;

#[derive(Clone, Copy, Debug, Default)]
pub struct WifiInfo {
    pub signal_dbm: Reading<f32>,
    /// 0..100 derived from dBm: -50 and above is full, -100 and below none.
    pub quality_pct: Reading<f32>,
    pub frequency_mhz: Reading<u32>,
    pub width_mhz: Reading<u32>,
    /// Negotiated link rates; the ceiling, not the throughput.
    pub rx_link_mbps: Reading<f32>,
    pub tx_link_mbps: Reading<f32>,
    pub power_save: Reading<bool>,
    pub connected_secs: Reading<u32>,
    pub counters: WifiCounters,
}

/// Totals since the connection was made; `None` when the driver has none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WifiCounters {
    pub sent: Option<u32>,
    pub retries: Option<u32>,
    pub failed: Option<u32>,
    pub beacon_loss: Option<u32>,
    /// Time the radio listened to the current channel, and how much of it the
    /// channel was in use. Many drivers only update this while scanning.
    pub channel_active_ms: Option<u64>,
    pub channel_busy_ms: Option<u64>,
}

pub struct WifiCollector {
    link: Option<(Socket, u16)>,
}

impl WifiCollector {
    pub fn new() -> Self {
        Self { link: open().ok() }
    }

    /// Wireless interfaces by name. Wired-only machines yield an empty map.
    pub fn collect(&mut self) -> HashMap<String, WifiInfo> {
        let Some((sock, family)) = &mut self.link else {
            return HashMap::new();
        };
        let mut found = Vec::new();
        let request = genl(CMD_GET_INTERFACE, None);
        if sock
            .request(*family, NLM_F_DUMP, &request, |_, body| {
                found.extend(parse_interface(body.get(4..).unwrap_or_default()));
            })
            .is_err()
        {
            return HashMap::new();
        }
        found
            .into_iter()
            .map(|(index, name, mut info)| {
                fill_station(sock, *family, index, &mut info);
                let mut ps = Reading::Unmeasured(Why::NotReported);
                let r = sock.request(
                    *family,
                    0,
                    &genl(CMD_GET_POWER_SAVE, Some(index)),
                    |_, body| {
                        for (t, v) in attrs(body.get(4..).unwrap_or_default()) {
                            if t == ATTR_PS_STATE {
                                ps = Reading::new(u32_at(v, 0) == 1, SOURCE);
                            }
                        }
                    },
                );
                info.power_save = match r {
                    Ok(()) => ps,
                    Err(e) => Reading::Unmeasured(Why::from(&e)),
                };
                let survey = genl(CMD_GET_SURVEY, Some(index));
                // Optional: a driver without a survey answers with an error.
                let _ = sock.request(*family, NLM_F_DUMP, &survey, |_, body| {
                    for (t, v) in attrs(body.get(4..).unwrap_or_default()) {
                        if t == ATTR_SURVEY_INFO
                            && let Some((active, busy)) = parse_survey(v)
                        {
                            info.counters.channel_active_ms = active;
                            info.counters.channel_busy_ms = busy;
                        }
                    }
                });
                (name, info)
            })
            .collect()
    }
}

/// Names of the networks this computer is connected to. Only read so that they
/// can be kept out of a report.
pub fn network_names() -> Vec<String> {
    let Ok((mut sock, family)) = open() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    // Without an answer the names in the log are still recognised as such.
    let _ = sock.request(
        family,
        NLM_F_DUMP,
        &genl(CMD_GET_INTERFACE, None),
        |_, body| {
            for (t, v) in attrs(body.get(4..).unwrap_or_default()) {
                if t == ATTR_SSID && !v.is_empty() {
                    names.push(String::from_utf8_lossy(v).into_owned());
                }
            }
        },
    );
    names
}

impl Default for WifiCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn open() -> io::Result<(Socket, u16)> {
    let mut sock = Socket::open(libc::NETLINK_GENERIC)?;
    let mut req = vec![CTRL_CMD_GETFAMILY, 1, 0, 0];
    put_attr(&mut req, CTRL_ATTR_FAMILY_NAME, b"nl80211\0");
    let mut id = 0;
    sock.request(GENL_ID_CTRL, 0, &req, |_, body| {
        for (t, v) in attrs(body.get(4..).unwrap_or_default()) {
            if t == CTRL_ATTR_FAMILY_ID {
                id = u16_at(v, 0);
            }
        }
    })?;
    if id == 0 {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    Ok((sock, id))
}

fn genl(cmd: u8, ifindex: Option<u32>) -> Vec<u8> {
    let mut b = vec![cmd, 0, 0, 0];
    if let Some(i) = ifindex {
        put_attr(&mut b, ATTR_IFINDEX, &i.to_ne_bytes());
    }
    b
}

fn parse_interface(body: &[u8]) -> Option<(u32, String, WifiInfo)> {
    let mut index = None;
    let mut name = None;
    let mut freq = None;
    let mut width = None;
    for (t, v) in attrs(body) {
        match t {
            ATTR_IFINDEX => index = Some(u32_at(v, 0)),
            ATTR_IFNAME => {
                name = Some(
                    String::from_utf8_lossy(v)
                        .trim_end_matches('\0')
                        .to_string(),
                );
            }
            ATTR_WIPHY_FREQ => freq = Some(u32_at(v, 0)),
            ATTR_CHANNEL_WIDTH => width = channel_width_mhz(u32_at(v, 0)),
            // Multi-link (Wi-Fi 7) associations carry the channel per link.
            ATTR_MLO_LINKS => {
                for (_, link) in attrs(v) {
                    for (t, v) in attrs(link) {
                        match t {
                            ATTR_WIPHY_FREQ if freq.is_none() => freq = Some(u32_at(v, 0)),
                            ATTR_CHANNEL_WIDTH if width.is_none() => {
                                width = channel_width_mhz(u32_at(v, 0));
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // Entries without a name (P2P devices) have no network interface.
    Some((
        index?,
        name?,
        WifiInfo {
            frequency_mhz: Reading::from_option(freq, SOURCE),
            width_mhz: Reading::from_option(width, SOURCE),
            ..Default::default()
        },
    ))
}

fn channel_width_mhz(code: u32) -> Option<u32> {
    Some(match code {
        0 | 1 => 20,
        2 => 40,
        3 => 80,
        4 | 5 => 160,
        6 => 5,
        7 => 10,
        13 => 320,
        _ => return None,
    })
}

fn fill_station(sock: &mut Socket, family: u16, index: u32, info: &mut WifiInfo) {
    let mut sta = None;
    let request = genl(CMD_GET_STATION, Some(index));
    let r = sock.request(family, NLM_F_DUMP, &request, |_, body| {
        for (t, v) in attrs(body.get(4..).unwrap_or_default()) {
            if t == ATTR_STA_INFO && sta.is_none() {
                sta = Some(parse_station(v));
            }
        }
    });
    let missing = r.as_ref().err().map_or(Why::NotReported, Why::from);
    let s = sta.unwrap_or_default();
    let reading = |v: Option<f32>| match v {
        Some(v) => Reading::new(v, SOURCE),
        None => Reading::Unmeasured(missing),
    };
    info.signal_dbm = reading(s.signal_dbm);
    info.quality_pct = info.signal_dbm.map(dbm_to_pct);
    info.rx_link_mbps = reading(s.rx_mbps);
    info.tx_link_mbps = reading(s.tx_mbps);
    info.connected_secs = match s.connected_secs {
        Some(v) => Reading::new(v, SOURCE),
        None => Reading::Unmeasured(missing),
    };
    info.counters = s.counters;
}

fn parse_survey(data: &[u8]) -> Option<(Option<u64>, Option<u64>)> {
    let find = |kind| attrs(data).find(|(t, _)| *t == kind).map(|(_, v)| v);
    find(SURVEY_IN_USE)?;
    let ms = |kind| find(kind).map(|v| u64_at(v, 0));
    Some((ms(SURVEY_ACTIVE_MS), ms(SURVEY_BUSY_MS)))
}

#[derive(Default, Debug, PartialEq)]
struct Station {
    signal_dbm: Option<f32>,
    rx_mbps: Option<f32>,
    tx_mbps: Option<f32>,
    connected_secs: Option<u32>,
    counters: WifiCounters,
}

fn parse_station(data: &[u8]) -> Station {
    let mut s = Station::default();
    for (t, v) in attrs(data) {
        match t {
            // Drivers without a reading leave 0 dBm, which no receiver sees.
            STA_SIGNAL => {
                s.signal_dbm = v.first().map(|b| *b as i8 as f32).filter(|dbm| *dbm != 0.0);
            }
            STA_TX_BITRATE => s.tx_mbps = parse_rate(v),
            STA_RX_BITRATE => s.rx_mbps = parse_rate(v),
            STA_CONNECTED_SECS => s.connected_secs = Some(u32_at(v, 0)),
            STA_TX_PACKETS => s.counters.sent = Some(u32_at(v, 0)),
            STA_TX_RETRIES => s.counters.retries = Some(u32_at(v, 0)),
            STA_TX_FAILED => s.counters.failed = Some(u32_at(v, 0)),
            STA_BEACON_LOSS => s.counters.beacon_loss = Some(u32_at(v, 0)),
            _ => {}
        }
    }
    s
}

fn parse_rate(data: &[u8]) -> Option<f32> {
    let mut rate = None;
    for (t, v) in attrs(data) {
        match t {
            RATE_BITRATE32 => rate = Some(u32_at(v, 0)),
            RATE_BITRATE if rate.is_none() => rate = Some(u16_at(v, 0) as u32),
            _ => {}
        }
    }
    rate.filter(|r| *r > 0).map(|r| r as f32 / 10.0)
}

fn dbm_to_pct(dbm: f32) -> f32 {
    ((dbm + 100.0) * 2.0).clamp(0.0, 100.0)
}

#[cfg(test)]
#[path = "wifi_tests.rs"]
mod tests;
