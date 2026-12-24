//! Sections: what a cutting line takes away, and the faces it leaves.
use super::P3;
use super::fit::P2;
use super::hide::Eye;
use super::vec::{add, cross, dot, mul, sub, unit};
use crate::mesh::Mesh;
use manifold_rust::linalg::{Mat3x4, Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use serde::Deserialize;
use std::collections::HashMap;

/// Where to cut. `along` is the direction of the cutting line; each point is
/// how far along it, and how far towards the viewer the cut lies there. The
/// first and last run on to the ends. No depth: not cut there.
#[derive(Deserialize, Clone, Debug)]
pub struct Cut {
    pub along: P3,
    pub line: Vec<(f64, Option<f64>)>,
}

fn v3(p: P3) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

pub struct Knife {
    along: P3,
    /// Stretches cut at one depth: from, to, depth.
    flats: Vec<(f64, f64, f64)>,
    /// Where the line steps from one depth to another.
    steps: Vec<f64>,
    body: Manifold,
    to: P3,
}

impl Knife {
    pub fn new(cut: &Cut, eye: &Eye, lo: P3, hi: P3) -> Result<Knife, String> {
        let corners: Vec<P3> = (0..8)
            .map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 0 { lo[k] } else { hi[k] }))
            .collect();
        let range = |d: P3| {
            corners
                .iter()
                .map(|c| dot(*c, d))
                .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)))
        };
        let side = cross(cut.along, eye.to);
        let (s0, s1) = range(cut.along);
        let (d0, d1) = range(eye.to);
        let (e0, e1) = range(side);
        let m = 1.0 + 0.1 * (s1 - s0 + d1 - d0 + e1 - e0);
        let (from, to, top) = (s0 - m, s1 + m, d1 + 2.0 * m);
        if cut.line.is_empty() || cut.line.iter().all(|p| p.1.is_none()) {
            return Err("A section needs a cutting line.".into());
        }
        let mut line = cut.line.clone();
        if line.windows(2).any(|w| w[1].0 < w[0].0 - 1e-9) {
            return Err("The cutting line doubles back on itself.".into());
        }
        line.insert(0, (from, line[0].1));
        line.push((to, line[line.len() - 1].1));
        let mut flats: Vec<(f64, f64, f64)> = Vec::new();
        let mut steps = Vec::new();
        for w in line.windows(2) {
            let ((a, da), (b, db)) = (w[0], w[1]);
            let level = match (da, db) {
                (Some(x), Some(y)) => (x - y).abs() < 1e-6,
                (None, None) => true,
                _ => false,
            };
            if b - a > 1e-6 {
                if !level {
                    return Err(
                        "Each stretch of the cutting line runs along it or straight across it."
                            .into(),
                    );
                }
                if let Some(d) = da {
                    match flats.last_mut() {
                        Some((_, e, l)) if *e == a && *l == d => *e = b,
                        _ => flats.push((a, b, d)),
                    }
                }
            } else if !level {
                steps.push(a);
            }
        }
        let mut ring: Vec<Vec2> = line
            .iter()
            .map(|(s, d)| Vec2::new(*s, d.unwrap_or(d1 + m).clamp(d0 - m, d1 + m)))
            .collect();
        ring.push(Vec2::new(to, top));
        ring.push(Vec2::new(from, top));
        ring.dedup_by(|a, b| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
        let body = Manifold::extrude(&vec![ring], e1 - e0 + 2.0 * m, 0, 0.0, Vec2::new(1.0, 1.0))
            .transform(&Mat3x4::from_cols(
                v3(cut.along),
                v3(eye.to),
                v3(side),
                v3(mul(side, e0 - m)),
            ));
        if body.is_empty() {
            return Err("That cutting line cannot be used.".into());
        }
        Ok(Knife {
            along: cut.along,
            flats,
            steps,
            body,
            to: eye.to,
        })
    }

    pub fn cut(&self, m: &Manifold) -> Manifold {
        m.difference(&self.body)
    }

    /// Whether a round shape lies wholly in what the cut takes away.
    pub fn takes(&self, from: P3, to: P3, r: f64) -> bool {
        let axis = unit(sub(to, from));
        let range = |d: P3| {
            let (a, b) = (dot(from, d), dot(to, d));
            let wide = r * (1.0 - dot(axis, d).powi(2)).max(0.0).sqrt();
            (a.min(b) - wide, a.max(b) + wide)
        };
        let (a, b) = range(self.along);
        let near = range(self.to).0;
        let taken: f64 = (self.flats.iter())
            .filter(|(_, _, deep)| near > deep - 1e-3)
            .map(|(s, e, _)| (e.min(b) - s.max(a)).max(0.0))
            .sum();
        taken > b - a - 1e-3
    }

    /// A step in the cutting line is not shown on the section.
    pub fn is_step(&self, a: P3, b: P3) -> bool {
        self.steps
            .iter()
            .any(|s| (dot(a, self.along) - s).abs() < 1e-3 && (dot(b, self.along) - s).abs() < 1e-3)
    }

    /// The outlines of the cut faces, as seen: each outside with its holes.
    pub fn faces(&self, m: &Mesh, eye: &Eye) -> Vec<Vec<Vec<P2>>> {
        let at = |v: u32| m.verts[v as usize].map(f64::from);
        let mut out = Vec::new();
        for (from, to, deep) in &self.flats {
            let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
            for t in &m.tris {
                let p = t.map(at);
                if p.iter().any(|q| (dot(*q, self.to) - deep).abs() > 2e-3) {
                    continue;
                }
                let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                let mid = dot(add(add(p[0], p[1]), p[2]), self.along) / 3.0;
                if dot(n, self.to) <= 0.0 || mid < *from || mid > *to {
                    continue;
                }
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    // Shared sides cancel; what is left runs round the outside.
                    if let Some(l) = next.get_mut(&b)
                        && let Some(i) = l.iter().position(|x| *x == a)
                    {
                        l.swap_remove(i);
                    } else {
                        next.entry(a).or_default().push(b);
                    }
                }
            }
            let mut rings: Vec<Vec<P2>> = Vec::new();
            let mut starts: Vec<u32> = next.keys().copied().collect();
            starts.sort_unstable();
            for s in starts {
                while let Some(mut v) = next.get_mut(&s).and_then(Vec::pop) {
                    let mut ring = vec![eye.flat(at(s))];
                    while v != s {
                        ring.push(eye.flat(at(v)));
                        let Some(n) = next.get_mut(&v).and_then(Vec::pop) else {
                            break;
                        };
                        v = n;
                    }
                    let ring = straight(ring);
                    if ring.len() > 2 {
                        rings.push(ring);
                    }
                }
            }
            let (outer, holes): (Vec<_>, Vec<_>) = rings.into_iter().partition(|r| area(r) > 0.0);
            let mut faces: Vec<Vec<Vec<P2>>> = outer.into_iter().map(|r| vec![r]).collect();
            for h in holes {
                let home = faces
                    .iter_mut()
                    .filter(|f| inside(h[0], &f[0]) || inside(mid(h[0], h[1]), &f[0]))
                    .min_by(|a, b| area(&a[0]).total_cmp(&area(&b[0])));
                if let Some(f) = home {
                    f.push(h);
                }
            }
            faces.retain(|f| area(&f[0]) > 1e-4);
            out.extend(faces);
        }
        out
    }
}

