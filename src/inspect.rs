//! Measures a finished model the way an engineer would before letting it go:
//! what each part weighs and where its middle is, which parts run into each
//! other, how closely they fit, every round hole and shaft, and pictures from
//! any side, cut open where asked.
use crate::faces::Skin;
use crate::mesh::{Mesh, cross, norm};
use crate::raster::{self, Image, Shot};
use crate::script::features::mates::Free;
use crate::script::{Model, Part, short};
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

type P3 = [f64; 3];

#[derive(Serialize, Clone)]
pub struct PartFacts {
    pub name: String,
    /// What it is made of and its density in g/cm3, when the script says so.
    pub material: String,
    pub density: Option<f64>,
    pub lo: P3,
    pub hi: P3,
    pub volume_mm3: f64,
    pub area_mm2: f64,
    pub centre: P3,
    /// About its own centre of mass, along x, y and z, for 1 g/cm3: g mm2.
    pub inertia: P3,
    /// Loose pieces it falls into: where each is, smallest first, when more than one.
    pub loose: Vec<(P3, P3, f64)>,
    pub rounds: Vec<Round>,
}

/// A round hole or a round outside, found on the finished surface.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Round {
    pub hole: bool,
    pub diameter: f64,
    /// The middles of its two ends.
    pub from: P3,
    pub to: P3,
}

#[derive(Serialize, Clone)]
pub struct Clash {
    pub a: usize,
    pub b: usize,
    pub volume_mm3: f64,
    pub lo: P3,
    pub hi: P3,
}

#[derive(Serialize, Clone)]
pub struct Facts {
    pub parts: Vec<PartFacts>,
    /// Parts that take up the same space.
    pub clashes: Vec<Clash>,
    /// Parts less than 2 mm from each other, and by how much; 0 touches.
    pub gaps: Vec<(usize, usize, f64)>,
    pub volume_mm3: f64,
    pub centre: P3,
    /// What the mates leave each part free to do.
    pub free: Vec<Free>,
}

const NEAR: f64 = 2.0;
/// Every pair is compared, so very large assemblies are only measured part by part.
const PAIRS: usize = 40;

fn bounds(m: &Manifold) -> (P3, P3) {
    let b = m.bounding_box();
    ([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z])
}

pub fn facts(m: &Model) -> Facts {
    let parts: Vec<PartFacts> = m
        .parts
        .iter()
        .zip(&m.solids)
        .map(|(p, s)| part(p, s))
        .collect();
    let (mut clashes, mut gaps) = (Vec::new(), Vec::new());
    if parts.len() <= PAIRS {
        for a in 0..parts.len() {
            for b in a + 1..parts.len() {
                let (p, q) = (&parts[a], &parts[b]);
                if (0..3).any(|k| p.lo[k] > q.hi[k] + NEAR || q.lo[k] > p.hi[k] + NEAR) {
                    continue;
                }
                let both = m.solids[a].intersection(&m.solids[b]);
                let volume = both.volume();
                // Faces that only touch leave slivers.
                if volume > 0.01 {
                    let (lo, hi) = bounds(&both);
                    clashes.push(Clash {
                        a,
                        b,
                        volume_mm3: volume,
                        lo,
                        hi,
                    });
                } else {
                    let gap = m.solids[a].min_gap(&m.solids[b], NEAR);
                    if gap < NEAR {
                        gaps.push((a, b, if gap < 1e-3 { 0.0 } else { gap }));
                    }
                }
            }
        }
    }
    clashes.sort_by(|a, b| b.volume_mm3.total_cmp(&a.volume_mm3));
    let volume: f64 = parts.iter().map(|p| p.volume_mm3).sum();
    let centre = [0, 1, 2].map(|k| {
        parts
            .iter()
            .map(|p| p.centre[k] * p.volume_mm3)
            .sum::<f64>()
            / volume.max(1e-9)
    });
    Facts {
        parts,
        clashes,
        gaps,
        volume_mm3: volume,
        centre,
        free: m.extra.free.clone(),
    }
}

