//! Quick sums beside the model: a beam, a bolted joint, a shaft, a bearing, a
//! gear pair, a spring, a press fit, a belt, an O-ring and a heat sink. And for
//! a circuit: tracks, vias, wires, impedance, an LED's resistor, a divider, a
//! filter, a battery and a regulator. Each says what it needs, works it out
//! with a published formula, and names the formula and the book it is from. The same sums are there in a script, as
//! `calc("beam", #{ ... })`.
//!
//! They are for sizing a part before it is tested. What a formula does not
//! cover is withheld and says why, just as the solvers do.
//!
//! "Shigley" is Budynas and Nisbett, Shigley's Mechanical Engineering Design,
//! 9th and 10th editions. The tests hold each sum against a worked example.
use crate::engineering;
use crate::script::Model;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

mod belt;
mod circuit;
mod contact;
mod copper;
mod fill;
mod heat;
mod joint;
mod line;
mod seal;
mod turning;
pub use fill::fill;

/// What a sum asks for.
#[derive(Clone, Copy, Serialize)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    #[serde(flatten)]
    pub kind: Kind,
    /// A word of help, where the label is not enough.
    pub hint: &'static str,
    /// Shown only while another field has one of these values.
    pub when: Option<(&'static str, &'static [&'static str])>,
}
#[derive(Clone, Copy, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Kind {
    Number {
        start: f64,
        min: f64,
        max: f64,
    },
    /// A number that may be left out; the hint says what happens then.
    Maybe {
        min: f64,
        max: f64,
    },
    Choice {
        start: &'static str,
        of: &'static [(&'static str, &'static str)],
    },
    /// A material of the library: it fills in what the sum needs of it.
    Material {
        start: &'static str,
    },
}

/// One sum.
#[derive(Clone, Copy, Serialize)]
pub struct Sum {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub fields: &'static [Field],
    /// The formulas, as a person would write them.
    pub formulas: &'static [&'static str],
    /// The books and standards they are from.
    pub sources: &'static [&'static str],
    #[serde(skip)]
    run: fn(&In) -> Result<Answer, String>,
}

/// One figure that comes out.
#[derive(Clone, Debug, Serialize)]
pub struct Out {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub value: Option<f64>,
    /// Why there is no figure, when there is none.
    pub why: String,
    /// "good", "warn" or "bad" where the figure can be judged, or empty.
    pub level: &'static str,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Answer {
    pub out: Vec<Out>,
    /// What to know before relying on it.
    pub notes: Vec<String>,
}

impl Answer {
    fn put(&mut self, key: &'static str, label: &'static str, unit: &'static str, value: f64) {
        self.judge(key, label, unit, value, "");
    }
    fn judge(
        &mut self,
        key: &'static str,
        label: &'static str,
        unit: &'static str,
        value: f64,
        level: &'static str,
    ) {
        let known = value.is_finite();
        self.out.push(Out {
            key,
            label,
            unit,
            value: known.then_some(value),
            why: if known {
                ""
            } else {
                "it has no end or no answer with these figures"
            }
            .into(),
            level: if known { level } else { "" },
        });
    }
    /// A safety factor: under 1 it gives way, under 1.5 it is close.
    fn safety(&mut self, key: &'static str, label: &'static str, value: f64) {
        let level = match value {
            v if v < 1.0 => "bad",
            v if v < 1.5 => "warn",
            _ => "good",
        };
        self.judge(key, label, "", value, level);
    }
    fn hold(
        &mut self,
        key: &'static str,
        label: &'static str,
        unit: &'static str,
        why: impl Into<String>,
    ) {
        self.out.push(Out {
            key,
            label,
            unit,
            value: None,
            why: why.into(),
            level: "",
        });
    }
    fn note(&mut self, s: impl Into<String>) {
        self.notes.push(s.into());
    }
    pub fn get(&self, key: &str) -> Option<f64> {
        self.out.iter().find(|o| o.key == key)?.value
    }
}

