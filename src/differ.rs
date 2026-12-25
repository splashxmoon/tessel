//! What a suggestion would do to the model: which parts are new, gone,
//! changed or moved, what is added and cut away, and how sizes, weight and
//! goals change. Worked out on the finished shapes, not on the script.
use crate::goals::{Standing, Verdict};
use crate::mesh::Mesh;
use crate::script::{self, Model, Part, short};
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Beyond this many triangles in the two versions of a part, cutting one out
/// of the other takes too long to do while the person waits.
const HEAVY: usize = 400_000;
/// Faces that only touch, and curves cut into other facets, leave slivers.
const SLIVER: f64 = 0.01;

#[derive(Default)]
pub struct Desk {
    stop: Mutex<Arc<AtomicBool>>,
    /// What is added and taken away, in the order the last answer listed it.
    last: Mutex<Vec<Mesh>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum How {
    New,
    Gone,
    Changed,
    Moved,
    /// Another colour or material, or bought instead of made.
    Look,
    Same,
}
struct Pair {
    was: Option<usize>,
    now: Option<usize>,
    how: How,
    by: [f64; 3],
    added: Option<Manifold>,
    removed: Option<Manifold>,
    /// Too detailed to cut one out of the other.
    heavy: bool,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn bounds(m: &Manifold) -> ([f64; 3], [f64; 3]) {
    let b = m.bounding_box();
    ([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z])
}
fn size(m: &Manifold) -> [f64; 3] {
    let (lo, hi) = bounds(m);
    [0, 1, 2].map(|k| hi[k] - lo[k])
}
fn some(m: Manifold) -> Option<Manifold> {
    (m.volume() > SLIVER).then_some(m)
}

/// The parts of both, matched by name; the second "foot" is the second again.
fn pairs(a: &Model, b: &Model) -> Vec<(Option<usize>, Option<usize>)> {
    let named = |m: &Model| {
        let mut n: HashMap<String, usize> = HashMap::new();
        let mut of = |p: &Part| {
            let c = n.entry(p.name.clone()).or_default();
            *c += 1;
            (p.name.clone(), *c)
        };
        m.parts.iter().map(&mut of).collect::<Vec<_>>()
    };
    let (x, y) = (named(a), named(b));
    let mut out: Vec<_> = (y.iter().enumerate())
        .map(|(j, k)| (x.iter().position(|q| q == k), Some(j)))
        .collect();
    out.extend(
        (0..x.len())
            .filter(|i| !y.contains(&x[*i]))
            .map(|i| (Some(i), None)),
    );
    out
}

fn pair(a: &Model, b: &Model, was: Option<usize>, now: Option<usize>) -> Pair {
    let mut p = Pair {
        was,
        now,
        how: How::Same,
        by: [0.0; 3],
        added: None,
        removed: None,
        heavy: false,
    };
    let (Some(i), Some(j)) = (was, now) else {
        p.how = if was.is_none() { How::New } else { How::Gone };
        p.added = now.and_then(|j| some((*b.solids[j]).clone()));
        p.removed = was.and_then(|i| some((*a.solids[i]).clone()));
        return p;
    };
    let (q, r) = (&a.parts[i], &b.parts[j]);
    if (q.color, q.aid, &q.material) != (r.color, r.aid, &r.material) {
        p.how = How::Look;
    }
    if q.mesh.verts == r.mesh.verts && q.mesh.tris == r.mesh.tris {
        return p;
    }
    let (s, t) = (&*a.solids[i], &*b.solids[j]);
    // The same shape elsewhere: it fits itself once it is brought back.
    let ((from, _), (to, _)) = (bounds(s), bounds(t));
    let by = [0, 1, 2].map(|k| to[k] - from[k]);
    let near = |x: f64, y: f64, e: f64| (x - y).abs() <= e * x.abs().max(y.abs()).max(1.0);
    let alike = near(s.volume(), t.volume(), 1e-6)
        && near(s.surface_area(), t.surface_area(), 1e-6)
        && (0..3).all(|k| (size(s)[k] - size(t)[k]).abs() < 1e-4);
    p.heavy = s.num_tri() + t.num_tri() > HEAVY;
    let moved = by.iter().any(|d| d.abs() > 1e-4);
    if alike && moved && !p.heavy {
        let there = s.translate(Vec3::new(by[0], by[1], by[2]));
        if there.difference(t).volume() <= SLIVER {
            (p.how, p.by) = (How::Moved, by);
        }
    }
    if p.heavy {
        p.how = How::Changed;
        return p;
    }
    p.added = some(t.difference(s));
    p.removed = some(s.difference(t));
    if p.how != How::Moved && (p.added.is_some() || p.removed.is_some()) {
        p.how = How::Changed;
    }
    p
}

/// Goals that stand otherwise with the suggestion. One that a test decides
/// was not tested on it, so there is no figure for it, only that.
fn goals(was: &[Verdict], now: &[Verdict], shape: bool) -> Vec<Value> {
    let key = |v: &Verdict| (v.title.clone(), v.part.clone(), v.test);
    let one = |v: Option<&Verdict>| {
        v.map(|v| json!({"state": v.state, "figure": v.figure, "limit": v.limit, "why": v.why}))
    };
    let mut out = Vec::new();
    for v in now {
        let old = was.iter().find(|o| key(o) == key(v));
        let retest = shape
            && v.test.is_some()
            && old.is_some_and(|o| matches!(o.state, Standing::Pass | Standing::Fail));
        let differs =
            old.is_none_or(|o| (o.state, &o.figure, &o.limit) != (v.state, &v.figure, &v.limit));
        if differs || retest {
            out.push(
                json!({"title": v.title, "part": v.part, "test": v.test, "retest": retest,
                            "from": one(old), "to": one(Some(v))}),
            );
        }
    }
    for o in was.iter().filter(|o| !now.iter().any(|v| key(v) == key(o))) {
        out.push(
            json!({"title": o.title, "part": o.part, "test": o.test, "retest": false,
                        "from": one(Some(o)), "to": Value::Null}),
        );
    }
    out
}

impl Desk {
    /// Build `src` and hold it against `a`. `density` is for parts that do
    /// not say what they are made of.
    pub fn run(
        &self,
        a: &Arc<Model>,
        src: &str,
        density: f64,
        verdicts: &dyn Fn(&Arc<Model>) -> Vec<Verdict>,
    ) -> Result<Value, String> {
        let stop = crate::api::renew(&self.stop);
        let gone = || stop.load(Ordering::Relaxed);
        let b = Arc::new(script::build(src, &HashMap::new(), stop.clone())?);
        let list: Vec<Pair> = pairs(a, &b)
            .into_par_iter()
            .filter(|_| !gone())
            .map(|(i, j)| pair(a, &b, i, j))
            .collect();
        if gone() {
            return Err("superseded".into());
        }
        let dense = |p: &Part| {
            if p.material.is_empty() {
                Some(density)
            } else {
                crate::engineering::material(&p.material).map(|m| m.density)
            }
        };
        // Of what is made here; a part of unknown stuff leaves no total.
        let weight = |m: &Model| -> Option<f64> {
            (m.parts.iter().zip(&m.solids).filter(|(p, _)| !p.aid))
                .map(|(p, s)| dense(p).map(|d| d * s.volume() / 1000.0))
                .sum()
        };
        let mut meshes = Vec::new();
        let mut pieces = Vec::new();
        let mut parts = Vec::new();
        for p in list.iter().filter(|p| p.how != How::Same) {
            let part = p
                .now
                .map_or_else(|| &a.parts[p.was.unwrap_or(0)], |j| &b.parts[j]);
            let solid = |m: &Model, i: Option<usize>| i.map(|i| m.solids[i].clone());
            let (s, t) = (solid(a, p.was), solid(&b, p.now));
            for (kind, m) in [("added", &p.added), ("removed", &p.removed)] {
                if let Some(m) = m {
                    pieces.push(json!({"part": parts.len(), "kind": kind}));
                    meshes.push(Mesh::from_solid(m));
                }
            }
            let place = [&p.added, &p.removed].into_iter().flatten().map(bounds);
            let place = place.reduce(|x, y| {
                (
                    [0, 1, 2].map(|k| x.0[k].min(y.0[k])),
                    [0, 1, 2].map(|k| x.1[k].max(y.1[k])),
                )
            });
            let (lo, hi) = place
                .or_else(|| t.as_ref().or(s.as_ref()).map(|m| bounds(m)))
                .unwrap_or_default();
            let volume = |m: &Option<Manifold>| m.as_ref().map_or(0.0, |m| m.volume());
            parts.push(json!({
                "name": part.name, "was": p.was, "now": p.now,
                "how": match p.how { How::New => "new", How::Gone => "gone", How::Changed => "changed", How::Moved => "moved", _ => "look" },
                "by": p.by, "heavy": p.heavy, "lo": lo, "hi": hi,
                "added_mm3": volume(&p.added), "removed_mm3": volume(&p.removed),
                "from": s.map(|m| size(&m)), "to": t.map(|m| size(&m)),
            }));
        }
        let shape = !pieces.is_empty() || list.iter().any(|p| p.heavy);
        let goals = goals(&verdicts(a), &verdicts(&b), shape);
        // Checked and stored under one lock, so that an old answer never
        // leaves its shapes under a newer one.
        let mut last = lock(&self.last);
        if gone() {
            return Err("superseded".into());
        }
        *last = meshes;
        Ok(json!({
            "parts": parts, "pieces": pieces, "goals": goals,
            "grams": {"from": weight(a), "to": weight(&b)},
            "size": {"from": size(&a.solid), "to": size(&b.solid)},
            "words": words(a, &b, &list),
        }))
    }

