//! A circuit in few words: what an agent reads and writes of one, and what
//! Tessel answers. One line says one thing, and only what is said changes.
use super::library::{Footprint, Symbol};
use super::{Class, Design, Net, P, Part, Pin, Place, Text, Zone};
use crate::raster::Image;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Circuits to start from: name, what it is, and all of it.
pub const STARTERS: [(&str, &str, &str); 3] = [
    (
        "LED blinker",
        "A 555 timer that blinks an LED about once a second, from 5 V.",
        include_str!("starters/blinker.txt"),
    ),
    (
        "5 V regulator board",
        "Makes a steady 5 V from 7 to 12 V, for up to a few hundred milliamps.",
        include_str!("starters/regulator.txt"),
    ),
    (
        "Microcontroller board",
        "An ATmega328P with its crystal, a light, and pins to program and talk to it.",
        include_str!("starters/microcontroller.txt"),
    ),
];

/// What the window asks: the starting circuits, or one read from its text.
pub fn call(d: &Design, a: &Value) -> Result<Value, String> {
    match a["do"].as_str().unwrap_or("") {
        "starters" => Ok(json!(
            STARTERS.map(|(name, about, _)| json!({"name": name, "about": about}))
        )),
        "starter" => {
            let one = STARTERS.iter().find(|s| a["name"] == s.0);
            read(
                &Design::default(),
                one.ok_or("There is no such circuit.")?.2,
            )
            .map(|r| json!(r.0))
        }
        "read" => {
            let (design, notes) = read(d, a["text"].as_str().unwrap_or(""))?;
            Ok(json!({"design": design, "notes": notes}))
        }
        "write" => Ok(json!(write(d))),
        x => Err(format!("There is no \"{x}\" here.")),
    }
}

// ---- Words ----

/// The words of a line: "10u 25V" in quotes is one, and # starts a remark.
fn words(line: &str) -> Vec<String> {
    let (mut out, mut now, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            '#' if !quoted && now.is_empty() => break,
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut now));
                }
                any = false;
            }
            c => {
                now.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(now);
    }
    out
}
fn quote(s: &str) -> String {
    if s.is_empty() || s.contains(|c: char| c.is_whitespace() || c == '#') {
        format!("\"{}\"", s.replace('"', "'"))
    } else {
        s.replace('"', "'")
    }
}
fn number(s: &str) -> Result<f64, String> {
    (s.trim_end_matches("mm").parse::<f64>().ok())
        .filter(|v| v.is_finite() && v.abs() < 10_000.0)
        .ok_or(format!("\"{s}\" is not a number"))
}
fn point(s: &str) -> Result<P, String> {
    let (x, y) = s
        .split_once(',')
        .ok_or(format!("\"{s}\" is not a place: write x,y"))?;
    Ok([number(x)?, number(y)?])
}
fn neat(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    format!("{}", if v == 0.0 { 0.0 } else { v })
}
/// "turn 90 back" as pairs: a word that takes a number, or stands alone.
fn after<'a>(l: &'a [String], word: &str) -> Option<&'a String> {
    l.iter().position(|w| w == word).and_then(|i| l.get(i + 1))
}
fn size(l: &[String], word: &str) -> Result<Option<f64>, String> {
    if !l.iter().any(|w| w == word) {
        return Ok(None);
    }
    let v = after(l, word).ok_or(format!("{word} needs a number"))?;
    number(v).map(Some)
}

// ---- Shapes ----

fn ring(at: P, r: f64) -> Vec<P> {
    (0..24)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 24.0;
            [at[0] + r * a.cos(), at[1] + r * a.sin()]
        })
        .collect()
}
/// The middle and size across of an outline that is round.
fn round(l: &[P]) -> Option<(P, f64)> {
    if l.len() < 12 {
        return None;
    }
    let n = l.len() as f64;
    let mid = [0, 1].map(|k| l.iter().map(|p| p[k]).sum::<f64>() / n);
    let far: Vec<f64> = l
        .iter()
        .map(|p| (p[0] - mid[0]).hypot(p[1] - mid[1]))
        .collect();
    let r = far.iter().sum::<f64>() / n;
    far.iter()
        .all(|f| (f - r).abs() < 0.02 * r + 0.01)
        .then_some((mid, r * 2.0))
}
fn sheet(w: f64, h: f64, r: f64) -> Vec<P> {
    let r = r.clamp(0.0, w.min(h) / 2.0);
    if r < 1e-6 {
        return vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    }
    let corners = [
        ([w - r, r], 270.0),
        ([w - r, h - r], 0.0),
        ([r, h - r], 90.0),
        ([r, r], 180.0),
    ];
    let mut out = Vec::new();
    for (c, from) in corners {
        for i in 0..=6 {
            let a = (from + 15.0 * f64::from(i)).to_radians();
            out.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
        }
    }
    out
}
fn box_of(l: &[P]) -> (P, P) {
    l.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), p| {
        (
            [a[0].min(p[0]), a[1].min(p[1])],
            [b[0].max(p[0]), b[1].max(p[1])],
        )
    })
}
/// The corner radius when the edge is an upright rectangle at 0,0.
fn plain_sheet(l: &[P]) -> Option<(f64, f64, f64)> {
    let (lo, hi) = box_of(l);
    if l.len() < 4 || lo.iter().any(|v| v.abs() > 1e-6) {
        return None;
    }
    // The lowest point farthest left on the bottom edge tells the radius.
    let low = l.iter().filter(|p| p[1].abs() < 1e-6).map(|p| p[0]);
    let r = low.fold(f64::MAX, f64::min);
    let same = sheet(hi[0], hi[1], r);
    let on = |p: &P| same.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 0.01);
    (same.len() == l.len() && l.iter().all(on)).then_some((hi[0], hi[1], r))
}

// ---- Writing ----

