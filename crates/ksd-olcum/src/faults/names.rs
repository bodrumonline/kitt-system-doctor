//! Names of makers and models from the lists every distribution ships. The
//! program brings no list of its own; what none of them knows stays a number.

use std::collections::HashMap;
use std::fs;

/// Maker and model as the lists write them.
pub type Key = (u16, u16);

/// A list as `pci.ids` and `usb.ids` are laid out, and the hardware database
/// of systemd with the same content for systems without them.
pub struct Lists {
    pub ids: &'static [&'static str],
    pub hwdb: &'static [&'static str],
}

/// Maker and model; the model is empty where only the maker is known.
pub type Name = (String, String);

/// One pass over one file for all.
pub fn find(lists: &Lists, keys: &[Key]) -> HashMap<Key, Name> {
    if keys.is_empty() {
        return HashMap::new();
    }
    let read = |p: &&str| fs::read(p).ok();
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    if let Some(db) = lists.ids.iter().find_map(read) {
        return in_ids(&text(db), keys);
    }
    let db = lists.hwdb.iter().find_map(read);
    db.map(|db| in_hwdb(&text(db), keys)).unwrap_or_default()
}

fn hex(s: &str) -> Option<u16> {
    u16::from_str_radix(s, 16).ok()
}

/// Vendors start at column 0, their devices are indented by one tab.
pub fn in_ids(db: &str, keys: &[Key]) -> HashMap<Key, Name> {
    let mut out = HashMap::new();
    let mut maker: Option<u16> = None;
    let entry = |l: &str| Some((hex(l.get(..4)?)?, l.get(4..)?.trim().to_string()));
    for l in db.lines() {
        // Classes and, for USB, terms of other lists follow behind the devices.
        if l.len() > 1 && l.as_bytes()[1] == b' ' && l.starts_with(|c: char| c.is_ascii_uppercase())
        {
            break;
        }
        if let Some(l) = l.strip_prefix('\t') {
            let Some(v) = maker.filter(|_| !l.starts_with('\t')) else {
                continue;
            };
            let Some((d, name)) = entry(l) else { continue };
            if let Some((_, model)) = out.get_mut(&(v, d)) {
                let model: &mut String = model;
                *model = name;
            }
        } else if let Some((v, name)) = entry(l) {
            let own = keys.iter().filter(|k| k.0 == v);
            let before = out.len();
            out.extend(own.map(|k| (*k, (name.clone(), String::new()))));
            maker = (out.len() > before).then_some(v);
        }
    }
    out
}

/// `usb:v1234pABCD*` or `pci:v00001234d0000ABCD*`, then ` ID_…=NAME`.
pub fn in_hwdb(db: &str, keys: &[Key]) -> HashMap<Key, Name> {
    let mut out: HashMap<Key, Name> = HashMap::new();
    let mut about: Option<(u16, Option<u16>)> = None;
    let number = |s: &str| u32::from_str_radix(s, 16).ok()?.try_into().ok();
    for l in db.lines() {
        if let Some(value) = l.strip_prefix(' ') {
            let (Some((v, d)), Some((key, name))) = (about, value.split_once('=')) else {
                continue;
            };
            for k in keys.iter().filter(|k| k.0 == v) {
                match (key, d) {
                    ("ID_VENDOR_FROM_DATABASE", None) => {
                        out.entry(*k).or_default().0 = name.trim().to_string();
                    }
                    ("ID_MODEL_FROM_DATABASE", Some(d)) if d == k.1 => {
                        out.entry(*k).or_default().1 = name.trim().to_string();
                    }
                    _ => {}
                }
            }
            continue;
        }
        about = l.split_once(":v").and_then(|(_, rest)| {
            let rest = rest.strip_suffix('*')?;
            match rest.split_once(['p', 'd']) {
                Some((v, d)) => Some((number(v)?, Some(number(d)?))),
                None => Some((number(rest)?, None)),
            }
        });
    }
    out
}

/// `Advanced Micro Devices, Inc. [AMD/ATI]` is `AMD/ATI`, `Red Hat, Inc.` is
/// not `Red`.
pub fn short(maker: &str) -> &str {
    match maker.rsplit_once('[').and_then(|(_, r)| r.split_once(']')) {
        Some((name, _)) => name,
        None => match maker.split([' ', ',']).next() {
            Some(first) if first.len() > 3 => first,
            _ => maker.split(',').next().unwrap_or(maker),
        },
    }
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
