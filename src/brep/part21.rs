//! The text of a STEP file (ISO 10303-21) as numbered entries that refer to
//! each other. Nothing here knows shapes: it finds entries, reads their
//! values, and copies an entry with all it refers to into another file.
use crate::import::go_on;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::ops::Range;
use std::sync::atomic::AtomicBool;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Ref(u64),
    Text(String),
    Number(f64),
    /// .LIKE_THIS.
    Word(String),
    List(Vec<Value>),
    /// NAME(value), a value with its type.
    Typed(String, Vec<Value>),
    /// $ or *
    Nothing,
}

impl Value {
    pub fn id(&self) -> Option<u64> {
        match self {
            Value::Ref(i) => Some(*i),
            _ => None,
        }
    }
    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(x) => Some(*x),
            Value::Typed(_, l) => l.first()?.number(),
            _ => None,
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Value::Text(s) | Value::Word(s) => s,
            _ => "",
        }
    }
    pub fn list(&self) -> &[Value] {
        match self {
            Value::List(l) => l,
            _ => &[],
        }
    }
    pub fn ids(&self) -> Vec<u64> {
        self.list().iter().filter_map(Value::id).collect()
    }
}

/// One type's name and values. Entries of several types at once have several.
pub type Record = (String, Vec<Value>);

pub struct File<'a> {
    data: &'a [u8],
    at: HashMap<u64, Range<usize>>,
    /// The entries of each type, in the order of the file.
    kinds: HashMap<String, Vec<u64>>,
}

const DEEPEST: usize = 200;

impl<'a> File<'a> {
    pub fn size(&self) -> usize {
        self.data.len()
    }

