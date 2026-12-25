//! Putting parts together by their faces: mate("concentric", "pin", …) and its
//! like. The parts are placed once, as the model is built; how they move after
//! that is for the joints in src/motion.
use super::*;
use crate::faces::Skin;
use crate::faces::reshape::{Form, form_on};
use crate::inspect::circle;
use crate::motion::GROUND;
use serde::Serialize;

#[path = "mates/drag.rs"]
pub mod drag;
#[path = "mates/knot.rs"]
mod knot;
use knot::{Knot, untie};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Two flat faces lie on each other.
    Coincident,
    /// Two flat faces lie in one plane and look the same way.
    Flush,
    Concentric,
    Distance,
    Angle,
    Tangent,
    Parallel,
    Perpendicular,
    /// A place of the first part in the mouth of a hole: a screw in its hole.
    Seated,
    /// Two straight edges, or an edge and an axis, along one line.
    Inline,
}
const HOLDS: [(&str, Hold); 10] = [
    ("coincident", Hold::Coincident),
    ("flush", Hold::Flush),
    ("concentric", Hold::Concentric),
    ("distance", Hold::Distance),
    ("angle", Hold::Angle),
    ("tangent", Hold::Tangent),
    ("parallel", Hold::Parallel),
    ("perpendicular", Hold::Perpendicular),
    ("seated", Hold::Seated),
    ("inline", Hold::Inline),
];
impl Hold {
    pub fn named(s: &str) -> Res<Hold> {
        HOLDS
            .iter()
            .find(|h| h.0 == s)
            .map_or_else(
                || {
                    err(format!(
                        "there is no mate \"{s}\". There are coincident, flush, concentric, seated, inline, distance, angle, tangent, parallel and perpendicular"
                    ))
                },
                |h| Ok(h.1),
            )
    }
    /// Whether the first part could as well go in the other way round.
    pub fn flips(self) -> bool {
        !matches!(self, Hold::Coincident | Hold::Flush | Hold::Angle)
    }
    pub fn name(self) -> &'static str {
        HOLDS.iter().find(|h| h.1 == self).map_or("", |h| h.0)
    }
}

/// One mate as the script wrote it: `a` is brought to `b`.
#[derive(Clone, Debug)]
pub struct Mate {
    pub hold: Hold,
    pub a: String,
    pub at_a: [Vec3; 2],
    pub b: String,
    pub at_b: [Vec3; 2],
    pub value: Option<f64>,
    /// The other way round than it would go by itself.
    pub flipped: bool,
    pub place: Position,
}
/// Where a part stood when someone last let go of it: `rests_at("pin", …)`.
/// The mates start from there, so what they leave free stays as it was put.
#[derive(Clone, Debug)]
pub struct Rest {
    pub part: String,
    pub at: Vec3,
    pub turn: Turn,
}
thread_local! {
    /// The lines of the mates that spoiled the last build, for the window.
    static FAULTS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}
/// The script lines of the mates that could not hold together, the one that
/// broke it first. Asked right after a build, on the same thread.
pub fn faults() -> Vec<usize> {
    FAULTS.take()
}
fn blame<'a>(l: impl Iterator<Item = &'a Mate>) {
    let l = l.filter_map(|m| m.place.line()).collect();
    FAULTS.with_borrow_mut(|f| *f = l);
}
impl Mate {
    fn said(&self) -> String {
        format!(
            "the {} mate between \"{}\" and \"{}\"",
            self.hold.name(),
            self.a,
            self.b
        )
    }
    fn bad<T>(&self, why: &str) -> Result<T, String> {
        FAULTS.with_borrow_mut(|f| {
            if f.is_empty() {
                f.extend(self.place.line());
            }
        });
        let s = format!("{} {why}{}", self.said(), at(self.place));
        Err(format!("T{}", &s[1..]))
    }
}
/// The place in the script, as every other error says it.
fn at(p: Position) -> String {
    p.line().map_or(String::new(), |l| {
        format!(" (line {l}, position {})", p.position().unwrap_or(1))
    })
}