/// How two parts sit: `gap` apart at the closest, or `clash_mm3` shared.
#[derive(Serialize, Clone, Debug)]
pub struct Pair {
    pub a: usize,
    pub b: usize,
    pub gap: f64,
    pub clash_mm3: f64,
}
/// Every two parts closer than `least`, the worst first; or one pair, however
/// far apart it is.
pub fn clearance(m: &Model, least: f64, pair: Option<[usize; 2]>) -> Result<Vec<Pair>, String> {
    let n = m.solids.len();
    let list: Vec<(usize, usize)> = match pair {
        Some([a, b]) if a < n && b < n && a != b => vec![(a, b)],
        Some(_) => return Err("Choose two different parts.".into()),
        None if n > 3000 => {
            return Err("That is too many parts to compare each with every other.".into());
        }
        None => (0..n)
            .flat_map(|a| (a + 1..n).map(move |b| (a, b)))
            .collect(),
    };
    let boxes: Vec<(P3, P3)> = m.solids.iter().map(|s| bounds(s)).collect();
    let mut out: Vec<Pair> = list
        .into_par_iter()
        .filter_map(|(a, b)| {
            let ((l, h), (u, v)) = (boxes[a], boxes[b]);
            let far = if pair.is_some() {
                (0..3)
                    .map(|k| (h[k].max(v[k]) - l[k].min(u[k])).powi(2))
                    .sum::<f64>()
                    .sqrt()
            } else {
                least
            };
            if (0..3).any(|k| l[k] > v[k] + far || u[k] > h[k] + far) {
                return None;
            }
            let shared = m.solids[a].intersection(&m.solids[b]).volume();
            let clash = if shared > 0.01 { shared } else { 0.0 };
            let gap = if clash > 0.0 {
                0.0
            } else {
                m.solids[a].min_gap(&m.solids[b], far + 1e-6)
            };
            (pair.is_some() || clash > 0.0 || gap < least).then_some(Pair {
                a,
                b,
                gap: if gap < 1e-3 { 0.0 } else { gap },
                clash_mm3: clash,
            })
        })
        .collect();
    out.sort_by(|a, b| (b.clash_mm3.total_cmp(&a.clash_mm3)).then(a.gap.total_cmp(&b.gap)));
    Ok(out)
}

