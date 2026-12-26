//! Boards and diagrams of KiCad, 6 and later. What its files hold is told at
//! dev-docs.kicad.org/en/file-formats and, where that is thin, by its source
//! (pcb_io_kicad_sexpr_parser.cpp, sch_io_kicad_sexpr_parser.cpp, version 9).
//!
//! KiCad has y down. A pad's place there is about its part and unturned, but
//! its angle counts from the board. A part on the back is kept flipped top to
//! bottom, where Tessel flips left to right, so it stands half a turn further.
use super::super::{Design, P, Sheet};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

mod board;
mod diagram;
mod write;

pub use write::write;

/// A list of the file: its words and the lists in it.
#[derive(Debug, Default)]
pub struct Node {
    pub words: Vec<String>,
    pub lists: Vec<Node>,
}

impl Node {
    /// The word every list begins with.
    pub fn name(&self) -> &str {
        self.word(0)
    }
    pub fn word(&self, i: usize) -> &str {
        self.words.get(i).map_or("", |s| s.as_str())
    }
    pub fn num(&self, i: usize) -> f64 {
        self.word(i)
            .parse()
            .ok()
            .filter(|x: &f64| x.is_finite())
            .unwrap_or(0.0)
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.lists.iter().filter(move |l| l.name() == name)
    }
    pub fn get(&self, name: &str) -> Option<&Node> {
        self.lists.iter().find(|l| l.name() == name)
    }
    /// The first word of a list in it, as in (layer "F.Cu").
    pub fn says(&self, name: &str) -> &str {
        self.get(name).map_or("", |n| n.word(1))
    }
    /// "yes", or the bare word, which older versions write.
    pub fn is(&self, name: &str) -> bool {
        self.get(name).is_some_and(|n| n.word(1) != "no")
            || self.words.iter().skip(1).any(|w| w == name)
    }
    /// A place, with y up.
    pub fn at(&self, name: &str) -> P {
        self.get(name).map_or([0.0; 2], |n| [n.num(1), -n.num(2)])
    }
    pub fn property(&self, name: &str) -> Option<&str> {
        self.all("property")
            .find(|p| p.word(1) == name)
            .map(|p| p.word(2))
    }
}

/// Lists in brackets, without calling itself, so no file can go too deep.
pub fn parse(s: &str) -> Result<Node, String> {
    let bad = || "it is damaged or cut short".to_string();
    let mut open: Vec<Node> = vec![Node::default()];
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '(' => open.push(Node::default()),
            ')' => {
                let done = open.pop().ok_or_else(bad)?;
                open.last_mut().ok_or_else(bad)?.lists.push(done);
            }
            '"' => {
                let mut w = String::new();
                loop {
                    match it.next().ok_or_else(bad)?.1 {
                        '"' => break,
                        '\\' => match it.next().ok_or_else(bad)?.1 {
                            'n' => w.push('\n'),
                            't' => w.push('\t'),
                            c => w.push(c),
                        },
                        c => w.push(c),
                    }
                }
                open.last_mut().ok_or_else(bad)?.words.push(w);
            }
            c if c.is_whitespace() => {}
            _ => {
                let mut end = i + c.len_utf8();
                while let Some((j, c)) =
                    it.next_if(|(_, c)| !c.is_whitespace() && !"()\"".contains(*c))
                {
                    end = j + c.len_utf8();
                }
                open.last_mut()
                    .ok_or_else(bad)?
                    .words
                    .push(s[i..end].into());
            }
        }
    }
    let mut all = open.pop().filter(|_| open.is_empty()).ok_or_else(bad)?;
    all.lists
        .pop()
        .filter(|_| all.lists.is_empty())
        .ok_or_else(bad)
}

/// What could not be brought over, and how often.
#[derive(Default)]
pub struct Lost(BTreeMap<String, usize>);
#[derive(Serialize)]
struct Missing {
    says: String,
    count: usize,
}
impl Lost {
    pub fn add(&mut self, says: &str) {
        self.many(says, 1);
    }
    pub fn many(&mut self, says: &str, n: usize) {
        if n > 0 {
            *self.0.entry(says.into()).or_default() += n;
        }
    }
    pub fn list(self) -> Value {
        json!(
            (self.0.into_iter())
                .map(|(says, count)| Missing { says, count })
                .collect::<Vec<_>>()
        )
    }
}

/// Names as people wrote them: KiCad keeps a slash in a name as "{slash}".
fn plain(s: &str) -> String {
    s.replace("{slash}", "/")
}

/// The part of a library name after its library: "Resistor_SMD:R_0603" is R_0603.
fn short(s: &str) -> &str {
    s.split_once(':').map_or(s, |s| s.1)
}