    pub fn parse(data: &'a [u8], cancel: &AtomicBool) -> Result<File<'a>, String> {
        let mut s = Scan { d: data, i: 0 };
        let mut f = File {
            data,
            at: HashMap::new(),
            kinds: HashMap::new(),
        };
        let cut = || "the file is cut short".to_string();
        let mut inside = false;
        let mut done = false;
        let mut n = 0usize;
        loop {
            s.skip();
            let start = s.i;
            let end = match s.statement() {
                Some(e) => e,
                None if done => break,
                None => return Err(cut()),
            };
            n += 1;
            if n.is_multiple_of(65536) {
                go_on(cancel)?;
            }
            let line = &data[start..end];
            if !line.starts_with(b"#") {
                match line.trim_ascii() {
                    b"ENDSEC" => inside = false,
                    b"END-ISO-10303-21" => {
                        done = true;
                        break;
                    }
                    l if l.starts_with(b"DATA") => inside = true,
                    _ if inside => return Err("it has something that is not STEP".into()),
                    _ => {}
                }
                continue;
            }
            if !inside {
                return Err("it has entries outside its data".into());
            }
            let mut l = Scan { d: data, i: start };
            let id = l.reference().ok_or("it has an entry without a number")?;
            l.skip();
            if data.get(l.i) != Some(&b'=') {
                return Err(format!("entry #{id} is damaged"));
            }
            l.i += 1;
            l.skip();
            let body = l.i..end;
            for k in kinds(&data[body.clone()]) {
                f.kinds.entry(k).or_default().push(id);
            }
            if f.at.insert(id, body).is_some() {
                return Err(format!("the number #{id} is used twice"));
            }
        }
        if !done {
            return Err(cut());
        }
        Ok(f)
    }

    /// Whether its header names Tessel as the program that made it.
    pub fn by_tessel(&self) -> bool {
        let head = self.data.windows(5).position(|w| w == b"DATA;");
        let head = &self.data[..head.unwrap_or(0)];
        head.windows(17).any(|w| w == b"'Tessel','Tessel'")
    }

    /// All entries of a type.
    pub fn all(&self, kind: &str) -> &[u64] {
        self.kinds.get(kind).map_or(&[], Vec::as_slice)
    }

    pub fn has(&self, id: u64) -> bool {
        self.at.contains_key(&id)
    }

    /// The values of an entry; none when it is missing or damaged.
    pub fn records(&self, id: u64) -> Vec<Record> {
        let Some(r) = self.at.get(&id) else {
            return Vec::new();
        };
        let mut s = Scan {
            d: &self.data[..r.end],
            i: r.start,
        };
        if s.peek() != Some(b'(') {
            return s.record(0).into_iter().collect();
        }
        s.i += 1;
        let mut out = Vec::new();
        while !matches!(s.peek(), None | Some(b')')) {
            match s.record(0) {
                Some(r) => out.push(r),
                None => break,
            }
        }
        out
    }

    /// The values an entry has as this type.
    pub fn get(&self, id: u64, kind: &str) -> Option<Vec<Value>> {
        self.records(id)
            .into_iter()
            .find(|r| r.0 == kind)
            .map(|r| r.1)
    }

    /// The type of an entry; the first one when it has several.
    pub fn kind(&self, id: u64) -> String {
        let body = self.at.get(&id).map(|r| &self.data[r.clone()]);
        body.and_then(|b| kinds(b).into_iter().next())
            .unwrap_or_default()
    }

    /// Everything an entry refers to directly.
    pub fn refs(&self, id: u64) -> Vec<u64> {
        let mut out = Vec::new();
        if let Some(r) = self.at.get(&id) {
            each_ref(&self.data[r.clone()], |_, id| out.push(id));
        }
        out
    }

    /// These entries and all they refer to, however far, in numeric order.
    pub fn closure(&self, from: &[u64]) -> Result<Vec<u64>, String> {
        let mut seen: HashSet<u64> = from.iter().copied().collect();
        let mut todo = from.to_vec();
        while let Some(id) = todo.pop() {
            if !self.has(id) {
                return Err(format!("#{id} is used but missing"));
            }
            for r in self.refs(id) {
                if seen.insert(r) {
                    todo.push(r);
                }
            }
        }
        let mut out: Vec<u64> = seen.into_iter().collect();
        out.sort_unstable();
        Ok(out)
    }

    /// Writes an entry as it stands, but with its references renumbered.
    pub fn copy(&self, id: u64, to: &HashMap<u64, u64>, out: &mut Vec<u8>) {
        let Some(r) = self.at.get(&id) else { return };
        let body = &self.data[r.clone()];
        let mut from = 0;
        each_ref(body, |at, id| {
            out.extend(&body[from..at.start]);
            let mut n = String::new();
            let _ = write!(n, "#{}", to.get(&id).unwrap_or(&id));
            out.extend(n.as_bytes());
            from = at.end;
        });
        out.extend(&body[from..]);
    }
}

/// The type names of an entry, without reading its values.
fn kinds(body: &[u8]) -> Vec<String> {
    let mut s = Scan { d: body, i: 0 };
    let several = s.peek() == Some(b'(');
    if several {
        s.i += 1;
    }
    let mut out = Vec::new();
    while let Some(name) = s.name() {
        out.push(name);
        if !several || s.peek() != Some(b'(') || !s.past() {
            break;
        }
    }
    out
}

fn each_ref(body: &[u8], mut f: impl FnMut(Range<usize>, u64)) {
    let mut s = Scan { d: body, i: 0 };
    while s.i < body.len() {
        match body[s.i] {
            b'\'' => {
                s.string();
            }
            b'/' if body.get(s.i + 1) == Some(&b'*') => s.skip(),
            b'#' => {
                let start = s.i;
                match s.reference() {
                    Some(id) => f(start..s.i, id),
                    None => s.i = start + 1,
                }
            }
            _ => s.i += 1,
        }
    }
}

struct Scan<'a> {
    d: &'a [u8],
    i: usize,
}

