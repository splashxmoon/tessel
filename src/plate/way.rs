//! Which way up to print a piece, and why.
use crate::arrange::{Body, Turn, downward, lay_down, squared};
use crate::mesh::{V3, dot, len};
use manifold_rust::linalg::{Mat3x4, Vec3};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct Way {
    pub turn: Turn,
    /// "best", "now", "strong", "clean" or "looks": what it is the pick for.
    pub picks: Vec<&'static str>,
    pub why: Vec<String>,
    /// Air under the overhangs that props would have to fill, cm3.
    pub under: f64,
    pub high: f64,
    /// What touches the bed, mm2.
    pub contact: f64,
    /// The smallest layer in the middle nine tenths, mm2: where it snaps.
    pub neck: f64,
    /// Shallow slopes, which show their stairs, and faces that props scar, mm2.
    pub rough: f64,
    /// How easily it snaps between two layers: height over the width of the
    /// neck. Layers hold together less well than lines hold along their way.
    pub slender: f64,
}

fn weigh(b: &Body, down: V3, turn: Turn, scale: f64) -> Way {
    let m = &b.mesh;
    let (mut floor, mut top) = (f32::MIN, f32::MAX);
    for v in &m.verts {
        let d = dot(*v, down);
        floor = floor.max(d);
        top = top.min(d);
    }
    let k = scale as f32;
    let (mut contact, mut under, mut rough) = (0.0f64, 0.0f64, 0.0f64);
    for t in 0..m.tris.len() {
        let raw = m.face_normal(t);
        let l = len(raw);
        let lean = dot(raw, down) / l.max(1e-12);
        let area = l as f64 / 2.0 * scale * scale;
        let c = m.corners(t).map(|p| (floor - dot(p, down)) * k);
        if lean > 0.99 && c.iter().all(|h| *h < 0.05) {
            contact += area;
        } else if lean > 0.768 {
            let up = c.iter().sum::<f32>() as f64 / 3.0;
            under += area * lean as f64 * up / 1000.0;
            rough += area;
        } else if lean < -0.35 && lean > -0.996 {
            // Under some 20 degrees from level is worst; upright shows none.
            rough += area * 0.5 * (-lean as f64);
        }
    }
    let high = (floor - top) as f64 * scale;
    // The turned solid, for its layers.
    let at = |c: usize| Vec3::new(turn[0][c], turn[1][c], turn[2][c]);
    let up = (b.solid).transform(&Mat3x4::from_cols(
        at(0),
        at(1),
        at(2),
        Vec3::new(0.0, 0.0, 0.0),
    ));
    let (lo, hi) = (-(floor as f64), -(top as f64));
    let neck = (1..12)
        .map(|i| {
            up.slice(lo + (hi - lo) * (0.05 + 0.9 * i as f64 / 12.0))
                .area()
        })
        .filter(|a| *a > 1e-6)
        .fold(f64::MAX, f64::min);
    let neck = if neck == f64::MAX {
        0.0
    } else {
        neck * scale * scale
    };
    Way {
        turn,
        picks: Vec::new(),
        why: Vec::new(),
        under,
        high,
        contact,
        neck,
        rough,
        slender: high / neck.max(1e-3).sqrt(),
    }
}

