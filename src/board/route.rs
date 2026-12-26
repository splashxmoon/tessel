//! Placing parts and drawing the copper between them.
use super::Design;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

mod geo;
mod grid;
mod judge;
mod lay;
mod place;
mod tidy;

#[cfg(test)]
mod boards;
#[cfg(test)]
mod tests;

/// How far the work that is running has come, for the window to ask about.
static NOW: Mutex<Option<(f64, String)>> = Mutex::new(None);

fn tell(done: f64, says: String) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = Some((done, says));
}

/// Clears what is told when the work ends, however it ends.
struct Running;

impl Drop for Running {
    fn drop(&mut self) {
        *NOW.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// "place" and "route" give {"design", "says", "report"}.
///
/// "place" moves every part that is not fixed; "keep": true leaves those that
/// already have a place. "route" keeps the tracks that are there when it can
/// finish around them; "again": true lays all but the fixed ones anew.
/// "progress" gives {"running", "done", "says"} at once.
pub fn call(d: &Design, a: &Value, stop: &AtomicBool) -> Result<Value, String> {
    match a["do"].as_str().unwrap_or("") {
        "place" => {
            let _running = Running;
            tell(0.0, "Placing the parts".into());
            let (design, report) = place::place(d, a["keep"] == true, stop)?;
            Ok(json!({"design": design, "says": report.says, "report": report}))
        }
        "route" => {
            let _running = Running;
            tell(0.0, "Laying the tracks".into());
            let (design, report) = lay::route(d, a["again"] == true, stop)?;
            Ok(json!({"design": design, "says": report.says, "report": report}))
        }
        "progress" => {
            let now = NOW.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let (done, says) = now.clone().unwrap_or_default();
            Ok(json!({"running": now.is_some(), "done": done, "says": says}))
        }
        x => Err(format!("Routing has nothing called \"{x}\".")),
    }
}
