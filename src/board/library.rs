//! The components: what each looks like on the diagram and on the board.
use super::{Design, P};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

mod bom;
mod kicad;
mod lands;
mod own;
mod parts;
mod search;
mod symbols;
mod value;
pub use own::load;

/// A component on the diagram. Pin ends sit on a 2.54 mm grid.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Symbol {
    pub kind: String,
    pub label: String,
    /// The letters its names start with: R, C, U.
    pub prefix: String,
    pub pins: Vec<SymbolPin>,
    pub lines: Vec<Vec<P>>,
    /// Middle and radius.
    pub circles: Vec<(P, f64)>,
    /// Footprints it comes in, the usual one first.
    pub footprints: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SymbolPin {
    /// As the footprint's pad has it.
    pub pin: String,
    pub name: String,
    pub at: P,
    /// Which way the wire leaves: 0 right, 90 up, 180 left, 270 down.
    pub turn: f64,
    pub does: PinKind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinKind {
    #[default]
    Passive,
    Input,
    Output,
    Both,
    OpenDrain,
    PowerIn,
    PowerOut,
    /// Must be left alone.
    Unused,
}

/// A component on the board, seen from the front, about its own middle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Footprint {
    pub name: String,
    pub pads: Vec<Pad>,
    pub silk: Vec<Vec<P>>,
    /// The room it needs, no other part inside.
    pub court: Vec<P>,
    /// The body: width along x, depth along y, height off the board.
    pub body: [f64; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    pub pin: String,
    pub at: P,
    pub size: P,
    pub turn: f64,
    /// Corner radius: 0 is a rectangle, half the short side is round ended.
    pub round: f64,
    /// The hole across, or 0 for a pad on the surface only.
    pub drill: f64,
    /// The hole's width and height in the pad's own turn when it is oval, its
    /// ends round; left out when it is round. `drill` is then the shorter.
    #[serde(skip_serializing_if = "round_hole")]
    pub slot: P,
    /// A hole without copper in it, for a screw or a peg.
    pub bare: bool,
}

fn round_hole(slot: &P) -> bool {
    *slot == [0.0; 2]
}

/// What a kind looks like on the diagram. Case, dashes and spaces do not
/// matter. "ic_14" and "connector_5" are made for any count, and
/// "ic:VCC,GND,IN,OUT" for any names in the order of their numbers. The
/// number of a real part, such as "atmega328p-pu", gives that part.
pub fn symbol(kind: &str) -> Option<Symbol> {
    symbols::find(kind)
        .or_else(|| parts::symbol(kind))
        .or_else(|| own::symbol(kind))
}

/// A footprint by its name, such as "0603", "SOIC-8", "Header 1x4".
pub fn footprint(name: &str) -> Option<Footprint> {
    lands::find(name)
        .map(|(f, _)| f)
        .or_else(|| own::footprint(name))
}

/// Every kind that comes with Tessel.
pub fn kinds() -> Vec<String> {
    (symbols::KINDS.iter().map(|k| k.to_string()))
        .chain(parts::kinds())
        .collect()
}

/// Every footprint that comes with Tessel, families with a number at their usual sizes.
pub fn footprints() -> Vec<String> {
    lands::names()
}

/// Those asked for by name under `key`, or all.
fn wanted(a: &Value, key: &str, all: impl FnOnce() -> Vec<String>) -> Vec<String> {
    match a[key].as_array() {
        Some(l) => (l.iter().filter_map(|v| v.as_str().map(String::from))).collect(),
        None => all(),
    }
}

/// The names in the design that the list lacks, after it.
fn and_used<'a>(mut all: Vec<String>, used: impl Iterator<Item = &'a String>) -> Vec<String> {
    for n in used {
        if !n.is_empty() && !all.contains(n) {
            all.push(n.clone());
        }
    }
    all
}

fn names(o: &own::Own) -> Value {
    let symbols: Vec<_> = o.symbols.iter().map(|s| &s.kind).collect();
    let footprints: Vec<_> = o.footprints.iter().map(|f| &f.name).collect();
    json!({"symbols": symbols, "footprints": footprints})
}