/// The way it lies now, and the best ones for each thing one may care about.
pub fn ways(b: &Body, now: &Turn, scale: f64) -> Vec<Way> {
    let under = [-now[2][0] as f32, -now[2][1] as f32, -now[2][2] as f32];
    let mut all: Vec<Way> = vec![weigh(b, under, *now, scale)];
    let sides = b.sides();
    // Coarse meshes have a few sides; a ball has thousands, all alike.
    let few: Vec<V3> = sides.iter().take(24).copied().collect();
    all.par_extend(
        few.par_iter()
            .filter(|s| dot(**s, under) < 0.9999)
            .filter_map(|s| {
                // The same way as `now` spun about is no other way.
                let turn = squared(b, downward(*s));
                lay_down(b, &turn).then(|| weigh(b, *s, turn, scale))
            }),
    );
    let steady = |w: &Way| w.contact > 25.0 && w.high < 6.0 * w.contact.sqrt();
    let shaky = |w: &Way| if steady(w) { 0.0 } else { 1.0 };
    // Hours, roughly: props cost plastic and marks, a shaky stand a failed
    // print, a slender part a broken one.
    let cost = |w: &Way| {
        w.under * 0.3
            + shaky(w) * 5.0
            + w.high / 60.0
            + (w.slender - 3.0).max(0.0) * 0.25
            + w.rough / 3000.0
    };
    let pick = |f: &dyn Fn(&Way) -> f64| -> usize {
        // Something else has to be clearly better than how it lies now.
        let mut best = 0;
        for i in 1..all.len() {
            if f(&all[i])
                < f(&all[best])
                    - if best == 0 {
                        0.03 * f(&all[0]).abs() + 0.02
                    } else {
                        0.0
                    }
            {
                best = i;
            }
        }
        best
    };
    let found = [
        ("best", pick(&cost)),
        (
            "strong",
            pick(&|w| w.slender + shaky(w) * 4.0 + w.under * 0.02),
        ),
        (
            "clean",
            pick(&|w| w.under + shaky(w) * 5.0 + w.high / 500.0),
        ),
        (
            "looks",
            pick(&|w| w.rough / 100.0 + shaky(w) * 5.0 + w.under * 0.05),
        ),
    ];
    let mut out: Vec<Way> = Vec::new();
    let mut from: Vec<usize> = Vec::new();
    for (name, i) in std::iter::once(found[0])
        .chain(std::iter::once(("now", 0)))
        .chain(found[1..].iter().copied())
    {
        match from.iter().position(|f| *f == i) {
            Some(k) => out[k].picks.push(name),
            None => {
                from.push(i);
                let mut w = all[i].clone();
                w.picks.push(name);
                out.push(w);
            }
        }
    }
    let least = |f: &dyn Fn(&Way) -> f64| all.iter().map(f).fold(f64::MAX, f64::min);
    let (short, firm, smooth) = (
        least(&|w| w.high),
        least(&|w| w.slender),
        least(&|w| w.rough),
    );
    for w in &mut out {
        w.why = reasons(w, steady(w), short, firm, smooth);
    }
    out
}

/// Strength first, then supports, then looks, in plain words.
fn reasons(w: &Way, steady: bool, short: f64, firm: f64, smooth: f64) -> Vec<String> {
    let mut y = Vec::new();
    y.push(if w.slender < 3.0 {
        "Strong: every layer is wide for its height, so it will not snap between two.".into()
    } else if w.slender < firm * 1.15 + 0.1 {
        format!("As strong as it gets: the thinnest layer, {:.0} mm², sits in the shortest stack.", w.neck)
    } else {
        format!(
            "Weaker upright: at its thinnest a layer is {:.0} mm² under a stack of {:.0} mm, and it snaps there when bent.",
            w.neck, w.high
        )
    });
    y.push(if w.under < 0.05 {
        "No supports.".into()
    } else {
        format!("Supports would fill about {:.1} cm³.", w.under)
    });
    y.push(if w.rough < 30.0 {
        "Smooth: no shallow slopes and no marks from supports.".into()
    } else if w.rough < smooth * 1.15 + 20.0 {
        format!(
            "As clean as it gets: {:.1} cm² will show steps or marks.",
            w.rough / 100.0
        )
    } else {
        format!("{:.1} cm² will show steps or marks.", w.rough / 100.0)
    });
    if !steady {
        y.push(format!(
            "Stands on only {:.0} mm²: give it a brim.",
            w.contact
        ));
    }
    if w.high <= short * 1.05 {
        y.push("The lowest way, so among the quickest.".into());
    }
    y
}