/// All of a circuit that an agent works with, as it would write it itself.
pub fn write(d: &Design) -> String {
    let mut s = String::new();
    let mut line = |t: String| {
        s += &t;
        s.push('\n');
    };
    if !d.name.is_empty() {
        line(format!("name {}", d.name));
    }
    let b = &d.board;
    if let Some(edge) = b.outline.first() {
        let (lo, hi) = box_of(edge);
        let more = format!(
            " layers {} thick {} copper {}",
            b.layers,
            neat(b.thickness),
            neat(b.copper)
        );
        line(match plain_sheet(edge) {
            Some((w, h, r)) => {
                format!("board {} x {} round {}{more}", neat(w), neat(h), neat(r))
            }
            None => format!(
                "# The board has an outline of its own, from {},{} to {},{}{more}. It stays when you send no board line.",
                neat(lo[0]),
                neat(lo[1]),
                neat(hi[0]),
                neat(hi[1])
            ),
        });
        let mut holes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (at, across) in b.outline[1..].iter().filter_map(|h| round(h)) {
            let l = holes.entry(neat((across * 100.0).round() / 100.0));
            l.or_default()
                .push(format!("{},{}", neat(at[0]), neat(at[1])));
        }
        for (across, at) in holes {
            line(format!("holes {across} at {}", at.join(" ")));
        }
    }
    let r = &d.rules;
    line(format!(
        "rules clearance {} track {} drill {} via {} edge {}",
        r.clearance, r.track, r.drill, r.via, r.edge
    ));
    for (name, c) in &r.classes {
        let all = [
            ("track", c.track),
            ("clearance", c.clearance),
            ("amps", c.amps),
            ("ohms", c.ohms),
        ];
        let all = all
            .iter()
            .filter_map(|(k, v)| v.map(|v| format!(" {k} {}", neat(v))));
        line(format!("class {}{}", quote(name), all.collect::<String>()));
    }
    for p in &d.parts {
        let mut t = format!(
            "{} {} {} {}",
            quote(&p.name),
            quote(&p.kind),
            quote(&p.value),
            quote(&p.footprint)
        );
        for (k, v) in &p.fields {
            t += &format!(" {}={}", k.replace([' ', '='], "_"), quote(v));
        }
        if p.skip && p.kind != "sim_source" {
            t += " not_fitted=yes";
        }
        line(t);
    }
    let names: BTreeMap<u32, &str> = d.parts.iter().map(|p| (p.id, p.name.as_str())).collect();
    for n in &d.nets {
        let class = if n.class.is_empty() {
            String::new()
        } else {
            format!(" class {}", quote(&n.class))
        };
        let pins = n.pins.iter().map(|p| {
            format!(
                " {}.{}",
                names.get(&p.part).copied().unwrap_or("?"),
                called(d, p)
            )
        });
        line(format!(
            "net {}{class}:{}",
            quote(&n.name),
            pins.collect::<String>()
        ));
    }
    for (p, at) in d.parts.iter().filter_map(|p| Some((p, p.place.as_ref()?))) {
        line(format!(
            "place {} {},{}{}{}{}",
            quote(&p.name),
            neat(at.at[0]),
            neat(at.at[1]),
            if at.turn == 0.0 {
                String::new()
            } else {
                format!(" turn {}", neat(at.turn))
            },
            if at.back { " back" } else { "" },
            if at.fixed {
                " # held by the person"
            } else {
                ""
            }
        ));
    }
    for z in &b.zones {
        let side = match z.layer {
            0 => "front".into(),
            l if l + 1 == b.layers => "back".into(),
            l => l.to_string(),
        };
        line(format!("fill {} {side}", quote(&z.net)));
    }
    if !b.tracks.is_empty() {
        line(format!(
            "# {} tracks and {} vias are drawn.",
            b.tracks.len(),
            b.vias.len()
        ));
    }
    s
}
/// What one circuit has that another does not, as lines.
pub fn news(old: &Design, new: &Design) -> String {
    let (was, now) = (write(old), write(new));
    let was: BTreeSet<&str> = was.lines().collect();
    let l = now
        .lines()
        .filter(|l| !l.starts_with('#') && !was.contains(l));
    let mut l: Vec<String> = l.map(String::from).collect();
    let gone = |p: &&Part| !new.parts.iter().any(|n| n.name == p.name);
    l.extend((old.parts.iter().filter(gone)).map(|p| format!("remove {}", quote(&p.name))));
    let gone = |n: &&Net| !new.nets.iter().any(|x| x.name == n.name);
    l.extend((old.nets.iter().filter(gone)).map(|n| format!("remove net {}", quote(&n.name))));
    l.join("\n")
}
/// A pin by its number, with its name when that says more.
fn called(d: &Design, p: &Pin) -> String {
    let kind = d.parts.iter().find(|x| x.id == p.part).map(|x| &x.kind);
    let symbol = kind.and_then(|k| d.symbol(k));
    let pins = symbol.map(|s| s.pins).unwrap_or_default();
    let one = pins.iter().find(|x| x.pin == p.pin);
    // A name that several pins share would say all of them.
    match one.filter(|o| pins.iter().filter(|x| x.name == o.name).count() == 1) {
        Some(o) if !o.name.is_empty() && !o.name.contains(char::is_whitespace) => o.name.clone(),
        _ => p.pin.clone(),
    }
}

// ---- Reading ----

/// Whether the library of components is there to be asked.
fn library() -> bool {
    super::library::symbol("resistor").is_some()
}
fn is_name(s: &str) -> bool {
    let end = s.trim_end_matches(|c: char| c.is_ascii_digit());
    end.len() < s.len() && !end.is_empty() && end.chars().all(|c| c.is_ascii_alphabetic())
}