/// Points of an arc by its start, middle and end, all of them included.
fn arc(a: P, m: P, b: P) -> Vec<P> {
    use super::shape::{add, len, sides, sub, turned};
    let (u, v) = (sub(m, a), sub(b, a));
    let d = 2.0 * (u[0] * v[1] - u[1] * v[0]);
    if d.abs() < 1e-9 {
        return vec![a, m, b];
    }
    let (p, q) = (u[0] * u[0] + u[1] * u[1], v[0] * v[0] + v[1] * v[1]);
    let c = add(a, [(v[1] * p - u[1] * q) / d, (u[0] * q - v[0] * p) / d]);
    let r = len(sub(a, c));
    let angle = |p: P| (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees();
    let from = angle(a);
    // Turning left when the middle lies to the right of the way across.
    let left = d > 0.0;
    let sweep = if left {
        (angle(b) - from).rem_euclid(360.0)
    } else {
        -(from - angle(b)).rem_euclid(360.0)
    };
    // A hundredth of a millimetre off a true curve is less than a shop's own.
    let n = ((sides(r) as f64 / 3.0 * sweep.abs() / 360.0).ceil() as usize).max(2);
    let mut l: Vec<P> = (0..n)
        .map(|i| add(c, turned([r, 0.0], from + sweep * i as f64 / n as f64)))
        .collect();
    l[0] = a;
    l.push(b);
    l
}

/// The lines of a drawn thing, whatever kind it is; `pre` is "gr" or "fp".
/// None for what is not a line, such as text.
fn drawn(n: &Node, pre: &str, version: f64) -> Option<Vec<P>> {
    let kind = n.name().strip_prefix(pre)?.strip_prefix('_')?;
    let xy = |n: &Node| -> Vec<P> { n.all("xy").map(|p| [p.num(1), -p.num(2)]).collect() };
    Some(match kind {
        "line" => vec![n.at("start"), n.at("end")],
        "rect" => {
            let (a, b) = (n.at("start"), n.at("end"));
            vec![a, [b[0], a[1]], b, [a[0], b[1]], a]
        }
        "circle" => {
            let (c, e) = (n.at("center"), n.at("end"));
            let r = super::super::check::dist(c, e);
            // As the Board page draws a screw hole, and back to the start.
            (0..=48)
                .map(|i| {
                    super::shape::add(c, super::shape::turned([r, 0.0], f64::from(i % 48) * 7.5))
                })
                .collect()
        }
        // Up to version 6 an arc had its middle point first, then its start.
        "arc" if n.get("mid").is_none() || version <= 20_210_925.0 => {
            let (c, a) = (n.at("start"), n.at("end"));
            let turn = n.get("angle").map_or(0.0, |a| -a.num(1));
            let to = |k: f64| {
                super::shape::add(c, super::shape::turned(super::shape::sub(a, c), turn * k))
            };
            arc(a, to(0.5), to(1.0))
        }
        "arc" => arc(n.at("start"), n.at("mid"), n.at("end")),
        "poly" => {
            let mut l = Vec::new();
            for p in n.get("pts")?.lists.iter() {
                match p.name() {
                    "xy" => l.push([p.num(1), -p.num(2)]),
                    "arc" => l.extend(arc(p.at("start"), p.at("mid"), p.at("end"))),
                    _ => {}
                }
            }
            l.extend(l.first().copied());
            l
        }
        "curve" => {
            let p = xy(n.get("pts")?);
            let [a, b, c, d] = p.try_into().ok()?;
            (0..=24)
                .map(|i| {
                    let t = f64::from(i) / 24.0;
                    let u = 1.0 - t;
                    let at = |k: usize| {
                        a[k] * u * u * u
                            + 3.0 * (b[k] * u * u * t + c[k] * u * t * t)
                            + d[k] * t * t * t
                    };
                    [at(0), at(1)]
                })
                .collect()
        }
        _ => return None,
    })
}

/// Lines joined end to end into rings; the rest that does not close comes second.
fn rings(mut l: Vec<Vec<P>>) -> (Vec<Vec<P>>, usize) {
    use super::super::check::dist;
    const TOUCH: f64 = 0.02;
    let (mut done, mut left) = (Vec::new(), 0);
    while let Some(mut now) = l.pop() {
        loop {
            let (a, b) = (now[0], now[now.len() - 1]);
            if now.len() > 3 && dist(a, b) < TOUCH {
                now.pop();
                done.push(now);
                break;
            }
            // The nearest end, so small gaps never pick the wrong line.
            let best = (l.iter().enumerate())
                .flat_map(|(i, m)| {
                    [
                        (dist(b, m[0]), i, false),
                        (dist(b, m[m.len() - 1]), i, true),
                    ]
                })
                .min_by(|p, q| p.0.total_cmp(&q.0))
                .filter(|m| m.0 < TOUCH);
            let Some((_, i, back)) = best else {
                left += 1;
                break;
            };
            let mut next = l.swap_remove(i);
            if back {
                next.reverse();
            }
            now.extend(next.into_iter().skip(1));
        }
    }
    (done, left)
}

const MOST: u64 = 200 << 20;

fn load(path: &Path) -> Result<Node, String> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let wrong = |e: String| format!("{name} could not be opened: {e}");
    let size = std::fs::metadata(path)
        .map_err(|e| wrong(e.to_string()))?
        .len();
    if size > MOST {
        return Err(wrong("it is larger than Tessel can open".into()));
    }
    let b = std::fs::read(path).map_err(|e| wrong(e.to_string()))?;
    parse(&String::from_utf8_lossy(&b)).map_err(wrong)
}

