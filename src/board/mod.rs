//! Electronics: a circuit and the board that carries it, as one design.
//!
//! Lengths are millimetres, x to the right and y up, as in the rest of Tessel.
//! Angles are degrees, turning left. Values are in volts, amps, ohms, farads
//! and henries. What is joined is told by the nets alone: wires on the diagram
//! and copper on the board show it, and the checks say where they do not.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

pub mod check;
pub mod fab;
pub mod library;
pub mod physical;
pub mod route;
pub mod said;
pub mod spice;

pub type P = [f64; 2];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    pub name: String,
    pub parts: Vec<Part>,
    pub nets: Vec<Net>,
    pub sheets: Vec<Sheet>,
    pub board: Board,
    pub rules: Rules,
    /// Footprints and symbols that came with the design, from another program
    /// or the person's own. They go before the library's of the same name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub footprints: Vec<library::Footprint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<library::Symbol>,
}

impl Design {
    /// What a part looks like on the board: its own first, then the library's.
    pub fn footprint(&self, name: &str) -> Option<library::Footprint> {
        let own = self.footprints.iter().find(|f| f.name == name);
        own.cloned().or_else(|| library::footprint(name))
    }

    /// What a part looks like on the diagram: its own first, then the library's.
    pub fn symbol(&self, kind: &str) -> Option<library::Symbol> {
        let own = self.symbols.iter().find(|s| s.kind == kind);
        own.cloned().or_else(|| library::symbol(kind))
    }
}

/// One component. `id` never changes and is never used again; `name` is what
/// is printed beside it, such as R1.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub id: u32,
    pub name: String,
    /// What it is in the library, such as "resistor".
    pub kind: String,
    /// As people write it: "4.7k", "100n", "ATmega328P".
    pub value: String,
    /// Its place in the library, such as "0603".
    pub footprint: String,
    /// Maker, part number, tolerance, power and what else is known.
    pub fields: BTreeMap<String, String>,
    /// Left out of the assembly: the pads are there, the part is not.
    pub skip: bool,
    pub symbol: Option<Spot>,
    pub place: Option<Place>,
}

/// Where its symbol stands on the diagram.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    pub sheet: usize,
    pub at: P,
    pub turn: f64,
    pub mirror: bool,
}

/// Where it stands on the board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub at: P,
    pub turn: f64,
    pub back: bool,
    /// Held by the person: nothing automatic moves it.
    pub fixed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Net {
    pub name: String,
    /// A name in `Rules::classes`, or empty.
    pub class: String,
    pub pins: Vec<Pin>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Pin {
    pub part: u32,
    /// The pin's number as the footprint has it: "1", "A4".
    pub pin: String,
}

/// One page of the diagram.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    pub name: String,
    pub wires: Vec<Wire>,
    pub labels: Vec<Label>,
    pub notes: Vec<Label>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wire {
    pub net: String,
    pub path: Vec<P>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Label {
    pub text: String,
    pub at: P,
    pub turn: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    /// The edge first, then the holes cut in it. Closed without repeating the first point.
    pub outline: Vec<Vec<P>>,
    pub thickness: f64,
    /// How many copper layers: 1, 2, 4, 6 or 8. Layer 0 is the front, the last is the back.
    pub layers: u8,
    /// Thickness of each layer's copper, in millimetres. 0.035 is "1 oz".
    pub copper: f64,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub zones: Vec<Zone>,
    pub texts: Vec<Text>,
}

impl Default for Board {
    fn default() -> Self {
        Board {
            outline: vec![],
            thickness: 1.6,
            layers: 2,
            copper: 0.035,
            tracks: vec![],
            vias: vec![],
            zones: vec![],
            texts: vec![],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub net: String,
    pub layer: u8,
    pub width: f64,
    pub path: Vec<P>,
    pub fixed: bool,
}

/// A plated hole that joins every layer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Via {
    pub net: String,
    pub at: P,
    pub drill: f64,
    pub size: f64,
    pub fixed: bool,
}

/// An area filled with copper, as far as the rules let it. The fill is worked
/// out when asked for and is not kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Zone {
    pub net: String,
    pub layer: u8,
    pub outline: Vec<P>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Text {
    pub text: String,
    pub at: P,
    pub turn: f64,
    pub height: f64,
    pub back: bool,
}

/// The least a shop or the design asks for, in millimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub clearance: f64,
    pub track: f64,
    pub drill: f64,
    pub via: f64,
    pub edge: f64,
    pub classes: BTreeMap<String, Class>,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            clearance: 0.2,
            track: 0.2,
            drill: 0.3,
            via: 0.6,
            edge: 0.3,
            classes: BTreeMap::new(),
        }
    }
}

/// What a group of nets asks for beyond the rules; nothing means as the rules say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Class {
    pub clearance: Option<f64>,
    pub track: Option<f64>,
    /// The most amps it carries.
    pub amps: Option<f64>,
    /// Ohms to ground, for fast signals.
    pub ohms: Option<f64>,
}

/// Something a check found. Both kinds of check and the shop check use it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finding {
    /// True stops the board from working or being made; false is worth a look.
    pub bad: bool,
    /// The same fault always has the same word, such as "clearance".
    pub rule: String,
    /// One plain sentence, with the figure and what to do.
    pub says: String,
    pub parts: Vec<u32>,
    pub nets: Vec<String>,
    /// Where on the board, or on the diagram for a fault in the circuit.
    pub at: Option<P>,
    pub layer: Option<u8>,
}

/// The design a call brings along.
pub fn read(a: &Value) -> Result<Design, String> {
    match &a["design"] {
        Value::Null => Ok(Design::default()),
        d => serde_json::from_value(d.clone()).map_err(|e| format!("design: {e}")),
    }
}

/// Every call from the window: {"area": "check", "do": "...", "design": {...}}.
/// Each area answers for itself. Long work looks at `stop`.
pub fn call(a: &Value, stop: &AtomicBool) -> Result<Value, String> {
    let d = read(a)?;
    match a["area"].as_str().unwrap_or("") {
        "said" => said::call(&d, a),
        "library" => library::call(&d, a, stop),
        "check" => check::call(&d, a, stop),
        "route" => route::call(&d, a, stop),
        "spice" => spice::call(&d, a, stop),
        "fab" => fab::call(&d, a, stop),
        "physical" => physical::call(&d, a, stop),
        x => Err(format!("There is no electronics area called \"{x}\".")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_reads_what_it_wrote_and_fills_in_what_is_left_out() {
        let d: Design = serde_json::from_str(
            r#"{"parts": [{"id": 1, "name": "R1", "kind": "resistor", "value": "4.7k"}],
                "nets": [{"name": "VCC", "pins": [{"part": 1, "pin": "1"}]}]}"#,
        )
        .unwrap();
        assert_eq!(
            (d.board.layers, d.board.thickness, d.rules.clearance),
            (2, 1.6, 0.2)
        );
        let back = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(d, back);
    }

    #[test]
    fn an_unknown_area_says_so() {
        let e = call(
            &serde_json::json!({"area": "nowhere"}),
            &AtomicBool::new(false),
        );
        assert!(e.unwrap_err().contains("nowhere"));
    }
}