/// What was given, checked against what the sum asks for.
pub struct In {
    numbers: BTreeMap<&'static str, f64>,
    words: BTreeMap<&'static str, String>,
}
impl In {
    fn n(&self, key: &str) -> f64 {
        self.numbers.get(key).copied().unwrap_or(f64::NAN)
    }
    fn maybe(&self, key: &str) -> Option<f64> {
        self.numbers.get(key).copied()
    }
    fn w(&self, key: &str) -> &str {
        self.words.get(key).map_or("", String::as_str)
    }
    fn stuff(&self, key: &str) -> Result<&'static engineering::Material, String> {
        let name = self.w(key);
        engineering::material(name).ok_or_else(|| {
            let near = engineering::meant(name);
            format!("\"{name}\" is not in the materials library. {near}")
        })
    }
    /// A material with a stiffness and a strength that are the same every way.
    fn solid(&self, key: &str) -> Result<&'static engineering::Material, String> {
        let m = self.stuff(key)?;
        match m.unfit {
            Some(why) => Err(format!("{} cannot be used in this sum: {why}.", m.name)),
            None => Ok(m),
        }
    }
}

const fn num(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    start: f64,
    min: f64,
    max: f64,
) -> Field {
    Field {
        key,
        label,
        unit,
        kind: Kind::Number { start, min, max },
        hint: "",
        when: None,
    }
}
const fn maybe(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    hint: &'static str,
) -> Field {
    Field {
        key,
        label,
        unit,
        kind: Kind::Maybe { min, max },
        hint,
        when: None,
    }
}
const fn pick(
    key: &'static str,
    label: &'static str,
    start: &'static str,
    of: &'static [(&'static str, &'static str)],
) -> Field {
    Field {
        key,
        label,
        unit: "",
        kind: Kind::Choice { start, of },
        hint: "",
        when: None,
    }
}
const fn stuff(key: &'static str, label: &'static str, start: &'static str) -> Field {
    Field {
        key,
        label,
        unit: "",
        kind: Kind::Material { start },
        hint: "",
        when: None,
    }
}
impl Field {
    const fn hint(mut self, hint: &'static str) -> Field {
        self.hint = hint;
        self
    }
    const fn when(mut self, key: &'static str, is: &'static [&'static str]) -> Field {
        self.when = Some((key, is));
        self
    }
}

pub const SUMS: &[Sum] = &[
    joint::BEAM,
    joint::BOLT,
    turning::SHAFT,
    turning::BEARING,
    contact::GEARS,
    contact::SPRING,
    joint::PRESS,
    belt::BELT,
    seal::ORING,
    heat::SINK,
    copper::TRACK,
    copper::VIA,
    line::IMPEDANCE,
    copper::WIRE,
    circuit::LED,
    circuit::DIVIDER,
    circuit::FILTER,
    circuit::BATTERY,
    circuit::REGULATOR,
];

/// About a circuit or its board: a mechanical part says nothing of these.
pub(super) const ELECTRIC: &[&str] = &[
    "track",
    "via",
    "impedance",
    "wire",
    "led",
    "divider",
    "filter",
    "battery",
    "regulator",
];

fn find(id: &str) -> Result<&'static Sum, String> {
    SUMS.iter().find(|s| s.id == id).ok_or_else(|| {
        let all: Vec<_> = SUMS.iter().map(|s| s.id).collect();
        format!(
            "There is no calculator called \"{id}\". There are {}.",
            all.join(", ")
        )
    })
}

