//! A sketch as it is written in a script, taken apart and put back. What did
//! not change keeps its own words, comments and all.
use super::{Geo, Kind, P, Rule};
use serde::{Deserialize, Serialize};

/// A number as a person would write it: 12, 12.5, -0.375.
pub fn number(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
fn point(p: P) -> String {
    format!("[{}, {}]", number(p[0]), number(p[1]))
}

/// A piece of geometry as the script writes it.
pub fn geo(g: &Geo) -> String {
    let p: Vec<String> = g.pts.iter().map(|p| point(*p)).collect();
    let id = &g.id;
    let s = match g.kind {
        Kind::Point => format!("point(\"{id}\", {})", p[0]),
        Kind::Line => format!("line(\"{id}\", {}, {})", p[0], p[1]),
        Kind::Circle => format!("circle(\"{id}\", {}, {})", p[0], number(g.r)),
        Kind::Arc => format!("arc(\"{id}\", {}, {}, {})", p[0], p[1], p[2]),
        Kind::Ellipse => format!("ellipse(\"{id}\", {}, {}, {})", p[0], p[1], number(g.r)),
        Kind::Spline => {
            let back = if g.closed {
                format!(", {}", p[0])
            } else {
                String::new()
            };
            format!("spline(\"{id}\", [{}{back}])", p.join(", "))
        }
    };
    if g.guide { format!("guide({s})") } else { s }
}
pub fn rule(r: &Rule) -> String {
    match r.at {
        Some(p) => format!("{}.at({})", r.show(), point(p)),
        None => r.show(),
    }
}

/// Where a comment or a string that starts at `i` ends.
fn skip(s: &[u8], i: usize) -> Option<usize> {
    let find = |from: usize, what: &[u8]| {
        (from..s.len())
            .find(|j| s[*j..].starts_with(what))
            .map_or(s.len(), |j| j + what.len())
    };
    match s[i] {
        b'/' if s.get(i + 1) == Some(&b'/') => Some(find(i, b"\n").min(s.len())),
        b'/' if s.get(i + 1) == Some(&b'*') => Some(find(i + 2, b"*/")),
        q @ (b'"' | b'`' | b'\'') => {
            let mut j = i + 1;
            while j < s.len() {
                match s[j] {
                    b'\\' => j += 1,
                    c if c == q => return Some(j + 1),
                    _ => {}
                }
                j += 1;
            }
            Some(s.len())
        }
        _ => None,
    }
}
/// Where the bracket that opens at `i` closes.
fn shut(s: &[u8], mut i: usize) -> Option<usize> {
    let mut depth = 0;
    while i < s.len() {
        if let Some(j) = skip(s, i) {
            i = j;
            continue;
        }
        match s[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}
/// Cut at the commas that are not inside brackets, strings or comments.
fn split(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut out, mut from, mut depth, mut i) = (Vec::new(), 0, 0, 0);
    while i < b.len() {
        if let Some(j) = skip(b, i) {
            i = j;
            continue;
        }
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                out.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[from..]);
    out
}
/// How much blank and comment stands at the front.
fn lead(s: &str) -> usize {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
        } else if b[i] == b'/' && matches!(b.get(i + 1), Some(b'/' | b'*')) {
            i = skip(b, i).unwrap_or(b.len());
        } else {
            break;
        }
    }
    i
}