/// What is left to a part after its mates.
#[derive(Clone, Debug, Serialize)]
pub struct Free {
    pub part: String,
    /// Held where it was made; the others are brought to it.
    pub still: bool,
    /// How many of the six ways to move are left, and which.
    pub left: usize,
    pub ways: Vec<String>,
    /// The same as motions, to show them: a shift in mm and a turn in radians
    /// about `mid`, each of size one.
    pub moves: Vec<[f64; 6]>,
    pub mid: [f64; 3],
    /// Where it went from where the script made it: turned, then moved.
    pub lin: Turn,
    pub at: [f64; 3],
}

/// A turn and a shift, applied to a part as it was made.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    r: Turn,
    t: Vec3,
}
const HOME: Pose = Pose { r: STILL, t: HERE };
fn by(r: &Turn, v: Vec3) -> Vec3 {
    let v = [v.x, v.y, v.z];
    let f = |i: usize| r[i][0] * v[0] + r[i][1] * v[1] + r[i][2] * v[2];
    Vec3::new(f(0), f(1), f(2))
}
/// The turn about `w` by its length, in radians.
fn spun(w: Vec3) -> Turn {
    let a = size(w);
    if a < 1e-14 {
        return STILL;
    }
    let (k, (s, c)) = (w * (1.0 / a), a.sin_cos());
    let d = 1.0 - c;
    [
        [
            c + k.x * k.x * d,
            k.x * k.y * d - k.z * s,
            k.x * k.z * d + k.y * s,
        ],
        [
            k.y * k.x * d + k.z * s,
            c + k.y * k.y * d,
            k.y * k.z * d - k.x * s,
        ],
        [
            k.z * k.x * d - k.y * s,
            k.z * k.y * d + k.x * s,
            c + k.z * k.z * d,
        ],
    ]
}
impl Pose {
    fn put(&self, p: Vec3) -> Vec3 {
        by(&self.r, p) + self.t
    }
    /// Turned by `w` about `c`, then shifted.
    fn then(&self, c: Vec3, w: Vec3, d: Vec3) -> Pose {
        let q = spun(w);
        Pose {
            r: turn(q, self.r),
            t: by(&q, self.t - c) + c + d,
        }
    }
    fn form(&self, f: Form) -> Form {
        match f {
            Form::Flat { p, n } => Form::Flat {
                p: self.put(p),
                n: by(&self.r, n),
            },
            Form::Round {
                p,
                axis,
                r,
                hole,
                cone,
            } => Form::Round {
                p: self.put(p),
                axis: by(&self.r, axis),
                r,
                hole,
                cone,
            },
        }
    }
}
fn way(f: &Form) -> Vec3 {
    match f {
        Form::Flat { n, .. } => *n,
        Form::Round { axis, .. } => *axis,
    }
}

