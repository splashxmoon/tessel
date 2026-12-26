//! What the model can tell a calculator: sizes, holes and materials read from
//! the chosen part, and sizes of the script that go by the same name.
use super::{Kind, Sum, joint::COARSE};
use crate::engineering;
use crate::inspect::{self, PartFacts, Round};
use crate::script::Model;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A value read from the model, and where on it that was.
#[derive(Clone, Debug, Serialize)]
pub struct Read {
    pub value: Value,
    pub from: String,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Filled {
    pub values: BTreeMap<&'static str, Read>,
    /// What could not be read, and why, where that is worth a word.
    pub notes: Vec<String>,
}

fn tidy(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
fn long(r: &Round) -> f64 {
    (0..3)
        .map(|k| (r.to[k] - r.from[k]).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// Read what a sum asks for from one part of the model: the one that is
/// chosen, or the first that is made.
pub fn fill(s: &Sum, m: &Model, part: Option<usize>, printing: &str) -> Result<Filled, String> {
    let i = part
        .or_else(|| m.parts.iter().position(|p| !p.aid))
        .unwrap_or(0);
    if super::ELECTRIC.contains(&s.id) {
        return Ok(Filled::default());
    }
    let p = m.parts.get(i).ok_or("That part is gone.")?;
    let f = inspect::facts(&Model {
        parts: vec![p.clone()],
        solids: vec![m.solids[i].clone()],
        curves: vec![None],
        ..m.printed().into_owned()
    });
    let f = &f.parts[0];
    let mut out = Filled::default();
    let known = |key: &str| s.fields.iter().find(|f| f.key == key);
    let put = |out: &mut Filled, key: &str, value: Value, from: &str| {
        let Some(field) = known(key) else { return };
        // Only what the sum would take.
        let fits = match field.kind {
            Kind::Number { min, max, .. } | Kind::Maybe { min, max } => {
                value.as_f64().is_some_and(|v| v >= min && v <= max)
            }
            _ => value.is_string(),
        };
        if fits {
            out.values.insert(
                field.key,
                Read {
                    value,
                    from: from.into(),
                },
            );
        }
    };
    let size = [0, 1, 2].map(|k| tidy(f.hi[k] - f.lo[k]));
    let name = &p.name;
    let made = engineering::material(if p.material.is_empty() {
        printing
    } else {
        &p.material
    });
    if let Some(m) = made {
        let from = if p.material.is_empty() {
            "the printing material".to_string()
        } else {
            format!("what {name} is made of")
        };
        for key in ["material", "hub_material", "material1"] {
            put(&mut out, key, json!(m.name), &from);
        }
    }
    match s.id {
        "beam" => bar(&mut out, f, size, name, &put),
        "shaft" => {
            let out_round = f.rounds.iter().filter(|r| !r.hole);
            if let Some(r) = out_round.min_by(|a, b| a.diameter.total_cmp(&b.diameter)) {
                put(
                    &mut out,
                    "diameter",
                    json!(tidy(r.diameter)),
                    &format!("the thinnest round of {name}"),
                );
                put(
                    &mut out,
                    "length",
                    json!(tidy(long(r))),
                    &format!("the thinnest round of {name}"),
                );
            } else {
                out.notes.push(format!(
                    "{name} has nothing round on it, so give the diameter."
                ));
            }
        }
        "bolt" => {
            // The hole of a bolt is a little wider than the bolt: ISO 273.
            let fits = |r: &&Round| r.hole && size_for(r.diameter).is_some();
            if let Some(r) = f
                .rounds
                .iter()
                .filter(fits)
                .max_by(|a, b| a.diameter.total_cmp(&b.diameter))
            {
                let from = format!(
                    "the {} mm hole in {name}",
                    crate::script::short(tidy(r.diameter))
                );
                put(&mut out, "size", json!(size_for(r.diameter)), &from);
                put(&mut out, "grip", json!(tidy(long(r))), &from);
            } else {
                out.notes.push(format!(
                    "{name} has no hole that a bolt from M3 to M24 passes through."
                ));
            }
        }
        "press" => {
            let hole = f.rounds.iter().filter(|r| r.hole);
            if let Some(h) = hole.max_by(|a, b| a.diameter.total_cmp(&b.diameter)) {
                let from = format!("the widest hole in {name}");
                put(&mut out, "diameter", json!(tidy(h.diameter)), &from);
                put(&mut out, "length", json!(tidy(long(h))), &from);
                // The thinnest wall round it decides whether it bursts.
                let along = (0..3)
                    .max_by(|a, b| {
                        (h.to[*a] - h.from[*a])
                            .abs()
                            .total_cmp(&(h.to[*b] - h.from[*b]).abs())
                    })
                    .unwrap_or(2);
                let wall = (0..3)
                    .filter(|k| *k != along)
                    .map(|k| (f.hi[k] - h.from[k]).min(h.from[k] - f.lo[k]))
                    .fold(f64::MAX, f64::min);
                put(
                    &mut out,
                    "hub",
                    json!(tidy(2.0 * wall)),
                    &format!("the thinnest wall round that hole in {name}"),
                );
            } else {
                out.notes
                    .push(format!("{name} has no round hole to press a shaft into."));
            }
        }
        "heatsink" => {
            put(
                &mut out,
                "tall",
                json!(size[2]),
                &format!("the height of {name}"),
            );
            put(
                &mut out,
                "across",
                json!(size[0].max(size[1])),
                &format!("the width of {name}"),
            );
        }
        _ => {}
    }
    // A size of the script that goes by the very name of a field.
    for field in s.fields {
        let same = |n: &str| {
            let n = n.trim().to_lowercase().replace('_', " ");
            n == field.key.replace('_', " ") || n == field.label.to_lowercase()
        };
        let number = matches!(field.kind, Kind::Number { .. } | Kind::Maybe { .. });
        // What was measured on the part goes first, and "width" of a part that
        // is no plain bar says nothing of the section that bends.
        let taken = out.values.contains_key(field.key);
        let section = s.id == "beam" && !out.values.contains_key("section");
        let guess = section && matches!(field.key, "width" | "height" | "diameter" | "wall");
        if taken || guess {
            continue;
        }
        if let Some(p) = m.params.iter().find(|p| number && same(&p.name)) {
            put(
                &mut out,
                field.key,
                json!(p.value),
                &format!("the size \"{}\"", p.name),
            );
        }
    }
    Ok(out)
}

/// The largest bolt that passes a hole with the usual room round it.
fn size_for(hole: f64) -> Option<&'static str> {
    COARSE
        .iter()
        .rev()
        .find(|c| hole >= c.1 * 1.02 && hole <= c.1 * 1.22 + 0.3)
        .map(|c| c.0)
}

type Put<'a> = dyn Fn(&mut Filled, &str, Value, &str) + 'a;
fn bar(out: &mut Filled, f: &PartFacts, size: [f64; 3], name: &str, put: &Put) {
    let along = (0..3)
        .max_by(|a, b| size[*a].total_cmp(&size[*b]))
        .unwrap_or(0);
    put(
        out,
        "length",
        json!(size[along]),
        &format!("the longest side of {name}"),
    );
    let whole = size.iter().product::<f64>().max(1e-9);
    let round = f
        .rounds
        .iter()
        .find(|r| !r.hole && long(r) > 0.98 * size[along] && f.volume_mm3 > 0.77 * whole);
    if f.volume_mm3 > 0.99 * whole {
        // The load is taken as going down, unless the bar itself stands up.
        let (w, h) = match along {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let from = format!("the section of {name}");
        put(out, "section", json!("rectangle"), &from);
        put(out, "width", json!(size[w]), &from);
        put(out, "height", json!(size[h]), &from);
    } else if let Some(r) = round {
        let from = format!("the round of {name}");
        put(out, "section", json!("round"), &from);
        put(out, "diameter", json!(tidy(r.diameter)), &from);
    } else {
        out.notes.push(format!(
            "{name} is not a plain bar, so only its length was read. Give the section at its weakest spot, or use the Stress tab."
        ));
    }
}
