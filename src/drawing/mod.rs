//! Engineering drawings: views of the model with hidden lines worked out,
//! sections, details and broken views, and the places on the model that
//! dimensions hold on to. Everything is in millimetres; a view's own axes run
//! to the right and up from where the model's origin lands on it.
mod cut;
pub(crate) mod fit;
mod hide;
mod letters;
mod pins;
pub mod table;
mod vec;

pub use cut::{Cut, area};
pub use fit::{P2, Shape};
pub use letters::letters;
pub use table::{Hole, Row, parts};

use crate::inspect::{Round, rounds};
use crate::mesh::Mesh;
use crate::script::Model;
use cut::{Knife, trim};
use fit::{Kind, Once, Piece, segment, segment_loop};
use hide::{Body, Eye, Screen};
use pins::Spots;
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use vec::{add, cross, dot, len, sub, unit};

pub type P3 = [f64; 3];

/// A stretch left out of a long part: across x or y, and the gap drawn.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Break {
    pub up: bool,
    pub from: f64,
    pub to: f64,
    pub gap: f64,
}

/// What a view shows.
#[derive(Deserialize, Clone, Debug)]
pub struct Spec {
    pub right: P3,
    pub up: P3,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub tangent: bool,
    #[serde(default)]
    pub centre: bool,
    #[serde(default)]
    pub cut: Option<Cut>,
    /// Only what lies in this circle: x, y and radius.
    #[serde(default)]
    pub circle: Option<P3>,
    #[serde(default)]
    pub breaks: Vec<Break>,
    /// Parts left out, and parts a section goes round rather than through.
    #[serde(default)]
    pub without: Vec<String>,
    #[serde(default)]
    pub whole: Vec<String>,
}
impl Spec {
    /// A plain view along an axis of the model.
    pub fn looking(right: P3, up: P3) -> Spec {
        Spec {
            right,
            up,
            hidden: true,
            tangent: false,
            centre: true,
            cut: None,
            circle: None,
            breaks: vec![],
            without: vec![],
            whole: vec![],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Ink {
    Visible,
    Tangent,
    Hidden,
    Centre,
    Break,
}
#[derive(Clone, Debug)]
pub struct Line {
    pub ink: Ink,
    pub part: usize,
    pub shape: Shape,
}

/// A named place: where it is drawn, and where it truly is on the view.
#[derive(Clone, Debug)]
pub struct Pin {
    pub name: String,
    pub part: usize,
    pub at: P2,
    pub real: P2,
}

#[derive(Default)]
pub struct View {
    pub lines: Vec<Line>,
    /// Cut faces, one part each: the outside, then its holes.
    pub faces: Vec<(usize, Vec<Vec<P2>>)>,
    pub pins: Vec<Pin>,
    pub holes: Vec<Hole>,
    /// Old names, and what they are called now, if they are still there.
    pub moved: BTreeMap<String, Option<Pin>>,
    pub lo: P2,
    pub hi: P2,
    pub notes: Vec<String>,
}

/// A model worked through once, for any number of views.
pub struct Prep {
    pub stamp: String,
    bodies: Vec<Body>,
    spots: Spots,
    names: Vec<String>,
    lo: P3,
    hi: P3,
    size: f64,
    rounds: OnceLock<Vec<Vec<Round>>>,
}

/// The same for the same shape, whatever order its triangles come in.
pub fn stamp(m: &Model) -> String {
    let mix = |h: u64, x: u64| {
        let h = (h ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^ (h >> 29)
    };
    let mut all = 17u64;
    for p in &m.parts {
        for b in p.name.bytes().chain(p.material.bytes()) {
            all = mix(all, b.into());
        }
        let q: Vec<u64> = (p.mesh.verts.par_iter())
            .map(|v| {
                v.iter().fold(3, |h, x| {
                    mix(h, (f64::from(*x) * 1e3).round() as i64 as u64)
                })
            })
            .collect();
        let sum = (p.mesh.tris.par_iter())
            .map(|t| {
                let c = t.map(|i| q[i as usize]);
                let k = (0..3).min_by_key(|k| c[*k]).unwrap_or(0);
                (0..3).fold(5, |h, i| mix(h, c[(k + i) % 3]))
            })
            .reduce(|| 0, u64::wrapping_add);
        all = mix(all, sum);
    }
    format!("{all:016x}")
}

impl Prep {
    pub fn new(m: &Model) -> Result<Prep, String> {
        if m.parts.iter().all(|p| p.mesh.tris.is_empty()) {
            return Err("There is no model to draw yet.".into());
        }
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in m.parts.iter().filter(|p| !p.mesh.verts.is_empty()) {
            let (a, b) = p.mesh.bounds();
            for k in 0..3 {
                lo[k] = lo[k].min(a[k].into());
                hi[k] = hi[k].max(b[k].into());
            }
        }
        let size = len(sub(hi, lo));
        let bodies: Vec<Body> = (m.parts.par_iter().enumerate())
            .map(|(i, p)| Body::new(i, &p.mesh, size))
            .collect();
        let names: Vec<String> = m.parts.iter().map(|p| p.name.clone()).collect();
        Ok(Prep {
            stamp: stamp(m),
            spots: Spots::new(&bodies, &names, lo, hi),
            bodies,
            names,
            lo,
            hi,
            size,
            rounds: OnceLock::new(),
        })
    }

    fn rounds(&self, m: &Model) -> &Vec<Vec<Round>> {
        (self.rounds).get_or_init(|| m.parts.par_iter().map(|p| rounds(&p.mesh)).collect())
    }
}

/// The part of the page a stretch of the view is drawn from, and by how much
/// it is moved.
struct Window {
    keep: Keep,
    by: P2,
}
#[derive(Clone, Copy)]
enum Keep {
    All,
    Band(usize, f64, f64),
    Circle(P2, f64),
}
impl Keep {
    fn holds(&self, p: P2) -> bool {
        match *self {
            Keep::All => true,
            Keep::Band(k, a, b) => p[k] >= a - 1e-9 && p[k] <= b + 1e-9,
            Keep::Circle(c, r) => (p[0] - c[0]).hypot(p[1] - c[1]) <= r + 1e-9,
        }
    }
    /// The stretch of a straight line that lies in it.
    fn part(&self, p: P2, q: P2) -> Option<(f64, f64)> {
        let (a, b) = match *self {
            Keep::All => (0.0, 1.0),
            Keep::Band(k, lo, hi) => {
                let d = q[k] - p[k];
                if d.abs() < 1e-12 {
                    return self.holds(p).then_some((0.0, 1.0));
                }
                let (s, t) = ((lo - p[k]) / d, (hi - p[k]) / d);
                (s.min(t), s.max(t))
            }
            Keep::Circle(c, r) => {
                let (d, e) = ([q[0] - p[0], q[1] - p[1]], [p[0] - c[0], p[1] - c[1]]);
                let a = d[0] * d[0] + d[1] * d[1];
                if a < 1e-18 {
                    return self.holds(p).then_some((0.0, 1.0));
                }
                let b = d[0] * e[0] + d[1] * e[1];
                let k = b * b - a * (e[0] * e[0] + e[1] * e[1] - r * r);
                if k <= 0.0 {
                    return None;
                }
                ((-b - k.sqrt()) / a, (-b + k.sqrt()) / a)
            }
        };
        let (a, b) = (a.max(0.0), b.min(1.0));
        (b - a > 1e-9).then_some((a, b))
    }
    fn ring(&self, r: &[P2]) -> Vec<P2> {
        match *self {
            Keep::All => r.to_vec(),
            Keep::Band(k, a, b) => {
                let n = |s: f64| if k == 0 { [s, 0.0] } else { [0.0, s] };
                trim(&trim(r, n(1.0), a), n(-1.0), -b)
            }
            Keep::Circle(c, q) => (0..72).fold(r.to_vec(), |l, i| {
                let (y, x) = (f64::from(i) * std::f64::consts::TAU / 72.0).sin_cos();
                trim(&l, [-x, -y], -(x * c[0] + y * c[1] + q))
            }),
        }
    }
}

fn windows(s: &Spec) -> Result<Vec<Window>, String> {
    if let Some([x, y, r]) = s.circle {
        if r <= 0.0 {
            return Err("A detail needs a circle with some size.".into());
        }
        return Ok(vec![Window {
            keep: Keep::Circle([x, y], r),
            by: [0.0; 2],
        }]);
    }
    if s.breaks.is_empty() {
        return Ok(vec![Window {
            keep: Keep::All,
            by: [0.0; 2],
        }]);
    }
    let mut l = s.breaks.clone();
    if l.iter().any(|b| b.up != l[0].up) {
        return Err("A view can be broken across its width or its height, not both.".into());
    }
    l.sort_by(|a, b| a.from.total_cmp(&b.from));
    if l.iter().any(|b| b.to - b.from <= b.gap || b.gap < 0.0)
        || l.windows(2).any(|w| w[1].from <= w[0].to)
    {
        return Err("That break leaves nothing out.".into());
    }
    let k = usize::from(l[0].up);
    let (mut out, mut at, mut by) = (Vec::new(), -1e9, 0.0);
    let mut push = |a: f64, b: f64, by: f64| {
        let mut d = [0.0; 2];
        d[k] = by;
        out.push(Window {
            keep: Keep::Band(k, a, b),
            by: d,
        });
    };
    for b in &l {
        push(at, b.from, by);
        by -= b.to - b.from - b.gap;
        at = b.to;
    }
    push(at, 1e9, by);
    Ok(out)
}

/// How a stretch of an edge shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Show {
    Seen,
    Hidden,
    Gone,
}

/// One piece of a run between two places on it, as it looks from `eye`.
fn project(p: &[P3], piece: &Piece, x0: f64, x1: f64, eye: &Eye) -> Option<Shape> {
    let at = |x: f64| {
        let i = (x as usize).min(p.len() - 2);
        let f = x - i as f64;
        [0, 1, 2].map(|k| p[i][k] + (p[i + 1][k] - p[i][k]) * f)
    };
    let flat = |x: f64| eye.flat(at(x));
    let whole = piece.to == p.len() - 1
        && piece.from == 0
        && x1 - x0 > (piece.to - piece.from) as f64 - 1e-9
        && len(sub(p[0], p[piece.to])) < 1e-9;
    let shape = match &piece.kind {
        Kind::Line => Shape::Line(flat(x0), flat(x1)),
        Kind::Free => {
            let mut l = vec![flat(x0)];
            l.extend((x0.floor() as usize + 1..x1.ceil() as usize).map(|i| eye.flat(p[i])));
            l.push(flat(x1));
            Shape::Poly(l)
        }
        Kind::Arc(c) => {
            let tilt = dot(c.n, eye.to);
            let m = eye.flat(c.c);
            // The way round as seen: anticlockwise when it faces the viewer.
            let (a, b) = if tilt >= 0.0 { (x0, x1) } else { (x1, x0) };
            let round = |x: f64, f: &dyn Fn(P2) -> f64| {
                let q = flat(x);
                f([q[0] - m[0], q[1] - m[1]])
            };
            let sweep = |s: f64, e: f64| {
                let w = (e - s).rem_euclid(std::f64::consts::TAU);
                if whole || w < 1e-9 {
                    std::f64::consts::TAU
                } else {
                    w
                }
            };
            if tilt.abs() > 1.0 - 1e-9 {
                let f = |d: P2| d[1].atan2(d[0]);
                let (s, e) = (round(a, &f), round(b, &f));
                Shape::Arc(m, c.r, s, sweep(s, e))
            } else if tilt.abs() < 1e-4 {
                // Seen from its edge: as wide as it reaches.
                let d = eye.flat(unit(cross(eye.to, c.n)));
                let l = d[0].hypot(d[1]).max(1e-12);
                let on = |q: P2| ((q[0] - m[0]) * d[0] + (q[1] - m[1]) * d[1]) / l;
                let mut lo = (f64::MAX, m);
                let mut hi = (f64::MIN, m);
                let mids = x0.floor() as usize + 1..x1.ceil() as usize;
                for q in [flat(x0), flat(x1)]
                    .into_iter()
                    .chain(mids.map(|i| eye.flat(p[i])))
                {
                    let t = on(q);
                    if t < lo.0 {
                        lo = (t, q);
                    }
                    if t > hi.0 {
                        hi = (t, q);
                    }
                }
                // Facets fall short of the circle's own side.
                for (s, d) in [(-1.0, d), (1.0, d)] {
                    let side = add(c.c, vec::mul(unit(cross(eye.to, c.n)), s * c.r));
                    let (from, on) = (c.angle(at(x0)), c.angle(side));
                    let tau = std::f64::consts::TAU;
                    let sweep = (c.angle(at(x1)) - from).rem_euclid(tau);
                    if whole || (on - from).rem_euclid(tau) <= sweep {
                        let q = [m[0] + d[0] / l * s * c.r, m[1] + d[1] / l * s * c.r];
                        if s < 0.0 { lo.1 = q } else { hi.1 = q }
                    }
                }
                Shape::Line(lo.1, hi.1)
            } else {
                let d = eye.flat(unit(cross(eye.to, c.n)));
                let major = [d[0] * c.r, d[1] * c.r];
                let k = tilt.abs();
                let f = |q: P2| {
                    let x = (q[0] * d[0] + q[1] * d[1]) / c.r;
                    let y = (q[1] * d[0] - q[0] * d[1]) / (c.r * k);
                    y.atan2(x)
                };
                let (s, e) = (round(a, &f), round(b, &f));
                Shape::Ellipse(m, major, k, s, sweep(s, e))
            }
        }
    };
    (shape.length() > 1e-6).then_some(shape)
}

/// Works out one view. `old` are names dimensions still hold on to.
pub fn view(m: &Model, prep: &Prep, spec: &Spec, old: &[String]) -> Result<View, String> {
    let right = unit(spec.right);
    let up = unit(sub(spec.up, vec::mul(right, dot(spec.up, right))));
    let to = cross(right, up);
    if !(len(to) - 1.0).abs().lt(&1e-6) {
        return Err("A view needs a direction to the right and one up.".into());
    }
    let eye = Eye { right, up, to };
    let size = prep.size;
    let windows = windows(spec)?;
    let knife = match &spec.cut {
        Some(c) => Some(Knife::new(c, &eye, prep.lo, prep.hi)?),
        None => None,
    };
    let shown: Vec<usize> = (0..m.parts.len())
        .filter(|i| !spec.without.contains(&prep.names[*i]))
        .collect();
    let mut out = View::default();
    // The bodies as they are after the cut.
    let mut cut: Vec<Body> = Vec::new();
    let mut bodies: Vec<&Body> = Vec::new();
    if let Some(k) = &knife {
        let made: Vec<_> = shown
            .par_iter()
            .filter(|i| !spec.whole.contains(&prep.names[**i]))
            .map(|i| {
                let mesh = Mesh::from_solid(&k.cut(&m.solids[*i]));
                let faces = k.faces(&mesh, &eye);
                (Body::new(*i, &mesh, size), faces)
            })
            .collect();
        for (b, f) in made {
            for face in f {
                for w in &windows {
                    let rings: Vec<Vec<P2>> = face
                        .iter()
                        .map(|r| w.keep.ring(r))
                        .filter(|r| r.len() > 2 && area(r).abs() > 1e-6)
                        .map(|r| r.iter().map(|p| [p[0] + w.by[0], p[1] + w.by[1]]).collect())
                        .collect();
                    if !rings.is_empty() {
                        out.faces.push((b.part, rings));
                    }
                }
            }
            cut.push(b);
        }
        if out.faces.is_empty() {
            return Err("The cutting line misses the part.".into());
        }
        bodies.extend(&cut);
        bodies.extend(
            shown
                .iter()
                .filter(|i| spec.whole.contains(&prep.names[**i]))
                .map(|i| &prep.bodies[*i]),
        );
    } else {
        bodies.extend(shown.iter().map(|i| &prep.bodies[*i]));
    }
    let screen = Screen::new(&bodies, &eye, size);
    let small = size * 5e-5;

    struct Job<'a> {
        points: Vec<P3>,
        verts: &'a [u32],
        sides: &'a [[u32; 2]],
        pieces: Vec<Piece>,
        ink: Ink,
        /// For outlines, whose points are already as seen: clear of facets.
        clear: Option<Vec<P3>>,
        depth: Vec<P3>,
        body: &'a Body,
    }
    let page = Eye {
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        to: [0.0, 0.0, 1.0],
    };
    let outlines: Vec<_> = bodies.par_iter().map(|b| b.outlines(&eye, size)).collect();
    let mut jobs: Vec<Job> = Vec::new();
    for (b, l) in bodies.iter().zip(outlines) {
        let b: &Body = b;
        for o in l {
            let flat: Vec<P3> = o.at.iter().map(|p| [p[0], p[1], 0.0]).collect();
            let tol = 0.02f64.min(size * 1e-3).max(size * 2e-5);
            let pieces = if o.closed {
                let whole = segment(&flat, tol, tol);
                if whole.len() == 1 {
                    whole
                } else {
                    // Its start is no corner, but one seam in a curve does no harm.
                    let mut turned = flat.clone();
                    let (l, by) = segment_loop(&mut turned, tol, tol);
                    if by == 0 { l } else { whole }
                }
            } else {
                segment(&flat, tol, tol)
            };
            jobs.push(Job {
                points: flat,
                verts: &[],
                sides: &[],
                pieces,
                ink: Ink::Visible,
                clear: Some(o.clear),
                depth: o.at,
                body: b,
            });
        }
        let kinds = [(&b.sharp, Ink::Visible), (&b.smooth, Ink::Tangent)];
        for (list, ink) in kinds {
            if ink == Ink::Tangent && !spec.tangent {
                continue;
            }
            for c in list {
                // Lofts are cut into faces along no line anyone drew.
                if ink == Ink::Tangent && c.pieces.len() > 4.max(c.sides.len() / 3) {
                    continue;
                }
                let points: Vec<P3> = c.verts.iter().map(|i| b.verts[*i as usize]).collect();
                jobs.push(Job {
                    depth: points.iter().map(|p| eye.see(*p)).collect(),
                    points,
                    verts: &c.verts,
                    sides: &c.sides,
                    pieces: c.pieces.clone(),
                    ink,
                    clear: None,
                    body: b,
                });
            }
        }
    }
    let drawn: Vec<(Ink, usize, bool, Shape)> = jobs
        .par_iter()
        .flat_map_iter(|j| {
            let b = j.body;
            let states: Vec<Vec<(f64, f64)>> = (0..j.depth.len() - 1)
                .map(|i| {
                    if let Some(c) = &j.clear {
                        return screen.hidden(c[i], c[i + 1]);
                    }
                    let hidden = screen.hidden(j.depth[i], j.depth[i + 1]);
                    // Where both faces turn away the part itself is in front.
                    let ends = (j.verts[i], j.verts[i + 1]);
                    let faces = j.sides[i].map(|t| b.facing(t, ends.0, ends.1, &eye));
                    let Some((lo, hi)) = (match faces {
                        [Some(x), Some(y)] => Some((x.0.min(y.0), x.1.max(y.1))),
                        [x, y] => x.or(y),
                    }) else {
                        return vec![(0.0, 1.0)];
                    };
                    if lo <= 0.0 && hi >= 1.0 {
                        return hidden;
                    }
                    let mut l = vec![(0.0, lo)];
                    l.extend(hidden.into_iter().filter(|h| h.1 > lo && h.0 < hi));
                    l.push((hi, 1.0));
                    l
                })
                .collect();
            let mut out = Vec::new();
            for w in &windows {
                for piece in &j.pieces {
                    let mut runs: Vec<(Show, f64, f64)> = Vec::new();
                    let mut push = |s: Show, a: f64, b: f64| match runs.last_mut() {
                        Some(l) if l.0 == s && (l.2 - a).abs() < 1e-9 => l.2 = b,
                        _ if b > a => runs.push((s, a, b)),
                        _ => {}
                    };
                    for i in piece.from..piece.to {
                        let (p, q) = (j.depth[i], j.depth[i + 1]);
                        let x = i as f64;
                        let gone = (knife.as_ref()).is_some_and(|k| {
                            let v = |p: P3| {
                                add(
                                    add(vec::mul(eye.right, p[0]), vec::mul(eye.up, p[1])),
                                    vec::mul(eye.to, p[2]),
                                )
                            };
                            k.is_step(v(p), v(q))
                        });
                        let on = w.keep.part([p[0], p[1]], [q[0], q[1]]);
                        let Some((s, e)) = on.filter(|_| !gone) else {
                            push(Show::Gone, x, x + 1.0);
                            continue;
                        };
                        push(Show::Gone, x, x + s);
                        let mut at = s;
                        for (h, k) in &states[i] {
                            let (h, k) = (h.clamp(at, e), k.clamp(at, e));
                            push(Show::Seen, x + at, x + h);
                            push(Show::Hidden, x + h, x + k);
                            at = k;
                        }
                        push(Show::Seen, x + at, x + e);
                        push(Show::Gone, x + e, x + 1.0);
                    }
                    // A sliver between two stretches belongs to them.
                    let long = |r: &(Show, f64, f64)| {
                        let at = |x: f64| {
                            let i = (x as usize).min(j.points.len() - 2);
                            let f = x - i as f64;
                            [0, 1, 2]
                                .map(|k| j.points[i][k] + (j.points[i + 1][k] - j.points[i][k]) * f)
                        };
                        if r.2 - r.1 > 2.0 {
                            f64::MAX
                        } else {
                            len(sub(at(r.2), at(r.1)))
                        }
                    };
                    for i in 0..runs.len() {
                        if runs.len() > 1 && runs[i].0 != Show::Gone && long(&runs[i]) < small {
                            let n = if i > 0 { i - 1 } else { i + 1 };
                            runs[i].0 = runs[n].0;
                        }
                    }
                    let mut one: Vec<(Show, f64, f64)> = Vec::new();
                    for r in runs {
                        match one.last_mut() {
                            Some(l) if l.0 == r.0 => l.2 = r.2,
                            _ => one.push(r),
                        }
                    }
                    for (s, a, b) in one {
                        let ink = match (s, j.ink) {
                            (Show::Seen, i) => i,
                            (Show::Hidden, Ink::Visible) if spec.hidden => Ink::Hidden,
                            _ => continue,
                        };
                        let view = if j.clear.is_some() { &page } else { &eye };
                        if let Some(mut s) = project(&j.points, piece, a, b, view) {
                            s.shift(w.by);
                            out.push((ink, j.body.part, j.clear.is_some(), s));
                        }
                    }
                }
            }
            out
        })
        .collect();
    // Corners first, then the sides of curves; what is seen before what is not.
    let mut once = Once::new(size * 4e-5, size);
    let near = 0.03f64.min(size * 1e-3).max(size * 4e-5);
    let mut order: Vec<usize> = (0..drawn.len()).collect();
    let length: Vec<f64> = drawn.par_iter().map(|d| d.3.length()).collect();
    order.sort_by(|a, b| {
        let k = |i: usize| (drawn[i].0, drawn[i].2);
        k(*a)
            .cmp(&k(*b))
            .then(length[*b].total_cmp(&length[*a]))
            .then(a.cmp(b))
    });
    for i in order {
        let (ink, part, side, s) = &drawn[i];
        if (*side || *ink != Ink::Visible || matches!(s, Shape::Poly(_))) && once.covered(s, near) {
            continue;
        }
        for s in once.add(s.clone()) {
            if *ink != Ink::Hidden {
                once.mark(&s);
            }
            out.lines.push(Line {
                ink: *ink,
                part: *part,
                shape: s,
            });
        }
    }
    out.lines = join(out.lines, size * 4e-5);
    let hidden = out.lines.iter().filter(|l| l.ink == Ink::Hidden).count();
    if hidden > 15_000 {
        out.lines.retain(|l| l.ink != Ink::Hidden);
        out.notes.push(format!(
            "{hidden} hidden lines would bury the view, so they are left out."
        ));
    }
    let breaks = zigzags(&windows, &out.lines);
    out.lines.extend(breaks);
    let rounds = prep.rounds(m);
    if spec.centre {
        let l = centres(rounds, &shown, &eye, &windows, size, &|part, r| {
            let cut = knife
                .as_ref()
                .filter(|_| !spec.whole.contains(&prep.names[part]));
            cut.is_some_and(|k| k.takes(r.from, r.to, r.diameter / 2.0))
        });
        if l.len() > 1000 {
            out.notes
                .push("There are too many holes for centre lines.".into());
        } else {
            out.lines.extend(l);
        }
    }
    // Names of places, the nearest to the viewer where several coincide.
    let place = |p: P3| {
        let real = eye.flat(p);
        let w = windows.iter().find(|w| w.keep.holds(real))?;
        Some(([real[0] + w.by[0], real[1] + w.by[1]], real))
    };
    let mut pins: Vec<(f64, Pin)> = prep
        .spots
        .seen(&eye)
        .into_iter()
        .filter(|(_, _, part)| shown.contains(part))
        .filter_map(|(name, p, part)| {
            let (at, real) = place(p)?;
            Some((
                dot(p, eye.to),
                Pin {
                    name,
                    part,
                    at,
                    real,
                },
            ))
        })
        .collect();
    pins.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
    let mut taken: HashMap<(i64, i64), ()> = HashMap::new();
    for (_, p) in pins {
        let k = p.at.map(|x| (x * 1e4).round() as i64);
        if taken.insert((k[0], k[1]), ()).is_none() {
            out.pins.push(p);
        }
    }
    if out.pins.len() > 4000 {
        out.notes.push(format!(
            "Only 4000 of {} corners can be dimensioned in this view.",
            out.pins.len()
        ));
        out.pins.truncate(4000);
    }
    for o in old {
        let now = prep.spots.find(o, &eye).and_then(|(name, p, part)| {
            let (at, real) = place(p)?;
            shown.contains(&part).then_some(Pin {
                name,
                part,
                at,
                real,
            })
        });
        out.moved.insert(o.clone(), now);
    }
    if spec.cut.is_none() {
        let meshes: Vec<&Mesh> = m.parts.iter().map(|p| &p.mesh).collect();
        out.holes = table::holes(&meshes, rounds, &prep.spots, &eye)
            .into_iter()
            .filter(|h| shown.contains(&h.part))
            .filter(|h| windows.iter().any(|w| w.keep.holds(h.at)))
            .map(|mut h| {
                // Named as the view names that place: the end nearest the eye.
                let here = |p: &&Pin| {
                    p.part == h.part
                        && (p.real[0] - h.at[0]).hypot(p.real[1] - h.at[1]) < 5e-3
                        && p.name.starts_with('m')
                };
                if let Some(p) = out.pins.iter().find(here) {
                    h.pin = Some(p.name.clone());
                }
                h
            })
            .collect();
    }
    (out.lo, out.hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for l in out.lines.iter().filter(|l| l.ink != Ink::Centre) {
        for p in l.shape.points() {
            for k in 0..2 {
                out.lo[k] = out.lo[k].min(p[k]);
                out.hi[k] = out.hi[k].max(p[k]);
            }
        }
    }
    if out.lines.is_empty() {
        return Err("There is nothing to see there.".into());
    }
    Ok(out)
}

/// Lines that carry straight on, and arcs that carry on round, become one.
fn join(lines: Vec<Line>, tol: f64) -> Vec<Line> {
    // By kind, part and the line or circle they lie on.
    type Key = (Ink, usize, [i64; 4]);
    let q = |x: f64, by: f64| (x / by).round() as i64;
    let mut groups: BTreeMap<Key, Vec<(f64, f64)>> = BTreeMap::new();
    let mut out = Vec::new();
    for l in lines {
        match l.shape {
            Shape::Line(a, b) => {
                let (a, b) = if (a[0], a[1]) < (b[0], b[1]) {
                    (a, b)
                } else {
                    (b, a)
                };
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let n = dx.hypot(dy);
                let mut turn = dy.atan2(dx);
                if turn < 1e-5 - std::f64::consts::FRAC_PI_2 {
                    turn += std::f64::consts::PI;
                }
                // Straight up and level exactly, so that they group.
                let turn = (turn * 1e5).round() / 1e5;
                let (s, c) = turn.sin_cos();
                let off = a[1] * c - a[0] * s;
                let on = |p: P2| p[0] * c + p[1] * s;
                if n > 0.0 {
                    let k = [0, q(turn, 1e-5), q(off, tol.max(1e-4)), 0];
                    let e = (on(a).min(on(b)), on(a).max(on(b)));
                    groups.entry((l.ink, l.part, k)).or_default().push(e);
                    out.push((l, Some((k, e))));
                }
            }
            Shape::Arc(c, r, s, w) if w < std::f64::consts::TAU - 1e-9 => {
                let t = tol.max(1e-4);
                let k = [1, q(c[0], t), q(c[1], t), q(r, t)];
                let s = s.rem_euclid(std::f64::consts::TAU);
                groups
                    .entry((l.ink, l.part, k))
                    .or_default()
                    .push((s, s + w));
                out.push((l, Some((k, (s, s + w)))));
            }
            _ => out.push((l, None)),
        }
    }
    for (k, l) in &mut groups {
        let arc = k.2[0] == 1;
        let gap = if arc {
            tol / (k.2[3] as f64 * tol.max(1e-4)).max(tol)
        } else {
            tol
        };
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut m: Vec<(f64, f64)> = Vec::new();
        for e in l.iter() {
            match m.last_mut() {
                Some(x) if e.0 <= x.1 + gap => x.1 = x.1.max(e.1),
                _ => m.push(*e),
            }
        }
        // Round past the start again.
        if arc && m.len() > 1 {
            let last = m[m.len() - 1];
            if last.1 >= m[0].0 + std::f64::consts::TAU - gap {
                m[0].0 = last.0 - std::f64::consts::TAU;
                m.pop();
            }
        }
        *l = m;
    }
    let mut done: std::collections::HashSet<(Key, i64)> = std::collections::HashSet::new();
    out.into_iter()
        .filter_map(|(mut l, k)| {
            let Some((k, e)) = k else { return Some(l) };
            let key = (l.ink, l.part, k);
            let tau = std::f64::consts::TAU;
            let (i, run) = groups[&key].iter().enumerate().find(|(_, r)| {
                let holds = |x: f64| x >= r.0 - 1e-9 && x <= r.1 + 1e-9;
                holds((e.0 + e.1) / 2.0) || k[0] == 1 && holds((e.0 + e.1) / 2.0 - tau)
            })?;
            if !done.insert((key, i as i64)) {
                return None;
            }
            match &mut l.shape {
                Shape::Line(a, b) => {
                    // Moved along its own line, so nothing turns by rounding.
                    let n = (b[0] - a[0]).hypot(b[1] - a[1]);
                    let u = [(b[0] - a[0]) / n, (b[1] - a[1]) / n];
                    let back = (a[0], a[1]) > (b[0], b[1]);
                    let (s, t) = (e.0 - run.0, run.1 - e.1);
                    let (s, t) = if back { (t, s) } else { (s, t) };
                    if s > 1e-9 || t > 1e-9 {
                        *a = [a[0] - u[0] * s, a[1] - u[1] * s];
                        *b = [b[0] + u[0] * t, b[1] + u[1] * t];
                    }
                }
                Shape::Arc(_, _, s, w) => {
                    *s = run.0;
                    *w = (run.1 - run.0).min(tau);
                }
                _ => {}
            }
            Some(l)
        })
        .collect()
}

/// The jagged lines either side of a break.
fn zigzags(windows: &[Window], lines: &[Line]) -> Vec<Line> {
    let mut out = Vec::new();
    for (i, w) in windows.iter().enumerate() {
        let Keep::Band(k, a, b) = w.keep else {
            continue;
        };
        for (side, at) in [(i > 0, a), (i + 1 < windows.len(), b)] {
            if !side {
                continue;
            }
            let at = at + w.by[k];
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for l in lines.iter().filter(|l| l.ink != Ink::Tangent) {
                for p in [l.shape.at(0.0), l.shape.at(1.0)] {
                    if (p[k] - at).abs() < 1e-6 {
                        lo = lo.min(p[1 - k]);
                        hi = hi.max(p[1 - k]);
                    }
                }
            }
            if hi <= lo {
                continue;
            }
            let (l, m) = (hi - lo, (hi + lo) / 2.0);
            let z = (l * 0.08).min(4.0);
            let pts = [
                (lo - l * 0.08, 0.0),
                (m - z, 0.0),
                (m - z * 0.4, z * 0.7),
                (m + z * 0.4, -z * 0.7),
                (m + z, 0.0),
                (hi + l * 0.08, 0.0),
            ];
            out.push(Line {
                ink: Ink::Break,
                part: 0,
                shape: Shape::Poly(
                    pts.iter()
                        .map(|(s, d)| {
                            let mut p = [at + d; 2];
                            p[1 - k] = *s;
                            p
                        })
                        .collect(),
                ),
            });
        }
    }
    out
}

/// Crosses through round shapes seen from the end, and lines through those
/// seen from the side.
fn centres(
    rounds: &[Vec<Round>],
    shown: &[usize],
    eye: &Eye,
    windows: &[Window],
    size: f64,
    gone: &dyn Fn(usize, &Round) -> bool,
) -> Vec<Line> {
    let mut marks: Vec<(P2, f64, usize)> = Vec::new();
    let mut axes: Vec<(P2, P2, usize)> = Vec::new();
    for part in shown {
        for r in rounds[*part].iter().filter(|r| !gone(*part, r)) {
            let (a, b) = (eye.see(r.from), eye.see(r.to));
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]);
            let long = len(sub(r.to, r.from));
            if l < 1e-3 * long.max(1e-6) {
                let c = [a[0], a[1]];
                match marks
                    .iter_mut()
                    .find(|m| (m.0[0] - c[0]).hypot(m.0[1] - c[1]) < 5e-3)
                {
                    Some(m) => m.1 = m.1.max(r.diameter / 2.0),
                    None => marks.push((c, r.diameter / 2.0, *part)),
                }
            } else if l > 0.999 * long {
                let u = [d[0] / l, d[1] / l];
                let on = |p: P2, q: P2| (q[0] - p[0]) * u[0] + (q[1] - p[1]) * u[1];
                let off = |p: P2, q: P2| (q[0] - p[0]) * u[1] - (q[1] - p[1]) * u[0];
                let (mut s, mut e) = ([a[0], a[1]], [b[0], b[1]]);
                // Rounds on one axis share one line, across short gaps too.
                let gap = 0.15 * size;
                axes.retain(|(p, q, _)| {
                    if off(s, *p).abs() > 5e-3 || off(s, *q).abs() > 5e-3 {
                        return true;
                    }
                    let (x, y) = (on(s, *p), on(s, *q));
                    let (p, q, x, y) = if x < y {
                        (*p, *q, x, y)
                    } else {
                        (*q, *p, y, x)
                    };
                    if x > on(s, e) + gap || y < -gap {
                        return true;
                    }
                    if x < 0.0 {
                        s = p;
                    }
                    if y > on(p, e) - x.min(0.0) * 0.0 && on(e, q) > 0.0 {
                        e = q;
                    }
                    false
                });
                axes.push((s, e, *part));
            }
        }
    }
    let mut raw: Vec<(P2, P2, usize)> = Vec::new();
    for (c, r, part) in marks {
        let r = r * 1.2 + size * 0.004;
        raw.push(([c[0] - r, c[1]], [c[0] + r, c[1]], part));
        raw.push(([c[0], c[1] - r], [c[0], c[1] + r], part));
    }
    for (a, b, part) in axes {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        let k = (0.06 * l + size * 0.01) / l;
        raw.push((
            [a[0] - d[0] * k, a[1] - d[1] * k],
            [b[0] + d[0] * k, b[1] + d[1] * k],
            part,
        ));
    }
    let mut out = Vec::new();
    for (a, b, part) in raw {
        for w in windows {
            if let Some((s, e)) = w.keep.part(a, b) {
                let mut shape = Shape::Line(Shape::Line(a, b).at(s), Shape::Line(a, b).at(e));
                shape.shift(w.by);
                out.push(Line {
                    ink: Ink::Centre,
                    part,
                    shape,
                });
            }
        }
    }
    out
}

fn tidy(x: f64) -> f64 {
    (x * 1e5).round() / 1e5 + 0.0
}
impl View {
    /// For the drawing window. Angles are in radians and arcs anticlockwise.
    pub fn json(&self, stamp: &str) -> Value {
        let two = |p: &P2| [tidy(p[0]), tidy(p[1])];
        let line = |l: &Line| {
            let ink = match l.ink {
                Ink::Visible => "v",
                Ink::Tangent => "t",
                Ink::Hidden => "h",
                Ink::Centre => "c",
                Ink::Break => "b",
            };
            let (k, d) = match &l.shape {
                Shape::Line(a, b) => ("l", json!([two(a), two(b)].concat())),
                Shape::Arc(c, r, s, w) => ("a", json!([tidy(c[0]), tidy(c[1]), tidy(*r), s, w])),
                Shape::Ellipse(c, m, q, s, w) => (
                    "e",
                    json!([tidy(c[0]), tidy(c[1]), tidy(m[0]), tidy(m[1]), q, s, w]),
                ),
                Shape::Poly(p) => ("p", json!(p.iter().flat_map(two).collect::<Vec<_>>())),
            };
            json!({"c": ink, "p": l.part, "k": k, "d": d})
        };
        let pin =
            |p: &Pin| json!({"n": p.name, "p": two(&p.at), "m": two(&p.real), "part": p.part});
        json!({
            "stamp": stamp,
            "lines": self.lines.iter().map(line).collect::<Vec<_>>(),
            "faces": self.faces.iter().map(|(p, r)| json!({
                "p": p, "rings": r.iter().map(|r| r.iter().map(two).collect::<Vec<_>>()).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "pins": self.pins.iter().map(pin).collect::<Vec<_>>(),
            "moved": self.moved.iter().map(|(k, v)| (k.clone(), v.as_ref().map(pin))).collect::<BTreeMap<_, _>>(),
            "holes": self.holes,
            "box": [tidy(self.lo[0]), tidy(self.lo[1]), tidy(self.hi[0]), tidy(self.hi[1])],
            "notes": self.notes,
        })
    }
}

/// The last models drawn, so that one view after another is quick.
static LAST: Mutex<Vec<Arc<Prep>>> = Mutex::new(Vec::new());

pub fn prepared(m: &Model) -> Result<Arc<Prep>, String> {
    let s = stamp(m);
    let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = l.iter().find(|p| p.stamp == s) {
        return Ok(p.clone());
    }
    let p = Arc::new(Prep::new(m)?);
    l.insert(0, p.clone());
    l.truncate(2);
    Ok(p)
}

#[derive(Deserialize)]
struct Ask {
    spec: Spec,
    #[serde(default)]
    pins: Vec<String>,
}

/// What the drawing window asks for: `{"do": "stamp" | "views" | "parts"}`.
/// Views come one for each asked, or say why not.
pub fn call(m: &Model, a: &Value) -> Result<Value, String> {
    match a["do"].as_str().unwrap_or("") {
        "stamp" => Ok(json!({"stamp": stamp(m)})),
        "parts" => Ok(json!({"stamp": stamp(m), "parts": parts(m)})),
        "views" => {
            let asks: Vec<Ask> =
                serde_json::from_value(a["views"].clone()).map_err(|e| format!("views: {e}"))?;
            let prep = prepared(m)?;
            let (lo, hi) = (prep.lo, prep.hi);
            let views: Vec<Value> = asks
                .iter()
                .map(|v| match view(m, &prep, &v.spec, &v.pins) {
                    Ok(x) => x.json(&prep.stamp),
                    Err(e) => json!({"error": e}),
                })
                .collect();
            Ok(
                json!({"stamp": prep.stamp, "min": lo, "max": hi, "parts": parts(m), "views": views}),
            )
        }
        k => Err(format!("The drawing cannot do \"{k}\".")),
    }
}
