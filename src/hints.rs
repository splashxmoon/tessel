//! A quiet second pair of eyes: the few things most worth knowing about the
//! model on show, from checks that are there anyway and cost no agent turn.
//! It only looks. Nothing here changes a model or starts a test.
use crate::goals::{Standing, Verdict};
use crate::inspect::{self, Facts, Round};
use crate::print::{self, Machine, Material};
use crate::script::{Model, short};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

type P3 = [f64; 3];

/// Where on the model, exact enough to light up.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Place {
    /// The part's place in the model's list, and its name.
    pub part: Option<usize>,
    pub name: String,
    pub at: P3,
    /// The room it takes, to look at.
    pub lo: P3,
    pub hi: P3,
}

#[derive(Clone, Debug, Serialize)]
pub struct Hint {
    /// The same for the same trouble at the same parts, for "Don't show again".
    pub key: String,
    /// "clash", "goal", "loose", "screw", "print" or "make".
    pub kind: &'static str,
    pub title: String,
    pub why: String,
    pub place: Option<Place>,
}

#[derive(Debug, Default, Serialize)]
pub struct Found {
    pub hints: Vec<Hint>,
    /// What was not looked at, and why; empty when all was.
    pub skipped: String,
}

/// Beyond this many triangles the checks would keep the computer busy.
const HEAVY: usize = 600_000;

/// A pressed fit overlaps on purpose. ISO 286's H7/p6 to H7/s6, the usual
/// press fits, overlap at most 0.06 mm across up to 50 mm, 0.03 a side.
const PRESSED: f64 = 0.06;

/// Coarse thread sizes and the height of their standard nut, ISO 4032: a nut
/// that high holds as much as its screw, so that is the least thread to want.
const NUTS: [(f64, f64); 9] = [
    (2.0, 1.6),
    (2.5, 2.0),
    (3.0, 2.4),
    (4.0, 3.2),
    (5.0, 4.7),
    (6.0, 5.2),
    (8.0, 6.8),
    (10.0, 8.4),
    (12.0, 10.8),
];

fn sub(a: P3, b: P3) -> P3 {
    [0, 1, 2].map(|k| a[k] - b[k])
}
fn dot(a: P3, b: P3) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}
fn mid(a: P3, b: P3) -> P3 {
    [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0)
}

/// A screw in the hole its thread goes into.
struct Held {
    screw: usize,
    hole: usize,
    d: f64,
    /// How much thread is in the hole; below zero it stops short by that.
    deep: f64,
    /// What the two share when all is well: the thread's own metal.
    shared: f64,
    at: P3,
}

/// The rod of a screw: a bought part with a round of a thread's size and a
/// head wider than it. Gives the size, and the rod from the head to its tip.
fn shank(m: &Model, f: &Facts, i: usize) -> Option<(f64, P3, P3)> {
    let p = &f.parts[i];
    if !m.parts[i].aid {
        return None;
    }
    let long = |r: &&Round| dot(sub(r.to, r.from), sub(r.to, r.from));
    let r = (p.rounds.iter())
        .filter(|r| !r.hole && NUTS.iter().any(|(d, _)| (d - r.diameter).abs() < 0.03))
        .max_by(|a, b| long(a).total_cmp(&long(b)))?;
    let l = long(&r).sqrt();
    if l < 0.5 {
        return None;
    }
    let axis = sub(r.to, r.from).map(|x| x / l);
    // Only along x, y or z can its box tell the head from the tip.
    let k = (0..3).find(|k| axis[*k].abs() > 0.999)?;
    let wide = (0..3)
        .filter(|j| *j != k)
        .all(|j| p.hi[j] - p.lo[j] > 1.4 * r.diameter);
    let end = |q: P3| (q[k] - p.lo[k]).abs() < 0.02 || (q[k] - p.hi[k]).abs() < 0.02;
    match (wide, end(r.from), end(r.to)) {
        (true, true, false) => Some((r.diameter, r.to, r.from)),
        (true, false, true) => Some((r.diameter, r.from, r.to)),
        _ => None,
    }
}

