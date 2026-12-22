//! The true surface of a body, for drawing air that slides along it.
//!
//! The wind tunnel sees a body as cubes of its grid, so a path traced in its
//! flow alone runs along those cubes and cuts through the real, smooth
//! surface wherever it is rounder than they are. `Wall` answers how far a
//! point is from the real surface, on which side and which way is out, so a
//! path can be kept outside it.

use crate::mesh::Mesh;
use std::collections::HashMap;

type P = [f32; 3];

/// The nearest point of the surface to a point near it.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    /// Distance in mm: positive outside the body, negative inside.
    pub dist: f32,
    /// The nearest point on the surface.
    pub at: P,
    /// Unit direction out of the body there.
    pub out: P,
}

/// A body's triangles, filed by the small boxes of a grid they pass through.
pub struct Wall {
    tris: Vec<[P; 3]>,
    normal: Vec<P>,
    /// Each triangle's bounds, to pass over the far ones cheaply.
    bounds: Vec<[P; 2]>,
    lo: P,
    size: f32,
    reach: f32,
    boxes: HashMap<[i32; 3], Vec<u32>>,
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
/// The squared distance from p to a box.
fn gap2(p: P, [lo, hi]: [P; 2]) -> f32 {
    (0..3)
        .map(|k| {
            let d = (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0);
            d * d
        })
        .sum()
}
fn along(a: P, d: P, t: f32) -> P {
    [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t]
}

/// The point of triangle a b c nearest to p (Ericson, Real-Time Collision
/// Detection, 5.1.5).
fn nearest(p: P, [a, b, c]: [P; 3]) -> P {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return along(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return along(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return along(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let k = 1.0 / (va + vb + vc);
    let (v, w) = (vb * k, vc * k);
    along(along(a, ab, v), ac, w)
}

impl Wall {
    /// The surface of `mesh`, ready to answer for points within `reach` mm
    /// of it. Further points get no answer.
    pub fn new(mesh: &Mesh, reach: f32) -> Wall {
        let reach = reach.max(1e-3);
        let tris: Vec<[P; 3]> = (0..mesh.tris.len()).map(|t| mesh.corners(t)).collect();
        let normal = tris
            .iter()
            .map(|[a, b, c]| {
                let n = cross(sub(*b, *a), sub(*c, *a));
                let l = dot(n, n).sqrt();
                if l > 0.0 { n.map(|v| v / l) } else { [0.0; 3] }
            })
            .collect();
        let mut lo = [f32::MAX; 3];
        for p in tris.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
            }
        }
        // Boxes half the reach across: a fine mesh puts few triangles in each,
        // and a search ring by ring from a point stops as soon as no box left
        // can hold anything nearer.
        let bounds = tris
            .iter()
            .map(|[a, b, c]| {
                [
                    std::array::from_fn(|k| a[k].min(b[k]).min(c[k])),
                    std::array::from_fn(|k| a[k].max(b[k]).max(c[k])),
                ]
            })
            .collect();
        let mut wall = Wall {
            tris,
            normal,
            bounds,
            lo,
            size: reach / 2.0,
            reach,
            boxes: HashMap::new(),
        };
        for (t, tri) in wall.tris.iter().enumerate() {
            let (mut a, mut b) = ([i32::MAX; 3], [i32::MIN; 3]);
            for p in tri {
                let c = wall.cell(*p);
                for k in 0..3 {
                    a[k] = a[k].min(c[k]);
                    b[k] = b[k].max(c[k]);
                }
            }
            for z in a[2]..=b[2] {
                for y in a[1]..=b[1] {
                    for x in a[0]..=b[0] {
                        wall.boxes.entry([x, y, z]).or_default().push(t as u32);
                    }
                }
            }
        }
        wall
    }

    fn cell(&self, p: P) -> [i32; 3] {
        std::array::from_fn(|k| ((p[k] - self.lo[k]) / self.size).floor() as i32)
    }

    /// The surface near `p`, if it is within reach.
    pub fn near(&self, p: P) -> Option<Near> {
        let c = self.cell(p);
        // Nothing beyond reach counts.
        let (mut best, mut at, mut gap, mut side, mut which) =
            (self.reach * self.reach, [0.0; 3], 0.0f32, 1.0f32, None);
        let rings = (self.reach / self.size).ceil() as i32 + 1;
        for r in 0..=rings {
            // Every box on ring r is at least r - 1 boxes from p.
            let close = (r - 1).max(0) as f32 * self.size;
            if close * close > best {
                break;
            }
            for z in -r..=r {
                for y in -r..=r {
                    for x in -r..=r {
                        if x.abs().max(y.abs()).max(z.abs()) != r {
                            continue;
                        }
                        let b = [c[0] + x, c[1] + y, c[2] + z];
                        let lo: P = std::array::from_fn(|k| self.lo[k] + b[k] as f32 * self.size);
                        if gap2(p, [lo, along(lo, [1.0; 3], self.size)]) > best {
                            continue;
                        }
                        let Some(list) = self.boxes.get(&b) else {
                            continue;
                        };
                        for &t in list {
                            if gap2(p, self.bounds[t as usize]) > best {
                                continue;
                            }
                            let q = nearest(p, self.tris[t as usize]);
                            let d = sub(p, q);
                            let dd = dot(d, d);
                            if dd > best * (1.0 + 1e-5) {
                                continue;
                            }
                            // Ties are corners and edges shared by several
                            // triangles: the one that faces the point most
                            // squarely tells the side best.
                            let face = dot(d, self.normal[t as usize]);
                            let square = if dd > 0.0 {
                                face.abs() / dd.sqrt()
                            } else {
                                1.0
                            };
                            if dd < best * (1.0 - 1e-5) || square > gap {
                                (best, at, gap, which) = (dd, q, square, Some(t));
                                side = if face < 0.0 { -1.0 } else { 1.0 };
                            }
                        }
                    }
                }
            }
        }
        let t = which?;
        let dist = best.sqrt();
        let out = if dist > 1e-5 {
            sub(p, at).map(|v| v * side / dist)
        } else {
            // On the surface itself: the face's own way out.
            self.normal[t as usize]
        };
        Some(Near {
            dist: dist * side,
            at,
            out,
        })
    }

    /// `p` moved out of the body to at least `gap` mm off its surface.
    pub fn outside(&self, p: P, gap: f32) -> P {
        match self.near(p) {
            Some(n) if n.dist < gap => along(n.at, n.out, gap),
            _ => p,
        }
    }
}
