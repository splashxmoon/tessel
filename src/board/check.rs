//! Does the circuit make sense, and does the copper keep to the rules.
mod circuit;
mod copper;
mod joined;
mod pour;
mod shapes;
#[cfg(test)]
mod tests;

use super::{Design, Finding};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

pub use copper::width_for;
pub use joined::{Unjoined, joined, unjoined};
pub use pour::{Fill, Filled, pour};
pub use shapes::*;

/// "circuit" gives {findings}, "board" gives {findings, unjoined} and "pour"
/// gives {zones}, each zone with its filled shapes. Findings come worst first.
pub fn call(d: &Design, a: &Value, stop: &AtomicBool) -> Result<Value, String> {
    let answer = match a["do"].as_str().unwrap_or("") {
        "circuit" => json!({"findings": circuit::circuit(d)}),
        "board" => {
            let (findings, unjoined) = copper::board(d, stop);
            json!({"findings": findings, "unjoined": unjoined})
        }
        "pour" => {
            let pads = pads_on_board(d);
            let copper = shapes::copper(d, &pads);
            json!({"zones": pour::pour_with(d, &pads, &copper, stop).fills})
        }
        x => return Err(format!("There is no check called \"{x}\".")),
    };
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    Ok(answer)
}

/// Worst first, and otherwise in the order they were found.
fn tidy(mut all: Vec<Finding>) -> Vec<Finding> {
    all.sort_by_key(|f| !f.bad);
    all
}

/// A length as people write it: 0.15 mm.
fn mm(v: f64) -> String {
    let v = if v > 0.0 && v < 0.001 { 0.001 } else { v };
    let t = format!("{v:.3}");
    format!("{} mm", t.trim_end_matches('0').trim_end_matches('.'))
}

/// "R1", "R1 and R2", "R1, R2 and 5 more".
fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] if names.len() <= 6 => format!("{} and {last}", rest.join(", ")),
        _ => format!("{} and {} more", names[..5].join(", "), names.len() - 5),
    }
}