fn screws(m: &Model, f: &Facts) -> Vec<Held> {
    let mut out = Vec::new();
    for i in 0..f.parts.len() {
        let Some((d, head, tip)) = shank(m, f, i) else {
            continue;
        };
        let l = dot(sub(tip, head), sub(tip, head)).sqrt();
        let axis = sub(tip, head).map(|x| x / l);
        let mut best: Option<Held> = None;
        for (j, p) in f.parts.iter().enumerate().filter(|(j, _)| *j != i) {
            // A hole across the thread leaves it in pieces: they count together.
            let mut own: Option<Held> = None;
            for h in p.rounds.iter().filter(|h| h.hole) {
                // Drilled for a thread, or for a screw that cuts its own.
                if h.diameter < 0.7 * d || h.diameter > 0.95 * d {
                    continue;
                }
                let off = |q: P3| {
                    let v = sub(q, head);
                    let t = dot(v, axis);
                    (t, dot(v, v) - t * t)
                };
                let ((a, x), (b, y)) = (off(h.from), off(h.to));
                if x.max(y) > 0.01 {
                    continue;
                }
                let (from, to) = (a.min(b), a.max(b));
                // A hole behind the head, or far beyond the tip, is another's.
                if to < 0.0 || from - l > 2.0 * d {
                    continue;
                }
                let deep = to.min(l) - from.max(0.0);
                let ring = std::f64::consts::PI / 4.0 * (d * d - h.diameter * h.diameter);
                if let Some(o) = own.as_mut().filter(|o| o.deep > 0.0 && deep > 0.0) {
                    o.deep += deep;
                    o.shared += ring * deep;
                } else if own.as_ref().is_none_or(|b| deep > b.deep) {
                    let t = from.max(0.0);
                    own = Some(Held {
                        screw: i,
                        hole: j,
                        d,
                        deep,
                        shared: ring * deep.max(0.0),
                        at: [0, 1, 2].map(|k| head[k] + axis[k] * t),
                    });
                }
            }
            if let Some(o) = own.filter(|o| best.as_ref().is_none_or(|b| o.deep > b.deep)) {
                best = Some(o);
            }
        }
        out.extend(best);
    }
    out
}

