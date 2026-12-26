//! The board as a thing: its solid, its warmth, and how it sits in a case.
use super::Design;
use serde_json::Value;
use std::sync::atomic::AtomicBool;

pub fn call(_d: &Design, a: &Value, _stop: &AtomicBool) -> Result<Value, String> {
    Err(format!(
        "\"{}\" is not here yet.",
        a["do"].as_str().unwrap_or("")
    ))
}
