//! The board as a thing: its solid, its warmth, and how it sits in a case.
use super::Design;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};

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

pub fn call(_d: &Design, a: &Value, _stop: &AtomicBool) -> Result<Value, String> {
    Err(format!(
        "\"{}\" is not here yet.",
        a["do"].as_str().unwrap_or("")
    ))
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