/// Puts what the lines say into a design. All that is wrong is told at once,
/// and then nothing is changed. Also gives what to know of what was done.
pub fn read(old: &Design, text: &str) -> Result<(Design, Vec<String>), String> {
    let mut d = old.clone();
    if d.sheets.is_empty() {
        d.sheets.push(super::Sheet {
            name: "Main".into(),
            ..Default::default()
        });
    }
    let (mut bad, mut notes, mut later) = (Vec::new(), Vec::new(), Vec::new());
    // Parts first, then what speaks of them, so that the order does not matter.
    for (i, l) in text.lines().enumerate() {
        let w = words(l);
        let Some(first) = w.first() else { continue };
        if matches!(
            first.as_str(),
            "net" | "join" | "place" | "fill" | "holes" | "text"
        ) {
            later.push((i, l, w));
        } else if let Err(e) = begin(&mut d, &w, l, &mut notes) {
            bad.push(format!("Line {}: {e}.", i + 1));
        }
    }
    for (i, l, w) in later {
        if let Err(e) = join(&mut d, &w, l) {
            bad.push(format!("Line {}: {e}.", i + 1));
        }
    }
    if !bad.is_empty() {
        let more = bad.len().saturating_sub(12);
        bad.truncate(12);
        if more > 0 {
            bad.push(format!("And {more} more."));
        }
        return Err(bad.join("\n"));
    }
    d.nets.retain(|n| !n.pins.is_empty());
    clean(old, &mut d);
    carry(&mut d);
    Ok((d, notes))
}
/// Copies the person's own symbols and footprints that the parts use into the
/// design, so that it draws on another computer too.
fn carry(d: &mut Design) {
    let own = super::library::call(d, &json!({"do": "own"}), &AtomicBool::new(false));
    let Ok(own) = own else { return };
    let symbols: Vec<Symbol> = serde_json::from_value(own["symbols"].clone()).unwrap_or_default();
    let prints: Vec<Footprint> =
        serde_json::from_value(own["footprints"].clone()).unwrap_or_default();
    for s in symbols {
        let used = d.parts.iter().any(|p| p.kind == s.kind);
        if used && d.symbols.iter().all(|x| x.kind != s.kind) {
            d.symbols.push(s);
        }
    }
    for f in prints {
        let used = d.parts.iter().any(|p| p.footprint == f.name);
        if used && d.footprints.iter().all(|x| x.name != f.name) {
            d.footprints.push(f);
        }
    }
}

/// The lines that stand by themselves: the board, the rules, parts and what goes.
fn begin(d: &mut Design, w: &[String], l: &str, notes: &mut Vec<String>) -> Result<(), String> {
    match w[0].as_str() {
        "name" => d.name = l.trim()[4..].trim().trim_matches('"').into(),
        "board" => {
            let flat = w[1..].join(" ").replace(['x', '×'], " ");
            let mut n = flat.split_whitespace();
            let mut next = || number(n.next().ok_or("write board WIDTH x HEIGHT")?);
            let (x, y) = (next()?, next()?);
            if x.min(y) < 1.0 || x.max(y) > 1000.0 {
                return Err("a board is 1 to 1000 mm on a side".into());
            }
            let b = &mut d.board;
            let was = b.outline.first().and_then(|e| plain_sheet(e));
            let r = size(w, "round")?.unwrap_or(was.map_or(0.0, |w| w.2));
            let holes = b.outline.drain(..).skip(1).collect::<Vec<_>>();
            b.outline = vec![sheet(x, y, r)];
            b.outline.extend(holes);
            if let Some(n) = size(w, "layers")? {
                if ![1.0, 2.0, 4.0, 6.0, 8.0].contains(&n) {
                    return Err("a board has 1, 2, 4, 6 or 8 layers".into());
                }
                b.layers = n as u8;
            }
            b.thickness = size(w, "thick")?.unwrap_or(b.thickness).clamp(0.2, 10.0);
            b.copper = size(w, "copper")?.unwrap_or(b.copper).clamp(0.005, 0.5);
        }
        "rules" => {
            let r = &mut d.rules;
            for (k, v) in [
                ("clearance", &mut r.clearance),
                ("track", &mut r.track),
                ("drill", &mut r.drill),
                ("via", &mut r.via),
                ("edge", &mut r.edge),
            ] {
                if let Some(n) = size(w, k)? {
                    if n <= 0.0 {
                        return Err(format!("{k} is more than 0"));
                    }
                    *v = n;
                }
            }
        }
        "class" => {
            let name = w.get(1).ok_or("a class needs a name")?;
            let c = Class {
                track: size(w, "track")?,
                clearance: size(w, "clearance")?,
                amps: size(w, "amps")?,
                ohms: size(w, "ohms")?,
            };
            d.rules.classes.insert(name.clone(), c);
        }
        "remove" => match w.get(1).map(String::as_str) {
            Some("net") => {
                for n in &w[2..] {
                    let i = d.nets.iter().position(|x| x.name == *n);
                    d.nets.remove(i.ok_or(format!("there is no net {n}"))?);
                }
            }
            Some("fill") => {
                for n in &w[2..] {
                    d.board.zones.retain(|z| z.net != *n);
                }
            }
            _ => {
                for n in &w[1..] {
                    let i = d.parts.iter().position(|x| x.name == *n);
                    let p = d.parts.remove(i.ok_or(format!("there is no part {n}"))?);
                    for n in &mut d.nets {
                        n.pins.retain(|x| x.part != p.id);
                    }
                }
            }
        },
        name if is_name(name) => part(d, w, notes)?,
        x => {
            return Err(format!(
                "\"{x}\" is neither a part's name, such as R1, nor a word this format has"
            ));
        }
    }
    Ok(())
}