/// A mate between known faces, with the choices settled that stay the same
/// while the parts are brought together.
#[derive(Clone, Debug)]
struct Rule {
    hold: Hold,
    a: usize,
    b: usize,
    fa: Form,
    fb: Form,
    v: f64,
    /// Which way round the two directions go: 1 the same way, -1 opposite.
    sense: f64,
    /// Which side a distance is kept on.
    side: f64,
}
impl Rule {
    /// How far it is from holding; all zero when it does. In mm, turns
    /// counted at the arm `l`.
    fn miss(&self, pose: &[Pose], l: f64) -> Vec<f64> {
        let (fa, fb) = (pose[self.a].form(self.fa), pose[self.b].form(self.fb));
        let (u, w) = (way(&fa), way(&fb));
        let along = |out: &mut Vec<f64>| {
            let d = (u - w * self.sense) * l;
            out.extend([d.x, d.y, d.z]);
        };
        let square = |out: &mut Vec<f64>| out.push(dot(u, w) * l);
        let point = |f: &Form| match f {
            Form::Flat { p, .. } | Form::Round { p, .. } => *p,
        };
        let gap = point(&fa) - point(&fb);
        // Across an axis, what is left of the way between them.
        let beside = |out: &mut Vec<f64>| {
            let d = gap - w * dot(gap, w);
            out.extend([d.x, d.y, d.z]);
        };
        let flat = |f: &Form| matches!(f, Form::Flat { .. });
        let radius = |f: &Form| match f {
            Form::Round { r, hole, .. } => (*r, *hole),
            Form::Flat { .. } => (0.0, false),
        };
        let mut out = Vec::new();
        // An axis kept away from a plane, or from another axis.
        let mut away = |v: f64| match (flat(&fa), flat(&fb)) {
            (true, true) => {
                along(&mut out);
                out.push(dot(gap, w) - v * self.side);
            }
            (false, true) => {
                square(&mut out);
                out.push(dot(gap, w) - v * self.side);
            }
            (true, false) => {
                square(&mut out);
                out.push(dot(gap, u) + v * self.side);
            }
            (false, false) => {
                along(&mut out);
                if v < 1e-9 {
                    beside(&mut out);
                } else {
                    out.push(size(gap - w * dot(gap, w)) - v);
                }
            }
        };
        match self.hold {
            Hold::Seated => {
                along(&mut out);
                out.extend([gap.x, gap.y, gap.z]);
            }
            Hold::Inline => {
                along(&mut out);
                beside(&mut out);
            }
            Hold::Coincident | Hold::Flush => {
                along(&mut out);
                out.push(dot(gap, w));
            }
            Hold::Concentric => {
                along(&mut out);
                beside(&mut out);
            }
            Hold::Distance => away(self.v),
            Hold::Tangent => {
                let ((r, h), (q, g)) = (radius(&fa), radius(&fb));
                away(if h != g && !flat(&fa) && !flat(&fb) {
                    (r - q).abs()
                } else {
                    r + q
                });
            }
            Hold::Angle => {
                // Faces that lie on each other are at 0 degrees.
                let (s, c) = (size(cross(u, w)), -dot(u, w) * self.sense);
                out.push((s.atan2(c) - self.v) * l);
            }
            Hold::Parallel if flat(&fa) == flat(&fb) => along(&mut out),
            Hold::Perpendicular if flat(&fa) != flat(&fb) => along(&mut out),
            Hold::Parallel | Hold::Perpendicular => square(&mut out),
        }
        out
    }
    /// Whether it wants the two directions in line at all.
    fn lines_up(&self) -> bool {
        let same = matches!(self.fa, Form::Flat { .. }) == matches!(self.fb, Form::Flat { .. });
        match self.hold {
            Hold::Coincident | Hold::Flush | Hold::Concentric | Hold::Seated | Hold::Inline => true,
            Hold::Perpendicular => !same,
            Hold::Angle => false,
            _ => same,
        }
    }
}

/// The eigenvalues and vectors (in rows) of a symmetric matrix.
fn eigen(mut a: Vec<Vec<f64>>) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a.len();
    let mut v: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect())
        .collect();
    let all: f64 = a.iter().flatten().map(|x| x * x).sum::<f64>().max(1e-300);
    for _ in 0..60 {
        let mut off = 0.0;
        for p in 0..n {
            for q in p + 1..n {
                off += a[p][q] * a[p][q];
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let t = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = t.signum() / (t.abs() + (t * t + 1.0).sqrt());
                let t = if t == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (x, y) = (row[p], row[q]);
                    (row[p], row[q]) = (c * x - s * y, s * x + c * y);
                }
                let turned = |m: &mut Vec<Vec<f64>>| {
                    for k in 0..n {
                        let (x, y) = (m[p][k], m[q][k]);
                        (m[p][k], m[q][k]) = (c * x - s * y, s * x + c * y);
                    }
                };
                turned(&mut a);
                turned(&mut v);
            }
        }
        if off < all * 1e-24 {
            break;
        }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

/// A direction in words: along an axis when it is one.
fn along(d: Vec3) -> String {
    let d = unit(d);
    let l = [d.x, d.y, d.z];
    (0..3).find(|k| l[*k].abs() > 0.9995).map_or_else(
        || {
            let s = l.map(|v| short((v * 100.0).round() / 100.0 + 0.0));
            format!("[{}]", s.join(", "))
        },
        |k| ["x", "y", "z"][k].into(),
    )
}