/// Work one out. What is left out takes the value the sum starts with; a name
/// it does not know is an error, so that a slip is not a silent default.
pub fn run(id: &str, given: &Map<String, Value>) -> Result<Answer, String> {
    let s = find(id)?;
    if let Some(k) = given
        .keys()
        .find(|k| !s.fields.iter().any(|f| f.key == k.as_str()))
    {
        let all: Vec<_> = s.fields.iter().map(|f| f.key).collect();
        return Err(format!(
            "The {id} calculator has no \"{k}\". It takes {}.",
            all.join(", ")
        ));
    }
    let mut a = In {
        numbers: BTreeMap::new(),
        words: BTreeMap::new(),
    };
    for f in s.fields {
        let v = given.get(f.key).filter(|v| !v.is_null());
        let number = |v: &Value, min: f64, max: f64| -> Result<f64, String> {
            let n = v
                .as_f64()
                .ok_or_else(|| format!("{} needs a number.", f.label))?;
            if n >= min && n <= max {
                return Ok(n);
            }
            let unit = if f.unit.is_empty() {
                String::new()
            } else {
                format!(" {}", f.unit)
            };
            Err(format!(
                "{} goes from {} to {}{unit}, not {}.",
                f.label,
                crate::script::short(min),
                crate::script::short(max),
                crate::script::short(n)
            ))
        };
        match f.kind {
            Kind::Number { start, min, max } => {
                let n = v.map_or(Ok(start), |v| number(v, min, max))?;
                a.numbers.insert(f.key, n);
            }
            Kind::Maybe { min, max } => {
                if let Some(v) = v {
                    a.numbers.insert(f.key, number(v, min, max)?);
                }
            }
            Kind::Choice { start, of } => {
                let w = v.map_or(Some(start), Value::as_str).unwrap_or("");
                if !of.iter().any(|o| o.0 == w) {
                    let all: Vec<_> = of.iter().map(|o| format!("\"{}\"", o.0)).collect();
                    return Err(format!("{} is one of {}.", f.label, all.join(", ")));
                }
                a.words.insert(f.key, w.into());
            }
            Kind::Material { start } => {
                let w = v.map_or(Some(start), Value::as_str).unwrap_or("");
                a.words.insert(f.key, w.into());
            }
        }
    }
    (s.run)(&a)
}

/// `calc("beam", #{ load: 200, length: 150 })` in a script: a map with every
/// figure by its key. One that is withheld is an error when it is asked for by
/// name in a sum, so it is left out rather than given as nothing, and
/// `.withheld` says why.
pub(crate) fn add(e: &mut rhai::Engine) {
    type Res = Result<rhai::Map, Box<rhai::EvalAltResult>>;
    let work = |id: &str, given: rhai::Map| -> Res {
        let given = crate::script::plain(&rhai::Dynamic::from_map(given))?;
        let none = Map::new();
        let a = run(id, given.as_object().unwrap_or(&none))
            .map_err(|why| -> Box<rhai::EvalAltResult> { why.into() })?;
        let mut out = rhai::Map::new();
        let mut held = rhai::Map::new();
        for o in a.out {
            match o.value {
                Some(v) => out.insert(o.key.into(), rhai::Dynamic::from_float(v)),
                None => held.insert(o.key.into(), o.why.into()),
            };
        }
        out.insert("withheld".into(), held.into());
        Ok(out)
    };
    e.register_fn("calc", work);
    e.register_fn("calc", move |id: &str| work(id, rhai::Map::new()));
}

/// What the window asks for: "calc_list", "calc_run" and "calc_fill".
pub fn call(name: &str, a: &Value, m: Option<&Model>, printing: &str) -> Result<Value, String> {
    let id = a["id"].as_str().unwrap_or("");
    match name {
        "calc_list" => Ok(json!(SUMS)),
        "calc_run" => {
            let none = Map::new();
            run(id, a["values"].as_object().unwrap_or(&none)).map(|r| json!(r))
        }
        "calc_fill" => {
            let m = m.ok_or("There is no model yet.")?;
            fill(
                find(id)?,
                m,
                a["part"].as_u64().map(|n| n as usize),
                printing,
            )
            .map(|r| json!(r))
        }
        _ => Err(format!("unknown call {name}")),
    }
}

/// For an agent, or anyone reading text: the figures, then how and from where.
pub fn told(id: &str, a: &Answer) -> Result<String, String> {
    let s = find(id)?;
    let mut t = s.title.to_string();
    for o in &a.out {
        let v = match o.value {
            Some(v) => format!("{} {}", crate::simulate::few(v), o.unit),
            None => format!("withheld, {}", o.why),
        };
        t.push_str(&format!("\n{}: {}", o.label, v.trim_end()));
    }
    for n in &a.notes {
        t.push_str(&format!("\n- {n}"));
    }
    t.push_str(&format!("\nBy {}", s.sources.join("; ")));
    Ok(t)
}

#[cfg(test)]
#[path = "electric_tests.rs"]
mod electric;
#[cfg(test)]
mod tests;