/// One `sketch(...)` in a script.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Call {
    /// What it is kept in: `let plate = sketch(...)`. Empty when in nothing.
    pub name: String,
    pub line: usize,
    /// Where the statement starts, and the call from its first letter to
    /// past its last bracket.
    pub stmt: usize,
    pub start: usize,
    pub end: usize,
    /// Inside a function, loop or list, where it cannot be drawn by hand.
    pub inner: bool,
}
pub fn calls(src: &str) -> Vec<Call> {
    let b = src.as_bytes();
    let (mut out, mut i, mut depth, mut stmt) = (Vec::new(), 0, 0, 0);
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    while i < b.len() {
        if let Some(j) = skip(b, i) {
            i = j;
            continue;
        }
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' => depth -= 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    stmt = i + 1;
                }
            }
            b';' if depth == 0 => stmt = i + 1,
            b's' if src[i..].starts_with("sketch") && (i == 0 || !word(b[i - 1])) => {
                let gap = src[i + 6..].len() - src[i + 6..].trim_start().len();
                let open = i + 6 + gap;
                let before = src[stmt..i].trim_end();
                if b.get(open) == Some(&b'(')
                    && !before.ends_with('.')
                    && !before.ends_with("fn")
                    && let Some(end) = shut(b, open)
                {
                    let name = before
                        .strip_suffix('=')
                        .and_then(|s| {
                            let s = s.trim_end();
                            let id = s
                                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                                .next()?;
                            let kept = s[..s.len() - id.len()].trim_end();
                            (kept.ends_with("let") || kept.ends_with("const"))
                                .then(|| id.to_string())
                        })
                        .unwrap_or_default();
                    out.push(Call {
                        name,
                        line: src[..i].matches('\n').count() + 1,
                        stmt: stmt + lead(&src[stmt..]),
                        start: i,
                        end: end + 1,
                        inner: depth > 0,
                    });
                }
                i += 5;
            }
            c if word(c) => {
                while i + 1 < b.len() && word(b[i + 1]) {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// A call taken apart: everything up to the first item, the items with what
/// stands in front of each, and everything after the last.
pub struct Parts<'a> {
    pub head: &'a str,
    pub items: Vec<&'a str>,
    pub tail: String,
}
/// None when the last argument is not a plain list.
pub fn parts(call: &str) -> Option<Parts<'_>> {
    let open = call.find('(')?;
    let args = split(&call[open + 1..call.len() - 1]);
    let mut last = *args.last()?;
    if last[lead(last)..].is_empty() && args.len() > 1 {
        last = args[args.len() - 2];
    }
    let at = last.as_ptr() as usize - call.as_ptr() as usize;
    let from = at + lead(last);
    let b = call.as_bytes();
    if b.get(from) != Some(&b'[') {
        return None;
    }
    let to = shut(b, from)?;
    // Nothing but the end of the call may follow the list.
    if last[to + 1 - at..].trim() != "" {
        return None;
    }
    let mut items = split(&call[from + 1..to]);
    let mut tail = String::new();
    if let Some(l) = items.last().copied() {
        if l[lead(l)..].is_empty() {
            items.pop();
            tail = if items.is_empty() {
                l.into()
            } else {
                format!(",{l}")
            };
        } else {
            let kept = body(l).map_or(l.trim_end().len(), |b| b.1);
            tail = l[kept..].into();
            *items.last_mut().unwrap() = &l[..kept];
        }
    }
    tail.push_str(&call[to..]);
    Some(Parts {
        head: &call[..=from],
        items,
        tail,
    })
}
/// Where the words of an item start and end, without comments around them.
fn body(item: &str) -> Option<(usize, usize)> {
    let from = lead(item);
    let b = item.as_bytes();
    let mut i = from;
    let mut end = from;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
        } else if b[i] == b'/' && matches!(b.get(i + 1), Some(b'/' | b'*')) {
            i = skip(b, i)?;
        } else {
            i = match b[i] {
                b'(' | b'[' | b'{' => shut(b, i)? + 1,
                _ => skip(b, i).unwrap_or(i + 1),
            };
            end = i;
        }
    }
    (end > from).then_some((from, end))
}
/// How the sizes of a rule are written: what follows the names.
pub fn sizes(item: &str) -> Vec<String> {
    let Some((from, end)) = body(item) else {
        return Vec::new();
    };
    let s = &item[from..end];
    let Some(open) = s.find('(') else {
        return Vec::new();
    };
    let Some(to) = shut(s.as_bytes(), open) else {
        return Vec::new();
    };
    split(&s[open + 1..to])
        .into_iter()
        .map(str::trim)
        .filter(|a| {
            !a.is_empty() && !(a.starts_with('"') && skip(a.as_bytes(), 0) == Some(a.len()))
        })
        .map(String::from)
        .collect()
}

/// What an item was when it was read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Which item of the list, its own words, and what they come to.
    pub nth: usize,
    pub raw: String,
    pub was: String,
}
impl Kept {
    fn write(&self, now: &str) -> String {
        if now == self.was {
            return self.raw.clone();
        }
        // Changed: the comment before it still holds.
        format!("{}{now}", &self.raw[..lead(&self.raw)])
    }
}

/// The call written again. `old` is how it was before; for a new sketch
/// `plane` is how the script names where it lies.
pub fn write(
    old: Option<&str>,
    plane: &str,
    geos: &[(String, Option<Kept>)],
    rules: &[(String, Option<Kept>)],
) -> String {
    let was = old.and_then(parts);
    let line = |s: &str| format!("\n  {s}");
    let mut list: Vec<(usize, String)> = Vec::new();
    for (now, kept) in geos.iter().chain(rules) {
        if let Some(k) = kept {
            list.push((k.nth, k.write(now)));
        }
    }
    list.sort_by_key(|l| l.0);
    let last = geos.iter().filter_map(|g| Some(g.1.as_ref()?.nth)).max();
    let after = list
        .iter()
        .take_while(|l| last.is_some_and(|n| l.0 <= n))
        .count();
    let new = |l: &[(String, Option<Kept>)]| -> Vec<String> {
        l.iter()
            .filter(|g| g.1.is_none())
            .map(|g| line(&g.0))
            .collect()
    };
    let mut all: Vec<String> = list.into_iter().map(|l| l.1).collect();
    all.splice(after..after, new(geos));
    let fresh = new(rules);
    all.extend(fresh);
    let (head, mut tail) = match &was {
        Some(p) => (p.head.to_string(), p.tail.clone()),
        None => {
            let plane = if plane.is_empty() {
                String::new()
            } else {
                format!("{plane}, ")
            };
            (format!("sketch({plane}["), ",\n])".into())
        }
    };
    if all.is_empty() {
        tail = tail.trim_start_matches(',').into();
    }
    format!("{head}{}{tail}", all.join(","))
}