fn mid(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}
pub fn area(r: &[P2]) -> f64 {
    (0..r.len())
        .map(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            (a[0] * b[1] - a[1] * b[0]) / 2.0
        })
        .sum()
}
fn inside(p: P2, r: &[P2]) -> bool {
    (0..r.len()).fold(false, |c, i| {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            !c
        } else {
            c
        }
    })
}
/// Leaves out points in the middle of straight stretches.
fn straight(r: Vec<P2>) -> Vec<P2> {
    let n = r.len();
    (0..n)
        .filter(|i| {
            let (a, b, c) = (r[(i + n - 1) % n], r[*i], r[(i + 1) % n]);
            let (p, q) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let x = (p[0] * q[1] - p[1] * q[0]).abs();
            x > 1e-6 * p[0].hypot(p[1]) * q[0].hypot(q[1])
        })
        .map(|i| r[i])
        .collect()
}

/// A ring cut down to one side of a line: where `n . p >= d`.
pub fn trim(r: &[P2], n: P2, d: f64) -> Vec<P2> {
    let h = |p: P2| n[0] * p[0] + n[1] * p[1] - d;
    let mut out = Vec::with_capacity(r.len() + 2);
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        let (x, y) = (h(a), h(b));
        if x >= 0.0 {
            out.push(a);
        }
        if (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0) {
            let t = x / (x - y);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}
