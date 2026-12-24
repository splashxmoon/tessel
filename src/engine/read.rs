//! An engine description measured on a model.
//!
//! The parts are told apart by their names; everything else is measured by
//! cutting them. A cylinder about the axis cuts blades into aerofoils, whose
//! number, chord and angles can be read off; a plane across the axis shows
//! hub, tip and casing. What cannot be seen in a shape (temperatures, shaft
//! speed, efficiencies) is left assumed and says so.

use super::rows::{Blades, Fitted, Impeller, Role, Stage};
use super::{Engine, From, Kind, Technology};
use crate::mesh::Mesh;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

type P3 = [f64; 3];
type P2 = [f64; 2];

/// A part turned so that the axis is z, the air goes to +z, and the axis
/// runs through the origin.
struct Body {
    verts: Vec<P3>,
    tris: Vec<[usize; 3]>,
    radii: Vec<f64>,
}

/// A closed outline where a part is cut. Solid lies to its left.
struct Loop {
    points: Vec<P2>,
}

impl Loop {
    fn area(&self) -> f64 {
        let n = self.points.len();
        (0..n)
            .map(|i| {
                let (a, b) = (self.points[i], self.points[(i + 1) % n]);
                a[0] * b[1] - a[1] * b[0]
            })
            .sum::<f64>()
            / 2.0
    }
    /// Turns about the origin.
    fn winding(&self) -> i32 {
        let n = self.points.len();
        let all: f64 = (0..n)
            .map(|i| {
                let (a, b) = (self.points[i], self.points[(i + 1) % n]);
                (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
            })
            .sum();
        (all / TAU).round() as i32
    }
    /// Nearest and farthest the outline comes to the origin.
    fn reach(&self) -> (f64, f64) {
        let n = self.points.len();
        let mut near = f64::MAX;
        let mut far = 0.0f64;
        for i in 0..n {
            let (a, b) = (self.points[i], self.points[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let q = (d[0] * d[0] + d[1] * d[1]).max(1e-30);
            let t = (-(a[0] * d[0] + a[1] * d[1]) / q).clamp(0.0, 1.0);
            near = near.min((a[0] + t * d[0]).hypot(a[1] + t * d[1]));
            far = far.max(a[0].hypot(a[1]));
        }
        (near, far)
    }
}

impl Body {
    fn new(m: &Mesh, axis: P3, centre: P3) -> Body {
        let dot = |a: P3, b: P3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let cross = |a: P3, b: P3| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let side = if axis[0].abs() < 0.8 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let y = cross(axis, side);
        let l = dot(y, y).sqrt();
        let y = y.map(|c| c / l);
        let x = cross(y, axis);
        let turned = |p: &[f32; 3]| {
            let p = [
                f64::from(p[0]) - centre[0],
                f64::from(p[1]) - centre[1],
                f64::from(p[2]) - centre[2],
            ];
            [dot(p, x), dot(p, y), dot(p, axis)]
        };
        let mut b = Body {
            verts: m.verts.iter().map(turned).collect(),
            tris: m.tris.iter().map(|t| t.map(|i| i as usize)).collect(),
            radii: Vec::new(),
        };
        b.refine();
        b.radii = b.verts.iter().map(|p| p[0].hypot(p[1])).collect();
        b
    }

    /// Halves edges that sag toward the axis between their ends, so that a
    /// cylinder cannot pass through the middle of an edge unnoticed. An edge
    /// is judged by itself, so triangles sharing it agree.
    fn refine(&mut self) {
        let far = self
            .verts
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold(0.0, f64::max);
        for _ in 0..12 {
            let mut middle: HashMap<(usize, usize), Option<usize>> = HashMap::new();
            let mut next = Vec::with_capacity(self.tris.len());
            let mut split = false;
            for t in std::mem::take(&mut self.tris) {
                let m = [0, 1, 2].map(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    *middle.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        let (p, q) = (self.verts[a], self.verts[b]);
                        let c = [0, 1, 2].map(|i| (p[i] + q[i]) / 2.0);
                        let low = p[0].hypot(p[1]).min(q[0].hypot(q[1]));
                        (c[0].hypot(c[1]) < low - far * 1e-3).then(|| {
                            self.verts.push(c);
                            self.verts.len() - 1
                        })
                    })
                });
                split |= m.iter().any(Option::is_some);
                match m {
                    [None, None, None] => next.push(t),
                    [Some(a), Some(b), Some(c)] => {
                        next.extend([[t[0], a, c], [a, t[1], b], [c, b, t[2]], [a, b, c]])
                    }
                    _ => {
                        // Fan out from a new corner, going round the outline.
                        let mut ring = Vec::new();
                        for k in 0..3 {
                            ring.push(t[k]);
                            ring.extend(m[k]);
                        }
                        let first = (0..3).find_map(|k| m[k]).unwrap_or(t[0]);
                        let at = ring.iter().position(|v| *v == first).unwrap_or(0);
                        ring.rotate_left(at);
                        for k in 1..ring.len() - 1 {
                            next.push([ring[0], ring[k], ring[k + 1]]);
                        }
                    }
                }
            }
            self.tris = next;
            if !split || self.tris.len() > 4_000_000 {
                break;
            }
        }
    }

