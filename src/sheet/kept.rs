//! What a solid of the script still is, besides a solid: a sheet, or a frame.
//!
//! Solids go through a good many hands in a script. So the sheet is not a part
//! of the solid but kept beside it, found again by the solid itself: moving
//! moves it, cutting cuts it too, and anything that adds metal ends it.
use super::Sheet;
use crate::frame;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use serde::ser::SerializeSeq;
use serde::{Serialize, Serializer};
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone)]
pub enum Kept {
    Sheet(Arc<Sheet>),
    Frame(Arc<frame::Frame>),
}

/// The parts of a finished model that are sheets or frames.
#[derive(Clone, Default)]
pub struct Work(pub Vec<(usize, Kept)>);
impl Work {
    pub fn of(&self, part: usize) -> Option<&Kept> {
        self.0.iter().find(|k| k.0 == part).map(|k| &k.1)
    }
}
impl std::fmt::Debug for Work {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} kept", self.0.len())
    }
}
impl Serialize for Work {
    /// Only what the window needs to know which parts these are.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut l = s.serialize_seq(Some(self.0.len()))?;
        for (part, k) in &self.0 {
            l.serialize_element(&match k {
                Kept::Sheet(s) => json!({"part": part, "kind": "sheet", "thickness": s.t,
                    "radius": s.radius, "bends": s.bends.len()}),
                Kept::Frame(f) => {
                    json!({"part": part, "kind": "frame", "members": f.members.len(),
                        "nodes": f.nodes().iter().map(|n| n.at).collect::<Vec<_>>()})
                }
            })?;
        }
        l.end()
    }
}

type Known = HashMap<usize, (Arc<Manifold>, Kept)>;
thread_local! {
    /// By the address of the solid, which is held here so that it stays its own.
    static KNOWN: RefCell<Known> = RefCell::default();
}

/// Before and after a script runs.
pub(crate) fn clear() {
    KNOWN.take();
}
pub(crate) fn keep(m: &Arc<Manifold>, k: Kept) {
    KNOWN.with_borrow_mut(|l| l.insert(Arc::as_ptr(m) as usize, (m.clone(), k)));
}
pub(crate) fn find(m: &Arc<Manifold>) -> Option<Kept> {
    KNOWN.with_borrow(|l| l.get(&(Arc::as_ptr(m) as usize)).map(|k| k.1.clone()))
}

/// A solid was turned, moved or mirrored.
pub(crate) fn placed(was: &Arc<Manifold>, now: &Arc<Manifold>, lin: super::Turn, d: [f64; 3]) {
    let k = match find(was) {
        Some(Kept::Sheet(s)) => s.placed(lin, d).map(|s| Kept::Sheet(Arc::new(s))),
        Some(Kept::Frame(f)) => f.placed(lin, d).map(|f| Kept::Frame(Arc::new(f))),
        None => None,
    };
    if let Some(k) = k {
        keep(now, k);
    }
}

/// A solid was cut with another.
pub(crate) fn cut(was: &Arc<Manifold>, with: &Manifold, now: &Arc<Manifold>) {
    let k = match find(was) {
        Some(Kept::Sheet(s)) => {
            let mut s = (*s).clone();
            let full = metal(&s);
            s.cut(with, 0.0);
            let gone = full - metal(&s);
            square(&mut s, gone, was.volume() - now.volume());
            Kept::Sheet(Arc::new(s))
        }
        Some(Kept::Frame(f)) => {
            let mut f = (*f).clone();
            f.drilled |= was.volume() - now.volume() > 1e-6;
            Kept::Frame(Arc::new(f))
        }
        None => return,
    };
    keep(now, k);
}

/// A solid was changed some other way: a cut if nothing was added to it.
pub(crate) fn changed(was: &Arc<Manifold>, now: &Arc<Manifold>) {
    if find(was).is_none() {
        return;
    }
    let more = now.difference(was).volume();
    if more > 1e-4 * was.volume().max(1.0) {
        return;
    }
    cut(was, &was.boolean(now, OpType::Subtract), now);
}

const SLANTED: &str = "Some cuts are not square through the sheet, such as a countersink or a pocket. The flat pattern shows them where they pass the middle of the sheet, and they are finished after.";

/// How much metal the sheet holds.
fn metal(s: &Sheet) -> f64 {
    (s.panels.iter())
        .map(|p| p.region.area() * s.t)
        .chain(s.bends.iter().map(|b| {
            // The middle of the sheet is longer or shorter than the strip.
            let mid = b.angle.abs() * (b.r + s.t / 2.0);
            b.region.area() * s.t * mid / b.ba
        }))
        .sum()
}
/// Notes when a cut took more or less out of the solid than out of the sheet.
fn square(s: &mut Sheet, gone: f64, cut: f64) {
    if (gone - cut).abs() > 0.02 * s.t.powi(3) + 0.02 * cut && !s.notes.iter().any(|n| n == SLANTED)
    {
        s.notes.push(SLANTED.into());
    }
}
