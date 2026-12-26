//! Writing Gerber X2, after the Gerber Layer Format Specification, revision
//! 2026.05: ucamco.com/en/gerber. The numbers in brackets are its sections.
use super::super::P;
use super::super::check::area;
use super::art::{Form, Mark, What};
use super::shape::{add, sub, turned};
use std::collections::BTreeMap;
use std::fmt::Write;

/// What a file holds, in the words of .FileFunction (5.6.3).
pub fn function(what: What, layers: u8) -> String {
    let side = |back| if back { "Bot" } else { "Top" };
    match what {
        What::Copper(n) => {
            let place = match n {
                0 => "Top",
                n if n + 1 == layers => "Bot",
                _ => "Inr",
            };
            format!("Copper,L{},{place}", n + 1)
        }
        What::Mask { back } => format!("Soldermask,{}", side(back)),
        What::Paste { back } => format!("Paste,{}", side(back)),
        What::Silk { back } => format!("Legend,{}", side(back)),
        What::Edge => "Profile,NP".into(),
    }
}

/// A field of an attribute (3.4.4): signs with a meaning of their own are
/// written as their number, and so are letters outside ASCII.
fn field(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '%' | '*' | '\\' | ',' => write!(out, "\\u{:04X}", c as u32).unwrap(),
            ' '..='~' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{7f}' => out.push(' '),
            c if (c as u32) <= 0xFFFF => write!(out, "\\u{:04X}", c as u32).unwrap(),
            c => write!(out, "\\U{:08X}", c as u32).unwrap(),
        }
    }
    out
}