    /// Outlines where `height` of the corners is zero. `place` gives the
    /// point on a cut edge.
    fn cut(&self, height: impl Fn(usize) -> f64, place: impl Fn(P3, P3) -> P2) -> Vec<Vec<P2>> {
        let side = |v: usize| height(v) > 0.0;
        let mut next: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
        for t in &self.tris {
            let s = t.map(side);
            if s[0] == s[1] && s[1] == s[2] {
                continue;
            }
            // Going round the triangle, it is left by one edge and entered
            // by another; that gives the cut its direction.
            let (mut up, mut down) = ((0, 0), (0, 0));
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if side(a) != side(b) {
                    let e = (a.min(b), a.max(b));
                    if side(b) {
                        up = e;
                    } else {
                        down = e;
                    }
                }
            }
            next.insert(down, up);
        }
        let mut loops = Vec::new();
        let mut keys: Vec<_> = next.keys().copied().collect();
        keys.sort_unstable();
        for k in keys {
            let mut points = Vec::new();
            let mut at = k;
            while let Some(to) = next.remove(&at) {
                points.push(place(self.verts[at.0], self.verts[at.1]));
                at = to;
            }
            if points.len() >= 3 {
                loops.push(points);
            }
        }
        loops
    }

    /// Cut across the axis at `z`.
    fn across(&self, z: f64) -> Vec<Loop> {
        let l = self.cut(
            |v| self.verts[v][2] - z,
            |a, b| {
                let t = (z - a[2]) / (b[2] - a[2]);
                [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
            },
        );
        l.into_iter().map(|points| Loop { points }).collect()
    }

    /// Cut by a cylinder of radius `r`, laid flat: distance round, distance
    /// along. Outlines that go all the way round come back separately, as
    /// they are.
    fn round(&self, r: f64) -> (Vec<Loop>, Vec<Loop>) {
        let loops = self.cut(
            |v| self.radii[v] - r,
            |a, b| {
                let d = [b[0] - a[0], b[1] - a[1]];
                let qa = d[0] * d[0] + d[1] * d[1];
                let qb = a[0] * d[0] + a[1] * d[1];
                let qc = a[0] * a[0] + a[1] * a[1] - r * r;
                let root = (qb * qb - qa * qc).max(0.0).sqrt();
                // The edge's ends lie on either side: one crossing in reach.
                let t = if qc < 0.0 { -qb + root } else { -qb - root } / qa.max(1e-30);
                let t = t.clamp(0.0, 1.0);
                let (x, y) = (a[0] + t * d[0], a[1] + t * d[1]);
                [y.atan2(x), a[2] + t * (b[2] - a[2])]
            },
        );
        let (mut closed, mut rings) = (Vec::new(), Vec::new());
        for mut l in loops {
            let first = l[0][0];
            let mut last = first;
            for p in &mut l {
                p[0] = last + (p[0] - last + PI).rem_euclid(TAU) - PI;
                last = p[0];
            }
            let whole = (last - first).abs() > PI
                && (last + (first - last + PI).rem_euclid(TAU) - PI - first).abs() > 1.0;
            for p in &mut l {
                p[0] *= r;
            }
            if whole {
                rings.push(Loop { points: l });
            } else {
                closed.push(Loop { points: l });
            }
        }
        (closed, rings)
    }

    fn ends(&self) -> (f64, f64) {
        self.verts
            .iter()
            .fold((f64::MAX, f64::MIN), |e, p| (e.0.min(p[2]), e.1.max(p[2])))
    }
    fn farthest(&self) -> f64 {
        self.radii.iter().copied().fold(0.0, f64::max)
    }

    /// Angles at which a circle of radius `r` at `z` enters and leaves the
    /// part, as (middle, width) of each solid stretch.
    fn stretches(&self, r: f64, z: f64) -> Vec<(f64, f64)> {
        let mut at: Vec<(f64, bool)> = Vec::new();
        for l in self.across(z) {
            let n = l.points.len();
            for i in 0..n {
                let (a, b) = (l.points[i], l.points[(i + 1) % n]);
                let (ra, rb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
                if (ra > r) != (rb > r) {
                    let t = (r - ra) / (rb - ra);
                    let p = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                    // Solid is on the left: going outward it lies ahead.
                    at.push((p[1].atan2(p[0]), rb > ra));
                }
            }
        }
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = at.len();
        (0..n)
            .filter(|i| at[*i].1 && !at[(i + 1) % n].1)
            .map(|i| {
                let wide = (at[(i + 1) % n].0 - at[i].0).rem_euclid(TAU);
                (at[i].0 + wide / 2.0, wide)
            })
            .collect()
    }
}

/// A blade cut at one radius.
#[derive(Clone, Copy, Debug)]
struct Section {
    chord: f64,
    thick: f64,
    /// Distance round for each distance along, at the two ends.
    lean_in: f64,
    lean_out: f64,
    z: (f64, f64),
}

fn section(l: &Loop) -> Option<Section> {
    let p = &l.points;
    let mut ends = (0, 0, 0.0f64);
    for i in 0..p.len() {
        for j in 0..i {
            let d = (p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]);
            if d > ends.2 {
                ends = (i, j, d);
            }
        }
    }
    let chord = ends.2;
    let (a, b) = if p[ends.0][1] < p[ends.1][1] {
        (p[ends.0], p[ends.1])
    } else {
        (p[ends.1], p[ends.0])
    };
    if chord <= 0.0 {
        return None;
    }
    let (c, s) = ((b[0] - a[0]) / chord, (b[1] - a[1]) / chord);
    let flat: Vec<P2> = p
        .iter()
        .map(|q| {
            let d = [q[0] - a[0], q[1] - a[1]];
            [(d[0] * c + d[1] * s) / chord, (d[1] * c - d[0] * s) / chord]
        })
        .collect();
    // The middle line, half way between the two faces.
    let mut middle = Vec::new();
    let mut thick = 0.0f64;
    for k in 0..49 {
        let x = 0.02 + 0.96 * f64::from(k) / 48.0;
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for i in 0..flat.len() {
            let (u, v) = (flat[i], flat[(i + 1) % flat.len()]);
            if (u[0] > x) != (v[0] > x) {
                let y = u[1] + (x - u[0]) / (v[0] - u[0]) * (v[1] - u[1]);
                (lo, hi) = (lo.min(y), hi.max(y));
            }
        }
        if hi >= lo {
            middle.push([x, (lo + hi) / 2.0]);
            thick = thick.max(hi - lo);
        }
    }
    // On a curved blade that is not yet the middle: the faces have to be
    // measured square to the middle line itself, so go round a few times.
    for _ in 0..6 {
        let old = middle.clone();
        for k in 0..old.len() {
            let (u, v) = (old[k.saturating_sub(2)], old[(k + 2).min(old.len() - 1)]);
            let l = (v[0] - u[0]).hypot(v[1] - u[1]);
            let n = [-(v[1] - u[1]) / l, (v[0] - u[0]) / l];
            let q = old[k];
            let (mut under, mut over) = (f64::MIN, f64::MAX);
            for i in 0..flat.len() {
                let (a, b) = (flat[i], flat[(i + 1) % flat.len()]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let cross = n[0] * d[1] - n[1] * d[0];
                let w = [a[0] - q[0], a[1] - q[1]];
                let along = (w[0] * d[1] - w[1] * d[0]) / cross;
                let on = (w[0] * n[1] - w[1] * n[0]) / cross;
                if (0.0..1.0).contains(&on) {
                    if along > 0.0 {
                        over = over.min(along);
                    } else {
                        under = under.max(along);
                    }
                }
            }
            if under > f64::MIN && over < f64::MAX && over - under < 2.0 * thick {
                let step = (under + over) / 2.0;
                middle[k] = [q[0] + step * n[0], q[1] + step * n[1]];
            }
        }
    }
    // Which way it heads against how far along it is, carried on to each end
    // by a parabola through the third nearest it. The tips themselves are
    // left out: their rounding says nothing about the blade.
    let mut far = 0.0;
    let mut heads = Vec::new();
    for w in middle.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let l = d[0].hypot(d[1]);
        heads.push((far + l / 2.0, d[1].atan2(d[0])));
        far += l;
    }
    let ends = 0.02 * far / 0.96;
    let head = |from: f64, to: f64, at: f64| {
        let mut m = [[0.0f64; 4]; 3];
        for (q, angle) in heads
            .iter()
            .filter(|q| q.0 >= from * far && q.0 <= to * far)
        {
            let x = (q - at) / far;
            let row = [1.0, x, x * x];
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] += row[i] * row[j];
                }
                m[i][3] += row[i] * angle;
            }
        }
        for i in 0..3 {
            for r in 0..3 {
                if r != i {
                    let k = m[r][i] / m[i][i];
                    for c in 0..4 {
                        m[r][c] -= k * m[i][c];
                    }
                }
            }
        }
        m[0][3] / m[0][0]
    };
    let lean = |k: f64| (c - k * s) / (s + k * c);
    let (first, last) = (
        head(0.03, 0.3, -ends).tan(),
        head(0.7, 0.97, far + ends).tan(),
    );
    let z = p
        .iter()
        .fold((f64::MAX, f64::MIN), |e, q| (e.0.min(q[1]), e.1.max(q[1])));
    (first.is_finite() && last.is_finite()).then_some(Section {
        chord,
        thick: thick * chord,
        lean_in: lean(first),
        lean_out: lean(last),
        z,
    })
}