fn part(d: &mut Design, w: &[String], notes: &mut Vec<String>) -> Result<(), String> {
    let (said, fields): (Vec<_>, Vec<_>) = w[1..]
        .iter()
        .partition(|x| x.split_once('=').is_none_or(|(k, _)| !field(k)));
    let kind = said
        .first()
        .ok_or("a part is NAME KIND VALUE FOOTPRINT")?
        .to_string();
    let symbol = d.symbol(&kind);
    if library() && symbol.is_none() && kind != "sim_source" {
        return Err(format!(
            "there is no kind of part called \"{kind}\". Find the right one with a ```parts block"
        ));
    }
    let old = d.parts.iter().position(|p| p.name == w[0]);
    let id = d.parts.iter().map(|p| p.id);
    let pins = d.nets.iter().flat_map(|n| n.pins.iter().map(|p| p.part));
    let id = id.chain(pins).max().unwrap_or(0) + 1;
    let mut p = old.map_or_else(
        || Part {
            id,
            name: w[0].clone(),
            ..Default::default()
        },
        |i| d.parts[i].clone(),
    );
    if p.kind != kind {
        // Another symbol: it stands elsewhere, and its old case says nothing.
        (p.symbol, p.footprint) = (None, String::new());
    }
    p.kind = kind;
    if let Some(v) = said.get(1) {
        p.value = v.to_string();
    }
    if let Some(f) = said.get(2).filter(|f| !f.is_empty()) {
        if library() && d.footprint(f).is_none() {
            let has = symbol.as_ref().map(|s| s.footprints.join(", "));
            return Err(format!(
                "there is no footprint \"{f}\". {} comes in {}",
                p.kind,
                has.unwrap_or_default()
            ));
        }
        p.footprint = f.to_string();
    }
    if p.footprint.is_empty()
        && let Some(f) = symbol.as_ref().and_then(|s| s.footprints.first())
    {
        p.footprint.clone_from(f);
        notes.push(format!("{} got the usual footprint, {f}.", p.name));
    }
    if let Some(extra) = said.get(3) {
        return Err(format!(
            "\"{extra}\" is one word too many. Put a value of several words in quotes"
        ));
    }
    p.skip = p.kind == "sim_source";
    for f in fields {
        let (k, v) = f.split_once('=').unwrap_or_default();
        match (k, v) {
            ("not_fitted", v) => p.skip = v == "yes",
            (k, "") => drop(p.fields.remove(k)),
            (k, v) => drop(p.fields.insert(k.into(), v.into())),
        }
    }
    match old {
        Some(i) => d.parts[i] = p,
        None => d.parts.push(p),
    }
    Ok(())
}
fn field(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// "U1.GND" as the pins it means: every pin of that name.
fn pins(d: &Design, said: &str) -> Result<Vec<Pin>, String> {
    let (name, pin) = said
        .split_once('.')
        .ok_or(format!("\"{said}\" is not a pin: write U1.VCC or U1.8"))?;
    let p = d.parts.iter().find(|p| p.name == name);
    let p = p.ok_or(format!("there is no part {name}"))?;
    let one = |pin: &str| Pin {
        part: p.id,
        pin: pin.into(),
    };
    let Some(Symbol { pins, .. }) = d.symbol(&p.kind) else {
        return Ok(vec![one(pin)]);
    };
    if pins.iter().any(|x| x.pin == pin) {
        return Ok(vec![one(pin)]);
    }
    let l: Vec<Pin> = pins
        .iter()
        .filter(|x| x.name.eq_ignore_ascii_case(pin))
        .map(|x| one(&x.pin))
        .collect();
    if l.is_empty() {
        return Err(format!("{name} has no pin {pin}. It has {}", listed(&pins)));
    }
    Ok(l)
}
fn listed(pins: &[super::library::SymbolPin]) -> String {
    let l = pins.iter().take(64).map(|p| {
        if p.name.is_empty() || p.name == p.pin {
            p.pin.clone()
        } else {
            format!("{} {}", p.pin, p.name)
        }
    });
    l.collect::<Vec<_>>().join(", ")
}

/// The lines that speak of parts and of the board.
fn join(d: &mut Design, w: &[String], l: &str) -> Result<(), String> {
    match w[0].as_str() {
        k @ ("net" | "join") => {
            let (head, tail) = l.split_once(':').ok_or("write net NAME: U1.VCC C1.1")?;
            let head = words(head);
            let name = head.get(1).ok_or("a net needs a name")?.clone();
            let class = after(&head, "class").cloned();
            if let Some(c) = &class
                && !d.rules.classes.contains_key(c)
            {
                return Err(format!("there is no class {c}: add a class line for it"));
            }
            let mut all = Vec::new();
            for p in words(tail).iter().flat_map(|p| p.split(',')) {
                if !p.is_empty() {
                    all.extend(pins(d, p)?);
                }
            }
            // A pin is in one net only: the last to name it has it.
            for n in &mut d.nets {
                n.pins.retain(|p| !all.contains(p));
            }
            let i = d.nets.iter().position(|n| n.name == name);
            let i = i.unwrap_or_else(|| {
                d.nets.push(Net {
                    name,
                    ..Default::default()
                });
                d.nets.len() - 1
            });
            let n = &mut d.nets[i];
            if let Some(c) = class {
                n.class = c;
            }
            if k == "net" {
                n.pins.clear();
            }
            for p in all {
                if !n.pins.contains(&p) {
                    n.pins.push(p);
                }
            }
        }
        "place" => {
            let name = w.get(1).ok_or("write place NAME x,y")?;
            let at = point(w.get(2).ok_or("write place NAME x,y")?)?;
            let p = d.parts.iter_mut().find(|p| p.name == *name);
            let p = p.ok_or(format!("there is no part {name}"))?;
            if p.place.as_ref().is_some_and(|x| x.fixed && x.at != at) {
                return Err(format!(
                    "the person holds {name} in its place, so it cannot be moved"
                ));
            }
            p.place = Some(Place {
                at,
                turn: size(w, "turn")?.unwrap_or(0.0).rem_euclid(360.0),
                back: w.iter().any(|x| x == "back"),
                fixed: p.place.as_ref().is_some_and(|x| x.fixed),
            });
        }
        "fill" => {
            let net = w.get(1).ok_or("write fill NET back")?.clone();
            let layer = match w.get(2).map(String::as_str) {
                Some("front") => 0,
                Some("back") => d.board.layers.saturating_sub(1),
                Some(n) => number(n)? as u8,
                None => return Err("say front or back".into()),
            };
            if layer >= d.board.layers {
                return Err(format!("this board has {} layers", d.board.layers));
            }
            if !d.nets.iter().any(|n| n.name == net) {
                return Err(format!("there is no net {net}"));
            }
            let edge = d.board.outline.first();
            let outline = edge.ok_or("the board needs a size first")?.clone();
            d.board.zones.retain(|z| z.net != net || z.layer != layer);
            d.board.zones.push(Zone {
                net,
                layer,
                outline,
            });
        }
        "holes" => {
            let across = number(w.get(1).ok_or("write holes 3.2 at 3,3 47,3")?)?;
            if d.board.outline.is_empty() {
                return Err("the board needs a size first".into());
            }
            if !(0.3..=100.0).contains(&across) {
                return Err("a hole is 0.3 to 100 mm across".into());
            }
            let same = |h: &Vec<P>| round(h).is_some_and(|r| (r.1 - across).abs() < 0.05);
            let mut at = 0;
            d.board.outline.retain(|h| {
                at += 1;
                at == 1 || !same(h)
            });
            for p in w[2..].iter().filter(|x| *x != "at") {
                d.board.outline.push(ring(point(p)?, across / 2.0));
            }
        }
        _ => {
            let at = point(after(w, "at").ok_or("write text \"words\" at 10,5")?)?;
            let t = Text {
                text: w[1].clone(),
                at,
                turn: size(w, "turn")?.unwrap_or(0.0),
                height: size(w, "high")?.unwrap_or(1.0),
                back: w.iter().any(|x| x == "back"),
            };
            d.board.texts.retain(|x| x.text != t.text);
            d.board.texts.push(t);
        }
    }
    Ok(())
}

/// Copper and wires that no longer say the truth go, but for what a person holds.
fn clean(old: &Design, d: &mut Design) {
    let part = |d: &Design, id: u32| {
        d.parts
            .iter()
            .find(|p| p.id == id)
            .map(|p| (p.footprint.clone(), p.place.clone()))
    };
    let (mut copper, mut wires) = (BTreeSet::new(), BTreeSet::new());
    for o in &old.nets {
        let n = d.nets.iter().find(|n| n.name == o.name);
        let set = |n: &Net| n.pins.iter().cloned().collect::<BTreeSet<_>>();
        if n.is_none_or(|n| set(n) != set(o)) {
            wires.insert(o.name.clone());
            copper.insert(o.name.clone());
        } else if n.is_some_and(|n| n.class != o.class)
            || o.pins.iter().any(|p| part(old, p.part) != part(d, p.part))
        {
            copper.insert(o.name.clone());
        }
    }
    let b = &mut d.board;
    b.tracks.retain(|t| t.fixed || !copper.contains(&t.net));
    b.vias.retain(|v| v.fixed || !copper.contains(&v.net));
    b.zones
        .retain(|z| z.net.is_empty() || d.nets.iter().any(|n| n.name == z.net));
    for s in &mut d.sheets {
        s.wires.retain(|w| !wires.contains(&w.net));
        let there = |l: &super::Label| d.nets.iter().any(|n| n.name == l.text);
        s.labels.retain(|l| !wires.contains(&l.text) || there(l));
    }
}

// ---- What Tessel answers ----

const GONE: &str = "is not here yet.";

/// What was found, the worst first.
fn found(v: &Value) -> String {
    let l: Vec<super::Finding> = serde_json::from_value(v["findings"].clone()).unwrap_or_default();
    if l.is_empty() {
        return "nothing found".into();
    }
    let (bad, rest): (Vec<_>, Vec<_>) = l.iter().partition(|f| f.bad);
    let mut s = format!("{} wrong, {} worth a look", bad.len(), rest.len());
    for f in bad.iter().chain(&rest).take(24) {
        s += &format!("\n- {}{}", if f.bad { "WRONG: " } else { "" }, f.says);
    }
    if l.len() > 24 {
        s += &format!("\n- and {} more", l.len() - 24);
    }
    s
}

/// The parts to buy: those alike in one line.
pub fn bill(d: &Design) -> String {
    let mut l: BTreeMap<(&str, &str, &str), Vec<&str>> = BTreeMap::new();
    for p in d.parts.iter().filter(|p| !p.skip) {
        l.entry((&p.kind, &p.value, &p.footprint))
            .or_default()
            .push(&p.name);
    }
    let l = l
        .iter()
        .map(|((k, v, f), names)| format!("{} x {k} {v} {f}: {}", names.len(), names.join(", ")));
    l.collect::<Vec<_>>().join("\n")
}

/// Asks one of the other areas. Ok(None) when this Tessel does not have it.
fn ask(area: &str, what: &str, d: &Design, stop: &AtomicBool) -> Result<Option<Value>, String> {
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    match super::call(&json!({"area": area, "do": what, "design": d}), stop) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.ends_with(GONE) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Puts an agent's lines into the circuit, then checks it, places what has no
/// place yet, draws the copper and checks that. Nothing the person holds moves.
/// Gives the design, what to tell of it, and whether there is a picture.
pub fn work(
    now: &Design,
    text: &str,
    picture: &Path,
    stop: &AtomicBool,
) -> Result<(Design, String, bool), String> {
    let (mut d, notes) = read(now, text)?;
    let mut s = format!(
        "{} parts, {} nets.",
        d.parts.iter().filter(|p| p.kind != "sim_source").count(),
        d.nets.len()
    );
    for n in notes {
        s += &format!("\n{n}");
    }
    s += &format!("\nPARTS LIST\n{}", bill(&d));
    if !library() {
        s += "\nThe library of components is not in this Tessel yet: kinds, footprints and pin names were taken as you wrote them and not checked.";
    }
    let mut say =
        |head: &str, r: Result<Option<Value>, String>, told: &dyn Fn(&Value) -> String| {
            let (t, v) = match r {
                Ok(Some(v)) => (told(&v), Some(v)),
                Ok(None) => (
                    "NOT DONE: this Tessel cannot do it yet. Say so, and do not claim it".into(),
                    None,
                ),
                Err(e) => (format!("could not be done. {e}"), None),
            };
            s += &format!("\n{head}: {t}");
            v
        };
    say("CIRCUIT CHECK", ask("check", "circuit", &d, stop), &found);
    if d.board.outline.is_empty() {
        say(
            "BOARD",
            Err("It has no size yet, so nothing was placed or drawn. Send a board line".into()),
            &found,
        );
    } else {
        let says = |v: &Value| v["says"].as_str().unwrap_or("done").to_string();
        let made = |v: Option<Value>| {
            v.and_then(|v| serde_json::from_value::<Design>(v["design"].clone()).ok())
        };
        let open =
            |p: &Part| p.place.is_none() && !p.footprint.is_empty() && p.kind != "sim_source";
        if d.parts.iter().any(open) {
            // What stands already stays where it is while the rest finds its place.
            let mut held = d.clone();
            let loose: BTreeSet<u32> = (held.parts.iter_mut())
                .filter_map(|p| {
                    let at = p.place.as_mut().filter(|a| !a.fixed)?;
                    at.fixed = true;
                    Some(p.id)
                })
                .collect();
            let r = ask("route", "place", &held, stop);
            if let Some(mut n) = made(say("PLACING", r, &says)) {
                for p in n.parts.iter_mut().filter(|p| loose.contains(&p.id)) {
                    if let Some(a) = &mut p.place {
                        a.fixed = false;
                    }
                }
                d = n;
            }
        }
        if d.parts.iter().any(|p| p.place.is_some()) {
            let r = ask("route", "route", &d, stop);
            if let Some(n) = made(say("COPPER", r, &says)) {
                d = n;
            }
            say("BOARD CHECK", ask("check", "board", &d, stop), &found);
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    let shown = paint(&d).is_some_and(|i| std::fs::write(picture, i.png()).is_ok());
    Ok((d, s, shown))
}

/// Runs the simulation, as asked for in JSON, and tells the answer in words.
pub fn simulate(d: &Design, text: &str, stop: &AtomicBool) -> Result<String, String> {
    let ask: Value = serde_json::from_str(text).map_err(|e| format!("That is no JSON: {e}."))?;
    let a = json!({"area": "spice", "do": "tell", "ask": ask, "design": d});
    match super::call(&a, stop) {
        Ok(Value::String(s)) => Ok(s),
        Ok(v) => Ok(v.to_string().chars().take(4000).collect()),
        Err(e) if e.ends_with(GONE) => Err("Circuits cannot be simulated in this Tessel yet. Work it out by hand, show the sum, and say that it was not simulated.".into()),
        Err(e) => Err(e),
    }
}

fn symbols() -> Vec<Symbol> {
    let all = super::library::call(
        &Design::default(),
        &json!({"do": "symbols"}),
        &AtomicBool::new(false),
    );
    all.ok()
        .and_then(|v| serde_json::from_value(v["symbols"].clone()).ok())
        .unwrap_or_default()
}
/// Every kind of part there is, by name.
pub fn kinds() -> String {
    let l: Vec<String> = symbols().into_iter().map(|s| s.kind).collect();
    l.join(", ")
}
/// Looks parts up, one search a line: their pins and the cases they come in.
pub fn parts(text: &str) -> Result<String, String> {
    let all = symbols();
    if all.is_empty() {
        return Err("The library of components is not in this Tessel yet. Use plain kinds such as resistor, capacitor, led, diode, regulator, and pin numbers from the data sheet.".into());
    }
    let mut out = Vec::new();
    for q in text.lines().map(|l| l.trim().to_lowercase()).take(8) {
        if q.is_empty() {
            continue;
        }
        let a = json!({"do": "search", "text": q, "most": 6});
        let v = super::library::call(&Design::default(), &a, &AtomicBool::new(false));
        if let Some(l) = v.ok().as_ref().and_then(|v| v["found"].as_array())
            && !l.is_empty()
        {
            for f in l {
                let text = |k: &str| f[k].as_str().unwrap_or("").to_string();
                let cases: Vec<&str> = (f["footprints"].as_array().into_iter().flatten())
                    .filter_map(Value::as_str)
                    .collect();
                let pins = super::library::symbol(&text("kind")).map(|s| listed(&s.pins));
                let mut head = vec![text("kind"), quote(&text("value")), text("footprint")];
                if text("value").is_empty() {
                    head.truncate(1);
                }
                let label = Some(text("label")).filter(|l| !l.is_empty());
                out.push(format!(
                    "{}: {}Pins {}. Footprints {}",
                    head.join(" ").trim(),
                    label.map_or(String::new(), |l| format!("{l}. ")),
                    pins.unwrap_or_default(),
                    cases.join(", ")
                ));
            }
            continue;
        }
        let fits = |s: &&Symbol| {
            let all = format!("{} {}", s.kind, s.label).to_lowercase();
            q.split_whitespace().all(|w| all.contains(w))
        };
        let mut l: Vec<&Symbol> = all.iter().filter(fits).collect();
        l.sort_by_key(|s| (s.kind != q, s.kind.len()));
        if l.is_empty() {
            out.push(format!("{q}: nothing. Try one plain word."));
        }
        for s in l.iter().take(6) {
            out.push(format!(
                "{}: {}. Pins {}. Footprints {}",
                s.kind,
                s.label,
                listed(&s.pins),
                s.footprints.join(", ")
            ));
        }
        if l.len() > 6 {
            out.push(format!("and {} more for \"{q}\"", l.len() - 6));
        }
    }
    Ok(out.join("\n"))
}

/// What a person must be told of a board that can hurt someone, whatever the
/// agent said: nothing, when it is no such board or has been said.
pub fn caution(d: &Design, said: &str) -> Option<&'static str> {
    if said.to_lowercase().contains("qualified") {
        return None;
    }
    let mut all = format!("{} ", d.name);
    for p in &d.parts {
        all += &format!("{} {} ", p.kind, p.value);
        p.fields.values().for_each(|v| all += &format!("{v} "));
    }
    for n in &d.nets {
        all += &format!("{} ", n.name);
    }
    let all = all.to_lowercase();
    const DANGER: [&str; 22] = [
        "mains", "230v", "230 v", "240v", "240 v", "120v", "120 v", "110v", "110 v", "ac_l",
        "ac-dc", "acdc", "charger", "charging", "li-ion", "liion", "lipo", "li-po", "18650",
        "tp4056", "mcp73831", "bq24",
    ];
    // At the start of a word only: "remains" is no mains.
    let there = |w: &&str| {
        all.match_indices(*w)
            .any(|(i, _)| !all[..i].ends_with(char::is_alphanumeric))
    };
    DANGER.iter().any(there).then_some(
        "This board works with mains voltage or charges a battery. That can kill or start a fire. Have a qualified person check the design and the finished board before it is ever connected.",
    )
}

// ---- A picture ----

struct Canvas {
    image: Image,
    lo: P,
    k: f64,
}
impl Canvas {
    /// Fills what lies inside the outlines, by the even and odd rule.
    fn fill(&mut self, rings: &[Vec<P>], c: [u8; 3], most: f64) {
        let (w, h, k, lo) = (self.image.w, self.image.h, self.k, self.lo);
        let on: Vec<Vec<P>> = rings
            .iter()
            .map(|r| {
                r.iter()
                    .map(|p| [(p[0] - lo[0]) * k, h as f64 - (p[1] - lo[1]) * k])
                    .collect()
            })
            .collect();
        let all = on.iter().flatten().map(|p| p[1]);
        let (from, to) = all.fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(y), b.max(y)));
        for y in from.max(0.0) as usize..(to.max(0.0).ceil() as usize).min(h) {
            let at = y as f64 + 0.5;
            let mut x: Vec<f64> = Vec::new();
            for r in &on {
                for (i, a) in r.iter().enumerate() {
                    let b = r[(i + 1) % r.len()];
                    if (a[1] <= at) != (b[1] <= at) {
                        x.push(a[0] + (at - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                    }
                }
            }
            x.sort_by(f64::total_cmp);
            for s in x.chunks_exact(2) {
                let end = (s[1].max(0.0).round() as usize).min(w);
                for x in (s[0].max(0.0).round() as usize)..end {
                    let i = (y * w + x) * 3;
                    for (n, c) in c.iter().enumerate() {
                        let o = f64::from(self.image.rgb[i + n]);
                        self.image.rgb[i + n] = (o + (f64::from(*c) - o) * most) as u8;
                    }
                }
            }
        }
    }
    fn line(&mut self, path: &[P], wide: f64, c: [u8; 3]) {
        let half = (wide / 2.0).max(0.6 / self.k);
        for s in path.windows(2) {
            let d = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
            let l = d[0].hypot(d[1]).max(1e-9);
            let n = [-d[1] / l * half, d[0] / l * half];
            let q = vec![
                [s[0][0] + n[0], s[0][1] + n[1]],
                [s[1][0] + n[0], s[1][1] + n[1]],
                [s[1][0] - n[0], s[1][1] - n[1]],
                [s[0][0] - n[0], s[0][1] - n[1]],
            ];
            self.fill(&[q], c, 1.0);
        }
        if half * self.k > 1.5 {
            for p in path {
                self.fill(&[ring(*p, half)], c, 1.0);
            }
        }
    }
    fn words(&mut self, t: &str, at: P, high: f64, c: [u8; 3]) {
        let Ok(l) = crate::drawing::letters(t) else {
            return;
        };
        let wide = |c: char| l[c.to_string()]["w"].as_f64().unwrap_or(0.0) * high;
        let mut x = at[0] - t.chars().map(wide).sum::<f64>() / 2.0;
        for ch in t.chars() {
            let rings: Vec<Vec<P>> =
                serde_json::from_value(l[ch.to_string()]["lines"].clone()).unwrap_or_default();
            let put = |p: &P| [x + p[0] * high, at[1] + (p[1] - 0.36) * high];
            let rings: Vec<Vec<P>> = rings.iter().map(|r| r.iter().map(put).collect()).collect();
            self.fill(&rings, c, 1.0);
            x += wide(ch);
        }
    }
}

/// The board from the front, for an agent to look at: copper at the front red,
/// at the back blue, pads gold. None while it has no edge.
pub fn paint(d: &Design) -> Option<Image> {
    let edge = d.board.outline.first().filter(|e| e.len() > 2)?;
    let (lo, hi) = box_of(edge);
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let room = 0.04 * w.max(h) + 0.5;
    let k = 1100.0 / (w.max(h) + 2.0 * room);
    let px = |v: f64| ((v + 2.0 * room) * k).ceil().max(1.0) as usize;
    let mut c = Canvas {
        image: Image {
            w: px(w),
            h: px(h),
            rgb: vec![250; px(w) * px(h) * 3],
        },
        lo: [lo[0] - room, lo[1] - room],
        k,
    };
    c.fill(&d.board.outline, [32, 92, 62], 1.0);
    let back = d.board.layers.saturating_sub(1);
    let tone = |l: u8| match l {
        0 => [214, 82, 62],
        l if l == back => [70, 120, 220],
        _ => [190, 160, 60],
    };
    for z in &d.board.zones {
        c.fill(std::slice::from_ref(&z.outline), tone(z.layer), 0.14);
    }
    let mut tracks: Vec<_> = d.board.tracks.iter().collect();
    tracks.sort_by_key(|t| std::cmp::Reverse(t.layer));
    for t in tracks {
        c.line(&t.path, t.width, tone(t.layer));
    }
    for v in &d.board.vias {
        c.fill(&[ring(v.at, v.size / 2.0)], [225, 225, 225], 1.0);
        c.fill(&[ring(v.at, v.drill / 2.0)], [30, 30, 30], 1.0);
    }
    let mut names = Vec::new();
    for (p, at) in d.parts.iter().filter_map(|p| Some((p, p.place.as_ref()?))) {
        let (sin, cos) = at.turn.to_radians().sin_cos();
        let side = if at.back { -1.0 } else { 1.0 };
        let put = |q: &P| {
            let x = q[0] * side;
            [
                at.at[0] + x * cos - q[1] * sin,
                at.at[1] + x * sin + q[1] * cos,
            ]
        };
        let f = d.footprint(&p.footprint).unwrap_or_default();
        for pad in &f.pads {
            let (s, co) = pad.turn.to_radians().sin_cos();
            let [a, b] = [pad.size[0] / 2.0, pad.size[1] / 2.0];
            let q: Vec<P> = [[-a, -b], [a, -b], [a, b], [-a, b]]
                .iter()
                .map(|q| {
                    put(&[
                        pad.at[0] + q[0] * co - q[1] * s,
                        pad.at[1] + q[0] * s + q[1] * co,
                    ])
                })
                .collect();
            c.fill(
                &[q],
                if at.back {
                    [120, 150, 215]
                } else {
                    [226, 186, 82]
                },
                1.0,
            );
            if pad.drill > 0.0 {
                c.fill(&[ring(put(&pad.at), pad.drill / 2.0)], [30, 30, 30], 1.0);
            }
        }
        for l in &f.silk {
            let l: Vec<P> = l.iter().map(put).collect();
            c.line(&l, 0.12, [235, 235, 235]);
        }
        names.push((p.name.clone(), at.at));
    }
    let high = (h.max(w) / 32.0).clamp(0.8, 3.0);
    for (n, at) in names {
        c.words(&n, at, high, [255, 255, 255]);
    }
    Some(c.image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starter(i: usize) -> Design {
        read(&Design::default(), STARTERS[i].2).unwrap().0
    }
    fn net<'a>(d: &'a Design, n: &str) -> &'a Net {
        d.nets.iter().find(|x| x.name == n).unwrap()
    }

    #[test]
    fn every_starter_reads_and_comes_back_the_same() {
        for (i, (name, ..)) in STARTERS.iter().enumerate() {
            let d = starter(i);
            assert_eq!(d.name, *name);
            // Every part is joined to something, and no net has a loose end.
            for p in &d.parts {
                assert!(
                    d.nets.iter().any(|n| n.pins.iter().any(|x| x.part == p.id)),
                    "{name} {}",
                    p.name
                );
            }
            assert!(d.nets.iter().all(|n| n.pins.len() > 1), "{name}");
            let mut again = read(&Design::default(), &write(&d)).unwrap().0;
            // Words on the board are not told to an agent.
            again.board.texts.clone_from(&d.board.texts);
            assert_eq!(again.parts, d.parts, "{name}");
            assert_eq!(again.nets, d.nets, "{name}");
            assert_eq!(again.rules, d.rules, "{name}");
            assert_eq!(again.board.outline.len(), d.board.outline.len());
            assert_eq!(again.board.zones.len(), d.board.zones.len());
        }
    }

    #[test]
    fn only_what_is_said_changes() {
        let mut d = starter(0);
        d.parts[1].place = Some(Place {
            at: [17.0, 13.0],
            fixed: true,
            ..Default::default()
        });
        let track = |net: &str, fixed| super::super::Track {
            net: net.into(),
            fixed,
            ..Default::default()
        };
        d.board.tracks = vec![
            track("OUT", false),
            track("CONTROL", false),
            track("TIMING", true),
        ];
        let text = "R3 resistor 470\nR4 resistor 10k 0805 power=0.125\nnet OUT: U1.3 R3.1 R4.1\njoin GND: R4.2";
        let (n, _) = read(&d, text).unwrap();
        let r3 = n.parts.iter().find(|p| p.name == "R3").unwrap();
        assert_eq!((r3.value.as_str(), r3.footprint.as_str()), ("470", "0805"));
        assert_eq!(r3.id, d.parts.iter().find(|p| p.name == "R3").unwrap().id);
        let r4 = n.parts.last().unwrap();
        assert_eq!(
            (r4.id, r4.fields["power"].as_str()),
            (d.parts.len() as u32 + 1, "0.125")
        );
        assert_eq!(net(&n, "OUT").pins.len(), 3);
        assert_eq!(net(&n, "GND").pins.len(), net(&d, "GND").pins.len() + 1);
        assert_eq!(net(&n, "TIMING"), net(&d, "TIMING"));
        // Copper of a net that is another now goes; the rest and what is held stays.
        let left: Vec<&str> = n.board.tracks.iter().map(|t| t.net.as_str()).collect();
        assert_eq!(left, ["CONTROL", "TIMING"]);
        // What the person holds is not moved.
        assert!(read(&d, "place U1 1,1").unwrap_err().contains("holds U1"));

        let (n, _) = read(&n, "remove R4 R3\nremove net CONTROL").unwrap();
        assert!(!n.parts.iter().any(|p| p.name == "R3"));
        assert!(!n.nets.iter().any(|x| x.name == "CONTROL"));
        assert_eq!(net(&n, "OUT").pins.len(), 1);
    }

    #[test]
    fn all_that_is_wrong_is_told_at_once_with_its_line() {
        let e = read(
            &Design::default(),
            "R1 resistor 1k\nnet A: R1.1 Q9.B\nwhat is this\nfill A back\nboard 5 x 0",
        )
        .unwrap_err();
        for w in ["Line 2: there is no part Q9", "Line 3", "Line 4", "Line 5"] {
            assert!(e.contains(w), "{w} in {e}");
        }
    }

    #[test]
    fn a_pin_is_in_one_net_and_a_board_keeps_its_holes() {
        let (d, _) = read(
            &Design::default(),
            "board 20x10 layers 4\nholes 3 at 5,5\nR1 resistor 1k 0603\nnet A: R1.1 R1.2\nnet B: R1.2",
        )
        .unwrap();
        assert_eq!(net(&d, "A").pins.len(), 1);
        assert_eq!((d.board.layers, d.board.outline.len()), (4, 2));
        let (d, _) = read(&d, "board 40 x 10 round 1").unwrap();
        assert_eq!(d.board.outline.len(), 2);
        assert!(write(&d).contains("board 40 x 10 round 1 layers 4"));
        assert!(write(&d).contains("holes 3 at 5,5"));
    }

    #[test]
    fn what_was_not_done_is_said_and_the_board_is_painted() {
        let to = std::env::temp_dir().join(format!("tessel-said-{}.png", std::process::id()));
        let stop = AtomicBool::new(false);
        let (d, s, shown) = work(&Design::default(), STARTERS[0].2, &to, &stop).unwrap();
        assert_eq!(d.parts.len(), 9);
        assert!(shown && std::fs::read(&to).unwrap().starts_with(b"\x89PNG"));
        let _ = std::fs::remove_file(&to);
        assert!(
            s.contains("PARTS LIST") && s.contains("CIRCUIT CHECK"),
            "{s}"
        );
        stop.store(true, Ordering::Relaxed);
        assert!(work(&Design::default(), STARTERS[0].2, &to, &stop).is_err());
    }

    #[test]
    fn a_board_that_can_hurt_says_who_must_check_it() {
        let d = |t: &str| read(&Design::default(), t).unwrap().0;
        let charger = d("U1 ic_8 \"TP4056 charger\" SOIC-8");
        assert!(caution(&charger, "Done.").unwrap().contains("qualified"));
        assert!(caution(&charger, "A qualified person must check it.").is_none());
        assert!(caution(&d("J1 connector_2 \"230 V in\""), "").is_some());
        assert!(caution(&starter(1), "Done.").is_none());
    }
    /// Skipped while there is no library of components to ask.
    #[test]
    fn the_parts_of_a_starter_stand_apart_and_on_the_board() {
        for (name, _, text) in STARTERS {
            let d = read(&Design::default(), text).unwrap().0;
            let (low, high) = box_of(&d.board.outline.concat());
            let mut boxes: Vec<(String, P, P)> = Vec::new();
            for p in &d.parts {
                let (Some(at), Some(f)) = (&p.place, d.footprint(&p.footprint)) else {
                    continue;
                };
                let (s, c) = at.turn.to_radians().sin_cos();
                let court: Vec<P> = (f.court.iter())
                    .map(|q| {
                        [
                            at.at[0] + q[0] * c - q[1] * s,
                            at.at[1] + q[0] * s + q[1] * c,
                        ]
                    })
                    .collect();
                let (a, b) = box_of(&court);
                let inside = (0..2).all(|i| a[i] >= low[i] - 0.01 && b[i] <= high[i] + 0.01);
                assert!(
                    inside,
                    "{name}: {} hangs over the edge, {a:?} {b:?}",
                    p.name
                );
                for (other, x, y) in &boxes {
                    let apart = (0..2).any(|i| b[i] <= x[i] || a[i] >= y[i]);
                    assert!(apart, "{name}: {} stands on {other}", p.name);
                }
                boxes.push((p.name.clone(), a, b));
            }
        }
    }
}
