//! Where the window was, so that it comes back there.
use serde_json::{Value, json};
use std::path::Path;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow, Window};

const FILE: &str = "window.json";
/// This much of the window has to be on a screen for it to go back there.
const SEEN: i64 = 120;

pub fn keep(w: &Window, dir: &Path) {
    // One that is put away has no place worth keeping.
    if w.is_minimized().unwrap_or(false) {
        return;
    }
    let full = w.is_fullscreen().unwrap_or(false);
    let large = w.is_maximized().unwrap_or(false);
    let (Ok(at), Ok(size)) = (w.outer_position(), w.inner_size()) else {
        return;
    };
    let old = read(dir);
    // Its size in between is what it goes back to from the full screen.
    let (at, size) = if full || large {
        (old["at"].clone(), old["size"].clone())
    } else {
        (json!([at.x, at.y]), json!([size.width, size.height]))
    };
    let v = json!({"at": at, "size": size, "full": full, "large": large});
    let _ = tessel::project::disk::write(&dir.join(FILE), v.to_string().as_bytes());
}
fn read(dir: &Path) -> Value {
    (std::fs::read(dir.join(FILE)).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Whether the top edge, by which it is moved, is within reach on a screen.
fn seen(at: (i64, i64), wide: i64, screens: &[(i64, i64, i64, i64)]) -> bool {
    screens.iter().any(|&(x, y, w, h)| {
        let across = (at.0 + wide).min(x + w) - at.0.max(x);
        across >= SEEN && at.1 >= y && at.1 <= y + h - SEEN
    })
}

pub fn put_back(w: &WebviewWindow, dir: &Path) {
    let v = read(dir);
    let two = |v: &Value| Some((v[0].as_i64()?, v[1].as_i64()?));
    let screens: Vec<_> = w
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            (p.x.into(), p.y.into(), s.width.into(), s.height.into())
        })
        .collect();
    // A screen that is gone since leaves it in the middle of the one there is.
    if let (Some(at), Some(size)) = (two(&v["at"]), two(&v["size"]))
        && (400..20_000).contains(&size.0)
        && (300..20_000).contains(&size.1)
        && seen(at, size.0, &screens)
    {
        let _ = w.set_position(PhysicalPosition::new(at.0 as i32, at.1 as i32));
        let _ = w.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
    }
    if v["full"] == true {
        let _ = w.set_fullscreen(true);
    } else if v["large"] == true {
        let _ = w.maximize();
    }
}

#[cfg(test)]
mod tests {
    use super::seen;
    #[test]
    fn a_window_comes_back_only_where_it_can_be_reached() {
        let one = [(0, 0, 1440, 900)];
        let two = [(0, 0, 1440, 900), (1440, -200, 1920, 1080)];
        assert!(seen((100, 50), 1200, &one));
        assert!(seen((-900, 50), 1200, &one));
        assert!(!seen((-1150, 50), 1200, &one), "a sliver at the side");
        assert!(!seen((100, 850), 1200, &one), "under the bottom edge");
        assert!(!seen((1600, 0), 1200, &one), "on a screen that is gone");
        assert!(seen((1600, -100), 1200, &two));
    }
}