/// A ring of blades as found on a part.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ring {
    blades: usize,
    hub: (f64, f64),
    tip: (f64, f64),
    middle: Section,
}

/// Every ring of blades on a part, in flow order.
fn rings(b: &Body) -> Vec<Ring> {
    let far = b.farthest();
    const CUTS: usize = 48;
    let cut = |r: f64| -> Vec<(f64, f64)> {
        let (closed, _) = b.round(r);
        closed
            .iter()
            .filter(|l| l.area() > 0.0)
            .map(|l| {
                l.points
                    .iter()
                    .fold((f64::MAX, f64::MIN), |e, q| (e.0.min(q[1]), e.1.max(q[1])))
            })
            .collect()
    };
    // Which stretches of the axis hold separate outlines, over all radii.
    let mut spans: Vec<(f64, f64)> = Vec::new();
    let radius = |k: usize| far * (0.08 + 0.915 * k as f64 / (CUTS - 1) as f64);
    let found: Vec<Vec<(f64, f64)>> = (0..CUTS).map(|k| cut(radius(k))).collect();
    let mut all: Vec<(f64, f64)> = found.iter().flatten().copied().collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (lo, hi) in all {
        match spans.last_mut() {
            // Neighbouring rings may lean into each other a little.
            Some(s) if lo < s.1 - 0.3 * (s.1 - s.0).min(hi - lo) => s.1 = s.1.max(hi),
            _ => spans.push((lo, hi)),
        }
    }
    let mut out = Vec::new();
    for s in spans {
        let count = |c: &[(f64, f64)]| {
            c.iter()
                .filter(|z| (s.0..=s.1).contains(&((z.0 + z.1) / 2.0)))
                .count()
        };
        let counts: Vec<usize> = found.iter().map(|c| count(c)).collect();
        let Some(n) = counts
            .iter()
            .copied()
            .filter(|n| *n >= 2)
            .max_by_key(|n| counts.iter().filter(|m| *m == n).count())
        else {
            continue;
        };
        let with: Vec<usize> = (0..CUTS).filter(|k| counts[*k] == n).collect();
        if with.len() < 2 {
            continue;
        }
        // Sharpens an end of the stretch of radii that holds n blades.
        let edge = |mut inside: f64, mut outside: f64| {
            for _ in 0..12 {
                let mid = (inside + outside) / 2.0;
                if count(&cut(mid)) == n {
                    inside = mid;
                } else {
                    outside = mid;
                }
            }
            inside
        };
        let (first, last) = (with[0], with[with.len() - 1]);
        let low = if first == 0 {
            radius(0)
        } else {
            edge(radius(first), radius(first - 1))
        };
        let high = edge(
            radius(last),
            if last + 1 < CUTS {
                radius(last + 1)
            } else {
                far * 1.001
            },
        );
        let at = |r: f64| -> Option<Section> {
            let (closed, _) = b.round(r);
            let mut each: Vec<Section> = closed
                .iter()
                .filter(|l| l.area() > 0.0)
                .filter_map(section)
                .filter(|q| (s.0..=s.1).contains(&((q.z.0 + q.z.1) / 2.0)))
                .collect();
            each.sort_by(|a, b| a.chord.total_cmp(&b.chord));
            each.get(each.len() / 2).copied()
        };
        let (Some(middle), Some(root), Some(end)) = (
            at((low + high) / 2.0),
            at(low + 0.06 * (high - low)),
            at(high - 0.06 * (high - low)),
        ) else {
            continue;
        };
        // Bolts and posts are as thick as they are long.
        if middle.chord < 2.5 * middle.thick {
            continue;
        }
        // The walls beside the blades' front and back edges.
        let wall = |z: f64, outer: bool| {
            let loops = b.across(z);
            let holes: Vec<(f64, f64)> = loops
                .iter()
                .filter(|l| l.area() < 0.0 && l.winding() == 0)
                .map(Loop::reach)
                .collect();
            if holes.len() + 1 >= n {
                let ends = holes
                    .iter()
                    .fold((f64::MAX, 0.0f64), |e, h| (e.0.min(h.0), e.1.max(h.1)));
                return Some(if outer { ends.1 } else { ends.0 });
            }
            let cased = loops
                .iter()
                .filter(|l| l.winding() < 0)
                .map(Loop::reach)
                .find(|r| r.1 > low && r.0 > 0.7 * low);
            if let Some(c) = cased {
                return Some(if outer { c.1 } else { c.0 });
            }
            let r = loops
                .iter()
                .filter(|l| l.winding() > 0)
                .map(Loop::reach)
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            Some(if outer { r.1 } else { r.0 })
        };
        let near = |q: &Section, k: f64| q.z.0 + k * (q.z.1 - q.z.0);
        let hub = |k: f64| {
            wall(near(&root, k), false)
                .filter(|r| *r > 0.4 * low && *r < (low + high) / 2.0)
                .unwrap_or(low)
        };
        let tip = |k: f64| {
            wall(near(&end, k), true)
                .filter(|r| *r > (low + high) / 2.0)
                .unwrap_or(high)
        };
        out.push(Ring {
            blades: n,
            hub: (hub(0.06), hub(0.94)),
            tip: (tip(0.06), tip(0.94)),
            middle,
        });
    }
    out
}