/// Millimetres with six decimals and no point (4.2.2).
type I = [i64; 2];
fn grid(p: P) -> I {
    [(p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64]
}
fn num(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// The aperture a pad is flashed with, and the macro it needs, if any.
fn aperture(size: P, turn: f64, round: f64) -> (String, Option<String>) {
    let turn = turn.rem_euclid(180.0);
    let (w, h) = (size[0], size[1]);
    let r = round.clamp(0.0, w.min(h) / 2.0);
    let full = w.min(h) / 2.0 - r < 1e-7;
    if full && (w - h).abs() < 1e-7 {
        return (format!("C,{}", num(w)), None); // (4.4.2)
    }
    let (straight, across) = (
        turn < 1e-7 || turn > 180.0 - 1e-7,
        (turn - 90.0).abs() < 1e-7,
    );
    if (straight || across) && (full || r < 1e-7) {
        let (w, h) = if across { (h, w) } else { (w, h) };
        let kind = if full { "O" } else { "R" }; // (4.4.4, 4.4.3)
        return (format!("{kind},{}X{}", num(w), num(h)), None);
    }
    // A macro (4.5) of two bars and four round corners. Everything in it is
    // turned about its middle (4.5.3).
    let t = num(turn);
    let mut m = String::new();
    if r < 1e-7 {
        write!(m, "21,1,{},{},0,0,{t}*", num(w), num(h)).unwrap();
    } else {
        for (w, h) in [(w, h - 2.0 * r), (w - 2.0 * r, h)] {
            if w > 1e-7 && h > 1e-7 {
                writeln!(m, "21,1,{},{},0,0,{t}*", num(w), num(h)).unwrap();
            }
        }
        let (x, y) = (w / 2.0 - r, h / 2.0 - r);
        let mut done: Vec<P> = Vec::new();
        for c in [[x, y], [-x, y], [-x, -y], [x, -y]] {
            if !done.iter().any(|d| super::shape::len(sub(*d, c)) < 1e-7) {
                done.push(c);
                writeln!(m, "1,1,{},{},{},{t}*", num(2.0 * r), num(c[0]), num(c[1])).unwrap();
            }
        }
    }
    (String::new(), Some(m.trim_end().into()))
}

/// One closed line that goes round an area and, by cut-ins (4.10.3), round
/// each hole in it: from the hole's leftmost corner straight to the left.
fn contour(l: &[Vec<P>]) -> Vec<I> {
    let snap = |l: &Vec<P>, left: bool| {
        let mut l: Vec<I> = l.iter().map(|p| grid(*p)).collect();
        l.dedup();
        while l.len() > 1 && l.first() == l.last() {
            l.pop();
        }
        let f: Vec<P> = l.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        if (area(&f) > 0.0) != left {
            l.reverse();
        }
        l
    };
    let Some(first) = l.first() else {
        return vec![];
    };
    let mut out = snap(first, true);
    let mut holes: Vec<Vec<I>> = l[1..].iter().map(|h| snap(h, false)).collect();
    holes.retain(|h| h.len() > 2);
    holes.sort_by_key(|h| h.iter().map(|p| p[0]).min());
    for mut h in holes {
        let from = (0..h.len()).min_by_key(|&i| h[i]).unwrap_or(0);
        h.rotate_left(from);
        let p = h[0];
        // The nearest line of what is there already, to the left.
        let mut best: Option<(i64, usize)> = None;
        for i in 0..out.len() {
            let (a, b) = (out[i], out[(i + 1) % out.len()]);
            if (a[1] > p[1]) == (b[1] > p[1]) {
                continue;
            }
            let t = (p[1] - a[1]) as f64 / (b[1] - a[1]) as f64;
            let x = (a[0] as f64 + (b[0] - a[0]) as f64 * t).round() as i64;
            if x <= p[0] && best.is_none_or(|b| x > b.0) {
                best = Some((x, i));
            }
        }
        // A hole outside its own area has nothing to take away.
        let Some((x, i)) = best else { continue };
        let q = [x, p[1]];
        let mut cut = vec![q];
        cut.extend(&h);
        cut.extend([p, q]);
        out.splice(i + 1..i + 1, cut);
        out.dedup();
    }
    while out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

pub fn write(function: &str, name: &str, marks: &[Mark]) -> String {
    let mut o = String::new();
    let mask = function.starts_with("Soldermask");
    // The three a set of files for a shop must have (6.2), then the rest.
    write!(
        o,
        "G04 Made by Tessel*\n%TF.GenerationSoftware,Tessel,Tessel,{}*%\n%TF.FileFunction,{function}*%\n%TF.FilePolarity,{}*%\n%TF.SameCoordinates*%\n%TF.Part,Single*%\n",
        env!("CARGO_PKG_VERSION"),
        if mask { "Negative" } else { "Positive" },
    )
    .unwrap();
    if !name.is_empty() {
        writeln!(o, "G04 Board: {}*", field(name)).unwrap();
    }
    o.push_str("%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\nG01*\n"); // (4.2.2, 4.2.1, 4.9.2, 4.7.1)

    // Every aperture first (4.3.1), told apart by shape and by role (5.6.10).
    let mut tools: BTreeMap<(String, &str), usize> = BTreeMap::new();
    let mut macros: BTreeMap<String, String> = BTreeMap::new();
    let mut of = |shape: (String, Option<String>), role: &'static str, o: &mut String| {
        let what = match shape {
            (s, None) => s,
            (_, Some(m)) => {
                let n = macros.len() + 1;
                let known = macros.entry(m.clone()).or_insert_with(|| {
                    writeln!(o, "%AMPad{n}*\n{m}%").unwrap();
                    format!("Pad{n}")
                });
                known.clone()
            }
        };
        let n = tools.len() + 10;
        *(tools.entry((what.clone(), role))).or_insert_with(|| {
            write!(o, "%TA.AperFunction,{role}*%\n%ADD{n}{what}*%\n%TD*%\n").unwrap();
            n
        })
    };
    let used: Vec<Option<usize>> = (marks.iter())
        .map(|m| match &m.form {
            Form::Pad {
                size, turn, round, ..
            } => Some(of(aperture(*size, *turn, *round), m.role, &mut o)),
            Form::Line { width, .. } => {
                Some(of((format!("C,{}", num(*width)), None), m.role, &mut o))
            }
            Form::Area(_) => None,
        })
        .collect();

    let (mut now, mut said) = (0, String::new());
    let xy = |p: I| format!("X{}Y{}", p[0], p[1]);
    for (m, tool) in marks.iter().zip(used) {
        // What it belongs to (5.6.13, 5.6.14).
        let mut tags = String::new();
        if let Some((part, pin)) = &m.pin {
            writeln!(tags, "%TO.P,{},{}*%", field(part), field(pin)).unwrap();
        }
        if let Some(net) = &m.net {
            writeln!(tags, "%TO.N,{}*%", field(net)).unwrap();
        }
        if tags != said {
            if !said.is_empty() {
                o.push_str("%TD*%\n"); // (5.5)
            }
            o.push_str(&tags);
            said = tags;
        }
        if let Some(n) = tool.filter(|n| *n != now) {
            writeln!(o, "D{n}*").unwrap();
            now = n;
        }
        match &m.form {
            Form::Pad { at, .. } => writeln!(o, "{}D03*", xy(grid(*at))).unwrap(), // (4.8.4)
            Form::Line { path, .. } => {
                let mut l: Vec<I> = path.iter().map(|p| grid(*p)).collect();
                l.dedup();
                if l.len() == 1 {
                    writeln!(o, "{}D03*", xy(l[0])).unwrap();
                } else {
                    for (i, p) in l.iter().enumerate() {
                        writeln!(o, "{}D0{}*", xy(*p), if i == 0 { 2 } else { 1 }).unwrap();
                    }
                }
            }
            Form::Area(l) => {
                let c = contour(l);
                if c.len() < 3 {
                    continue;
                }
                // An area takes its role from what was said last (5.3.1),
                // and nothing may be said inside it (5.1).
                write!(o, "%TA.AperFunction,{}*%\nG36*\n", m.role).unwrap();
                for (i, p) in c.iter().chain(c.first()).enumerate() {
                    writeln!(o, "{}D0{}*", xy(*p), if i == 0 { 2 } else { 1 }).unwrap();
                }
                o.push_str("G37*\n%TD.AperFunction*%\n");
            }
        }
    }
    o.push_str("M02*\n"); // (4.13)
    o
}

/// Corners of a turned rectangle, for the reader and its tests.
pub fn corners(size: P, mid: P, turn: f64) -> Vec<P> {
    let (x, y) = (size[0] / 2.0, size[1] / 2.0);
    [[-x, -y], [x, -y], [x, y], [-x, y]]
        .iter()
        .map(|p| turned(add(*p, mid), turn))
        .collect()
}