fn gram(rows: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = rows.first().map_or(0, Vec::len);
    (0..n)
        .map(|i| {
            (0..n)
                .map(|j| rows.iter().map(|r| r[i] * r[j]).sum::<f64>())
                .collect()
        })
        .collect()
}
/// The least motions that make up the ones given: three numbers of shift and
/// three of turn each, square to each other and of size one.
fn basis(free: &[Vec<f64>]) -> Vec<Vec<f64>> {
    if free.is_empty() {
        return Vec::new();
    }
    let (e, v) = eigen(gram(free));
    (0..6)
        .filter(|i| e[*i] > 1e-7)
        .map(|i| v[i].clone())
        .collect()
}
/// The ways one part can still go, in words, from its least motions.
fn ways(l: f64, own: &[Vec<f64>]) -> (usize, Vec<String>) {
    let left = own.len();
    if left == 0 {
        return (0, Vec::new());
    }
    // Mixes of the free motions that do not turn at all are slides.
    let turns: Vec<Vec<f64>> = (0..3)
        .map(|k| own.iter().map(|o| o[3 + k]).collect())
        .collect();
    let (e, v) = eigen(gram(&turns));
    let mix = |c: &[f64], from: usize| {
        let f = |k: usize| own.iter().zip(c).map(|(o, c)| o[from + k] * c).sum::<f64>();
        Vec3::new(f(0), f(1), f(2))
    };
    let (mut slide, mut spin) = (Vec::new(), Vec::new());
    for i in 0..left {
        if e[i] < 1e-7 {
            slide.push(mix(&v[i], 0));
        } else {
            spin.push(mix(&v[i], 3) * (1.0 / l));
        }
    }
    let mut out = Vec::new();
    match &slide[..] {
        [] => {}
        [d] => out.push(format!("slides along {}", along(*d))),
        [a, b] => out.push(format!(
            "slides in the plane facing {}",
            along(cross(*a, *b))
        )),
        _ => out.push("slides any way".into()),
    }
    match &spin[..] {
        [] => {}
        [d] => out.push(format!("turns about {}", along(*d))),
        [_, _] => out.push("turns two ways".into()),
        _ => out.push("turns any way".into()),
    }
    (left, out)
}