    /// The shapes of the last answer: how many, then each as in "try".
    pub fn bin(&self, put: impl Fn(&mut Vec<u8>, &Mesh)) -> Vec<u8> {
        let list = lock(&self.last);
        let mut out = (list.len() as u32).to_le_bytes().to_vec();
        list.iter().for_each(|m| put(&mut out, m));
        out
    }
}

/// One line for each part, for those who cannot see the picture.
fn words(a: &Model, b: &Model, list: &[Pair]) -> Vec<String> {
    let by = |m: &Manifold| size(m).map(short).join(" x ");
    list.iter()
        .filter_map(|p| {
            let name = p
                .now
                .map_or_else(|| p.was.map(|i| &a.parts[i]), |j| Some(&b.parts[j]))?;
            let name = &name.name;
            let (s, t) = (p.was.map(|i| &a.solids[i]), p.now.map(|j| &b.solids[j]));
            Some(match (p.how, s, t) {
                (How::New, _, Some(t)) => format!("{name} is new, {} mm", by(t)),
                (How::Gone, ..) => format!("{name} is taken away"),
                (How::Moved, ..) => {
                    let far: Vec<String> = ["x", "y", "z"]
                        .iter()
                        .zip(p.by)
                        .filter(|(_, d)| d.abs() > 1e-4)
                        .map(|(k, d)| format!("{} mm in {k}", short(d)))
                        .collect();
                    format!("{name} moves {}", far.join(", "))
                }
                (How::Changed, Some(s), Some(t)) if by(s) != by(t) => {
                    format!("{name} goes from {} to {} mm", by(s), by(t))
                }
                (How::Changed, ..) => format!("{name} changes shape, its size stays"),
                (How::Look, ..) => format!("{name} changes colour or material"),
                _ => return None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(a: &str, b: &str) -> (Value, Desk) {
        let d = Desk::default();
        let m = Arc::new(script::build_simple(a).unwrap());
        let v = d.run(&m, b, 1.24, &|m| {
            crate::goals::Checks::default().list(m, "PLA")
        });
        (v.unwrap(), d)
    }
    fn close(v: &Value, to: f64) {
        let v = v.as_f64().unwrap();
        assert!((v - to).abs() < 1e-3 * to.max(1.0), "{v} is not {to}");
    }

    #[test]
    fn says_what_is_added_and_taken_away() {
        let (v, d) = held(
            "part(\"box\", box(10, 10, 10));\npart(\"lid\", box(5, 5, 1).move(20, 0, 0));",
            "part(\"box\", box(12, 10, 10) - box(4, 4, 30).move(1, 1, 0));\npart(\"pin\", box(1, 1, 1));",
        );
        let by = |n: &str| {
            v["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == n)
                .unwrap()
                .clone()
        };
        let b = by("box");
        assert_eq!(b["how"], "changed");
        assert_eq!(
            (by("lid")["how"].as_str(), by("pin")["how"].as_str()),
            (Some("gone"), Some("new"))
        );
        // Every figure follows from the boxes themselves.
        assert!(b["added_mm3"].as_f64().unwrap() > 0.0 && b["removed_mm3"].as_f64().unwrap() > 0.0);
        close(&v["grams"]["from"], (1000.0 + 25.0) * 1.24 / 1000.0);
        let n = v["pieces"].as_array().unwrap().len();
        assert_eq!(n, 4);
        let bin = d.bin(|out, _| out.push(7));
        assert_eq!((bin[0] as usize, bin.len()), (n, 4 + n));
    }

    #[test]
    fn a_part_that_only_moved_is_not_a_change_of_shape() {
        let (v, _) = held(
            "part(\"a\", box(10, 10, 10));",
            "part(\"a\", box(10, 10, 10).move(3, 0, -2));",
        );
        assert_eq!(v["parts"][0]["how"], "moved");
        assert_eq!(v["words"][0], "a moves 3 mm in x, -2 mm in z");
        let (v, _) = held(
            "part(\"a\", box(10, 10, 10));",
            "part(\"a\", box(10, 10, 10));",
        );
        assert_eq!(
            (v["parts"].as_array().unwrap().len(), &v["goals"]),
            (0, &json!([]))
        );
    }

    #[test]
    fn a_goal_that_turns_is_named_and_a_tested_one_gets_no_figure() {
        let (v, _) = held(
            "part(\"a\", box(10, 10, 10));\ngoal(\"weight < 2 g\");",
            "part(\"a\", box(20, 10, 10));\ngoal(\"weight < 2 g\");",
        );
        let g = &v["goals"][0];
        assert_eq!(
            (&g["from"]["state"], &g["to"]["state"]),
            (&json!("pass"), &json!("fail"))
        );
    }

    #[test]
    fn a_script_that_does_not_build_is_an_error_and_keeps_nothing() {
        let m = Arc::new(script::build_simple("part(\"a\", box(1, 1, 1));").unwrap());
        let d = Desk::default();
        assert!(d.run(&m, "part(\"a\", box(1, 1", 1.0, &|_| vec![]).is_err());
        assert_eq!(d.bin(|_, _| ()), vec![0; 4]);
    }
}
