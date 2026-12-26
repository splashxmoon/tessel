//! The board as a thing: its solid, its warmth, and how it sits in a case.
use super::Design;
use crate::script::Model;
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};

pub mod case;
pub mod fit;
pub mod shape;
pub mod view;
pub mod warm;

/// Where `place_board()` put the board in a model, and what its parts are
/// called there: turned about the board's origin, then moved.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Pose {
    pub at: [f64; 3],
    pub turn: [f64; 3],
    pub board: String,
    /// The component and its name in the model.
    pub parts: Vec<(u32, String)>,
    /// What it was built from.
    #[serde(skip)]
    pub from: Option<Arc<Design>>,
}
impl Pose {
    /// Where a direction on the board points in the model.
    pub fn way(&self, v: [f64; 3]) -> [f64; 3] {
        let [(a, b), (c, d), (e, f)] = self.turn.map(|v| v.to_radians().sin_cos());
        let v = [v[0], v[1] * b - v[2] * a, v[1] * a + v[2] * b];
        let v = [v[0] * d + v[2] * c, v[1], v[2] * d - v[0] * c];
        [v[0] * f - v[1] * e, v[0] * e + v[1] * f, v[2]]
    }
    pub fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let v = self.way(p);
        [0, 1, 2].map(|k| v[k] + self.at[k])
    }
}

/// The design of the project that is open, for `board()` in a script.
static OPEN: RwLock<Option<Arc<Design>>> = RwLock::new(None);

/// Puts the open project's design where a script finds it, or takes it away.
pub fn hand(design: Option<Arc<Design>>) {
    *OPEN.write().unwrap_or_else(|e| e.into_inner()) = design;
}
pub fn handed() -> Option<Arc<Design>> {
    OPEN.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether a script asks for the board, so it is built again when that changes.
pub fn used(script: &str) -> bool {
    script.match_indices("board").any(|(i, w)| {
        let before = &script[..i];
        let before = before.strip_suffix("place_").unwrap_or(before);
        let own = |c: char| c.is_alphanumeric() || c == '_';
        !before.ends_with(own) && script[i + w.len()..].trim_start().starts_with('(')
    })
}

/// How the board sits in the model that is built. Without a model only what
/// the board says by itself.
pub fn fit(d: &Design, m: Option<&Model>) -> Result<Value, String> {
    serde_json::to_value(fit::check(d, m)?).map_err(|e| e.to_string())
}

pub fn call(d: &Design, a: &Value, stop: &AtomicBool) -> Result<Value, String> {
    match a["do"].as_str().unwrap_or("") {
        "case" => Ok(json!({"script": case::script(d)?})),
        "points" => {
            let b = shape::built(d)?;
            Ok(json!({
                "holes": b.holes, "openings": b.openings, "thickness": b.thickness,
                "above": b.above, "below": b.below, "notes": b.notes,
            }))
        }
        "view" => view::view(d),
        "warm" => {
            let ask = warm::Ask::read(d, a)?;
            serde_json::to_value(warm::run(d, &ask, stop)?).map_err(|e| e.to_string())
        }
        x => Err(format!("The 3D board cannot do \"{x}\".")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_that_asks_for_the_board_is_known() {
        assert!(used("let b = board();") && used("place_board ([0, 0, 5]);"));
        assert!(!used(
            "let board = 3; keyboard(2); my_board(1); on_board = (2)"
        ));
    }
}