/// What is most worth knowing, worst first, whole parts at a time.
pub fn find(
    m: &Model,
    machine: &Machine,
    mat: &Material,
    goals: &[Verdict],
    stop: &AtomicBool,
) -> Result<Found, String> {
    let left = || {
        if stop.load(Ordering::Relaxed) {
            Err("superseded".to_string())
        } else {
            Ok(())
        }
    };
    let mut out: Vec<Hint> = Vec::new();
    let mut found = Found::default();
    let name = |i: usize| m.parts[i].name.clone();
    let spot = |i: usize, at: P3, lo: P3, hi: P3| {
        Some(Place {
            part: Some(i),
            name: name(i),
            at,
            lo,
            hi,
        })
    };

    // A goal that fails is the person's own yardstick, so it comes first.
    for g in goals.iter().filter(|g| g.state == Standing::Fail) {
        let part = m.parts.iter().position(|p| p.name == g.part);
        out.push(Hint {
            key: format!("goal|{}|{}", g.title, g.part),
            kind: "goal",
            title: format!("A goal is not met: {}", g.title),
            why: g.why.clone(),
            place: part.and_then(|i| {
                let (lo, hi) = m.parts[i].mesh.bounds();
                let (lo, hi) = (lo.map(f64::from), hi.map(f64::from));
                spot(i, mid(lo, hi), lo, hi)
            }),
        });
    }

    if m.mesh.tris.len() > HEAVY {
        found.skipped = "This model is too detailed to look over by itself. Print and Make still check it when you ask.".into();
        found.hints = out;
        return Ok(found);
    }

    let f = inspect::facts(m);
    left()?;
    let held = screws(m, &f);
    for c in &f.clashes {
        let (a, b) = (&f.parts[c.a], &f.parts[c.b]);
        let screw = held
            .iter()
            .find(|h| (h.screw, h.hole) == (c.a, c.b) || (h.screw, h.hole) == (c.b, c.a));
        let place = spot(c.a, mid(c.lo, c.hi), c.lo, c.hi);
        if let Some(h) = screw {
            // The thread itself sits in the wall of its hole.
            if c.volume_mm3 <= h.shared * 1.15 + 0.5 {
                continue;
            }
            let (s, w) = (name(h.screw), name(h.hole));
            out.push(Hint {
                key: format!("screw|{s}|{w}|long"),
                kind: "screw",
                title: format!("{s} is too long for its hole"),
                why: format!(
                    "It runs into solid material in {w}, so it would stop before the head is down. Take a shorter screw or drill deeper."
                ),
                place,
            });
            continue;
        }
        // Spread over the skin of what they share, a pressed fit is thin.
        let shared = m.solids[c.a].intersection(&m.solids[c.b]);
        let thick = 2.0 * shared.volume() / shared.surface_area().max(1e-9);
        if thick < PRESSED {
            continue;
        }
        out.push(Hint {
            key: format!("clash|{}|{}", a.name, b.name),
            kind: "clash",
            title: format!("{} and {} run into each other", a.name, b.name),
            why: format!(
                "They share {} mm³, so both cannot be there as drawn.",
                short((c.volume_mm3 * 10.0).round() / 10.0)
            ),
            place,
        });
    }
    if f.parts.len() > 40 {
        found.skipped =
            "With more than 40 parts, whether they run into each other is not looked at here."
                .into();
    }
    for h in &held {
        let least = NUTS
            .iter()
            .find(|n| (n.0 - h.d).abs() < 0.03)
            .map_or(0.0, |n| n.1);
        if h.deep >= least - 0.02 {
            continue;
        }
        let (s, w) = (name(h.screw), name(h.hole));
        let size = short((h.d * 10.0).round() / 10.0);
        let mm = |v: f64| short((v * 10.0).round() / 10.0);
        let (title, why) = if h.deep <= 0.0 {
            (
                format!("{s} does not reach its thread"),
                format!(
                    "It ends {} mm before the hole in {w}. Take a longer screw.",
                    mm(-h.deep)
                ),
            )
        } else {
            (
                format!("{s} holds by too little thread"),
                format!(
                    "Only {} mm of it is in {w}. A standard M{size} nut has {} mm, and plastic wants more than that.",
                    mm(h.deep),
                    mm(least)
                ),
            )
        };
        let (lo, hi) = (h.at.map(|x| x - h.d), h.at.map(|x| x + h.d));
        out.push(Hint {
            key: format!("screw|{s}|{w}|short"),
            kind: "screw",
            title,
            why,
            place: spot(h.screw, h.at, lo, hi),
        });
    }
    for (i, p) in f.parts.iter().enumerate() {
        if m.parts[i].aid || p.loose.len() < 2 {
            continue;
        }
        let (lo, hi, _) = p.loose[0];
        out.push(Hint {
            key: format!("loose|{}", p.name),
            kind: "loose",
            title: format!("{} is in {} pieces", p.name, p.loose.len()),
            why: "They do not touch, so it would come out as loose pieces. That is fine if you meant it.".into(),
            place: spot(i, mid(lo, hi), lo, hi),
        });
    }
    left()?;

    // How it is made: the rules of the shop for metal, of the printer for
    // everything else.
    let made = crate::making::check(m);
    left()?;
    for p in made.pieces.iter().filter(|p| p.family == "metal") {
        let way = (p.ways.iter().find(|w| Some(w.process) == p.best))
            .or_else(|| p.ways.iter().find(|w| w.verdict == "changes"));
        let Some((w, x)) = way.and_then(|w| {
            let x = w.findings.iter().find(|x| x.level == "stop")?;
            Some((w, x))
        }) else {
            continue;
        };
        let r = 3.0;
        out.push(Hint {
            key: format!("make|{}|{}|{}", p.name, w.process, x.kind),
            kind: "make",
            title: format!("{}: {}", p.name, x.title),
            why: format!("{} {}", x.detail, x.fix),
            place: spot(p.part, x.at, x.at.map(|v| v - r), x.at.map(|v| v + r)),
        });
    }
    if !made.pieces.is_empty() && made.pieces.iter().all(|p| p.family != "metal") {
        let c = print::check(m, machine, mat);
        left()?;
        for x in c.issues.iter().filter(|x| x.level == "stop") {
            // Several pieces that need more than one bed are no fault.
            if x.title == "Not everything fits on the bed" {
                continue;
            }
            let place = (x.mark == Some("thin")).then(|| thinnest(m)).flatten();
            out.push(Hint {
                key: format!(
                    "print|{}|{}",
                    x.title,
                    place.as_ref().map_or("", |p| &p.name)
                ),
                kind: "print",
                title: x.title.clone(),
                why: x.detail.clone(),
                place,
            });
        }
    }
    let rank = |k: &str| {
        ["goal", "clash", "screw", "print", "make", "loose"]
            .iter()
            .position(|x| *x == k)
    };
    out.sort_by_key(|h| rank(h.kind));
    // Six holes with one fault are one thing to know.
    let mut seen = std::collections::HashSet::new();
    out.retain(|h| seen.insert(h.key.clone()));
    found.hints = out;
    Ok(found)
}

