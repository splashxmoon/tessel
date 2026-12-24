//! What goes in the tables of a drawing: holes as drilled, and the parts.
use super::P3;
use super::fit::P2;
use super::hide::Eye;
use super::pins::Spots;
use super::vec::{add, dot, mul, sub};
use crate::inspect::Round;
use crate::mesh::Mesh;
use crate::script::Model;
use rayon::prelude::*;
use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Hole {
    pub at: P2,
    /// The name of its middle, for a dimension or a tag to hold on to.
    pub pin: Option<String>,
    pub part: usize,
    /// Drilled size, and how deep from the outside; no depth: right through.
    pub d: f64,
    pub depth: Option<f64>,
    /// A wider flat-bottomed step at the top: size and depth.
    pub bore: Option<(f64, f64)>,
    /// A cone at the top: size and angle in degrees.
    pub sink: Option<(f64, f64)>,
    /// It opens on the far side only.
    pub far: bool,
}

/// How far a ray goes before it meets the part.
fn reach(m: &Mesh, o: P3, d: P3) -> Option<f64> {
    m.tris
        .par_iter()
        .filter_map(|t| {
            let [a, b, c] = t.map(|i| m.verts[i as usize].map(f64::from));
            let (e, f) = (sub(b, a), sub(c, a));
            let h = super::vec::cross(d, f);
            let k = dot(e, h);
            if k.abs() < 1e-14 {
                return None;
            }
            let s = sub(o, a);
            let u = dot(s, h) / k;
            let q = super::vec::cross(s, e);
            let v = dot(d, q) / k;
            let t = dot(f, q) / k;
            (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-6).then_some(t)
        })
        .min_by(f64::total_cmp)
}

