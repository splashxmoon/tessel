//! What the circuit does: volts and amps, still, over time and over frequency.
use super::Design;
use serde_json::Value;
use std::sync::atomic::AtomicBool;

pub fn call(_d: &Design, a: &Value, _stop: &AtomicBool) -> Result<Value, String> {
    Err(format!(
        "\"{}\" is not here yet.",
        a["do"].as_str().unwrap_or("")
    ))
}