/// A KiCad board or diagram. Where the other lies beside it under the same
/// name, both are read, so the parts have their symbols and their places.
pub fn open(path: &Path) -> Result<Value, String> {
    let n = load(path)?;
    let mut lost = Lost::default();
    let beside = |end: &str| Some(path.with_extension(end)).filter(|p| p.is_file());
    let mut d = match n.name() {
        "kicad_pcb" => {
            let mut d = board::read(&n, &mut lost)?;
            if let Some(p) = beside("kicad_sch") {
                match load(&p).and_then(|n| diagram::read(&n, &p, &mut lost)) {
                    Ok(s) => join(&mut d, s, &mut lost),
                    Err(e) => lost.add(&format!("The diagram: {e}")),
                }
            }
            d
        }
        "kicad_sch" => {
            let s = diagram::read(&n, path, &mut lost)?;
            match beside("kicad_pcb") {
                Some(p) => {
                    let mut d = board::read(&load(&p)?, &mut lost)?;
                    join(&mut d, s, &mut lost);
                    d
                }
                None => s,
            }
        }
        _ => return Err("That is not a KiCad board or diagram. Choose a .kicad_pcb or .kicad_sch file, from KiCad 6 or later.".into()),
    };
    if d.sheets.is_empty() {
        d.sheets.push(Sheet {
            name: "Main".into(),
            ..Default::default()
        });
    }
    d.name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Ok(json!({"design": d, "lost": lost.list()}))
}

/// Puts a diagram to the board made from it. The board says what is joined;
/// the diagram gives symbols, sheets and what is known about the parts.
fn join(d: &mut Design, s: Design, lost: &mut Lost) {
    use std::collections::HashMap;
    let names: HashMap<u32, &str> = s.parts.iter().map(|p| (p.id, p.name.as_str())).collect();
    let ids: HashMap<String, u32> = d.parts.iter().map(|p| (p.name.clone(), p.id)).collect();
    let on: HashMap<(u32, &str), &str> = (d.nets.iter())
        .flat_map(|n| {
            n.pins
                .iter()
                .map(|p| ((p.part, p.pin.as_str()), n.name.as_str()))
        })
        .collect();
    // Each net of the diagram goes by the name its pins have on the board.
    let mut called: HashMap<String, String> = HashMap::new();
    let mut differ = 0;
    for n in &s.nets {
        let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
        for p in &n.pins {
            if let Some(net) = (names.get(&p.part).and_then(|n| ids.get(*n)))
                .and_then(|id| on.get(&(*id, p.pin.as_str())))
            {
                *votes.entry(net).or_default() += 1;
            }
        }
        differ += usize::from(votes.len() > 1);
        if let Some((name, _)) = votes.into_iter().max_by_key(|v| v.1) {
            called.insert(n.name.clone(), name.into());
        }
    }
    lost.many("Nets that are joined on the diagram but not on the board, or the other way round. The board was followed", differ);
    let mut sheets = s.sheets;
    for sh in &mut sheets {
        for w in &mut sh.wires {
            if let Some(n) = called.get(&w.net) {
                w.net = n.clone();
            }
        }
        for l in &mut sh.labels {
            if let Some(n) = called.get(&l.text) {
                l.text = n.clone();
            }
        }
    }
    let mut next = d.parts.iter().map(|p| p.id).max().unwrap_or(0) + 1;
    for mut p in s.parts {
        match d.parts.iter_mut().find(|q| q.name == p.name) {
            Some(q) => {
                (q.kind, q.symbol) = (p.kind, p.symbol);
                q.skip |= p.skip;
                for (k, v) in p.fields {
                    q.fields.entry(k).or_insert(v);
                }
            }
            None => {
                lost.add(
                    "Parts on the diagram that are not on the board. They came without their nets",
                );
                p.id = next;
                next += 1;
                d.parts.push(p);
            }
        }
    }
    d.sheets = sheets;
    d.symbols = s.symbols;
}