/// The files to bring in: their text, as the window reads them, or a path.
fn files(a: &Value) -> Result<Vec<(String, String)>, String> {
    if let Some(l) = a["files"].as_array() {
        let one = |f: &Value| Some((f["name"].as_str()?.into(), f["text"].as_str()?.into()));
        return (l.iter().map(one).collect::<Option<_>>())
            .ok_or("Each file needs a name and its text.".into());
    }
    let path = std::path::Path::new(a["path"].as_str().ok_or("Which file?")?);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !name.ends_with(".kicad_sym") && !name.ends_with(".kicad_mod") {
        return Err("Tessel reads KiCad's .kicad_sym and .kicad_mod files.".into());
    }
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("{name} could not be read: {e}"))?;
    Ok(vec![(name.into(), text)])
}

/// What the window and the agent can ask:
/// - `symbols {kinds?}` and `footprints {names?}`: the drawings, all or some
/// - `symbol {kind}`, `footprint {name}`: one, the footprint with its source
/// - `list`: everything by name; `search {text, most?}`: best first
/// - `own`, `keep {symbols?, footprints?}`, `forget {symbol?, footprint?}`,
///   `import {files: [{name, text}]}` or `{path}`: the person's own
/// - `bom`: what to buy; `value {text, kind?}`: reads a value's spelling
pub fn call(d: &Design, a: &Value, _stop: &AtomicBool) -> Result<Value, String> {
    let text = |k: &str| a[k].as_str().unwrap_or("").trim();
    match text("do") {
        "symbol" => {
            let kind = text("kind");
            let s = d
                .symbol(kind)
                .ok_or(format!("There is no component \"{kind}\"."))?;
            Ok(json!({"symbol": s}))
        }
        "footprint" => {
            let name = text("name");
            let f = d
                .footprint(name)
                .ok_or(format!("There is no footprint \"{name}\"."))?;
            let own = d.footprints.contains(&f) || own::footprint(name).is_some();
            let source = lands::find(name)
                .filter(|_| !own)
                .map_or("Your own".into(), |l| l.1);
            Ok(json!({"footprint": f, "source": source}))
        }
        "list" => Ok(
            json!({"found": search::all(), "footprints": footprints(), "own": names(&own::all())}),
        ),
        "search" => {
            let mut found = search::search(text("text"));
            let of = found.len();
            found.truncate(a["most"].as_u64().unwrap_or(200) as usize);
            Ok(json!({"found": found, "of": of}))
        }
        "own" => Ok(json!(own::all())),
        "keep" => {
            let new = serde_json::from_value(a.clone()).map_err(|e| e.to_string())?;
            Ok(names(&own::keep(new)?))
        }
        "forget" => {
            own::forget(text("symbol"), text("footprint"))?;
            Ok(names(&own::all()))
        }
        "import" => {
            let (new, notes) = own::import(&files(a)?)?;
            let mut v = names(&new);
            v["notes"] = json!(notes);
            Ok(v)
        }
        "bom" => {
            let (skipped, lines): (Vec<_>, Vec<_>) =
                bom::lines(d).into_iter().partition(|l| l.skip);
            Ok(json!({"lines": lines, "skipped": skipped}))
        }
        "value" => {
            let unit = value::unit_of(text("kind"));
            let v = value::read(text("text"), unit)?;
            Ok(json!({"value": v, "neat": value::neat(v), "unit": unit}))
        }
        "symbols" => {
            let names = wanted(a, "kinds", || {
                let own = own::all().symbols;
                let brought = own.iter().chain(&d.symbols).map(|s| &s.kind);
                and_used(kinds(), brought.chain(d.parts.iter().map(|p| &p.kind)))
            });
            let found = names.iter().filter_map(|n| {
                let s = d.symbol(n)?;
                Some(Symbol {
                    kind: n.clone(),
                    ..s
                })
            });
            Ok(json!({"symbols": found.collect::<Vec<_>>()}))
        }
        "footprints" => {
            let names = wanted(a, "names", || {
                let own = own::all().footprints;
                let brought = own.iter().chain(&d.footprints).map(|f| &f.name);
                and_used(
                    footprints(),
                    brought.chain(d.parts.iter().map(|p| &p.footprint)),
                )
            });
            let found = names.iter().filter_map(|n| {
                let f = d.footprint(n)?;
                Some(Footprint {
                    name: n.clone(),
                    ..f
                })
            });
            Ok(json!({"footprints": found.collect::<Vec<_>>()}))
        }
        x => Err(format!("The library cannot do \"{x}\".")),
    }
}

#[cfg(test)]
mod tests;