/// How far each part goes in an exploded view: the largest stays, the others
/// leave by the shortest way out until each stands clear.
pub fn exploded(m: &Model) -> Vec<P3> {
    let boxes: Vec<(P3, P3)> = m.solids.iter().map(|s| bounds(s)).collect();
    spread(&boxes)
}
/// The same for parts known only by their boxes.
pub(crate) fn spread(boxes: &[(P3, P3)]) -> Vec<P3> {
    let mut out = vec![[0.0; 3]; boxes.len()];
    if boxes.len() < 2 || boxes.len() > 400 {
        return out;
    }
    let size = |b: &(P3, P3)| (0..3).map(|k| b.1[k] - b.0[k]).product::<f64>();
    let mid = |b: &(P3, P3)| [0, 1, 2].map(|k| (b.0[k] + b.1[k]) / 2.0);
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|a, b| size(&boxes[*b]).total_cmp(&size(&boxes[*a])));
    let base = boxes[order[0]];
    let whole = (0..3)
        .map(|k| (base.1[k] - base.0[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    let room = whole * 0.12 + 1.0;
    let mut placed = vec![base];
    for i in order.into_iter().skip(1) {
        let b = boxes[i];
        let d = [0, 1, 2].map(|k| mid(&b)[k] - mid(&base)[k]);
        let l = d
            .iter()
            .map(|v| v * v)
            .sum::<f64>()
            .sqrt()
            .max(whole * 0.02);
        let ways = (0..3).flat_map(|k| [(k, 1.0), (k, -1.0)]);
        let best = ways
            .map(|(k, s): (usize, f64)| {
                // Along this way, past everything that is in it.
                let mut go = 0.0;
                loop {
                    let hit = placed.iter().find(|p| {
                        (0..3).all(|j| {
                            let g = if j == k { s * go } else { 0.0 };
                            let slack = if j == k { room } else { 0.0 };
                            b.0[j] + g < p.1[j] + slack - 1e-6 && b.1[j] + g > p.0[j] - slack + 1e-6
                        })
                    });
                    match hit {
                        Some(p) if s > 0.0 => go = p.1[k] + room - b.0[k],
                        Some(p) => go = b.1[k] - p.0[k] + room,
                        None => break,
                    }
                }
                // Rather away from the middle than through it, and up than down.
                let cost = go * (1.6 - 0.6 * s * d[k] / l) + if k == 2 { 0.0 } else { room };
                (cost, k, s * go)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, k, go)) = best {
            out[i][k] = go;
            let (mut lo, mut hi) = b;
            lo[k] += go;
            hi[k] += go;
            placed.push((lo, hi));
        }
    }
    out
}

/// How thick each part is behind every triangle of its mesh, mm.
pub fn thickness(m: &Model) -> Vec<Vec<f32>> {
    let at = |(p, s): (&Part, &std::sync::Arc<Manifold>)| -> Vec<f32> {
        let (lo, hi) = p.mesh.bounds();
        let far = (0..3)
            .map(|k| f64::from(hi[k] - lo[k]).powi(2))
            .sum::<f64>()
            .sqrt()
            + 1.0;
        (0..p.mesh.tris.len())
            .into_par_iter()
            .map(|t| {
                let c = p.mesh.corners(t).map(|p| p.map(f64::from));
                let d = |a: P3, b: P3| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let (u, v) = (d(c[0], c[1]), d(c[0], c[2]));
                let n = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                let l = n.iter().map(|v| v * v).sum::<f64>().sqrt();
                if l < 1e-12 {
                    return far as f32;
                }
                // Straight in, from a hair under the surface.
                let go = |s: f64| {
                    let q = [0, 1, 2].map(|k| {
                        // Off the very middle, so as not to run along a seam.
                        c[0][k] * 0.34 + c[1][k] * 0.335 + c[2][k] * 0.325 - n[k] / l * s
                    });
                    Vec3::new(q[0], q[1], q[2])
                };
                s.ray_cast(go(1e-3), go(far))
                    .first()
                    .map_or(far, |h| h.distance * (far - 1e-3) + 1e-3) as f32
            })
            .collect()
    };
    m.parts.iter().zip(&m.solids).map(at).collect()
}

fn part(p: &Part, s: &Manifold) -> PartFacts {
    let (lo, hi) = bounds(s);
    let (volume, centre, inertia) = mass(&p.mesh);
    let mut pieces = s.decompose();
    pieces.retain(|d| d.volume().abs() > 1e-3);
    // A closed pocket comes apart as a piece of its own, and then the pieces
    // hold more than the solid does. It lies inside an odd number of others.
    let sum: f64 = pieces.iter().map(|d| d.volume()).sum();
    let pockets = pieces.len() > 1 && sum > s.volume() * (1.0 + 1e-6) + 1e-3;
    let mut loose: Vec<_> = pieces
        .iter()
        .enumerate()
        .filter(|(i, d)| {
            let holds = |(j, e): &(usize, &Manifold)| {
                j != i && e.volume() > d.volume() && d.difference(e).volume() < d.volume() * 1e-6
            };
            !pockets || pieces.iter().enumerate().filter(holds).count() % 2 == 0
        })
        .map(|(_, d)| {
            let (lo, hi) = bounds(d);
            (lo, hi, d.volume())
        })
        .collect();
    loose.sort_by(|a, b| a.2.total_cmp(&b.2));
    if loose.len() < 2 {
        loose.clear();
    }
    let made = crate::engineering::material(&p.material);
    PartFacts {
        name: p.name.clone(),
        material: made.map(|m| m.name.to_string()).unwrap_or_default(),
        density: made.map(|m| m.density),
        lo,
        hi,
        volume_mm3: volume,
        area_mm2: s.surface_area(),
        centre,
        inertia,
        loose,
        rounds: rounds(&p.mesh),
    }
}

/// Volume, centre of mass, and the moments about it at a density of 1 g/cm3.
fn mass(m: &Mesh) -> (f64, P3, P3) {
    // Measured from the middle of the box, so far-off parts lose no digits.
    let (lo, hi) = m.bounds();
    let o = [0, 1, 2].map(|k| (lo[k] as f64 + hi[k] as f64) / 2.0);
    let (mut v, mut first, mut second) = (0.0, [0.0; 3], [0.0; 3]);
    for t in 0..m.tris.len() {
        let [a, b, c] = m.corners(t).map(|p| [0, 1, 2].map(|k| p[k] as f64 - o[k]));
        let d = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
            + a[2] * (b[0] * c[1] - b[1] * c[0]))
            / 6.0;
        v += d;
        for k in 0..3 {
            let (x, y, z) = (a[k], b[k], c[k]);
            first[k] += d * (x + y + z) / 4.0;
            second[k] += d * (x * x + y * y + z * z + x * y + y * z + z * x) / 10.0;
        }
    }
    if v.abs() < 1e-9 {
        return (0.0, o, [0.0; 3]);
    }
    let c = first.map(|f| f / v);
    let s = [0, 1, 2].map(|k| second[k] - v * c[k] * c[k]);
    // mm5 at 1 g/cm3 is 0.001 g mm2.
    let i = [s[1] + s[2], s[0] + s[2], s[0] + s[1]].map(|x| x * 1e-3);
    (v, [0, 1, 2].map(|k| o[k] + c[k]), i)
}

/// Round rims on the surface, paired up into holes and shafts.
pub fn rounds(m: &Mesh) -> Vec<Round> {
    struct Rim {
        mid: P3,
        r: f64,
        axis: P3,
        hole: bool,
        face: u32,
    }
    let skin = Skin::of_mesh(m);
    let count = skin
        .edges
        .iter()
        .map(|e| e.chain as usize + 1)
        .max()
        .unwrap_or(0);
    let mut chains = vec![Vec::new(); count];
    for (i, e) in skin.edges.iter().enumerate() {
        chains[e.chain as usize].push(i);
    }
    let at = |v: usize| [skin.verts[v].x, skin.verts[v].y, skin.verts[v].z];
    let less = |a: P3, b: P3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let by = |a: P3, b: P3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let size = |a: P3| by(a, a).sqrt();
    let mut rims = Vec::new();
    for c in chains.iter().filter(|c| c.len() >= 12) {
        let n = c.len() as f64;
        let mut mid = [0.0; 3];
        for i in c {
            let (a, b) = (at(skin.edges[*i].a), at(skin.edges[*i].b));
            for k in 0..3 {
                mid[k] += (a[k] + b[k]) / (2.0 * n);
            }
        }
        let ends: Vec<P3> = c.iter().map(|i| at(skin.edges[*i].a)).collect();
        let r = ends.iter().map(|p| size(less(*p, mid))).sum::<f64>() / n;
        if r < 0.2
            || ends
                .iter()
                .any(|p| (size(less(*p, mid)) - r).abs() > 0.02 + r * 0.004)
        {
            continue;
        }
        // An arc has its middle elsewhere, so what is left is a whole circle.
        let (u, v) = (less(ends[0], mid), less(ends[c.len() / 4], mid));
        let x = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let l = size(x);
        if l < 1e-6 {
            continue;
        }
        let mut axis = x.map(|k| k / l);
        // Always the same way round, so that two ends of one hole agree.
        let lead = (0..3).max_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs()));
        if axis[lead.unwrap_or(2)] < 0.0 {
            axis = axis.map(|k| -k);
        }
        if ends.iter().any(|p| by(less(*p, mid), axis).abs() > 0.03) {
            continue;
        }
        let e = &skin.edges[c[0]];
        for t in [e.left, e.right] {
            let n = [skin.normal[t].x, skin.normal[t].y, skin.normal[t].z];
            // The wall runs along the axis; what caps it does not count.
            if by(n, axis).abs() > 0.05 {
                continue;
            }
            rims.push(Rim {
                mid,
                r,
                axis,
                hole: by(n, less(at(e.a), mid)) < 0.0,
                face: skin.face[t],
            });
        }
    }
    let (mut out, mut done) = (Vec::new(), Vec::new());
    let mut used = vec![false; rims.len()];
    for i in 0..rims.len() {
        if used[i] {
            continue;
        }
        let a = &rims[i];
        let other = (i + 1..rims.len())
            .find(|j| !used[*j] && rims[*j].face == a.face && (rims[*j].r - a.r).abs() < 0.05);
        let Some(j) = other else { continue };
        used[j] = true;
        done.push(a.face);
        let b = &rims[j];
        let (mut from, mut to) = (a.mid, b.mid);
        if by(less(to, from), a.axis) < 0.0 {
            std::mem::swap(&mut from, &mut to);
        }
        // Facets cut inside the circle they stand for, so the corners tell the size.
        out.push(Round {
            hole: a.hole,
            diameter: a.r + b.r,
            from,
            to,
        });
    }
    // A bore that opens into another, or into a curve, has no flat rim there:
    // its wall alone tells.
    let mut walls: Vec<Vec<usize>> = vec![Vec::new(); skin.flat.len()];
    for (t, f) in skin.face.iter().enumerate() {
        if !skin.flat[*f as usize] && !done.contains(f) {
            walls[*f as usize].push(t);
        }
    }
    let normal = |t: usize| [skin.normal[t].x, skin.normal[t].y, skin.normal[t].z];
    for wall in walls.iter().filter(|w| w.len() >= 24) {
        let first = normal(wall[0]);
        let across = |t: usize| {
            let n = normal(t);
            [
                first[1] * n[2] - first[2] * n[1],
                first[2] * n[0] - first[0] * n[2],
                first[0] * n[1] - first[1] * n[0],
            ]
        };
        let Some(x) = wall
            .iter()
            .map(|t| across(*t))
            .max_by(|a, b| size(*a).total_cmp(&size(*b)))
        else {
            continue;
        };
        let mut axis = x.map(|v| v / size(x).max(1e-9));
        let lead = (0..3).max_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs()));
        if axis[lead.unwrap_or(2)] < 0.0 {
            axis = axis.map(|v| -v);
        }
        if wall.iter().any(|t| by(normal(*t), axis).abs() > 0.02) {
            continue;
        }
        // The circle through its points, seen along the axis.
        let v = [
            axis[1] * first[2] - axis[2] * first[1],
            axis[2] * first[0] - axis[0] * first[2],
            axis[0] * first[1] - axis[1] * first[0],
        ];
        let points: Vec<P3> = wall.iter().flat_map(|t| skin.tris[*t]).map(at).collect();
        let o = points[0];
        let flat: Vec<[f64; 2]> = points
            .iter()
            .map(|p| [by(less(*p, o), first), by(less(*p, o), v)])
            .collect();
        let Some((c, r)) = circle(&flat) else {
            continue;
        };
        let mut seen = [false; 12];
        let mut round = true;
        for p in &flat {
            let d = [p[0] - c[0], p[1] - c[1]];
            round &= (d[0].hypot(d[1]) - r).abs() < 0.02 + r * 0.004;
            let turn = d[1].atan2(d[0]) / std::f64::consts::TAU + 0.5;
            seen[((turn * 12.0) as usize).min(11)] = true;
        }
        if !round || r < 0.2 || seen.contains(&false) {
            continue;
        }
        let (lo, hi) = points
            .iter()
            .map(|p| by(less(*p, o), axis))
            .fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(t), b.max(t)));
        let end = |t: f64| [0, 1, 2].map(|k| o[k] + first[k] * c[0] + v[k] * c[1] + axis[k] * t);
        let p = less(at(skin.tris[wall[0]][0]), end(0.0));
        out.push(Round {
            hole: by(first, p) < 0.0,
            diameter: 2.0 * r,
            from: end(lo),
            to: end(hi),
        });
    }
    out
}

