//! KiCad's libraries: a `.kicad_sym` file into symbols and a `.kicad_mod` file
//! into a footprint. KiCad draws a board with y down and a symbol with y up;
//! here y is up in both.
use super::{Footprint, P, Pad, PinKind, Symbol, SymbolPin};

// ---------------------------------------------------------------- the text

enum S {
    Word(String),
    List(Vec<S>),
}
impl S {
    fn list(&self) -> &[S] {
        if let S::List(l) = self { l } else { &[] }
    }
    fn word(&self) -> &str {
        if let S::Word(w) = self { w } else { "" }
    }
    fn head(&self) -> &str {
        self.list().first().map_or("", S::word)
    }
    fn at(&self, i: usize) -> &str {
        self.list().get(i).map_or("", S::word)
    }
    fn num(&self, i: usize) -> f64 {
        self.at(i)
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
            .unwrap_or(0.0)
    }
    fn each<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a S> {
        self.list().iter().filter(move |s| s.head() == name)
    }
    fn get(&self, name: &str) -> Option<&S> {
        self.list().iter().find(|s| s.head() == name)
    }
    fn point(&self, name: &str) -> Option<P> {
        self.get(name).map(|s| [s.num(1), s.num(2)])
    }
    fn has(&self, word: &str) -> bool {
        self.list().iter().any(|s| s.word() == word)
    }
}

fn parse(text: &str) -> Result<S, String> {
    let broken = || "The file ends too early or has a bracket too many.".to_string();
    let mut open: Vec<Vec<S>> = vec![vec![]];
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '(' if open.len() > 200 => return Err("The file is nested too deeply.".into()),
            '(' => open.push(vec![]),
            ')' => {
                let done = open.pop().ok_or_else(broken)?;
                open.last_mut().ok_or_else(broken)?.push(S::List(done));
            }
            '"' => {
                let mut w = String::new();
                loop {
                    match it.next().ok_or_else(broken)? {
                        '"' => break,
                        '\\' => match it.next().ok_or_else(broken)? {
                            'n' => w.push('\n'),
                            c => w.push(c),
                        },
                        c => w.push(c),
                    }
                }
                open.last_mut().ok_or_else(broken)?.push(S::Word(w));
            }
            c if c.is_whitespace() || c == '\u{feff}' => {}
            c => {
                let mut w = c.to_string();
                while let Some(&c) = it.peek() {
                    if c.is_whitespace() || "()\"".contains(c) {
                        break;
                    }
                    w.push(c);
                    it.next();
                }
                open.last_mut().ok_or_else(broken)?.push(S::Word(w));
            }
        }
    }
    match (open.pop(), open.is_empty()) {
        (Some(mut top), true) if top.len() == 1 => Ok(top.remove(0)),
        _ => Err(broken()),
    }
}

fn tidy(v: f64) -> f64 {
    let v = (v * 1e4).round() / 1e4;
    if v == 0.0 { 0.0 } else { v }
}