/// A whole round rim on a surface.
struct Rim {
    mid: Vec3,
    axis: Vec3,
}
/// A part's surface, sorted once for all the mates that speak of it.
struct Look {
    skin: Skin,
    rims: Option<Vec<Rim>>,
}
impl Look {
    fn rims(&mut self) -> &[Rim] {
        let s = &self.skin;
        self.rims.get_or_insert_with(|| {
            let many = s.edges.iter().map(|e| e.chain as usize + 1).max();
            let mut chains = vec![Vec::new(); many.unwrap_or(0)];
            for e in &s.edges {
                chains[e.chain as usize].push(s.verts[e.a]);
            }
            chains.iter().filter_map(|c| rim(c)).collect()
        })
    }
    /// The mouth of a hole, or the end of a pin, nearest `p` and square to `n`.
    /// Without one, the place itself, brought onto the face it is on.
    fn seat(&mut self, p: Vec3, n: Vec3) -> Result<Form, String> {
        let n = unit(n);
        let far = 1.0 + 0.12 * size(self.span());
        let best = self
            .rims()
            .iter()
            .filter(|r| dot(r.axis, n).abs() > 0.999)
            .map(|r| (size(r.mid - p), r.mid))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((d, p)) if d < far => Ok(Form::Flat { p, n }),
            _ => form_on(&self.skin, p, n),
        }
    }
    /// The line nearest `p`: a straight edge, or the axis of a round face.
    fn line(&mut self, p: Vec3, n: Vec3) -> Result<Form, String> {
        let s = &self.skin;
        let near = s.edges.iter().filter_map(|e| {
            let (a, d) = (s.verts[e.a], s.verts[e.b] - s.verts[e.a]);
            if size(d) < 1e-6 || dot(unit(d), unit(n)).abs() < 0.999 {
                return None;
            }
            let k = (dot(p - a, d) / dot(d, d)).clamp(0.0, 1.0);
            Some((size(p - a - d * k), a, unit(d)))
        });
        match near.min_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((d, a, axis)) if d < 1.0 + 0.12 * size(self.span()) => Ok(Form::Round {
                p: a + axis * dot(p - a, axis),
                axis: if dot(axis, n) < 0.0 {
                    axis * -1.0
                } else {
                    axis
                },
                r: 0.0,
                hole: false,
                cone: false,
            }),
            _ => match form_on(&self.skin, p, n)? {
                Form::Flat { .. } => Err("there is no straight edge or round face there".into()),
                f => Ok(f),
            },
        }
    }
    fn span(&self) -> Vec3 {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for v in &self.skin.verts {
            for (k, x) in [v.x, v.y, v.z].into_iter().enumerate() {
                lo[k] = lo[k].min(x);
                hi[k] = hi[k].max(x);
            }
        }
        Vec3::new(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2])
    }
}
/// The circle some corners lie on, if they go all the way round one.
fn rim(c: &[Vec3]) -> Option<Rim> {
    if c.len() < 8 {
        return None;
    }
    let far = |a: Vec3| {
        c.iter()
            .copied()
            .max_by(|x, y| size(*x - a).total_cmp(&size(*y - a)))
            .unwrap_or(a)
    };
    let (a, b) = (c[0], far(c[0]));
    let side = |v: &Vec3| size(cross(*v - a, b - a));
    let e = c
        .iter()
        .copied()
        .max_by(|x, y| side(x).total_cmp(&side(y)))?;
    let axis = cross(b - a, e - a);
    if size(axis) < 1e-9 {
        return None;
    }
    let axis = unit(axis);
    let (u, v) = (
        faces::stand_way(axis, Vec3::new(1.0, 0.0, 0.0)),
        faces::stand_way(axis, Vec3::new(0.0, 1.0, 0.0)),
    );
    let q: Vec<[f64; 2]> = c.iter().map(|p| [dot(*p - a, u), dot(*p - a, v)]).collect();
    let (m, r) = circle(&q)?;
    let on = |p: &[f64; 2]| ((p[0] - m[0]).hypot(p[1] - m[1]) - r).abs() < 0.02 + r * 0.004;
    if c.iter().any(|p| dot(*p - a, axis).abs() > 0.02) || !q.iter().all(on) {
        return None;
    }
    // An arc leaves a gap; a rim does not.
    let mut turns: Vec<f64> = q.iter().map(|p| (p[1] - m[1]).atan2(p[0] - m[0])).collect();
    turns.sort_by(f64::total_cmp);
    let gap = turns
        .windows(2)
        .map(|w| w[1] - w[0])
        .fold(turns[0] + 2.0 * PI - turns[turns.len() - 1], f64::max);
    (gap < 1.2).then_some(Rim {
        mid: a + u * m[0] + v * m[1],
        axis,
    })
}