/// The circle that lies closest to some points: its middle and radius.
pub(crate) fn circle(p: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    let n = p.len() as f64;
    let m = [0, 1].map(|k| p.iter().map(|q| q[k]).sum::<f64>() / n);
    let (mut a, mut b, mut c, mut d, mut e) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for q in p {
        let (x, y) = (q[0] - m[0], q[1] - m[1]);
        let z = x * x + y * y;
        a += x * x;
        b += x * y;
        c += y * y;
        d += x * z / 2.0;
        e += y * z / 2.0;
    }
    let k = a * c - b * b;
    if k.abs() < 1e-9 * (a + c).powi(2) {
        return None;
    }
    let (x, y) = ((d * c - e * b) / k, (a * e - b * d) / k);
    let r = (x * x + y * y + (a + c) / n).sqrt();
    Some(([m[0] + x, m[1] + y], r))
}

fn list(p: P3) -> String {
    format!(
        "({})",
        p.map(|v| short((v * 100.0).round() / 100.0 + 0.0))
            .join(", ")
    )
}
fn sized(lo: P3, hi: P3) -> String {
    [0, 1, 2]
        .map(|k| short(((hi[k] - lo[k]) * 100.0).round() / 100.0))
        .join(" x ")
}
fn way(a: P3, b: P3) -> String {
    let d = [0, 1, 2].map(|k| b[k] - a[k]);
    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-9);
    (0..3)
        .find(|k| (d[*k] / l).abs() > 0.9995)
        .map_or_else(|| list(d.map(|v| v / l)), |k| ["x", "y", "z"][k].into())
}

