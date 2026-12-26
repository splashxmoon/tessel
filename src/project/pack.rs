//! A project as one file: a zip archive, so that it can be looked into without
//! Tessel. Every entry carries its own checksum. The model comes first, so a
//! file that was cut short in a download still gives back the most important
//! things.
use super::disk;
use crate::import::Zip;
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

/// The newest this version reads. A larger number is from a newer Tessel.
pub const FORMAT: u64 = 2;
/// What a file is marked with. A Tessel that knows no circuits would drop one
/// as it saves, so only a file that holds one asks for a newer Tessel.
pub fn format(board: bool) -> u64 {
    if board { FORMAT } else { 1 }
}
/// Entries by name, as "chats/18f0.json".
pub type Entries = BTreeMap<String, Vec<u8>>;

/// The most a project may unpack to, so that a small file can't fill memory.
const MOST: usize = 2 << 30;
const FIRST: [&str; 2] = ["tessel.json", "model.rhai"];

/// Data that is packed already gains nothing from being packed again.
fn dense(name: &str) -> bool {
    let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
    matches!(
        end.as_str(),
        "png" | "jpg" | "jpeg" | "3mf" | "pdf" | "glb" | "zip"
    )
}

/// Puts entries in one archive. "tessel.json" says what it is.
pub fn pack(all: &Entries, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    let (mut out, mut list, mut count) = (Vec::new(), Vec::new(), 0u16);
    let first = FIRST.iter().filter_map(|n| all.get_key_value(*n));
    let rest = all.iter().filter(|e| !FIRST.contains(&e.0.as_str()));
    for (name, data) in first.chain(rest) {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let mut c = flate2::Crc::new();
        c.update(data);
        let packed = (!dense(name)).then(|| {
            let level = flate2::Compression::fast();
            let mut z = flate2::write::DeflateEncoder::new(Vec::new(), level);
            z.write_all(data).and_then(|_| z.finish())
        });
        let packed = packed.transpose().map_err(|e| e.to_string())?;
        let packed = packed.filter(|p| p.len() < data.len());
        let (how, body) = match &packed {
            Some(p) => (8u16, p.as_slice()),
            None => (0, data.as_slice()),
        };
        let too = |_| "This project is larger than 4 GB, too large for one file.".to_string();
        let at = u32::try_from(out.len()).map_err(too)?;
        let mut h = vec![20, 0, 0, 8]; // version, and names in UTF-8
        h.extend(how.to_le_bytes());
        h.extend([0, 0, 0x21, 0x5A]); // one fixed day: the real time is inside
        h.extend(c.sum().to_le_bytes());
        h.extend(u32::try_from(body.len()).map_err(too)?.to_le_bytes());
        h.extend(u32::try_from(data.len()).map_err(too)?.to_le_bytes());
        h.extend((name.len() as u16).to_le_bytes());
        h.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&h);
        out.extend(name.as_bytes());
        out.extend(body);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&h);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
        count = count
            .checked_add(1)
            .filter(|n| *n < u16::MAX)
            .ok_or("This project holds too many files.")?;
    }
    let start = u32::try_from(out.len()).map_err(|_| "This project is larger than 4 GB.")?;
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    Ok(out)
}

/// A name that stays inside the project: no way up, no other disk.
fn tame(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 400
        && !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .all(|p| !matches!(p, "" | "." | "..") && !p.starts_with('.'))
}

/// What a project file holds, and the entries that could not be read.
pub fn unpack(data: &[u8]) -> Result<(Entries, Vec<String>), String> {
    if data.is_empty() {
        return Err("the file is empty".into());
    }
    if !data.starts_with(b"PK") {
        return Err("it is not a Tessel project".into());
    }
    let (mut out, mut lost) = (Entries::new(), Vec::new());
    match Zip::open(data, MOST) {
        Ok(mut z) => {
            for name in z.names() {
                match z.get(&name) {
                    _ if name.ends_with('/') => {}
                    Ok(d) if tame(&name) => {
                        out.insert(name, d);
                    }
                    _ => lost.push(name),
                }
            }
        }
        // Cut short: the list at the end is gone, but what came before it
        // stands one after another.
        Err(_) => {
            out = whole(data);
            lost.push("the end of the file".into());
        }
    }
    if !out.contains_key("model.rhai") && !out.contains_key("tessel.json") {
        return Err(if lost.is_empty() {
            "it is a zip archive, but not a Tessel project".into()
        } else {
            "it is damaged, and the model in it could not be read".into()
        });
    }
    let about: serde_json::Value = out
        .get("tessel.json")
        .and_then(|b| serde_json::from_slice(b).ok())
        .unwrap_or_default();
    if about["format"].as_u64().unwrap_or(FORMAT) > FORMAT {
        return Err(format!(
            "it was saved by a newer Tessel ({}). Update Tessel to open it",
            about["version"].as_str().unwrap_or("unknown")
        ));
    }
    Ok((out, lost))
}

/// The entries of an archive without its list, up to where it breaks off.
fn whole(data: &[u8]) -> Entries {
    let (mut out, mut at, mut left) = (Entries::new(), 0usize, MOST);
    let two = |i: usize| Some(u16::from_le_bytes(data.get(i..i + 2)?.try_into().ok()?) as usize);
    let four = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
    while data.get(at..).is_some_and(|d| d.starts_with(b"PK\x03\x04")) {
        let one = || {
            let (how, sum) = (two(at + 8)?, four(at + 14)?);
            let (packed, full) = (four(at + 18)? as usize, four(at + 22)? as usize);
            let from = at + 30;
            let name = data.get(from..from + two(at + 26)?)?;
            let body = from + name.len() + two(at + 28)?;
            let end = body.checked_add(packed)?;
            let name = String::from_utf8(name.to_vec()).ok()?;
            Some((name, how, sum, full, data.get(body..end)?, end))
        };
        let Some((name, how, sum, full, body, end)) = one() else {
            break;
        };
        at = end;
        if full > left || !tame(&name) {
            continue;
        }
        if let Some(d) = crate::import::inflate(how as u16, body, full, sum) {
            left -= full;
            out.insert(name, d);
        }
    }
    out
}

/// A mark for a whole set of entries, whatever order they were made in.
pub fn sum(all: &Entries) -> String {
    let each: Vec<String> = all
        .iter()
        .map(|(n, d)| format!("{n} {}", disk::sum(d)))
        .collect();
    disk::sum(each.join("\n").as_bytes())
}
