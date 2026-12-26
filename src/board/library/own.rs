//! A person's own symbols and footprints, in `components.json` beside the
//! other things the app keeps. Those that come with Tessel cannot be changed,
//! so that "SOIC-8" means the same on every computer: one of the same name
//! that is brought in gets ", own" after it.
use super::{Footprint, Symbol, kicad, lands, symbols};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub symbols: Vec<Symbol>,
    pub footprints: Vec<Footprint>,
}
struct Shelf {
    own: Own,
    /// Where they are kept; nothing is written before the app says where.
    dir: Option<PathBuf>,
}
static SHELF: RwLock<Shelf> = RwLock::new(Shelf {
    own: Own {
        symbols: vec![],
        footprints: vec![],
    },
    dir: None,
});
fn shelf() -> RwLockReadGuard<'static, Shelf> {
    SHELF.read().unwrap_or_else(|e| e.into_inner())
}
fn open() -> RwLockWriteGuard<'static, Shelf> {
    SHELF.write().unwrap_or_else(|e| e.into_inner())
}

const FILE: &str = "components.json";
/// Read the person's own from where the app keeps its things.
pub fn load(dir: &Path) {
    let path = dir.join(FILE);
    let own = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            // Put it aside, so that saving the next one does not wipe it.
            let _ = std::fs::rename(&path, dir.join("components-unreadable.json"));
            Own::default()
        }),
        Err(_) => Own::default(),
    };
    *open() = Shelf {
        own,
        dir: Some(dir.into()),
    };
}
/// Change them and write them down. When that fails they stay as they were.
fn change<T>(f: impl FnOnce(&mut Own) -> Result<T, String>) -> Result<T, String> {
    let mut s = open();
    let mut next = s.own.clone();
    let out = f(&mut next)?;
    if let Some(dir) = &s.dir {
        let text = serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?;
        crate::api::write(&dir.join(FILE), text.as_bytes())?;
    }
    s.own = next;
    Ok(out)
}

pub fn all() -> Own {
    shelf().own.clone()
}
pub fn symbol(kind: &str) -> Option<Symbol> {
    let k = lands::plain(kind);
    let s = shelf();
    s.own
        .symbols
        .iter()
        .find(|s| lands::plain(&s.kind) == k)
        .cloned()
}
pub fn footprint(name: &str) -> Option<Footprint> {
    let n = lands::plain(name);
    let s = shelf();
    s.own
        .footprints
        .iter()
        .find(|f| lands::plain(&f.name) == n)
        .cloned()
}

fn free(name: &str, taken: bool) -> String {
    if taken {
        format!("{name}, own")
    } else {
        name.to_string()
    }
}
/// Keep them; one of the person's own with the same name gives way.
pub fn keep(mut new: Own) -> Result<Own, String> {
    for f in &mut new.footprints {
        f.name = f.name.trim().to_string();
        if f.name.is_empty() || f.pads.is_empty() {
            return Err("A footprint needs a name and at least one pad.".into());
        }
        let was = f.name.clone();
        f.name = free(&was, lands::find(&was).is_some());
        if f.name != was {
            // A symbol brought in beside it means this one.
            for l in new.symbols.iter_mut().flat_map(|s| &mut s.footprints) {
                if *l == was {
                    l.clone_from(&f.name);
                }
            }
        }
    }
    for s in &mut new.symbols {
        s.kind = s.kind.trim().to_string();
        if s.kind.is_empty() || s.pins.is_empty() {
            return Err("A symbol needs a name and at least one pin.".into());
        }
        s.kind = free(
            &s.kind,
            symbols::find(&s.kind).is_some() || super::parts::symbol(&s.kind).is_some(),
        );
    }
    change(|own| {
        for f in &new.footprints {
            own.footprints
                .retain(|o| lands::plain(&o.name) != lands::plain(&f.name));
            own.footprints.push(f.clone());
        }
        for s in &new.symbols {
            own.symbols
                .retain(|o| lands::plain(&o.kind) != lands::plain(&s.kind));
            own.symbols.push(s.clone());
        }
        Ok(())
    })?;
    Ok(new)
}
pub fn forget(symbol: &str, footprint: &str) -> Result<(), String> {
    change(|own| {
        let before = own.symbols.len() + own.footprints.len();
        own.symbols.retain(|s| s.kind != symbol);
        own.footprints.retain(|f| f.name != footprint);
        if own.symbols.len() + own.footprints.len() == before {
            return Err("Only a component of your own can be deleted.".into());
        }
        Ok(())
    })
}

/// Bring in the text of KiCad files, each told by what it says it is. A file
/// that cannot be read is named in the notes; it fails only when none can.
pub fn import(files: &[(String, String)]) -> Result<(Own, Vec<String>), String> {
    let (mut new, mut notes) = (Own::default(), vec![]);
    let mut failed = vec![];
    for (name, text) in files {
        let start = text.trim_start_matches('\u{feff}').trim_start();
        let done = if start.starts_with("(kicad_symbol_lib") {
            kicad::symbols(text).map(|(s, n)| {
                new.symbols.extend(s);
                n
            })
        } else if start.starts_with("(footprint") || start.starts_with("(module") {
            kicad::footprint(text).map(|(f, n)| {
                new.footprints.push(f);
                n
            })
        } else {
            Err("This is not a KiCad symbol or footprint file (.kicad_sym or .kicad_mod).".into())
        };
        match done {
            Ok(n) => notes.extend(n.into_iter().map(|n| format!("{name}: {n}"))),
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    if new == Own::default() {
        return Err(if failed.is_empty() {
            "No file was chosen.".into()
        } else {
            failed.join(" ")
        });
    }
    notes.extend(failed);
    let new = keep(new)?;
    for s in &new.symbols {
        if let Some(f) = s
            .footprints
            .first()
            .filter(|f| super::footprint(f).is_none())
        {
            notes.push(format!(
                "{} comes in \"{f}\", which is not in the library yet. Bring in its .kicad_mod file too.",
                s.kind
            ));
        }
    }
    Ok((new, notes))
}