/// An impeller, and which way it turns.
fn impeller(b: &Body) -> Option<(Impeller, f64, Vec<String>)> {
    let rim = b.farthest();
    let (front, back) = b.ends();
    // Where the blades stand at the rim: for each direction, how far
    // forward the wheel comes.
    let (closed, whole) = b.round(rim * 0.96);
    let mut face: Vec<f64> = Vec::new();
    for k in 0..720 {
        let u = rim * 0.96 * TAU * f64::from(k) / 720.0;
        let mut first = f64::MAX;
        for l in closed.iter().chain(&whole) {
            let n = l.points.len();
            for i in 0..n {
                let (p, q) = (l.points[i], l.points[(i + 1) % n]);
                let turn = rim * 0.96 * TAU;
                if (p[0] - q[0]).abs() > turn / 2.0 {
                    continue;
                }
                let shift = ((p[0] - u) / turn).round() * turn;
                for s in [shift - turn, shift, shift + turn] {
                    let (x, y) = (p[0] - s, q[0] - s);
                    if (x > u) != (y > u) {
                        first = first.min(p[1] + (u - x) / (y - x) * (q[1] - p[1]));
                    }
                }
            }
        }
        if first < f64::MAX {
            face.push(first);
        }
    }
    face.sort_by(f64::total_cmp);
    if face.len() < 100 {
        return None;
    }
    let (top, plate) = (face[face.len() / 100], face[face.len() * 9 / 10]);
    let width = plate - top;
    if width < rim * 0.005 {
        return None;
    }
    let z = top + width * 0.5;
    let blades = b.stretches(rim * 0.94, z).len();
    // The eye: the first cut where blades stand clear of the hub.
    let depth = back - front;
    let mut eye = None;
    for k in 1..60 {
        let z = front + depth * f64::from(k) / 60.0;
        let loops = b.across(z);
        let Some(r) = loops
            .iter()
            .filter(|l| l.winding() > 0)
            .map(Loop::reach)
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            continue;
        };
        let n = b.stretches(r.0 + 0.9 * (r.1 - r.0), z).len();
        if n >= 3 && r.1 > 1.1 * r.0 {
            eye = Some((z + depth / 60.0, n));
            break;
        }
    }
    let (z0, full) = eye?;
    let ring = b
        .across(z0)
        .iter()
        .filter(|l| l.winding() > 0)
        .map(Loop::reach)
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    // How far the blades shift round from one place to the next.
    let shift = |a: (f64, f64), b2: (f64, f64)| -> Option<f64> {
        let (from, to) = (b.stretches(a.0, a.1), b.stretches(b2.0, b2.1));
        let mut each: Vec<f64> = from
            .iter()
            .filter_map(|p| {
                to.iter()
                    .map(|q| (q.0 - p.0 + PI).rem_euclid(TAU) - PI)
                    .min_by(|x, y| x.abs().total_cmp(&y.abs()))
            })
            .collect();
        each.sort_by(f64::total_cmp);
        each.get(each.len() / 2).copied()
    };
    let r = ring.0 + 0.93 * (ring.1 - ring.0);
    let step = depth * 0.02;
    let lean = shift((r, z0), (r, z0 + step))? * r / step;
    let (r1, r2) = (rim * 0.88, rim * 0.96);
    let sweep = shift((r1, z), (r2, z))? * (r1 + r2) / 2.0 / (r2 - r1);
    // Blades lean into the air they meet, so against the way they turn.
    let turns = if lean.abs() > 0.05 {
        -lean.signum()
    } else {
        -sweep.signum()
    };
    let mut notes = Vec::new();
    if full < blades {
        notes.push(format!(
            "{} of the impeller's {blades} blades are splitters that start behind the eye",
            blades - full
        ));
    }
    Some((
        Impeller {
            blades: blades as f64,
            hub: ring.0,
            eye: ring.1,
            rim,
            width,
            angle_in: (-turns * lean).atan().to_degrees(),
            backsweep: (-turns * sweep).atan().to_degrees(),
            gap: 0.0,
            slip: None,
            power_input: None,
            efficiency: None,
        },
        turns,
        notes,
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    Propeller,
    Fan,
    Compressor,
    Impeller,
    CompressorVanes,
    TurbineVanes,
    Turbine,
    PowerTurbine,
    Burner,
    Afterburner,
    Casing,
    Nozzle,
    BypassNozzle,
    Plug,
    Motor,
    Other,
}

fn role(name: &str) -> Is {
    let n = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
    let still = has(&["stator", "vane", "ngv", "guide", "diffuser", "ogv"]);
    let turbine = has(&["turbine", "ngv", "hpt", "lpt"]);
    if turbine && (still || has(&["nozzle"])) {
        Is::TurbineVanes
    } else if still {
        Is::CompressorVanes
    } else if turbine && has(&["power", "free", "low", "lpt"]) {
        Is::PowerTurbine
    } else if turbine {
        Is::Turbine
    } else if has(&["afterburner", "reheat"]) {
        Is::Afterburner
    } else if has(&["combust", "burner", "flame", "liner"]) {
        Is::Burner
    } else if has(&["cone", "plug", "bullet"]) {
        Is::Plug
    } else if has(&["nozzle", "exhaust", "tailpipe"]) {
        if has(&["bypass", "fan", "cold"]) {
            Is::BypassNozzle
        } else {
            Is::Nozzle
        }
    } else if has(&[
        "casing", "shroud", "duct", "housing", "cowl", "nacelle", "case",
    ]) {
        Is::Casing
    } else if has(&["impeller", "centrifugal", "radial"]) {
        Is::Impeller
    } else if has(&["propeller", "airscrew"])
        || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "prop")
    {
        Is::Propeller
    } else if has(&["compressor", "hpc", "lpc", "blisk"]) {
        Is::Compressor
    } else if has(&["fan", "rotor"]) {
        Is::Fan
    } else if has(&["motor"]) {
        Is::Motor
    } else {
        Is::Other
    }
}