impl Facts {
    /// In words and numbers, for an agent. `density` in g/cm3.
    pub fn tell(&self, density: f64) -> String {
        let mut s = String::from("MEASURED");
        let many = self.parts.len() > 1;
        for p in self.parts.iter().take(30) {
            let made = if p.material.is_empty() {
                String::new()
            } else {
                format!(" in {}", p.material)
            };
            s.push_str(&format!(
                "\n{}: {} mm, from {} to {}, {:.2} cm³, {:.1} g solid{made}, centre of mass {}",
                p.name,
                sized(p.lo, p.hi),
                list(p.lo),
                list(p.hi),
                p.volume_mm3 / 1000.0,
                p.volume_mm3 / 1000.0 * p.density.unwrap_or(density),
                list(p.centre)
            ));
            if !p.loose.is_empty() {
                s.push_str(&format!(
                    "\n  FALLS APART into {} pieces that do not touch; the smallest is {} mm at {}",
                    p.loose.len(),
                    sized(p.loose[0].0, p.loose[0].1),
                    list([0, 1, 2].map(|k| (p.loose[0].0[k] + p.loose[0].1[k]) / 2.0))
                ));
            }
            for line in told(&p.rounds) {
                s.push_str(&format!("\n  {line}"));
            }
        }
        if self.parts.len() > 30 {
            s.push_str(&format!("\nand {} more parts", self.parts.len() - 30));
        }
        let name = |i: usize| self.parts[i].name.as_str();
        for c in self.clashes.iter().take(12) {
            s.push_str(&format!(
                "\nCLASH: {} and {} share {} mm³, {} mm around {}",
                name(c.a),
                name(c.b),
                short((c.volume_mm3 * 100.0).round() / 100.0),
                sized(c.lo, c.hi),
                list([0, 1, 2].map(|k| (c.lo[k] + c.hi[k]) / 2.0))
            ));
        }
        for (a, b, gap) in self.gaps.iter().take(20) {
            s.push_str(&match *gap {
                0.0 => format!("\n{} and {} touch", name(*a), name(*b)),
                g => format!("\n{} and {} are {:.2} mm apart", name(*a), name(*b), g),
            });
        }
        for f in self.free.iter().filter(|f| !f.still) {
            s.push_str(&match f.left {
                0 => format!("\n{} is held completely by its mates", f.part),
                n => format!(
                    "\n{} is placed by mates and still free in {n} of 6 ways: {}",
                    f.part,
                    f.ways.join(", ")
                ),
            });
        }
        if many && self.parts.len() > PAIRS {
            s.push_str("\nToo many parts to compare each with every other.");
        }
        s
    }
}

