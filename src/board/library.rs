//! The components: what each looks like on the diagram and on the board.
use super::{Design, P};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::AtomicBool;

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
    /// A hole without copper in it, for a screw or a peg.
    pub bare: bool,
}

pub fn symbol(_kind: &str) -> Option<Symbol> {
    None
}

pub fn footprint(_name: &str) -> Option<Footprint> {
    None
}

pub fn call(_d: &Design, a: &Value, _stop: &AtomicBool) -> Result<Value, String> {
    Err(format!(
        "\"{}\" is not here yet.",
        a["do"].as_str().unwrap_or("")
    ))
}