/// Places the parts so that every mate holds. Gives back what is left free,
/// and what it takes to drag the parts within that.
pub fn place(
    parts: &mut [(String, [u8; 3], Solid)],
    mates: &[Mate],
    rests: &[Rest],
    moving: Option<&motion::Setup>,
) -> Result<(Vec<Free>, Option<Arc<drag::Tied>>), String> {
    FAULTS.take();
    for r in rests {
        if !mates.iter().any(|m| m.a == r.part || m.b == r.part) {
            note(format!(
                "rests_at(\"{}\") does nothing: no mate speaks of that part",
                r.part
            ));
        }
    }
    if mates.is_empty() {
        return Ok((Vec::new(), None));
    }
    let find = |m: &Mate, name: &str| -> Result<usize, String> {
        let l: Vec<usize> = (0..parts.len()).filter(|i| parts[*i].0 == name).collect();
        match l[..] {
            [i] => Ok(i),
            [] if name == GROUND => Ok(parts.len()),
            [] => m.bad(&format!("names no part: there is no \"{name}\"")),
            _ => m.bad(&format!(
                "is not clear: {} parts are called \"{name}\". Give each a name of its own with rename_part()",
                l.len()
            )),
        }
    };
    let fixed =
        |i: usize| i == parts.len() || moving.is_some_and(|m| m.fixed.contains(&parts[i].0));
    let mut rules: Vec<Rule> = Vec::new();
    let mut looks: HashMap<usize, Look> = HashMap::new();
    for m in mates {
        let (a, b) = (find(m, &m.a)?, find(m, &m.b)?);
        if a == b {
            return m.bad("needs two different parts");
        }
        let mut face = |i: usize, [p, n]: [Vec3; 2], first: bool| {
            let as_is = Form::Flat { p, n: unit(n) };
            let Some(x) = parts.get(i) else {
                return Ok(match as_is {
                    Form::Flat { p, n } if m.hold == Hold::Inline => Form::Round {
                        p,
                        axis: n,
                        r: 0.0,
                        hole: false,
                        cone: false,
                    },
                    f => f,
                });
            };
            // Hardware is made with its own place at the origin.
            if m.hold == Hold::Seated && first && size(p) < 1e-9 {
                return Ok(as_is);
            }
            let s = looks.entry(i).or_insert_with(|| Look {
                skin: Skin::of(&x.2.0),
                rims: None,
            });
            match m.hold {
                Hold::Seated => s.seat(p, n),
                Hold::Inline => s.line(p, n),
                _ => form_on(&s.skin, p, n),
            }
            .or_else(|e| m.bad(&format!("found no face: {e}")))
        };
        let (fa, fb) = (face(a, m.at_a, true)?, face(b, m.at_b, false)?);
        let (flat_a, flat_b) = (
            matches!(fa, Form::Flat { .. }),
            matches!(fb, Form::Flat { .. }),
        );
        let cone = |f: &Form| matches!(f, Form::Round { cone: true, .. });
        match m.hold {
            Hold::Coincident | Hold::Flush if !(flat_a && flat_b) => {
                return m
                    .bad("needs two flat faces. For round ones use \"concentric\" or \"tangent\"");
            }
            Hold::Concentric if flat_a || flat_b => {
                return m.bad(
                    "needs two round faces: pick the wall of the hole or pin, not the flat around it",
                );
            }
            Hold::Tangent if flat_a && flat_b => return m.bad("needs a round face"),
            Hold::Tangent if cone(&fa) || cone(&fb) => {
                return m.bad("does not work on a cone");
            }
            Hold::Distance if m.value.is_some_and(|v| v < 0.0) => {
                return m.bad("cannot be below zero");
            }
            Hold::Angle if flat_a != flat_b => {
                return m.bad("needs two flat faces or two round ones");
            }
            Hold::Angle if !m.value.is_some_and(|v| (0.0..=180.0).contains(&v)) => {
                return m.bad("takes 0 to 180 degrees");
            }
            _ => {}
        }
        let same = dot(way(&fa), way(&fb)) >= 0.0;
        let p = |f: &Form| match f {
            Form::Flat { p, .. } | Form::Round { p, .. } => *p,
        };
        let gap = p(&fa) - p(&fb);
        let side = if flat_b {
            dot(gap, way(&fb))
        } else {
            -dot(gap, way(&fa))
        };
        let mut r = Rule {
            hold: m.hold,
            a,
            b,
            v: match m.hold {
                Hold::Angle => m.value.unwrap_or(0.0).to_radians(),
                _ => m.value.unwrap_or(0.0),
            },
            sense: match m.hold {
                Hold::Coincident => -1.0,
                Hold::Flush | Hold::Seated => 1.0,
                // Axes have no front: their angle is the sharp one.
                Hold::Angle if !flat_a && same => -1.0,
                Hold::Angle => 1.0,
                _ if same => 1.0,
                _ => -1.0,
            },
            side: if m.hold == Hold::Tangent {
                // A round part rests on the outside of a face.
                if flat_b { 1.0 } else { -1.0 }
            } else if side < -1e-9 {
                -1.0
            } else {
                1.0
            },
            fa,
            fb,
        };
        if m.flipped {
            r.sense = -r.sense;
            if m.hold == Hold::Tangent {
                r.side = -r.side;
            }
        }
        // At the ends of its range an angle has no slope; it is a direction.
        if m.hold == Hold::Angle && flat_a && (r.v < 1e-6 || r.v > PI - 1e-6) {
            r.hold = Hold::Parallel;
            r.sense = if r.v < 1e-6 { -1.0 } else { 1.0 };
        }
        rules.push(r);
    }

    // Parts tied together, group by group.
    let n = parts.len();
    let mut group: Vec<usize> = (0..n).collect();
    for r in rules.iter().filter(|r| r.a < n && r.b < n) {
        let (a, b) = (group[r.a], group[r.b]);
        group.iter_mut().for_each(|g| {
            if *g == a {
                *g = b;
            }
        });
    }
    let boxes: Vec<_> = parts.iter().map(|p| p.2.0.bounding_box()).collect();
    let mut mid: Vec<Vec3> = boxes.iter().map(|b| (b.min + b.max) * 0.5).collect();
    mid.push(HERE);
    let long: Vec<f64> = boxes.iter().map(|b| size(b.max - b.min)).collect();
    let mut pose = vec![HOME; n + 1];
    for r in rests {
        if let Some(i) = parts.iter().position(|p| p.0 == r.part) {
            pose[i] = Pose { r: r.turn, t: r.at };
        }
    }
    // Who stands still, group by group.
    let mut loose = vec![false; n + 1];
    let mut members: Vec<usize> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut known: HashMap<usize, usize> = HashMap::new();
    for (k, r) in rules.iter().enumerate() {
        let g = group[if r.a < n { r.a } else { r.b }];
        let at = *known.entry(g).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[at].push(k);
    }
    for mine in &groups {
        let mut all: Vec<usize> = mine
            .iter()
            .flat_map(|i| [rules[*i].a, rules[*i].b])
            .collect();
        all.sort_unstable();
        all.dedup();
        // The first named in a mate is brought to the second.
        for i in mine.iter().map(|i| rules[*i].a).filter(|i| !fixed(*i)) {
            loose[i] = true;
        }
        if all.iter().all(|i| loose[*i]) {
            loose[rules[mine[0]].b] = false;
        }
        for i in mine {
            let r = &rules[*i];
            // Both stand still, so it has to be so already.
            if !loose[r.a]
                && !loose[r.b]
                && r.miss(&vec![HOME; n + 1], 100.0)
                    .iter()
                    .any(|v| v.abs() > 1e-3)
            {
                return mates[*i].bad("cannot move either of them: both are held still by fix()");
            }
        }
        members.extend(all.into_iter().filter(|i| *i < n));
    }
    for i in 0..n {
        if !loose[i] {
            pose[i] = HOME;
        }
    }
    let mut moves: Vec<Vec<[f64; 6]>> = vec![Vec::new(); n + 1];
    for bunch in untie(&rules, &loose, None) {
        let l = bunch.parts.iter().map(|i| long[*i]).fold(1.0, f64::max);
        let knot = Knot {
            rules: bunch.rules.iter().map(|i| &rules[*i]).collect(),
            loose: bunch.parts.clone(),
            mid: &mid,
            l,
        };
        match knot.solve(&pose) {
            Some(p) => pose = p,
            None => {
                let l: Vec<&Mate> = knot
                    .quarrel(&pose)
                    .into_iter()
                    .map(|k| &mates[bunch.rules[k]])
                    .collect();
                blame(l.iter().copied());
                let others: Vec<String> = l[1..].iter().take(4).map(|m| m.said()).collect();
                return l[0].bad(&if others.is_empty() {
                    "cannot be met by moving the first part".into()
                } else {
                    let more = l.len() - 1 - others.len();
                    format!(
                        "cannot hold together with {}{}",
                        others.join(" and "),
                        if more > 0 {
                            format!(" and {more} more")
                        } else {
                            String::new()
                        }
                    )
                });
            }
        }
        let free = knot.free(&pose);
        for (k, i) in bunch.parts.iter().enumerate() {
            let here = pose[*i].put(mid[*i]);
            let mut own: Vec<Vec<f64>> =
                free.iter().map(|f| f[k * 6..k * 6 + 6].to_vec()).collect();
            // It goes along with what it hangs on.
            if let Some(p) = bunch.on {
                let arm = here - pose[p].put(mid[p]);
                own.extend(moves[p].iter().map(|m| {
                    let w = Vec3::new(m[3], m[4], m[5]);
                    let d = Vec3::new(m[0], m[1], m[2]) + cross(w, arm);
                    vec![d.x, d.y, d.z, w.x * l, w.y * l, w.z * l]
                }));
                for o in &mut own {
                    let s = sum_of(o).max(1e-300);
                    o.iter_mut().for_each(|v| *v /= s);
                }
            }
            moves[*i] = basis(&own)
                .iter()
                .map(|o| [o[0], o[1], o[2], o[3] / l, o[4] / l, o[5] / l])
                .collect();
        }
    }
    let out = members
        .into_iter()
        .map(|i| {
            let l = long[i].max(1.0);
            let own: Vec<Vec<f64>> = moves[i]
                .iter()
                .map(|m| {
                    let mut o = vec![m[0], m[1], m[2], m[3] * l, m[4] * l, m[5] * l];
                    let s = sum_of(&o).max(1e-300);
                    o.iter_mut().for_each(|v| *v /= s);
                    o
                })
                .collect();
            let (left, ways) = ways(l, &basis(&own));
            let c = pose[i].put(mid[i]);
            Free {
                part: parts[i].0.clone(),
                still: !loose[i],
                left,
                ways,
                moves: moves[i].clone(),
                mid: [c.x, c.y, c.z],
                lin: pose[i].r,
                at: [pose[i].t.x, pose[i].t.y, pose[i].t.z],
            }
        })
        .collect();
    if let Some(m) = moving {
        agree(m, mates, &rules, &pose, parts)?;
    }
    for (p, at) in parts.iter_mut().zip(&pose) {
        let still = size(at.t) < 1e-9
            && (0..3).all(|r| (0..3).all(|c| (at.r[r][c] - STILL[r][c]).abs() < 1e-12));
        if !still {
            let m = matrix(at.r, at.t);
            p.2 =
                p.2.place(at.r, at.t, |x| x.transform(&m))
                    .map_err(|e| e.to_string())?;
        }
    }
    let tied = drag::Tied::new(
        parts.iter().map(|p| p.0.clone()).collect(),
        rules,
        loose,
        mid,
        long,
        pose,
    );
    Ok((out, Some(Arc::new(tied))))
}
fn sum_of(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// A joint must be able to move the way it is meant to. An angle only says
/// where the movement starts, so it does not stand in the way.
fn agree(
    moving: &motion::Setup,
    mates: &[Mate],
    rules: &[Rule],
    pose: &[Pose],
    parts: &[(String, [u8; 3], Solid)],
) -> Result<(), String> {
    let place = |name: &str| {
        parts
            .iter()
            .position(|p| p.0 == name)
            .unwrap_or(parts.len())
    };
    for j in &moving.joints {
        let (turns, slides) = match j.kind {
            Kind::Hinge => (true, false),
            Kind::Slider => (false, true),
            Kind::Cylindrical => (true, true),
            Kind::Ball | Kind::Fixed => continue,
        };
        let (a, b) = (place(&j.a), place(&j.b));
        let v = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]);
        let (at, axis) = (v(j.at_mm), v(j.axis));
        if size(axis) < 1e-9 {
            continue;
        }
        let axis = unit(axis);
        for (m, r) in mates.iter().zip(rules) {
            if !(r.a == a && r.b == b || r.a == b && r.b == a) || m.hold == Hold::Angle {
                continue;
            }
            let blocked = |w: Vec3, d: Vec3| {
                let mut p = pose.to_vec();
                p[b] = p[b].then(at, w, d);
                r.miss(&p, 10.0).iter().any(|v| v.abs() > 1e-4)
            };
            let stuck = if turns && blocked(axis * 0.02, HERE) {
                "turn"
            } else if slides && blocked(HERE, axis * 0.2) {
                "slide"
            } else {
                continue;
            };
            return Err(format!(
                "The {} \"{}\" cannot {stuck} \"{}\" on \"{}\": {} does not let it{}",
                j.kind.name(),
                j.name,
                j.b,
                j.a,
                m.said(),
                self::at(m.place)
            ));
        }
    }
    Ok(())
}