/// Holes and shafts in words, the same ones together.
fn told(all: &[Round]) -> Vec<String> {
    let mut groups: Vec<(String, Vec<P3>)> = Vec::new();
    for r in all {
        let long = (0..3)
            .map(|k| (r.to[k] - r.from[k]).powi(2))
            .sum::<f64>()
            .sqrt();
        let key = format!(
            "{} Ø{} along {}, {} long",
            if r.hole { "hole" } else { "round" },
            short((r.diameter * 100.0).round() / 100.0),
            way(r.from, r.to),
            short((long * 100.0).round() / 100.0)
        );
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1.push(r.from),
            None => groups.push((key, vec![r.from])),
        }
    }
    let more = groups.len().saturating_sub(16);
    let mut out: Vec<String> = groups
        .into_iter()
        .take(16)
        .map(|(what, at)| {
            let dots = if at.len() > 8 { ", ..." } else { "" };
            let at: Vec<_> = at.iter().take(8).map(|p| list(*p)).collect();
            let n = if at.len() > 1 {
                format!("{} × ", at.len())
            } else {
                String::new()
            };
            format!("{n}{what}, starting at {}{dots}", at.join(", "))
        })
        .collect();
    if more > 0 {
        out.push(format!("and {more} more kinds of holes and rounds"));
    }
    out
}

// ---- Looking closer ----

