//! Putting parts together by their faces: mate("concentric", "pin", …) and its
//! like. The parts are placed once, as the model is built; how they move after
//! that is for the joints in src/motion.
use super::*;
use crate::faces::reshape::{Form, form};
use crate::motion::GROUND;
use serde::Serialize;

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
}
const HOLDS: [(&str, Hold); 8] = [
    ("coincident", Hold::Coincident),
    ("flush", Hold::Flush),
    ("concentric", Hold::Concentric),
    ("distance", Hold::Distance),
    ("angle", Hold::Angle),
    ("tangent", Hold::Tangent),
    ("parallel", Hold::Parallel),
    ("perpendicular", Hold::Perpendicular),
];
impl Hold {
    pub fn named(s: &str) -> Res<Hold> {
        HOLDS
            .iter()
            .find(|h| h.0 == s)
            .map_or_else(
                || {
                    err(format!(
                        "there is no mate \"{s}\". There are coincident, flush, concentric, distance, angle, tangent, parallel and perpendicular"
                    ))
                },
                |h| Ok(h.1),
            )
    }
    fn name(self) -> &'static str {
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
    pub place: Position,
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
    /// Where it went from where the script made it: turned, then moved.
    pub lin: Turn,
    pub at: [f64; 3],
}

/// A turn and a shift, applied to a part as it was made.
#[derive(Clone, Copy)]
struct Pose {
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
            Hold::Coincident | Hold::Flush | Hold::Concentric => true,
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

/// Parts tied to each other by mates, solved together.
struct Knot<'a> {
    rules: Vec<&'a Rule>,
    /// The parts free to go, by number, and the middles they turn about.
    loose: Vec<usize>,
    mid: &'a [Vec3],
    l: f64,
}
impl Knot<'_> {
    fn miss(&self, pose: &[Pose], many: usize) -> Vec<f64> {
        self.rules[..many]
            .iter()
            .flat_map(|r| r.miss(pose, self.l))
            .collect()
    }
    fn nudged(&self, pose: &[Pose], x: &[f64]) -> Vec<Pose> {
        let mut out = pose.to_vec();
        for (k, i) in self.loose.iter().enumerate() {
            let x = &x[k * 6..k * 6 + 6];
            let c = pose[*i].put(self.mid[*i]);
            out[*i] = pose[*i].then(
                c,
                Vec3::new(x[3], x[4], x[5]) * (1.0 / self.l),
                Vec3::new(x[0], x[1], x[2]),
            );
        }
        out
    }
    /// How every miss changes with every way to move, one row to a miss.
    fn slope(&self, pose: &[Pose], many: usize) -> Vec<Vec<f64>> {
        let n = self.loose.len() * 6;
        let h = self.l * 1e-6;
        let mut j: Vec<Vec<f64>> = Vec::new();
        for c in 0..n {
            let step = |s: f64| {
                let mut x = vec![0.0; n];
                x[c] = s;
                self.miss(&self.nudged(pose, &x), many)
            };
            let (a, b) = (step(h), step(-h));
            j.resize(a.len(), vec![0.0; n]);
            for (r, row) in j.iter_mut().enumerate() {
                row[c] = (a[r] - b[r]) / (2.0 * h);
            }
        }
        j
    }
    fn normal(&self, pose: &[Pose], many: usize) -> (Vec<Vec<f64>>, Vec<f64>) {
        let n = self.loose.len() * 6;
        let (j, r) = (self.slope(pose, many), self.miss(pose, many));
        let (mut a, mut g) = (vec![vec![0.0; n]; n], vec![0.0; n]);
        for (row, r) in j.iter().zip(&r) {
            for i in 0..n {
                if row[i] == 0.0 {
                    continue;
                }
                g[i] -= row[i] * r;
                for k in 0..n {
                    a[i][k] += row[i] * row[k];
                }
            }
        }
        (a, g)
    }
    /// Brings the parts to where the first `many` rules hold, by the shortest
    /// way it finds. None when they cannot all hold.
    fn solve(&self, from: &[Pose], many: usize) -> Option<Vec<Pose>> {
        let worst = |p: &[Pose]| {
            self.miss(p, many)
                .iter()
                .fold(0.0f64, |m, v| m.max(v.abs()))
        };
        for attempt in 0..6 {
            let mut pose = from.to_vec();
            if attempt > 0 {
                // Stuck on the wrong side of something: start from elsewhere.
                let n = self.loose.len() * 6;
                let x: Vec<f64> = (0..n)
                    .map(|i| ((i * 7 + attempt * 13) as f64).sin() * self.l * 0.35 * attempt as f64)
                    .collect();
                pose = self.nudged(&pose, &x);
            }
            self.line_up(&mut pose, many);
            let (mut damp, mut last) = (1e-6, sum(&self.miss(&pose, many)));
            for _ in 0..80 {
                if worst(&pose) < 1e-8 * self.l.max(1.0) {
                    break;
                }
                let (a, g) = self.normal(&pose, many);
                let mut better = false;
                for _ in 0..12 {
                    let Some(x) = solved(&a, &g, damp) else { break };
                    let next = self.nudged(&pose, &x);
                    let now = sum(&self.miss(&next, many));
                    if now < last {
                        better = now < last * (1.0 - 1e-9);
                        (pose, last) = (next, now);
                        damp = (damp * 0.2).max(1e-9);
                        break;
                    }
                    damp *= 8.0;
                }
                if !better {
                    break;
                }
            }
            if worst(&pose) < 1e-4 * (self.l / 100.0).max(1.0) {
                return Some(pose);
            }
        }
        None
    }
    /// Turns each part once so that its first face looks the right way. From
    /// exactly the wrong way round there is no slope to follow.
    fn line_up(&self, pose: &mut [Pose], many: usize) {
        let mut done: Vec<usize> = Vec::new();
        for r in &self.rules[..many] {
            if !r.lines_up() {
                continue;
            }
            let go = [(r.a, &r.fa, r.b, &r.fb), (r.b, &r.fb, r.a, &r.fa)]
                .into_iter()
                .find(|(i, ..)| self.loose.contains(i) && !done.contains(i));
            let Some((i, f, j, g)) = go else { continue };
            done.push(i);
            let (u, w) = (way(&pose[i].form(*f)), way(&pose[j].form(*g)) * r.sense);
            let (x, c) = (cross(u, w), dot(u, w));
            let x = if size(x) > 1e-7 {
                unit(x)
            } else if c > 0.0 {
                continue;
            } else {
                faces::stand_way(u, Vec3::new(1.0, 0.0, 0.0))
            };
            let mid = pose[i].put(self.mid[i]);
            pose[i] = pose[i].then(mid, x * c.clamp(-1.0, 1.0).acos(), HERE);
        }
    }
}
fn sum(l: &[f64]) -> f64 {
    l.iter().map(|v| v * v).sum()
}
/// Solves (a + damp) x = g.
fn solved(a: &[Vec<f64>], g: &[f64], damp: f64) -> Option<Vec<f64>> {
    let n = g.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i][j] + if i == j { damp } else { 0.0 };
            for k in 0..j {
                s -= l[i][k] * l[j][k];
            }
            if i == j {
                if s <= 0.0 {
                    return None;
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    let mut x = g.to_vec();
    for i in 0..n {
        for k in 0..i {
            x[i] -= l[i][k] * x[k];
        }
        x[i] /= l[i][i];
    }
    for i in (0..n).rev() {
        for k in i + 1..n {
            x[i] -= l[k][i] * x[k];
        }
        x[i] /= l[i][i];
    }
    Some(x)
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

/// The ways one part can still go, from the motions the mates leave: three
/// numbers of shift and three of turn each.
fn ways(l: f64, free: &[Vec<f64>]) -> (usize, Vec<String>) {
    let gram = |rows: &[Vec<f64>]| {
        let n = rows.first().map_or(0, Vec::len);
        (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| rows.iter().map(|r| r[i] * r[j]).sum::<f64>())
                    .collect()
            })
            .collect::<Vec<Vec<f64>>>()
    };
    if free.is_empty() {
        return (0, Vec::new());
    }
    let (e, v) = eigen(gram(free));
    let own: Vec<Vec<f64>> = (0..6)
        .filter(|i| e[*i] > 1e-7)
        .map(|i| v[i].clone())
        .collect();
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

/// Places the parts so that every mate holds. Gives back what is left free.
pub fn place(
    parts: &mut [(String, [u8; 3], Solid)],
    mates: &[Mate],
    moving: Option<&motion::Setup>,
) -> Result<Vec<Free>, String> {
    if mates.is_empty() {
        return Ok(Vec::new());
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
    for m in mates {
        let (a, b) = (find(m, &m.a)?, find(m, &m.b)?);
        if a == b {
            return m.bad("needs two different parts");
        }
        let face = |i: usize, [p, n]: [Vec3; 2]| match parts.get(i) {
            Some(x) => form(&x.2.0, p, n).or_else(|e| m.bad(&format!("found no face: {e}"))),
            None => Ok(Form::Flat { p, n: unit(n) }),
        };
        let (fa, fb) = (face(a, m.at_a)?, face(b, m.at_b)?);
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
                Hold::Flush => 1.0,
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
    let mut pose = vec![HOME; n + 1];
    let mut out = Vec::new();
    let mut groups: Vec<usize> = rules
        .iter()
        .map(|r| group[if r.a < n { r.a } else { r.b }])
        .collect();
    let mut seen = Vec::new();
    groups.retain(|g| {
        !seen.contains(g) && {
            seen.push(*g);
            true
        }
    });
    for g in groups {
        let of = |r: &Rule| group[if r.a < n { r.a } else { r.b }] == g;
        let mine: Vec<usize> = (0..rules.len()).filter(|i| of(&rules[*i])).collect();
        let mut members: Vec<usize> = mine
            .iter()
            .flat_map(|i| [rules[*i].a, rules[*i].b])
            .collect();
        members.sort_unstable();
        members.dedup();
        // The first named in a mate is brought to the second.
        let mut loose: Vec<usize> = members
            .iter()
            .copied()
            .filter(|i| !fixed(*i) && mine.iter().any(|r| rules[*r].a == *i))
            .collect();
        if loose.len() == members.len() {
            let still = rules[mine[0]].b;
            loose.retain(|i| *i != still);
        }
        for i in &mine {
            let r = &rules[*i];
            if !loose.contains(&r.a) && !loose.contains(&r.b) {
                // Both stand still, so it has to be so already.
                if r.miss(&pose, 100.0).iter().any(|v| v.abs() > 1e-3) {
                    return mates[*i]
                        .bad("cannot move either of them: both are held still by fix()");
                }
            }
        }
        let l = loose
            .iter()
            .map(|i| size(boxes[*i].max - boxes[*i].min))
            .fold(1.0, f64::max);
        let knot = Knot {
            rules: mine.iter().map(|i| &rules[*i]).collect(),
            loose,
            mid: &mid,
            l,
        };
        match knot.solve(&pose, mine.len()) {
            Some(p) => pose = p,
            None => {
                let k = (1..=mine.len())
                    .find(|k| knot.solve(&pose, *k).is_none())
                    .unwrap_or(mine.len());
                let m = &mates[mine[k - 1]];
                let before: Vec<String> = mine[..k - 1]
                    .iter()
                    .map(|i| &mates[*i])
                    .filter(|o| [&o.a, &o.b].iter().any(|x| **x == m.a || **x == m.b))
                    .map(Mate::said)
                    .collect();
                return m.bad(&if before.is_empty() {
                    "cannot be met by moving the first part".into()
                } else {
                    format!("cannot hold together with {}", before.join(" and "))
                });
            }
        }
        let (a, _) = knot.normal(&pose, mine.len());
        let (e, v) = eigen(a);
        let most = e.iter().fold(1.0f64, |m, v| m.max(*v));
        let free: Vec<&Vec<f64>> = (0..e.len())
            .filter(|i| e[*i] < most * 1e-8)
            .map(|i| &v[i])
            .collect();
        for i in members.into_iter().filter(|i| *i < n) {
            let at = knot.loose.iter().position(|j| *j == i);
            let (left, ways) = at.map_or((0, Vec::new()), |k| {
                let own: Vec<Vec<f64>> =
                    free.iter().map(|f| f[k * 6..k * 6 + 6].to_vec()).collect();
                ways(l, &own)
            });
            out.push(Free {
                part: parts[i].0.clone(),
                still: at.is_none(),
                left,
                ways,
                lin: pose[i].r,
                at: [pose[i].t.x, pose[i].t.y, pose[i].t.z],
            });
        }
    }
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
    Ok(out)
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