/// A ring with its place in the engine.
struct Found {
    name: String,
    is: Is,
    ring: Ring,
}

/// Reads an engine off its parts. `axis` is the shaft's direction, from the
/// intake to the exhaust; where the parts show it to be the other way round
/// it is turned. `centre_mm` is any point on the shaft.
pub fn read(
    parts: &[(String, &Mesh)],
    axis: [f64; 3],
    centre_mm: [f64; 3],
) -> Result<Engine, String> {
    let long = axis.iter().map(|c| c * c).sum::<f64>().sqrt();
    if !(long > 1e-9 && long.is_finite() && centre_mm.iter().all(|c| c.is_finite())) {
        return Err("the shaft needs a direction".into());
    }
    let mut axis = axis.map(|c| c / long);
    let mut notes: Vec<String> = Vec::new();
    // The compressor comes before the turbine, whichever way the axis runs.
    let along = |want: &[Is]| {
        let mut at = Vec::new();
        for (name, m) in parts {
            if want.contains(&role(name)) && !m.verts.is_empty() {
                let (lo, hi) = m.verts.iter().fold((f64::MAX, f64::MIN), |e, p| {
                    let z: f64 = (0..3).map(|k| f64::from(p[k]) * axis[k]).sum();
                    (e.0.min(z), e.1.max(z))
                });
                at.push((lo + hi) / 2.0);
            }
        }
        (!at.is_empty()).then(|| at.iter().sum::<f64>() / at.len() as f64)
    };
    let early = along(&[Is::Fan, Is::Compressor, Is::Impeller, Is::Propeller]);
    let late = along(&[Is::Turbine, Is::PowerTurbine]).or_else(|| along(&[Is::Nozzle]));
    match (early, late) {
        (Some(a), Some(b)) if a > b => axis = axis.map(|c| -c),
        (Some(_), Some(_)) => {}
        _ => notes.push("which way the air goes through was taken from the axis given".into()),
    }

    let mut found: Vec<Found> = Vec::new();
    let mut wheels: Vec<(String, Impeller, f64)> = Vec::new();
    let mut seen: Vec<Is> = Vec::new();
    let mut bodies: Vec<(Is, Body)> = Vec::new();
    for (name, mesh) in parts {
        let is = role(name);
        if is == Is::Other {
            notes.push(format!("\"{name}\" was not recognised as an engine part"));
            continue;
        }
        if mesh.tris.is_empty() {
            continue;
        }
        seen.push(is);
        let body = Body::new(mesh, axis, centre_mm);
        match is {
            Is::Impeller => match impeller(&body) {
                Some((i, turns, more)) => {
                    notes.extend(more);
                    wheels.push((name.clone(), i, turns));
                }
                None => notes.push(format!(
                    "no impeller blades could be made out on \"{name}\""
                )),
            },
            Is::Propeller
            | Is::Fan
            | Is::Compressor
            | Is::CompressorVanes
            | Is::TurbineVanes
            | Is::Turbine
            | Is::PowerTurbine => {
                let r = rings(&body);
                if r.is_empty() {
                    notes.push(format!("no blades could be made out on \"{name}\""));
                }
                let many = r.len() > 1;
                for (k, ring) in r.into_iter().enumerate() {
                    found.push(Found {
                        name: if many {
                            format!("{name} {}", k + 1)
                        } else {
                            name.clone()
                        },
                        is,
                        ring,
                    });
                }
            }
            _ => {}
        }
        bodies.push((is, body));
    }
    found.sort_by(|a, b| a.ring.middle.z.0.total_cmp(&b.ring.middle.z.0));

    let has = |k: Is| seen.contains(&k);
    let squeezes = has(Is::Compressor) || has(Is::Impeller);
    let turbine = has(Is::Turbine) || has(Is::PowerTurbine);
    let kind = if has(Is::Propeller) && turbine {
        Kind::Turboprop
    } else if squeezes && turbine && has(Is::Fan) {
        Kind::Turbofan
    } else if has(Is::PowerTurbine) && squeezes {
        Kind::Turboshaft
    } else if squeezes && turbine || has(Is::Fan) && turbine {
        Kind::Turbojet
    } else if has(Is::Fan) || has(Is::Propeller) || squeezes {
        Kind::ElectricFan
    } else if has(Is::Burner) {
        Kind::Ramjet
    } else {
        return Err("no fan, compressor, turbine or combustor was found: name the parts for what they are, such as \"compressor\", \"turbine vanes\", \"turbine\", \"nozzle\"".into());
    };

    let mut e = Engine::new(kind);
    e.notes = notes;
    // Casing radius less tip radius, where a casing is there to measure.
    let gap = |z: f64, tip: f64| -> Option<f64> {
        bodies
            .iter()
            .filter(|b| matches!(b.0, Is::Casing | Is::Nozzle))
            .flat_map(|b| b.1.across(z))
            .filter(|l| l.winding() < 0)
            .map(|l| l.reach().0 - tip)
            .filter(|g| *g > 0.0 && *g < 0.25 * tip)
            .min_by(f64::total_cmp)
    };
    let sign = |x: f64| if x < 0.0 { -1.0 } else { 1.0 };
    let mut ways: Vec<(String, f64)> = Vec::new();
    let blades = |f: &Found, inn: f64, out: f64| {
        let r = &f.ring;
        let mut said = Vec::new();
        let tip = r.tip.0.max(r.tip.1);
        let high = tip - r.hub.0.min(r.hub.1);
        let rotor = !matches!(f.is, Is::CompressorVanes | Is::TurbineVanes);
        let gap = if rotor {
            gap((r.middle.z.0 + r.middle.z.1) / 2.0, tip).unwrap_or_else(|| {
                said.push(format!(
                    "{}: tip gap {:.2} mm (no casing to measure it by)",
                    f.name,
                    0.015 * high
                ));
                0.015 * high
            })
        } else {
            0.0
        };
        (
            Blades {
                blades: r.blades as f64,
                hub_in: r.hub.0,
                tip_in: r.tip.0,
                hub_out: r.hub.1,
                tip_out: r.tip.1,
                angle_in: inn.atan().to_degrees(),
                angle_out: out.atan().to_degrees(),
                chord: r.middle.chord,
                gap,
                flow_angles: false,
                loss: None,
            },
            said,
        )
    };
    for (name, i, turns) in &wheels {
        let mut i = *i;
        i.gap = 0.05 * i.width;
        ways.push((name.clone(), *turns));
        e.rows.push(Fitted {
            name: name.clone(),
            role: Role::Compressor,
            stage: Stage::Centrifugal(i),
            material: String::new(),
            from: From::Measured,
            assumed: vec![
                format!("{name}: gap to the shroud {:.2} mm", i.gap),
                format!("{name}: a vaned diffuser that gives back most of the speed"),
            ],
        });
    }
    for (k, f) in found.iter().enumerate() {
        let m = &f.ring.middle;
        let (role, turns) = match f.is {
            Is::Propeller | Is::Fan | Is::Compressor => (
                if f.is == Is::Compressor || kind == Kind::Turbojet {
                    Role::Compressor
                } else {
                    Role::Fan
                },
                -sign(m.lean_in + m.lean_out),
            ),
            Is::Turbine => (Role::Turbine, -sign(m.lean_out)),
            Is::PowerTurbine => (Role::PowerTurbine, -sign(m.lean_out)),
            _ => continue,
        };
        ways.push((f.name.clone(), turns));
        let stage = if matches!(role, Role::Turbine | Role::PowerTurbine) {
            let (rotor, mut said) = blades(f, turns * m.lean_in, -turns * m.lean_out);
            let vanes = k.checked_sub(1).map(|k| &found[k]);
            let vanes = if let Some(v) = vanes.filter(|v| v.is == Is::TurbineVanes) {
                let q = &v.ring.middle;
                let way = turns;
                if way * q.lean_out < 0.0 {
                    e.notes.push(format!(
                        "\"{}\" turns the gas against \"{}\": one of them is mirrored",
                        v.name, f.name
                    ));
                }
                blades(v, -way * q.lean_in, way * q.lean_out).0
            } else {
                said.push(format!(
                    "{}: vanes in front of it, turning the gas to 65 degrees (none were found)",
                    f.name
                ));
                Blades {
                    angle_in: 0.0,
                    angle_out: 65.0,
                    hub_out: rotor.hub_in,
                    tip_out: rotor.tip_in,
                    gap: 0.0,
                    ..rotor
                }
            };
            (Stage::Turbine { vanes, rotor }, said)
        } else {
            let (rotor, said) = blades(f, -turns * m.lean_in, -turns * m.lean_out);
            let stator = found
                .get(k + 1)
                .filter(|v| v.is == Is::CompressorVanes)
                .map(|v| {
                    let q = &v.ring.middle;
                    if turns * q.lean_in < 0.0 {
                        e.notes.push(format!(
                            "\"{}\" faces away from the whirl \"{}\" makes: one of them is mirrored",
                            v.name, f.name
                        ));
                    }
                    blades(v, turns * q.lean_in, turns * q.lean_out).0
                });
            (Stage::Axial { rotor, stator }, said)
        };
        e.rows.push(Fitted {
            name: f.name.clone(),
            role,
            stage: stage.0,
            material: String::new(),
            from: From::Measured,
            assumed: stage.1,
        });
    }
    // A propeller or fan may turn against the core; what drives the
    // compressor may not.
    let on_core = |n: &str| {
        e.rows
            .iter()
            .any(|r| r.name == n && matches!(r.role, Role::Compressor | Role::Turbine))
    };
    let core: Vec<&(String, f64)> = ways.iter().filter(|w| on_core(&w.0)).collect();
    if let Some(odd) = core.iter().find(|w| w.1 != core[0].1) {
        let note = format!(
            "\"{}\" is made to turn the other way from \"{}\", though they share a shaft",
            odd.0, core[0].0
        );
        e.notes.push(note);
    }

    let widest = e
        .rows
        .iter()
        .map(|r| match &r.stage {
            Stage::Axial { rotor, .. } | Stage::Turbine { rotor, .. } => rotor.tip_in,
            Stage::Centrifugal(i) => i.rim,
        })
        .fold(0.0, f64::max);
    if widest > 0.0 && widest < 150.0 {
        e.technology = Technology::Hobby;
    }
    if let Some(p) = found.iter().find(|f| f.is == Is::Propeller) {
        let across = 2.0 * p.ring.tip.0.max(p.ring.tip.1) / 1000.0;
        if kind == Kind::Turboprop {
            e.set("propeller_diameter", across, From::Measured);
        }
    }
    // The way in, where the first ring stands.
    let first = |role: Role| {
        e.rows
            .iter()
            .find(|r| r.role == role)
            .map(|r| match &r.stage {
                Stage::Axial { rotor, .. } | Stage::Turbine { vanes: rotor, .. } => rotor.area_in(),
                Stage::Centrifugal(i) => PI * (i.eye * i.eye - i.hub * i.hub) * 1e-6,
            })
    };
    let face = first(Role::Fan)
        .filter(|_| kind != Kind::Turboprop)
        .or_else(|| first(Role::Compressor));
    if let Some(a) = face {
        e.set("area_2", a * 1e6, From::Measured);
    }
    for (what, station) in [(Is::Nozzle, "area_9"), (Is::BypassNozzle, "area_19")] {
        if let Some(a) = throat(&bodies, what) {
            e.set(station, a, From::Measured);
        }
    }
    if has(Is::Afterburner) {
        e.notes.push(
            "an afterburner was found; give its temperature (afterburner) to light it".into(),
        );
    }
    Ok(e.settled())
}