/// Holes that run straight towards the viewer.
pub fn holes(meshes: &[&Mesh], rounds: &[Vec<Round>], spots: &Spots, eye: &Eye) -> Vec<Hole> {
    let mut out = Vec::new();
    for (part, l) in rounds.iter().enumerate() {
        // Bottom and top as seen: far end first.
        let mut l: Vec<(P2, f64, f64, f64)> = l
            .iter()
            .filter(|r| r.hole)
            .filter_map(|r| {
                let (a, b) = (eye.see(r.from), eye.see(r.to));
                let straight = (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3;
                straight.then_some((
                    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
                    r.diameter,
                    a[2].min(b[2]),
                    a[2].max(b[2]),
                ))
            })
            .collect();
        l.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.0[0].total_cmp(&b.0[0])));
        let mut used = vec![false; l.len()];
        for i in 0..l.len() {
            if used[i] {
                continue;
            }
            used[i] = true;
            // Steps that carry on below, as long as they get no wider.
            let mut run = vec![l[i]];
            while let Some(j) = (0..l.len()).find(|j| {
                let (a, b) = (run[run.len() - 1], l[*j]);
                !used[*j]
                    && (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]) < 5e-3
                    && (a.2 - b.3).abs() < 5e-3
            }) {
                used[j] = true;
                run.push(l[j]);
            }
            let (at, _, _, mut top) = run[0];
            let bottom = run[run.len() - 1].2;
            let small = run.iter().map(|r| r.1).fold(f64::MAX, f64::min);
            // Off the middle, so the ray does not slip along a seam.
            let from = |z: f64| {
                add(
                    add(
                        mul(eye.right, at[0] + 0.031 * small),
                        mul(eye.up, at[1] + 0.017 * small),
                    ),
                    mul(eye.to, z),
                )
            };
            let open = |z: f64, d: P3, wide: f64| {
                reach(meshes[part], from(z), d).is_none_or(|t| t > 0.62 * wide)
            };
            let near = open(top - 1e-4, eye.to, run[0].1);
            let through = open(bottom + 1e-4, mul(eye.to, -1.0), run[run.len() - 1].1);
            if !near && !through {
                continue;
            }
            if !near {
                run.reverse();
            }
            // A wider rim just outside the first step is a cone.
            let mouth = if near { top } else { bottom };
            let first = run[0].1;
            let sink = spots
                .all
                .iter()
                .filter(|s| s.kind == 'm' && s.part == part && 2.0 * s.r > first + 0.02)
                .filter_map(|s| {
                    let p = eye.see(s.at);
                    let up = if near { p[2] - mouth } else { mouth - p[2] };
                    let on = (p[0] - at[0]).hypot(p[1] - at[1]) < 5e-3
                        && dot(s.axis, eye.to).abs() > 0.9999
                        && up > 1e-3
                        && up <= 2.0 * s.r;
                    let half = ((s.r - first / 2.0) / up).atan().to_degrees();
                    (on && (20.0..=75.0).contains(&half)).then_some((up, 2.0 * s.r, 2.0 * half))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((up, ..)) = sink {
                top = mouth + if near { up } else { -up };
            } else {
                top = mouth;
            }
            // The first step narrower than the one before is the drill's.
            let k = usize::from(run.len() > 1 && run[1].1 < run[0].1 - 0.02);
            let end = |r: &(P2, f64, f64, f64)| if near { top - r.2 } else { r.3 - top };
            let blind = if near { !through } else { !near };
            let pin = spots.all.iter().find(|s| {
                let p = eye.see(s.at);
                s.kind == 'm'
                    && s.part == part
                    && (p[0] - at[0]).hypot(p[1] - at[1]) < 5e-3
                    && (2.0 * s.r - run[k].1).abs() < 0.03
            });
            out.push(Hole {
                at,
                pin: pin.map(|s| s.name.clone()),
                part,
                d: run[k].1,
                depth: blind.then(|| end(&run[run.len() - 1])),
                bore: (k == 1).then(|| (run[0].1, end(&run[0]))),
                sink: sink.map(|s| (s.1, s.2)),
                far: !near,
            });
        }
    }
    // Reading order: left to right, then top to bottom.
    out.sort_by(|a, b| {
        let k = |v: f64| (v * 100.0).round();
        (k(a.at[0]).total_cmp(&k(b.at[0]))).then(k(b.at[1]).total_cmp(&k(a.at[1])))
    });
    out
}

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub name: String,
    /// Which of the model's parts these are.
    pub parts: Vec<usize>,
    pub names: Vec<String>,
    pub quantity: usize,
    pub material: String,
    /// Of one, in grams, when the material is known.
    pub grams: Option<f64>,
    pub volume_mm3: f64,
    /// Bought or only shown.
    pub aid: bool,
}

/// Parts of the same shape and material count together.
pub fn parts(m: &Model) -> Vec<Row> {
    let mut rows: Vec<(Row, f64)> = Vec::new();
    for (i, p) in m.parts.iter().enumerate() {
        let volume = p.mesh.volume();
        let area: f64 = (0..p.mesh.tris.len())
            .map(|t| f64::from(crate::mesh::len(p.mesh.face_normal(t))) / 2.0)
            .sum();
        let made = crate::engineering::material(&p.material);
        let material = made.map_or(p.material.clone(), |m| m.name.to_string());
        let same = |a: f64, b: f64| (a - b).abs() <= 2e-4 * a.abs().max(b.abs());
        if let Some((r, _)) = rows
            .iter_mut()
            .find(|(r, a)| r.material == material && same(r.volume_mm3, volume) && same(*a, area))
        {
            r.quantity += 1;
            r.parts.push(i);
            r.names.push(p.name.clone());
            continue;
        }
        rows.push((
            Row {
                name: p.name.clone(),
                parts: vec![i],
                names: vec![p.name.clone()],
                quantity: 1,
                grams: made.map(|m| m.density * volume / 1000.0),
                material,
                volume_mm3: volume,
                aid: p.aid,
            },
            area,
        ));
    }
    rows.into_iter().map(|r| r.0).collect()
}
