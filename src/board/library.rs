//! The components: what each looks like on the diagram and on the board.
use super::{Design, P};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

mod lands;
mod symbols;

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
/// "ic:VCC,GND,IN,OUT" for any names in the order of their numbers.
pub fn symbol(kind: &str) -> Option<Symbol> {
    symbols::find(kind)
}

/// A footprint by its name, such as "0603", "SOIC-8", "Header 1x4".
pub fn footprint(name: &str) -> Option<Footprint> {
    lands::find(name).map(|(f, _)| f)
}

/// Every kind a person can pick.
pub fn kinds() -> Vec<String> {
    symbols::KINDS.iter().map(|k| k.to_string()).collect()
}

/// Every footprint, families with a number at their usual sizes.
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

pub fn call(d: &Design, a: &Value, _stop: &AtomicBool) -> Result<Value, String> {
    match a["do"].as_str().unwrap_or("") {
        "symbols" => {
            let names = wanted(a, "kinds", || {
                let brought = d.symbols.iter().map(|s| &s.kind);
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
                let brought = d.footprints.iter().map(|f| &f.name);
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