impl Scan<'_> {
    /// Past spaces and comments.
    fn skip(&mut self) {
        loop {
            match self.d.get(self.i) {
                Some(c) if c.is_ascii_whitespace() => self.i += 1,
                Some(b'/') if self.d.get(self.i + 1) == Some(&b'*') => {
                    let rest = &self.d[self.i + 2..];
                    self.i = match rest.windows(2).position(|w| w == b"*/") {
                        Some(n) => self.i + n + 4,
                        None => self.d.len(),
                    };
                }
                _ => return,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.d.get(self.i).copied()
    }

    /// Goes past the next semicolon that ends a statement and says where it is.
    fn statement(&mut self) -> Option<usize> {
        while let Some(c) = self.d.get(self.i) {
            match c {
                b';' => {
                    self.i += 1;
                    return Some(self.i - 1);
                }
                b'\'' => {
                    self.string()?;
                }
                b'/' if self.d.get(self.i + 1) == Some(&b'*') => self.skip(),
                _ => self.i += 1,
            }
        }
        None
    }

    /// The bytes of a string that starts here, its quotes still doubled.
    fn string(&mut self) -> Option<&[u8]> {
        let start = self.i + 1;
        self.i = start;
        loop {
            match self.d.get(self.i)? {
                b'\'' if self.d.get(self.i + 1) == Some(&b'\'') => self.i += 2,
                b'\'' => {
                    self.i += 1;
                    return Some(&self.d[start..self.i - 1]);
                }
                _ => self.i += 1,
            }
        }
    }

    fn reference(&mut self) -> Option<u64> {
        let start = self.i + 1;
        let n = self
            .d
            .get(start..)?
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        self.i = start + n;
        std::str::from_utf8(&self.d[start..self.i])
            .ok()?
            .parse()
            .ok()
    }

    fn name(&mut self) -> Option<String> {
        self.skip();
        let n = self.d[self.i.min(self.d.len())..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'!'))
            .count();
        let s = String::from_utf8_lossy(&self.d[self.i..self.i + n]).to_ascii_uppercase();
        self.i += n;
        (n > 0).then_some(s)
    }

    /// Past a pair of brackets that starts here; false when it never closes.
    fn past(&mut self) -> bool {
        let mut deep = 0usize;
        while let Some(c) = self.d.get(self.i) {
            match c {
                b'\'' => {
                    if self.string().is_none() {
                        return false;
                    }
                    continue;
                }
                b'(' => deep += 1,
                b')' => {
                    deep = deep.saturating_sub(1);
                    if deep == 0 {
                        self.i += 1;
                        return true;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
        false
    }

    fn record(&mut self, deep: usize) -> Option<Record> {
        let name = self.name()?;
        Some((name, self.values(deep)?))
    }

    fn values(&mut self, deep: usize) -> Option<Vec<Value>> {
        if self.peek()? != b'(' || deep > DEEPEST {
            return None;
        }
        self.i += 1;
        let mut out = Vec::new();
        loop {
            match self.peek()? {
                b')' => {
                    self.i += 1;
                    return Some(out);
                }
                b',' => self.i += 1,
                _ => out.push(self.value(deep + 1)?),
            }
        }
    }

    fn value(&mut self, deep: usize) -> Option<Value> {
        Some(match self.peek()? {
            b'$' | b'*' => {
                self.i += 1;
                Value::Nothing
            }
            b'#' => Value::Ref(self.reference()?),
            b'\'' => Value::Text(decoded(self.string()?)),
            b'(' => Value::List(self.values(deep)?),
            b'.' => {
                self.i += 1;
                let w = self.name()?;
                if self.d.get(self.i) == Some(&b'.') {
                    self.i += 1;
                }
                Value::Word(w)
            }
            b'"' => {
                let rest = &self.d[self.i + 1..];
                self.i += rest.iter().position(|c| *c == b'"')? + 2;
                Value::Nothing
            }
            c if c.is_ascii_digit() || matches!(c, b'-' | b'+') => {
                let n = self.d[self.i..]
                    .iter()
                    .take_while(|c| {
                        c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'E' | b'e')
                    })
                    .count();
                let s = std::str::from_utf8(&self.d[self.i..self.i + n]).ok()?;
                self.i += n;
                Value::Number(s.parse().ok()?)
            }
            _ => {
                let (name, l) = self.record(deep)?;
                Value::Typed(name, l)
            }
        })
    }
}

/// A string as people read it. Letters outside ASCII are written as codes.
fn decoded(raw: &[u8]) -> String {
    // Files should be ASCII. Many aren't: then it is UTF-8, or else Latin-1.
    let s = match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => raw.iter().map(|b| *b as char).collect(),
    };
    let s = s.replace("''", "'");
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let code = &rest[i..];
        let hex = |from: usize, n: usize| {
            code.get(from..from + n)
                .and_then(|h| u32::from_str_radix(h, 16).ok())
        };
        let mut used = 1;
        if code.starts_with("\\\\") {
            out.push('\\');
            used = 2;
        } else if code.starts_with("\\X\\")
            && let Some(c) = hex(3, 2).and_then(char::from_u32)
        {
            out.push(c);
            used = 5;
        } else if let (Some(wide), Some(end)) = (
            match code.get(..4) {
                Some("\\X2\\") => Some(4),
                Some("\\X4\\") => Some(8),
                _ => None,
            },
            code.find("\\X0\\"),
        ) {
            let mut units = Vec::new();
            let mut at = 4;
            while at + wide <= end {
                units.push(hex(at, wide).unwrap_or(0xFFFD));
                at += wide;
            }
            if wide == 4 {
                let u: Vec<u16> = units.iter().map(|u| *u as u16).collect();
                out.push_str(&String::from_utf16_lossy(&u));
            } else {
                out.extend(
                    units
                        .iter()
                        .map(|u| char::from_u32(*u).unwrap_or('\u{FFFD}')),
                );
            }
            used = end + 4;
        } else if code.starts_with("\\S\\")
            && let Some(c) = code[3..].chars().next()
        {
            out.push(char::from_u32(c as u32 + 128).unwrap_or('\u{FFFD}'));
            used = 3 + c.len_utf8();
        } else if code.len() >= 4 && code.starts_with("\\P") && code.as_bytes()[3] == b'\\' {
            used = 4; // which alphabet \S\ is in; Latin-1 is what is used
        } else {
            out.push('\\');
        }
        rest = &code[used..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(data: &str) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_NAME('a;b');\nENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    #[test]
    fn entries_values_and_references_are_read() {
        let t = file(
            "#1=A('it''s; #9',(1.5,-2.E3),.T.,$,*,#2);\n/* #7=B(); */ #2 = (X(1)Y('q)',#1) Z()) ;\n#3=M(LENGTH_MEASURE(25.4));",
        );
        let f = File::parse(t.as_bytes(), &AtomicBool::new(false)).unwrap();
        let a = f.get(1, "A").unwrap();
        assert_eq!(a[0].text(), "it's; #9");
        assert_eq!(a[1].list()[1].number(), Some(-2000.0));
        assert_eq!((a[2].text(), &a[3]), ("T", &Value::Nothing));
        assert_eq!(f.refs(1), [2], "not the one in the text");
        assert_eq!(f.get(2, "Y").unwrap()[0].text(), "q)");
        assert_eq!((f.all("Z"), f.has(7)), (&[2][..], false));
        assert_eq!(f.get(3, "M").unwrap()[0].number(), Some(25.4));
        assert_eq!(f.closure(&[1]).unwrap(), [1, 2]);
        let mut out = Vec::new();
        f.copy(2, &HashMap::from([(1, 40)]), &mut out);
        assert_eq!(
            String::from_utf8(out).unwrap().trim(),
            "(X(1)Y('q)',#40) Z())"
        );
    }

    #[test]
    fn letters_outside_ascii_are_read() {
        for (raw, want) in [
            (r"\X2\00E9\X0\t\X\E9", "été"),
            (r"\X2\D83DDE00\X0\", "😀"),
            (r"\S\i a\\b \", "é a\\b \\"),
            ("é''", "é'"),
        ] {
            assert_eq!(decoded(raw.as_bytes()), want);
        }
        assert_eq!(decoded(b"\xE9"), "é");
    }

    #[test]
    fn damage_is_refused_with_a_reason() {
        let why = |t: &str| {
            File::parse(t.as_bytes(), &AtomicBool::new(false))
                .err()
                .unwrap()
        };
        let t = file("#1=A('x');");
        assert!(why(&t[..t.len() - 12]).contains("cut short"));
        assert!(why(&t.replace("'x'", "'x")).contains("cut short"));
        assert!(why(&file("#1=A();#1=B();")).contains("twice"));
        assert!(why(&file("nonsense;")).contains("not STEP"));
        let deep = file(&format!("#1=A({}{});", "(".repeat(5000), ")".repeat(5000)));
        let f = File::parse(deep.as_bytes(), &AtomicBool::new(false)).unwrap();
        assert!(f.get(1, "A").is_none(), "too deep to read, but no crash");
    }
}