#[derive(Deserialize)]
#[serde(untagged)]
enum From {
    Named(String),
    Way(P3),
}
#[derive(Deserialize)]
struct Cut {
    axis: String,
    #[serde(default)]
    at: f64,
}
#[derive(Deserialize, Default)]
struct View {
    from: Option<From>,
    cut: Option<Cut>,
    /// The middle of the picture, and how many mm it shows across.
    at: Option<P3>,
    size: Option<f64>,
    /// Only these parts.
    #[serde(default)]
    only: Vec<String>,
    /// How far the parts are pulled apart: 0 as built, 1 all clear.
    #[serde(default)]
    explode: f64,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Measure {
    Line { through: P3, along: P3 },
    Gap { between: [String; 2] },
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Ask {
    #[serde(default)]
    views: Vec<View>,
    #[serde(default)]
    measure: Vec<Measure>,
}

/// Up to four pictures on one sheet, and measurements, as asked for in JSON.
pub fn look(m: &Model, ask: &str) -> Result<(Option<Image>, String), String> {
    let ask: Ask = serde_json::from_str(ask)
        .map_err(|e| format!("That is not a request Tessel understands: {e}"))?;
    if ask.views.is_empty() && ask.measure.is_empty() {
        return Err("Ask for \"views\", \"measure\" or both.".into());
    }
    let find = |name: &str| {
        let known = || {
            let all: Vec<_> = m.parts.iter().map(|p| p.name.as_str()).collect();
            format!(
                "There is no part \"{name}\". There are: {}.",
                all.join(", ")
            )
        };
        m.parts
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
            .ok_or_else(known)
    };
    let mut said = String::new();
    let mut shots = Vec::new();
    for (i, v) in ask.views.iter().take(4).enumerate() {
        let (shot, words) = view(m, v, &find)?;
        said.push_str(&format!("Picture {}: {words}\n", i + 1));
        shots.push(shot);
    }
    for q in ask.measure.iter().take(12) {
        said.push_str(&match q {
            Measure::Line { through, along } => line(m, *through, *along)?,
            Measure::Gap { between: [a, b] } => {
                let (i, j) = (find(a)?, find(b)?);
                let (p, q) = (&m.solids[i], &m.solids[j]);
                let both = p.intersection(q).volume();
                let far = {
                    let ((l, h), (u, v)) = (bounds(p), bounds(q));
                    (0..3)
                        .map(|k| (h[k].max(v[k]) - l[k].min(u[k])).powi(2))
                        .sum::<f64>()
                        .sqrt()
                };
                if both > 0.01 {
                    format!("{a} and {b} run into each other: they share {both:.2} mm³")
                } else {
                    format!(
                        "{a} and {b}: {:.3} mm apart at the closest",
                        p.min_gap(q, far)
                    )
                }
            }
        });
        said.push('\n');
    }
    let sheet = (!shots.is_empty()).then(|| raster::shots(&shots, 640));
    Ok((sheet, said))
}

fn view(
    m: &Model,
    v: &View,
    find: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<(Shot, String), String> {
    let axis = |s: &str| {
        ["x", "y", "z"]
            .iter()
            .position(|a| *a == s)
            .ok_or("A cut's \"axis\" is \"x\", \"y\" or \"z\".".to_string())
    };
    let cut = v
        .cut
        .as_ref()
        .map(|c| Ok::<_, String>((axis(&c.axis)?, c.at)))
        .transpose()?;
    // The way from the model to the eye.
    let (eye, name): (P3, String) = match &v.from {
        Some(From::Way(d)) if d.iter().any(|k| k.abs() > 1e-9) => (*d, format!("from {}", list(*d))),
        Some(From::Way(_)) => return Err("\"from\" cannot be [0, 0, 0].".into()),
        Some(From::Named(n)) => (
            match n.as_str() {
                "front" => [0.0, -1.0, 0.0],
                "back" => [0.0, 1.0, 0.0],
                "right" => [1.0, 0.0, 0.0],
                "left" => [-1.0, 0.0, 0.0],
                "top" => [0.0, 0.0, 1.0],
                "bottom" => [0.0, 0.0, -1.0],
                "iso" => [0.6, -0.8, 0.6],
                "iso back" => [-0.6, 0.8, 0.6],
                "iso below" => [0.6, -0.8, -0.6],
                _ => return Err("\"from\" is front, back, left, right, top, bottom, iso, iso back, iso below, or a direction [x, y, z].".into()),
            },
            format!("from {n}"),
        ),
        // Straight at the cut, when nothing else is said.
        None => match cut {
            Some((0, _)) => ([1.0, 0.0, 0.0], "from right".into()),
            Some((1, _)) => ([0.0, -1.0, 0.0], "from front".into()),
            Some(_) => ([0.0, 0.0, 1.0], "from top".into()),
            None => ([0.6, -0.8, 0.6], "from iso".into()),
        },
    };
    let e = norm(eye.map(|k| k as f32));
    let up = if e[2].abs() > 0.98 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = norm(cross(up, e));
    let up = cross(e, right);
    let chosen: Vec<usize> = if v.only.is_empty() {
        (0..m.parts.len()).collect()
    } else {
        v.only.iter().map(|n| find(n)).collect::<Result<_, _>>()?
    };
    let mut parts = Vec::new();
    let mut words = name;
    if v.explode != 0.0 && cut.is_some() {
        return Err("A picture is cut open or exploded, not both.".into());
    }
    if v.explode != 0.0 {
        let go = exploded(m);
        let k = v.explode.clamp(0.0, 3.0);
        for i in &chosen {
            let mut p = m.parts[*i].clone();
            for q in &mut p.mesh.verts {
                for j in 0..3 {
                    q[j] += (go[*i][j] * k) as f32;
                }
            }
            parts.push(p);
        }
        words.push_str(", pulled apart to show how it goes together");
    } else if let Some((k, at)) = cut {
        // What stands between the cut and the eye goes.
        let keep = if e[k] > 0.0 { -1.0 } else { 1.0 };
        let mut n = [0.0; 3];
        n[k] = keep;
        for i in &chosen {
            let half = m.solids[*i].trim_by_plane(Vec3::new(n[0], n[1], n[2]), at * keep);
            if !half.is_empty() {
                let p = &m.parts[*i];
                parts.push(Part {
                    name: p.name.clone(),
                    color: p.color,
                    aid: p.aid,
                    material: p.material.clone(),
                    mesh: Mesh::from_solid(&half),
                });
            }
        }
        if parts.is_empty() {
            return Err(format!(
                "There is nothing left of the model behind {} = {at}.",
                ["x", "y", "z"][k]
            ));
        }
        words.push_str(&format!(
            ", cut open at {} = {}; the cut face is striped",
            ["x", "y", "z"][k],
            short(at)
        ));
    } else {
        parts.extend(chosen.iter().map(|i| m.parts[*i].clone()));
    }
    let shot = Shot {
        parts,
        right,
        up,
        at: v.at.map(|p| p.map(|k| k as f32)),
        size: v.size.map(|s| s.clamp(0.5, 5000.0) as f32),
        cut: cut.map(|(k, at)| (k, at as f32)),
    };
    let step = shot.grid();
    words.push_str(&format!("; one grid square is {} mm", short(step as f64)));
    Ok((shot, words))
}

/// What a straight line meets: walls, holes and gaps with their lengths.
fn line(m: &Model, p: P3, d: P3) -> Result<String, String> {
    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
    if l < 1e-9 {
        return Err("\"along\" cannot be [0, 0, 0].".into());
    }
    let d = d.map(|v| v / l);
    let (lo, hi) = m.mesh.bounds();
    let reach = (0..3)
        .map(|k| {
            let a = (lo[k] as f64 - p[k]).abs().max((hi[k] as f64 - p[k]).abs());
            a * a
        })
        .sum::<f64>()
        .sqrt()
        + 1.0;
    // A hair to the side, so that it does not run along an edge or a seam.
    let q = [p[0] + 1.3e-5, p[1] + 1.7e-5, p[2] + 1.1e-5];
    let end = |s: f64| Vec3::new(q[0] + d[0] * s, q[1] + d[1] * s, q[2] + d[2] * s);
    let mut runs: Vec<(f64, f64, &str)> = Vec::new();
    for (part, s) in m.parts.iter().zip(&m.solids) {
        let hits: Vec<f64> = s
            .ray_cast(end(-reach), end(reach))
            .iter()
            .map(|h| h.distance * 2.0 * reach - reach)
            .collect();
        for w in hits.chunks_exact(2) {
            runs.push((w[0], w[1], &part.name));
        }
    }
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut s = format!("Along {} through {}: ", way([0.0; 3], d), list(p));
    if runs.is_empty() {
        return Ok(s + "nothing there");
    }
    let r = |v: f64| short((v * 100.0).round() / 100.0 + 0.0);
    let mut last: Option<f64> = None;
    let mut out = Vec::new();
    for (a, b, name) in runs.iter().take(24) {
        if let Some(e) = last
            && *a - e > 5e-3
        {
            out.push(format!("{} open", r(a - e)));
        }
        out.push(format!("{} of {name}", r(b - a)));
        last = Some(last.unwrap_or(f64::MIN).max(*b));
    }
    s.push_str(&out.join(", then "));
    let first = [0, 1, 2].map(|k| p[k] + d[k] * runs[0].0);
    s.push_str(&format!(" (mm; starts at {})", list(first)));
    Ok(s)
}