/// The arc through three points, as short lines.
fn arc(a: P, m: P, b: P) -> Vec<P> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-9 {
        return vec![a, b];
    }
    let sq = |p: P| p[0] * p[0] + p[1] * p[1];
    let c = [
        (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d,
        (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d,
    ];
    let angle = |p: P| (p[1] - c[1]).atan2(p[0] - c[0]);
    let r = (a[0] - c[0]).hypot(a[1] - c[1]);
    let turn = std::f64::consts::TAU;
    let (from, mid, to) = (angle(a), angle(m), angle(b));
    let mut sweep = (to - from).rem_euclid(turn);
    if (mid - from).rem_euclid(turn) > sweep {
        sweep -= turn;
    }
    let n = (sweep.abs() / 0.2).ceil().max(2.0) as usize;
    (0..=n)
        .map(|k| {
            let t = from + sweep * k as f64 / n as f64;
            [tidy(c[0] + r * t.cos()), tidy(c[1] + r * t.sin())]
        })
        .collect()
}
/// The old way to write an arc: its middle, where it starts, and how far it turns.
fn swept(c: P, a: P, degrees: f64) -> Vec<P> {
    let by = |t: f64| {
        let (s, k) = t.to_radians().sin_cos();
        let (x, y) = (a[0] - c[0], a[1] - c[1]);
        [c[0] + x * k - y * s, c[1] + x * s + y * k]
    };
    arc(a, by(degrees / 2.0), by(degrees))
}
fn rectangle(a: P, b: P) -> Vec<P> {
    vec![a, [b[0], a[1]], b, [a[0], b[1]], a]
}
fn circle(c: P, r: f64) -> Vec<P> {
    (0..=32)
        .map(|k| {
            let (s, x) = (k as f64 * std::f64::consts::TAU / 32.0).sin_cos();
            [tidy(c[0] + r * x), tidy(c[1] + r * s)]
        })
        .collect()
}
fn points(s: &S) -> Vec<P> {
    s.get("pts").map_or(vec![], |p| {
        p.each("xy").map(|q| [q.num(1), q.num(2)]).collect()
    })
}
/// Any drawn shape as lines, in the file's own directions.
fn shape(s: &S, kind: &str) -> Vec<P> {
    let (a, b) = (s.point("start"), s.point("end"));
    match (kind, a, b) {
        ("line", Some(a), Some(b)) => vec![a, b],
        ("rect" | "rectangle", Some(a), Some(b)) => rectangle(a, b),
        ("arc", Some(a), Some(b)) => match (s.point("mid"), s.get("angle")) {
            (Some(m), _) => arc(a, m, b),
            // Here "start" is the middle and "end" where it begins.
            (None, Some(t)) => swept(a, b, t.num(1)),
            _ => vec![],
        },
        ("circle", _, Some(e)) => {
            let c = s.point("center").unwrap_or_default();
            circle(c, (e[0] - c[0]).hypot(e[1] - c[1]))
        }
        ("poly", _, _) => {
            let mut p = points(s);
            if let Some(&first) = p.first() {
                p.push(first);
            }
            p
        }
        _ => vec![],
    }
}

// ---------------------------------------------------------------- footprint

/// Read a `.kicad_mod` file. The second thing given back says what in it is
/// not kept as it was.
pub fn footprint(text: &str) -> Result<(Footprint, Vec<String>), String> {
    let f = parse(text)?;
    if !["footprint", "module"].contains(&f.head()) {
        return Err("This is not a KiCad footprint (a .kicad_mod file).".into());
    }
    let mut notes: Vec<String> = vec![];
    let mut note = |s: &str| {
        if !notes.iter().any(|n| n == s) {
            notes.push(s.into());
        }
    };
    let up = |p: P| [tidy(p[0]), tidy(-p[1])];
    let mut pads = vec![];
    for p in f.each("pad") {
        let layers = p.get("layers");
        let on = |l: &str| layers.is_some_and(|s| s.has(l));
        let copper = on("F.Cu") || on("*.Cu") || on("F&B.Cu");
        let (kind, form) = (p.at(2), p.at(3));
        let bare = kind == "np_thru_hole";
        let through = bare || kind == "thru_hole";
        if !through && !copper {
            // A window in the paste or the mask has no copper of its own.
            note(if on("B.Cu") {
                "Pads on the back were left out."
            } else {
                "Extra openings in the paste or the mask were left out."
            });
            continue;
        }
        let place = p.get("at");
        let turn = place.map_or(0.0, |a| a.num(3));
        let mut at = p.point("at").unwrap_or_default();
        let size = p.point("size").unwrap_or_default().map(f64::abs);
        let drill = p.get("drill");
        let mut slot = [0.0; 2];
        let mut hole = 0.0;
        if let Some(d) = drill.filter(|_| through) {
            if d.at(1) == "oval" {
                let h = d.num(3);
                slot = [d.num(2), if h > 0.0 { h } else { d.num(2) }];
                hole = slot[0].min(slot[1]);
                if slot[0] == slot[1] {
                    slot = [0.0; 2];
                }
            } else {
                hole = d.num(1);
            }
        }
        if let Some(o) = drill
            .and_then(|d| d.point("offset"))
            .filter(|o| *o != [0.0; 2])
        {
            if through {
                note("Some pads stand to one side of their hole; here the hole is in the middle.");
            } else {
                // Without a hole it only moves the copper, turned with the pad.
                let (s, c) = turn.to_radians().sin_cos();
                at = [at[0] + o[0] * c + o[1] * s, at[1] - o[0] * s + o[1] * c];
            }
        }
        let short = size[0].min(size[1]);
        let round = match form {
            "circle" | "oval" => short / 2.0,
            "roundrect" => short * p.get("roundrect_rratio").map_or(0.25, |r| r.num(1)),
            "custom" | "trapezoid" => {
                note("Pads of a special shape are drawn as the rectangle at their middle.");
                0.0
            }
            _ => 0.0,
        };
        if size[0] <= 0.0 || size[1] <= 0.0 || (through && hole <= 0.0) {
            return Err(format!("Pad \"{}\" has no size or no hole.", p.at(1)));
        }
        pads.push(Pad {
            pin: if bare { String::new() } else { p.at(1).into() },
            at: up(at),
            size: size.map(tidy),
            turn: tidy(turn.rem_euclid(360.0)),
            round: tidy(round.min(short / 2.0)),
            drill: tidy(hole),
            slot: slot.map(tidy),
            bare,
        });
    }
    if pads.is_empty() {
        return Err("There are no pads in this footprint.".into());
    }
    let on_layer = |layers: &[&str]| -> Vec<Vec<P>> {
        let mut out = vec![];
        for s in f.list() {
            let Some(kind) = s.head().strip_prefix("fp_") else {
                continue;
            };
            if s.get("layer").is_some_and(|l| layers.contains(&l.at(1))) {
                let l: Vec<P> = shape(s, kind).into_iter().map(up).collect();
                if l.len() > 1 {
                    out.push(l);
                }
            }
        }
        out
    };
    let span = |all: &[Vec<P>]| -> Option<[f64; 4]> {
        all.iter().flatten().fold(None, |b, p| {
            let b = b.unwrap_or([p[0], p[1], p[0], p[1]]);
            Some([
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ])
        })
    };
    let silk = on_layer(&["F.SilkS", "F.Silkscreen"]);
    let bodies = on_layer(&["F.Fab"]);
    let rooms = on_layer(&["F.CrtYd", "F.Courtyard"]);
    let around: Vec<Vec<P>> = (pads.iter().map(super::lands::bounds))
        .map(|b| vec![[b[0], b[1]], [b[2], b[3]]])
        .collect();
    let copper = span(&around).unwrap_or_default();
    let body = span(&bodies);
    let mut room = span(&rooms).unwrap_or_else(|| {
        note("It does not say how much room it needs, so 0.25 mm round it was taken.");
        let b = body.unwrap_or(copper);
        [
            copper[0].min(b[0]) - 0.25,
            copper[1].min(b[1]) - 0.25,
            copper[2].max(b[2]) + 0.25,
            copper[3].max(b[3]) + 0.25,
        ]
    });
    // About the middle of the body, as the rest of the library is.
    let b = body.unwrap_or(copper);
    let mid = [tidy((b[0] + b[2]) / 2.0), tidy((b[1] + b[3]) / 2.0)];
    let shift = |p: &mut P| *p = [tidy(p[0] - mid[0]), tidy(p[1] - mid[1])];
    pads.iter_mut().for_each(|p| shift(&mut p.at));
    let mut silk = silk;
    silk.iter_mut().flatten().for_each(shift);
    for (k, v) in room.iter_mut().enumerate() {
        *v = tidy(*v - mid[k % 2]);
    }
    let high = (f.each("property"))
        .find(|p| ["height", "max height"].contains(&p.at(1).to_lowercase().as_str()))
        .and_then(|p| {
            p.at(2)
                .trim()
                .trim_end_matches("mm")
                .trim()
                .parse::<f64>()
                .ok()
        })
        .filter(|h| (0.0..200.0).contains(h));
    if high.is_none() {
        note("KiCad's file does not say how tall it is; 1 mm was taken.");
    }
    let name = f.at(1).rsplit(':').next().unwrap_or("").trim().to_string();
    if name.is_empty() {
        return Err("The footprint has no name.".into());
    }
    let done = Footprint {
        name,
        pads,
        silk,
        court: vec![
            [room[0], room[1]],
            [room[2], room[1]],
            [room[2], room[3]],
            [room[0], room[3]],
        ],
        body: [tidy(b[2] - b[0]), tidy(b[3] - b[1]), high.unwrap_or(1.0)],
    };
    Ok((done, notes))
}

// ---------------------------------------------------------------- symbols

/// Read every symbol in a `.kicad_sym` file.
pub fn symbols(text: &str) -> Result<(Vec<Symbol>, Vec<String>), String> {
    let lib = parse(text)?;
    if lib.head() != "kicad_symbol_lib" {
        return Err("This is not a KiCad symbol library (a .kicad_sym file).".into());
    }
    let mut notes = vec![];
    let all: Vec<&S> = lib.each("symbol").collect();
    let mut out = vec![];
    for s in &all {
        // One that builds on another has only its own words; the drawing is the other's.
        let mut base = *s;
        for _ in 0..8 {
            let Some(e) = base.get("extends") else { break };
            match all.iter().find(|b| b.at(1) == e.at(1)) {
                Some(b) => base = b,
                None => break,
            }
        }
        match one(s, base, &mut notes) {
            Ok(done) => out.push(done),
            Err(why) => notes.push(why),
        }
    }
    if out.is_empty() {
        return Err(notes
            .pop()
            .unwrap_or("There are no symbols in this file.".into()));
    }
    Ok((out, notes))
}

fn one(s: &S, base: &S, notes: &mut Vec<String>) -> Result<Symbol, String> {
    let name = s.at(1).rsplit(':').next().unwrap_or("").to_string();
    let property = |key: &str| {
        let find = |s: &S| {
            (s.each("property").find(|p| p.at(1) == key))
                .map(|p| p.at(2).to_string())
                .filter(|v| !v.is_empty() && v != "~")
        };
        find(s).or_else(|| find(base)).unwrap_or_default()
    };
    let mut done = Symbol {
        kind: name.clone(),
        label: property("Description"),
        prefix: property("Reference").trim_start_matches('#').into(),
        ..Symbol::default()
    };
    if done.label.is_empty() {
        done.label = name.clone();
    }
    let land = property("Footprint");
    if !land.is_empty() {
        done.footprints
            .push(land.rsplit(':').next().unwrap_or("").into());
    }
    // The pieces of one chip lie over each other in the file: set them side by side.
    let mut pieces: std::collections::BTreeMap<usize, Symbol> = Default::default();
    for part in base.each("symbol") {
        // "NAME_unit_style": the first style only; the second is the other way
        // to draw the same gate. Unit 0 belongs to all.
        let mut ends = part
            .at(1)
            .rsplit('_')
            .map(|v| v.parse::<usize>().unwrap_or(0));
        let (style, unit) = (ends.next().unwrap_or(0), ends.next().unwrap_or(0));
        if style > 1 {
            continue;
        }
        let here = pieces.entry(unit).or_default();
        for d in part.list() {
            match d.head() {
                "pin" => {
                    let p = pin(d);
                    let long = d.get("length").map_or(0.0, |l| l.num(1));
                    let (s, c) = p.turn.to_radians().sin_cos();
                    let inner = [tidy(p.at[0] - long * c), tidy(p.at[1] - long * s)];
                    if long > 0.0 {
                        here.lines.push(vec![p.at, inner]);
                    }
                    here.pins.push(p);
                }
                "circle" => {
                    let c = d.point("center").unwrap_or_default();
                    here.circles
                        .push((c, d.get("radius").map_or(0.0, |r| r.num(1))));
                }
                "polyline" => here.lines.push(points(d)),
                kind @ ("rectangle" | "arc") => here.lines.push(shape(d, kind)),
                _ => {}
            }
        }
    }
    let common = pieces.remove(&0).unwrap_or_default();
    if pieces.is_empty() {
        pieces.insert(1, Symbol::default());
    }
    let count = pieces.len();
    let mut next: Option<f64> = None;
    for (_, mut piece) in pieces {
        piece.lines.extend(common.lines.iter().cloned());
        piece.circles.extend(common.circles.iter().cloned());
        piece.pins.extend(common.pins.iter().cloned());
        let edge = |far: fn(f64, f64) -> f64, from: f64, side: f64| {
            let rims = piece.circles.iter().map(|c| c.0[0] + side * c.1);
            (piece.lines.iter().flatten().map(|p| p[0]))
                .chain(piece.pins.iter().map(|p| p.at[0]))
                .chain(rims)
                .fold(from, far)
        };
        let (l, r) = (
            edge(f64::min, f64::MAX, -1.0),
            edge(f64::max, f64::MIN, 1.0),
        );
        if l > r {
            continue;
        }
        let by = next.map_or(0.0, |n| ((n + 2.54 - l) / 2.54).ceil() * 2.54);
        next = Some(r + by);
        piece
            .pins
            .iter_mut()
            .for_each(|p| p.at[0] = tidy(p.at[0] + by));
        piece
            .lines
            .iter_mut()
            .flatten()
            .for_each(|p| p[0] = tidy(p[0] + by));
        piece
            .circles
            .iter_mut()
            .for_each(|c| c.0[0] = tidy(c.0[0] + by));
        done.pins.extend(piece.pins);
        done.lines.extend(piece.lines);
        done.circles.extend(piece.circles);
    }
    if count > 1 {
        notes.push(format!(
            "\"{name}\" is drawn in {count} pieces; here they stand side by side as one."
        ));
    }
    done.lines.retain(|l| l.len() > 1);
    // Several pins with one number stand on one spot, such as grounds. Keep one of each.
    let mut seen = vec![];
    done.pins.retain(|p| {
        let new = !seen.contains(&p.pin);
        seen.push(p.pin.clone());
        new
    });
    if done.pins.is_empty() {
        return Err(format!("\"{name}\" has no pins."));
    }
    let off = |v: f64| (v / 2.54 - (v / 2.54).round()).abs() > 1e-3;
    if done.pins.iter().any(|p| p.at.iter().any(|v| off(*v))) {
        let whole = |v: f64| (v / 1.27 - (v / 1.27).round()).abs() < 1e-3;
        // Many symbols stand half a step off as a whole: move those over.
        let half = |k: usize| done.pins.iter().all(|p| off(p.at[k]) && whole(p.at[k]));
        let by = [0, 1].map(|k| if half(k) { 1.27 } else { 0.0 });
        let shift = |p: &mut P| *p = [tidy(p[0] + by[0]), tidy(p[1] + by[1])];
        done.pins.iter_mut().for_each(|p| shift(&mut p.at));
        done.lines.iter_mut().flatten().for_each(shift);
        done.circles.iter_mut().for_each(|c| shift(&mut c.0));
        if done.pins.iter().any(|p| p.at.iter().any(|v| off(*v))) {
            notes.push(format!(
                "Some pins of \"{name}\" are not on the 2.54 mm grid."
            ));
        }
    }
    Ok(done)
}

fn pin(d: &S) -> SymbolPin {
    let at = d.point("at").unwrap_or_default();
    let turn = d.get("at").map_or(0.0, |a| a.num(3));
    let name = d.get("name").map_or("", |n| n.at(1));
    SymbolPin {
        pin: d.get("number").map_or("", |n| n.at(1)).into(),
        name: if name == "~" {
            String::new()
        } else {
            name.into()
        },
        at,
        // KiCad's angle runs from the end into the symbol; ours leaves it.
        turn: (turn + 180.0).rem_euclid(360.0),
        does: match d.at(1) {
            "input" => PinKind::Input,
            "output" => PinKind::Output,
            "bidirectional" | "tri_state" => PinKind::Both,
            "open_collector" | "open_emitter" => PinKind::OpenDrain,
            "power_in" => PinKind::PowerIn,
            "power_out" => PinKind::PowerOut,
            "no_connect" => PinKind::Unused,
            _ => PinKind::Passive,
        },
    }
}