/// The tightest opening of a nozzle, less any plug standing in it, mm2.
fn throat(bodies: &[(Is, Body)], what: Is) -> Option<f64> {
    let open = |b: &Body, z: f64| {
        b.across(z)
            .iter()
            .filter(|l| l.winding() < 0)
            .map(|l| -l.area())
            .fold(0.0, f64::max)
    };
    let mut best: Option<f64> = None;
    for (_, b) in bodies.iter().filter(|b| b.0 == what) {
        let (lo, hi) = b.ends();
        for k in 0..=60 {
            let z = lo + (hi - lo) * (0.002 + 0.996 * f64::from(k) / 60.0);
            let area = open(b, z);
            if area <= 0.0 {
                continue;
            }
            // Whatever solid stands in the opening closes part of it.
            let filled: f64 = bodies
                .iter()
                .filter(|p| {
                    matches!(p.0, Is::Plug) || what == Is::BypassNozzle && p.0 == Is::Nozzle
                })
                .flat_map(|p| p.1.across(z))
                .filter(|l| l.winding() > 0)
                .map(|l| l.area())
                .fold(0.0, f64::max);
            let left = area - filled;
            if left > 0.0 && best.is_none_or(|b| left < b) {
                best = Some(left);
            }
        }
    }
    best
}
