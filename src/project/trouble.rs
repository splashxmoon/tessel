//! What went wrong, written down on this computer only, for a report a person
//! reads first and sends themselves if they want to.
use std::io::Write;
use std::path::{Path, PathBuf};

const FILE: &str = "problems.log";
/// The log starts over at this size, keeping the one before it.
const MOST: u64 = 200_000;

/// One line, with the time in front.
pub fn note(dir: &Path, what: &str) {
    let at = dir.join(FILE);
    if std::fs::metadata(&at).is_ok_and(|m| m.len() > MOST) {
        let _ = std::fs::rename(&at, dir.join("problems-before.log"));
    }
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(at);
    if let Ok(mut f) = f {
        let one: String = what.replace('\n', " | ").chars().take(2000).collect();
        let _ = writeln!(f, "{} {one}", stamp(super::desk::now()));
    }
}

/// Every panic from now on leaves a line, also those that are caught.
pub fn watch(dir: PathBuf) {
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        note(&dir, &format!("Tessel {}: {p}", env!("CARGO_PKG_VERSION")));
        old(p);
    }));
}

/// The last lines written, the newest last.
pub fn last(dir: &Path, lines: usize) -> Vec<String> {
    let b = std::fs::read(dir.join(FILE)).unwrap_or_default();
    let s = String::from_utf8_lossy(&b);
    let l: Vec<&str> = s.lines().collect();
    l[l.len().saturating_sub(lines)..]
        .iter()
        .map(|l| private(l))
        .collect()
}

/// Without the name of the person's own folder.
pub fn private(s: &str) -> String {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
    match home {
        Ok(h) if h.len() > 3 => s.replace(&h, "~"),
        _ => s.into(),
    }
}

/// Milliseconds since 1970 as "2026-12-24 15:04:05 UTC". The days are counted
/// as in Howard Hinnant's "chrono-Compatible Low-Level Date Algorithms".
pub fn stamp(ms: u64) -> String {
    let s = ms / 1000;
    let z = (s / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12 + 1);
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (h, min, sec) = (s / 3600 % 24, s / 60 % 60, s % 60);
    format!("{y}-{m:02}-{d:02} {h:02}:{min:02}:{sec:02} UTC")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_time_reads_as_a_date() {
        assert_eq!(super::stamp(0), "1970-01-01 00:00:00 UTC");
        // date -u -r 1709210096: a leap day.
        assert_eq!(super::stamp(1_709_210_096_000), "2024-02-29 12:34:56 UTC");
    }
}