/// Where the thinnest wall of a printed part is.
fn thinnest(m: &Model) -> Option<Place> {
    let all = inspect::thickness(m);
    let (i, t, _) = (all.iter().enumerate())
        .filter(|(i, _)| !m.parts[*i].aid)
        .flat_map(|(i, l)| l.iter().enumerate().map(move |(t, w)| (i, t, *w)))
        .filter(|x| x.2 > 0.0)
        .min_by(|a, b| a.2.total_cmp(&b.2))?;
    let c = m.parts[i].mesh.corners(t).map(|p| p.map(f64::from));
    let at = [0, 1, 2].map(|k| (c[0][k] + c[1][k] + c[2][k]) / 3.0);
    Some(Place {
        part: Some(i),
        name: m.parts[i].name.clone(),
        at,
        lo: at.map(|v| v - 3.0),
        hi: at.map(|v| v + 3.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::build_simple;

    fn look(src: &str) -> Vec<Hint> {
        let m = build_simple(src).unwrap();
        let g = crate::goals::Checks::default().list(&std::sync::Arc::new(m.clone()), "PLA");
        let (p, q) = (print::machine(""), print::material("PLA"));
        find(&m, p, q, &g, &AtomicBool::new(false)).unwrap().hints
    }
    fn kinds(src: &str) -> Vec<&'static str> {
        look(src).iter().map(|h| h.kind).collect()
    }
    /// A plate with a clearance hole on a block tapped `deep`, and an M4 screw.
    fn joint(length: f64, deep: f64) -> String {
        format!(
            "part(\"plate\", box(20, 20, 5) - cylinder(2.25, 5));
             part(\"block\", box(20, 20, 20).move(0, 0, -20) - cylinder(1.65, {deep}).move(0, 0, -{deep}));
             part(\"screw\", screw(\"M4\", {length}).move(0, 0, 5)); not_printed(\"screw\");"
        )
    }

    #[test]
    fn a_sound_model_gets_no_hints() {
        assert_eq!(kinds("part(\"a\", box(20, 20, 10));"), Vec::<&str>::new());
    }

    #[test]
    fn a_clash_says_where() {
        let l = look("part(\"a\", box(20, 20, 10));\npart(\"b\", box(20, 20, 10).move(15, 0, 0));");
        assert_eq!((l[0].kind, l[0].key.as_str()), ("clash", "clash|a|b"));
        let p = l[0].place.as_ref().unwrap();
        // They share a slab 5 mm wide, 20 deep and 10 high.
        assert!(l[0].why.contains("1000 mm³"), "{}", l[0].why);
        assert!((p.hi[0] - p.lo[0] - 5.0).abs() < 1e-3);
    }

    #[test]
    fn a_press_fit_is_no_clash() {
        // 0.04 mm on the diameter, within ISO 286's H7/s6 for 8 mm.
        let src = |over: f64| {
            format!(
                "part(\"hub\", cylinder(10, 10) - cylinder(4, 10));\npart(\"pin\", cylinder({}, 10));",
                4.0 + over / 2.0
            )
        };
        assert!(!kinds(&src(0.04)).contains(&"clash"));
        assert!(kinds(&src(1.0)).contains(&"clash"));
    }

    #[test]
    fn a_screw_must_reach_far_enough_into_its_thread() {
        // 5 mm of plate, so an M4 x 12 has 7 mm of thread in the block.
        assert_eq!(kinds(&joint(12.0, 10.0)), Vec::<&str>::new());
        // ISO 4032 gives an M4 nut 3.2 mm: 3 is short of it, 3.2 is not.
        assert_eq!(kinds(&joint(8.2, 10.0)), Vec::<&str>::new());
        let l = look(&joint(8.0, 10.0));
        assert_eq!(l[0].key, "screw|screw|block|short");
        assert!(l[0].why.contains("Only 3 mm"), "{}", l[0].why);
        let l = look(&joint(4.0, 10.0));
        assert!(l[0].title.contains("does not reach"), "{}", l[0].title);
        assert!(l[0].why.contains("ends 1 mm before"), "{}", l[0].why);
        // A slot across the thread leaves 2.5 mm above it and 2.5 mm below: 5 in all.
        let cut = joint(12.0, 10.0).replace(
            "cylinder(1.65, 10)",
            "box(20, 5, 2).move(0, 0, -4.5) - cylinder(1.65, 10)",
        );
        assert_eq!(kinds(&cut), Vec::<&str>::new());
        // Deeper than its hole.
        assert_eq!(look(&joint(20.0, 10.0))[0].key, "screw|screw|block|long");
    }

    #[test]
    fn a_failing_goal_comes_first() {
        let l = kinds(
            "part(\"a\", box(20, 20, 10));\npart(\"b\", box(20, 20, 10).move(15, 0, 0));\ngoal(\"weight < 1 g\");",
        );
        assert_eq!(l[..2], ["goal", "clash"]);
    }

    #[test]
    fn loose_pieces_and_walls_no_printer_can_make() {
        assert!(
            kinds("part(\"a\", box(9, 9, 9) + box(9, 9, 9).move(30, 0, 0));").contains(&"loose")
        );
        let l = look("part(\"a\", box(20, 20, 2) + box(20, 0.2, 15));");
        let h = l.iter().find(|h| h.kind == "print").unwrap();
        assert_eq!(h.place.as_ref().unwrap().name, "a");
    }

    #[test]
    fn a_newer_model_ends_the_look() {
        let m = build_simple("part(\"a\", box(1, 1, 1));").unwrap();
        let (p, q) = (print::machine(""), print::material("PLA"));
        assert_eq!(
            find(&m, p, q, &[], &AtomicBool::new(true)).unwrap_err(),
            "superseded"
        );
    }
}
