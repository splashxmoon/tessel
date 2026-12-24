//! Moving parts: joints, motors, springs, gears and contact between the parts
//! of a model, solved as rigid bodies in SI units, with mm at the edges.
//!
//! Every part has six ways to move and every joint takes some away (no tree of
//! joints is needed, so loops are nothing special). A step is RATTLE: half the
//! push, let the parts fly with their momentum, half the push again. The first
//! half is solved until the joints fit where the parts end up, so joints and
//! loops cannot drift apart, and energy swings a little without running away.
//! Motors with a largest torque, friction, stops and contact are solved
//! together with the joints, each held to what it may push. Contact is
//! between the meshes themselves, corners on faces and edges on edges.
//! Written here rather than taken from a crate: the ones there are favour
//! speed in games over joints that stay shut and forces one can read off.
//!
//! Measured by tests/motion.rs, against formulas, at the step chosen by itself:
//!   pendulum, 60 degrees each way: period to 1.5e-6, pull on the pivot to 2e-6
//!   top at 3000 rpm: rate of precession to 3e-6, nods by less than 1e-6 degrees
//!   crank and piston: position to 0.00002 mm, pin force to 1e-4 of its peak
//!   gear train: ratio and torque to 1e-7; planet gears likewise
//!   block sliding on a slope with friction: distance to 2e-8, no creep at rest
//!   four-bar linkage, 10 s free at 290 rpm: energy to 2e-4, joints to 1e-5 mm
//!   motor on an inertia: speed to 0.0002 rpm of 3000
//!   spring and damper: 0.004 mm of a 10 mm swing
//!   gear teeth driving gear teeth by contact alone: ratio to 6e-4
//!   bounce of 0.8 from 100 mm: comes back to 63.7 mm, not 64
//!
//! What it does not do:
//!   Parts do not bend, joints have no play, and friction is dry (one figure,
//!   the same at rest and sliding).
//!   Where joints hold a movement twice, how they share the load is a guess
//!   (told in `withheld`).
//!   Gears, belts and racks pass on torque without pushing on their bearings.
//!   Contact is between flat facets: a round part rolls as a polygon does.
//!   Landing is felt at the end of a step, so a bounce loses about 0.5 %.
//!   Overlaps are looked for at the written-down moments only, at corners and
//!   at points along edges; something quick or thin can slip through between.
//!   `loads_at` leaves out how fast a part spins up, and gives sideways weight
//!   and inertia as a push on the surface until stress::Load has Accelerate.
use crate::engineering;
use crate::script::Model;
use crate::stress;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

mod setup;
mod shape;
mod solve;

pub use setup::*;
use shape::{Pose, Shape, Touch};
use solve::{Firm, Heft, Row, Slack, Speed, Within, halves, settle, six};

// ------------------------------------------------------------------ vectors

type V = [f64; 3];
type M = [[f64; 3]; 3];
/// x, y, z, w.
type Q = [f64; 4];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V, k: f64) -> V {
    a.map(|x| x * k)
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn turned(m: &M, v: V) -> V {
    m.map(|r| dot(r, v))
}
fn turned_back(m: &M, v: V) -> V {
    [0, 1, 2].map(|k| (0..3).map(|i| m[i][k] * v[i]).sum())
}
/// Two directions square to this one and each other, right-handed with it.
fn across(n: V) -> (V, V) {
    let least = (0..3)
        .min_by(|a, b| n[*a].abs().total_cmp(&n[*b].abs()))
        .unwrap();
    let mut e = [0.0; 3];
    e[least] = 1.0;
    let s = cross(n, e);
    let s = scale(s, 1.0 / len(s));
    (s, cross(n, s))
}

/// First `b`, then `a`.
fn after(a: Q, b: Q) -> Q {
    let (u, v) = ([a[0], a[1], a[2]], [b[0], b[1], b[2]]);
    let r = add(add(scale(v, a[3]), scale(u, b[3])), cross(u, v));
    [r[0], r[1], r[2], a[3] * b[3] - dot(u, v)]
}
fn about(axis: V, angle: f64) -> Q {
    let (s, c) = (angle / 2.0).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}
fn matrix(q: Q) -> M {
    let [x, y, z, w] = q;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}
fn quaternion(m: &M) -> Q {
    let t = m[0][0] + m[1][1] + m[2][2];
    // The largest of the four, so that nothing is divided by almost zero.
    let four = [m[0][0] * 2.0 - t, m[1][1] * 2.0 - t, m[2][2] * 2.0 - t, t];
    let k = (0..4).max_by(|a, b| four[*a].total_cmp(&four[*b])).unwrap();
    let mut q = [0.0; 4];
    if k == 3 {
        q[3] = 1.0 + t;
        for i in 0..3 {
            let (j, l) = ((i + 1) % 3, (i + 2) % 3);
            q[i] = m[l][j] - m[j][l];
        }
    } else {
        let (j, l) = ((k + 1) % 3, (k + 2) % 3);
        q[k] = 1.0 + m[k][k] - m[j][j] - m[l][l];
        q[j] = m[j][k] + m[k][j];
        q[l] = m[l][k] + m[k][l];
        q[3] = m[l][j] - m[j][l];
    }
    unit4(q)
}
fn unit4(q: Q) -> Q {
    let l = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    q.map(|x| x / l)
}

// ------------------------------------------------------------------ results

/// Where every part is over time.
#[derive(Clone, Debug, Serialize)]
pub struct Track {
    /// Seconds.
    pub times: Vec<f32>,
    pub parts: Vec<String>,
    /// By time, then by part: x, y, z in mm, then a quaternion x, y, z, w. Put
    /// on the part's mesh as built it turns that about the model's origin,
    /// then moves it.
    pub poses: Vec<Vec<[f32; 7]>>,
}

/// What a joint did. Every list runs along `Track::times`.
#[derive(Clone, Debug, Serialize)]
pub struct JointReport {
    pub name: String,
    /// "fixed", "hinge", "slider", "cylindrical" or "ball".
    pub kind: String,
    pub a: String,
    pub b: String,
    /// How far `b` has turned (degrees, counted on past 360) or slid (mm)
    /// from where it was built. For a ball joint the angle whichever way.
    pub angle_or_mm: Vec<f32>,
    /// rpm or mm/s.
    pub speed: Vec<f32>,
    /// All the force that goes through the joint.
    pub force_n: Vec<f32>,
    /// For a hinge or cylindrical joint what turns `b` about the axis: motor,
    /// spring, friction, stops, gears and belts together. For the others the
    /// size of the moment the joint carries.
    pub torque_nm: Vec<f32>,
    /// What its motor puts in; below zero when it brakes.
    pub power_w: Vec<f32>,
    /// The motor's torque alone, N m, or its force along a slider, N.
    pub motor: Vec<f32>,
    /// How far a cylindrical joint has slid, mm; empty for the others.
    pub slide_mm: Vec<f32>,
}

/// Two parts that run into each other.
#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    pub a: String,
    pub b: String,
    /// When it starts, in seconds.
    pub time: f32,
    /// How deep the furthest point of one gets inside the other before they
    /// come apart again.
    pub depth_mm: f32,
}

/// What one joint, spring, load or contact does to one part, in the part's
/// own axes as built, by time.
#[derive(Clone, Debug)]
pub struct Push {
    pub part: String,
    pub from: String,
    pub at_mm: Vec<[f32; 3]>,
    pub newtons: Vec<[f32; 3]>,
    /// The moment about that point.
    pub newton_metres: Vec<[f32; 3]>,
}

/// A part that moves.
#[derive(Clone, Debug, Serialize)]
pub struct Moving {
    pub name: String,
    pub kg: f64,
    /// Its centre of mass as built.
    pub centre_mm: [f64; 3],
    /// Gravity less its own acceleration, m/s2 in its own axes as built: what
    /// every gram of it is pulled by. By time.
    #[serde(skip)]
    pub pull: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub joints: Vec<JointReport>,
    pub hits: Vec<Hit>,
    /// How far the energy strayed from what was put in and taken out, as a
    /// share of the most energy that was moving at any time.
    pub energy_drift: f64,
    /// How long the calculation took.
    pub seconds: f64,
    pub notes: Vec<String>,
    /// Numbers not to rely on, each "name: why".
    pub withheld: Vec<String>,
    pub parts: Vec<Moving>,
    /// For `loads_at`; too long to send to the window.
    #[serde(skip)]
    pub pushes: Vec<Push>,
}

const STOPPED: &str = "The motion run was stopped.";
/// Overlaps shallower than this are the flats of round shapes, mm.
const TOUCHING: f64 = 0.05;
/// Contacts closer than this push, m.
const RESTING: f64 = 2e-6;
/// Slower than this nothing bounces, m/s.
const DEAD: f64 = 0.02;
const MOST_STEPS: f64 = 3e6;

// ------------------------------------------------------------------ the machine

struct Body {
    /// Centre of mass as built, m, and the principal axes there.
    centre: V,
    built: Q,
    kg: f64,
    moments: V,
    moving: bool,
    shape: Option<Shape>,
}

struct Hold {
    kind: Kind,
    a: usize,
    b: usize,
    /// The joint's point and its three directions (two across, then the
    /// axis), in each body's own frame.
    at: [V; 2],
    ways: [[V; 3]; 2],
}

/// One way a joint moves.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Axis {
    joint: usize,
    slide: bool,
}

#[derive(Clone, Copy)]
enum Item {
    Joint(usize),
    /// A motor that always keeps its speed.
    Drive(usize),
    Link(usize),
}

/// Who pushes, for the books.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum From {
    Joint(usize),
    Link(usize),
    Spring(usize),
    Load(usize),
    Contact(usize),
}
#[derive(Clone, Copy, PartialEq)]
enum What {
    /// Does no work of its own, or work that is counted as stored.
    Stored,
    Motor,
    Other,
}
/// Whose a push with limits is: who, of what sort, along which joint axis and
/// how strongly, and where for a contact.
type Whose = (From, What, Option<(Axis, f64)>, Option<V>);
struct Act {
    row: Row,
    push: f64,
    from: From,
    what: What,
    /// The joint axes it acts along, and how strongly.
    along: [Option<(Axis, f64)>; 2],
    /// Where, for a contact.
    at: Option<V>,
}

struct Coil {
    on: [usize; 2],
    /// Its ends, in the frames of the two bodies.
    at: [V; 2],
    stiffness: f64,
    free: f64,
    damping: f64,
}

/// SI copies of what the setup says.
struct Machine {
    bodies: Vec<Body>,
    names: Vec<String>,
    joints: Vec<Hold>,
    /// (first, second, ratio in rad and m)
    links: Vec<(Axis, Axis, f64)>,
    drives: Vec<(Axis, f64, f64)>,
    capped: Vec<(Axis, f64, f64, f64)>,
    pushes: Vec<(Axis, f64)>,
    curves: Vec<(Axis, Vec<[f64; 2]>)>,
    limits: Vec<(Axis, f64, f64)>,
    friction: Vec<(Axis, f64)>,
    twists: Vec<(Axis, f64, f64, f64)>,
    springs: Vec<Coil>,
    loads: Vec<(usize, V, V, V)>,
    contacts: Vec<([usize; 2], f64, f64)>,
    gravity: V,
    items: Vec<Item>,
}

/// Where everything is.
#[derive(Clone)]
struct Place {
    x: Vec<V>,
    q: Vec<Q>,
    rot: Vec<M>,
}

fn si(slide: bool) -> f64 {
    if slide {
        1e-3
    } else {
        std::f64::consts::PI / 180.0
    }
}
fn si_speed(slide: bool) -> f64 {
    if slide {
        1e-3
    } else {
        std::f64::consts::PI / 30.0
    }
}

/// How far a motor has come and how fast it goes, reached over a ramp.
fn driven(speed: f64, ramp: f64, t: f64) -> (f64, f64) {
    if t < ramp {
        (speed * t * t / (2.0 * ramp), speed * t / ramp)
    } else {
        (speed * (t - ramp / 2.0), speed)
    }
}

impl Machine {
    fn axis_row(&self, a: Axis, p: &Place) -> Row {
        let j = &self.joints[a.joint];
        let u = turned(&p.rot[j.a], j.ways[0][2]);
        let mut r = Row::default();
        if a.slide {
            let on = add(p.x[j.b], turned(&p.rot[j.b], j.at[1]));
            r.add(j.a, six(scale(u, -1.0), cross(u, sub(on, p.x[j.a]))));
            r.add(j.b, six(u, cross(sub(on, p.x[j.b]), u)));
        } else {
            r.add(j.a, six([0.0; 3], scale(u, -1.0)));
            r.add(j.b, six([0.0; 3], u));
        }
        r
    }
    /// How far the axis has come; turning is counted on from `last`.
    fn reading(&self, a: Axis, p: &Place, last: f64) -> f64 {
        let j = &self.joints[a.joint];
        let way = |k: usize| turned(&p.rot[j.a], j.ways[0][k]);
        if a.slide {
            let on = add(p.x[j.b], turned(&p.rot[j.b], j.at[1]));
            let from = add(p.x[j.a], turned(&p.rot[j.a], j.at[0]));
            return dot(way(2), sub(on, from));
        }
        let r = turned(&p.rot[j.b], j.ways[1][0]);
        let raw = dot(way(1), r).atan2(dot(way(0), r));
        let round = 2.0 * std::f64::consts::PI;
        raw + round * ((last - raw) / round).round()
    }

    fn firm_rows(&self, p: &Place) -> Vec<Row> {
        let mut out = Vec::new();
        for item in &self.items {
            let j = match item {
                Item::Joint(i) => &self.joints[*i],
                Item::Drive(d) => {
                    out.push(self.axis_row(self.drives[*d].0, p));
                    continue;
                }
                Item::Link(l) => {
                    let (a, b, k) = self.links[*l];
                    out.push(self.axis_row(b, p).plus(&self.axis_row(a, p), -k));
                    continue;
                }
            };
            let on = add(p.x[j.b], turned(&p.rot[j.b], j.at[1]));
            let way = [0, 1, 2].map(|k| turned(&p.rot[j.a], j.ways[0][k]));
            let other = [0, 1, 2].map(|k| turned(&p.rot[j.b], j.ways[1][k]));
            let steps = match j.kind {
                Kind::Slider | Kind::Cylindrical => 2,
                _ => 3,
            };
            // Measured along a's own directions, which turn with it.
            for t in &way[..steps] {
                let mut r = Row::default();
                r.add(j.a, six(scale(*t, -1.0), cross(*t, sub(on, p.x[j.a]))));
                r.add(j.b, six(*t, cross(sub(on, p.x[j.b]), *t)));
                out.push(r);
            }
            let square: &[(usize, usize)] = match j.kind {
                Kind::Ball => &[],
                Kind::Hinge | Kind::Cylindrical => &[(0, 2), (1, 2)],
                Kind::Fixed | Kind::Slider => &[(0, 2), (1, 2), (0, 1)],
            };
            for (s, t) in square {
                let c = cross(way[*s], other[*t]);
                let mut r = Row::default();
                r.add(j.a, six([0.0; 3], c));
                r.add(j.b, six([0.0; 3], scale(c, -1.0)));
                out.push(r);
            }
        }
        out
    }

    /// How far each firm row is from where it should be at time `t`.
    fn off(&self, p: &Place, turns: &[f64], t: f64) -> Vec<f64> {
        let read = |a: Axis| self.reading(a, p, turns[a.joint]);
        let mut out = Vec::new();
        for item in &self.items {
            let j = match item {
                Item::Joint(i) => &self.joints[*i],
                Item::Drive(d) => {
                    let (a, speed, ramp) = self.drives[*d];
                    out.push(read(a) - driven(speed, ramp, t).0);
                    continue;
                }
                Item::Link(l) => {
                    let (a, b, k) = self.links[*l];
                    out.push(read(b) - k * read(a));
                    continue;
                }
            };
            let on = add(p.x[j.b], turned(&p.rot[j.b], j.at[1]));
            let from = add(p.x[j.a], turned(&p.rot[j.a], j.at[0]));
            let way = [0, 1, 2].map(|k| turned(&p.rot[j.a], j.ways[0][k]));
            let other = [0, 1, 2].map(|k| turned(&p.rot[j.b], j.ways[1][k]));
            let steps = match j.kind {
                Kind::Slider | Kind::Cylindrical => 2,
                _ => 3,
            };
            out.extend(way[..steps].iter().map(|t| dot(*t, sub(on, from))));
            match j.kind {
                Kind::Ball => {}
                Kind::Hinge | Kind::Cylindrical => {
                    out.extend([dot(way[0], other[2]), dot(way[1], other[2])]);
                }
                Kind::Fixed | Kind::Slider => out.extend([
                    dot(way[0], other[2]),
                    dot(way[1], other[2]),
                    dot(way[0], other[1]),
                ]),
            }
        }
        out
    }
    /// How fast each firm row should move at time `t`.
    fn rates(&self, rows: usize, t: f64) -> Vec<f64> {
        let mut out = Vec::with_capacity(rows);
        for item in &self.items {
            match item {
                Item::Joint(i) => {
                    let n = self.joints[*i].kind.holds();
                    out.extend(std::iter::repeat_n(0.0, n));
                }
                Item::Drive(d) => out.push(driven(self.drives[*d].1, self.drives[*d].2, t).1),
                Item::Link(_) => out.push(0.0),
            }
        }
        out
    }

    fn heft(&self, p: &Place) -> Vec<Heft> {
        (self.bodies.iter().zip(&p.rot))
            .map(|(b, r)| {
                if b.moving {
                    Heft {
                        mass: 1.0 / b.kg,
                        inertia: solve::inverse(r, b.moments),
                    }
                } else {
                    Heft {
                        mass: 0.0,
                        inertia: [[0.0; 3]; 3],
                    }
                }
            })
            .collect()
    }

    /// The spring's pull direction, length, and row (rate of getting longer).
    fn spring_row(&self, i: usize, p: &Place) -> (Row, f64) {
        let Coil { on: [a, b], at, .. } = &self.springs[i];
        let ends = [(*a, at[0]), (*b, at[1])].map(|(k, v)| add(p.x[k], turned(&p.rot[k], v)));
        let d = sub(ends[1], ends[0]);
        let l = len(d);
        let u = if l > 1e-12 {
            scale(d, 1.0 / l)
        } else {
            [0.0; 3]
        };
        let mut r = Row::default();
        r.add(*a, six(scale(u, -1.0), cross(u, sub(ends[0], p.x[*a]))));
        r.add(*b, six(u, cross(sub(ends[1], p.x[*b]), u)));
        (r, l)
    }

    fn energy(&self, p: &Place, w: &[Speed], turns: &[f64]) -> (f64, f64) {
        let (mut moving, mut stored) = (0.0, 0.0);
        for (i, b) in self.bodies.iter().enumerate().filter(|b| b.1.moving) {
            let (v, o) = halves(&w[i]);
            let o = turned_back(&p.rot[i], o);
            moving += 0.5 * b.kg * dot(v, v);
            moving += 0.5 * (0..3).map(|k| b.moments[k] * o[k] * o[k]).sum::<f64>();
            stored -= b.kg * dot(self.gravity, sub(p.x[i], b.centre));
        }
        for (i, s) in self.springs.iter().enumerate() {
            stored += 0.5 * s.stiffness * (self.spring_row(i, p).1 - s.free).powi(2);
        }
        for (a, k, rest, _) in &self.twists {
            stored += 0.5 * k * (self.reading(*a, p, turns[a.joint]) - rest).powi(2);
        }
        (moving, stored)
    }

    /// Let every body fly on for `h` with the momentum it has. Free turning
    /// is split into turns about the body's own axes, which keeps momentum
    /// exactly, and is itself exact when two of its moments are the same.
    fn fly(&self, p: &Place, w: &[Speed], turning: &[V], h: f64) -> Place {
        let mut out = p.clone();
        for (i, b) in self.bodies.iter().enumerate().filter(|b| b.1.moving) {
            let (v, _) = halves(&w[i]);
            out.x[i] = add(p.x[i], scale(v, h));
            let l = turning[i];
            let mut q = p.q[i];
            let own = |q: &mut Q, k: usize, h: f64| {
                let c = 1.0 / b.moments[k] - 1.0 / b.moments[1];
                if c != 0.0 {
                    let m = turned_back(&matrix(*q), l)[k];
                    let mut e = [0.0; 3];
                    e[k] = 1.0;
                    *q = after(*q, about(e, h * c * m));
                }
            };
            own(&mut q, 0, h / 2.0);
            own(&mut q, 2, h);
            own(&mut q, 0, h / 2.0);
            let size = len(l);
            if size > 0.0 {
                q = after(about(scale(l, 1.0 / size), h * size / b.moments[1]), q);
            }
            out.q[i] = unit4(q);
            out.rot[i] = matrix(out.q[i]);
        }
        out
    }
    /// Angular momentum from turning speed.
    fn turning(&self, p: &Place, w: &[Speed]) -> Vec<V> {
        (self.bodies.iter().enumerate())
            .map(|(i, b)| {
                let o = turned_back(&p.rot[i], halves(&w[i]).1);
                turned(&p.rot[i], [0, 1, 2].map(|k| o[k] * b.moments[k]))
            })
            .collect()
    }

    fn touches(&self, p: &Place, w: &[Speed], h: f64) -> Vec<(usize, Touch)> {
        let fall = len(self.gravity) * h * h;
        let mut out = Vec::new();
        for (i, (on, ..)) in self.contacts.iter().enumerate() {
            let [a, b] = on.map(|k| (self.bodies[k].shape.as_ref(), (p.x[k], p.rot[k])));
            let (Some(sa), Some(sb)) = (a.0, b.0) else {
                continue;
            };
            let fast = |k: usize, s: &Shape| {
                let (v, o) = halves(&w[k]);
                len(v) + len(o) * s.reach
            };
            let margin = 2e-5 + 2.0 * fall + 1.5 * h * (fast(on[0], sa) + fast(on[1], sb));
            out.extend(
                Shape::touches(sa, &a.1, sb, &b.1, margin)
                    .into_iter()
                    .map(|t| (i, t)),
            );
        }
        out
    }
    /// The rate at which two parts move apart where they touch, along `n`.
    fn touch_row(&self, pair: usize, at: V, n: V, p: &Place) -> Row {
        let [a, b] = self.contacts[pair].0;
        let mut r = Row::default();
        r.add(a, six(n, cross(sub(at, p.x[a]), n)));
        r.add(b, six(scale(n, -1.0), cross(n, sub(at, p.x[b]))));
        r
    }
}

/// The machine at one moment, with what depends only on where it is.
struct Now {
    place: Place,
    heft: Vec<Heft>,
    firm: Firm,
    touches: Vec<(usize, Touch)>,
}
impl Now {
    fn new(m: &Machine, place: Place, w: &[Speed], h: f64) -> Now {
        let heft = m.heft(&place);
        Now {
            firm: Firm::new(m.firm_rows(&place), &heft),
            touches: m.touches(&place, w, h),
            heft,
            place,
        }
    }
}

enum Stop {
    Cancelled,
    /// The step was too long for what happened, or it cannot be done at all.
    Lost(String),
}

/// Whether half a step comes before the parts move or after.
enum Half<'a> {
    First,
    Second {
        /// What the dampers did in the first half.
        damped: &'a [f64],
        /// How fast each pair ran into each other.
        came: &'a [f64],
    },
}

struct Pushed {
    acts: Vec<Act>,
    firm: Vec<f64>,
    damped: Vec<f64>,
}

impl Machine {
    /// Half a step's worth of force on everything, `h` being that half.
    fn push(
        &self,
        now: &Now,
        turns: &[f64],
        (t, h): (f64, f64),
        want: &[f64],
        half: &Half,
        w: &mut [Speed],
    ) -> Pushed {
        let p = &now.place;
        let mut acts: Vec<Act> = Vec::new();
        let act = |row: Row, push: f64, from: From, what: What, along: Option<(Axis, f64)>| Act {
            row,
            push,
            from,
            what,
            along: [along, None],
            at: None,
        };
        let read = |a: Axis| self.reading(a, p, turns[a.joint]);
        // What is known beforehand.
        for (i, _) in self.bodies.iter().enumerate().filter(|b| b.1.moving) {
            (0..3).for_each(|k| w[i][k] += self.gravity[k] * h);
        }
        for (i, (body, at, f, m)) in self.loads.iter().enumerate() {
            let arm = turned(&p.rot[*body], *at);
            let mut r = Row::default();
            r.add(*body, six(*f, add(*m, cross(arm, *f))));
            acts.push(act(r, h, From::Load(i), What::Other, None));
        }
        for (i, s) in self.springs.iter().enumerate() {
            let (r, l) = self.spring_row(i, p);
            acts.push(act(
                r,
                -s.stiffness * (l - s.free) * h,
                From::Spring(i),
                What::Stored,
                None,
            ));
        }
        for (a, k, rest, _) in &self.twists {
            let f = -k * (read(*a) - rest) * h;
            let from = From::Joint(a.joint);
            acts.push(act(
                self.axis_row(*a, p),
                f,
                from,
                What::Stored,
                Some((*a, 1.0)),
            ));
        }
        for (a, f) in &self.pushes {
            let from = From::Joint(a.joint);
            acts.push(act(
                self.axis_row(*a, p),
                f * h,
                from,
                What::Motor,
                Some((*a, 1.0)),
            ));
        }

        // What gives way: first dampers, taken at the speed halfway through
        // the step in both halves, which neither adds nor loses energy.
        let mut slack: Vec<Slack> = Vec::new();
        let mut who: Vec<Whose> = Vec::new();
        for (a, _, _, c) in self.twists.iter().filter(|t| t.3 > 0.0) {
            slack.push(Slack {
                row: self.axis_row(*a, p),
                want: 0.0,
                give: 1.0 / (c * h),
                within: Within::Range(f64::MIN, f64::MAX),
            });
            who.push((From::Joint(a.joint), What::Other, Some((*a, 1.0)), None));
        }
        for (i, s) in self
            .springs
            .iter()
            .enumerate()
            .filter(|s| s.1.damping > 0.0)
        {
            slack.push(Slack {
                row: self.spring_row(i, p).0,
                want: 0.0,
                give: 1.0 / (s.damping * h),
                within: Within::Range(f64::MIN, f64::MAX),
            });
            who.push((From::Spring(i), What::Other, None, None));
        }
        for (a, line) in &self.curves {
            let row = self.axis_row(*a, p);
            let speed = row.rate(w);
            // The straight piece of the curve the motor is on now.
            let k = line.partition_point(|q| q[0] <= speed);
            let k = k.min(line.len() - 1);
            let (slope, value) = if k == 0 {
                (0.0, line[0][1])
            } else {
                let (u, v) = (line[k - 1], line[k]);
                let slope = (v[1] - u[1]) / (v[0] - u[0]);
                (slope, u[1] + slope * (speed - u[0]))
            };
            // Falling with speed it works like a damper; else as a plain push.
            let falls = slope < -1e-12;
            slack.push(Slack {
                row,
                want: if falls { speed - value / slope } else { 0.0 },
                give: if falls { -1.0 / (slope * h) } else { 0.0 },
                within: if falls {
                    Within::Range(f64::MIN, f64::MAX)
                } else {
                    Within::Range(value * h, value * h)
                },
            });
            who.push((From::Joint(a.joint), What::Motor, Some((*a, 1.0)), None));
        }
        let dampers = slack.len();
        let mut stiff = vec![true; dampers];
        if let Half::Second { damped, .. } = half {
            for i in 0..dampers {
                let own = slack[i].row.answer(&now.heft);
                let mut moved = vec![[0.0; 6]; w.len()];
                own.push(&mut moved, 1.0);
                // Beyond this, taking the same push twice would ring.
                stiff[i] = slack[i].give < slack[i].row.rate(&moved);
                if !stiff[i] {
                    let (from, what, along, _) = who[i];
                    acts.push(act(slack[i].row, damped[i], from, what, along));
                }
            }
            let mut keep = stiff.iter().copied().chain(std::iter::repeat(true));
            slack.retain(|_| keep.next().unwrap());
            let mut keep = stiff.iter().copied().chain(std::iter::repeat(true));
            who.retain(|_| keep.next().unwrap());
        }
        for (a, speed, ramp, most) in &self.capped {
            let at = if matches!(half, Half::First) {
                t + h
            } else {
                t
            };
            slack.push(Slack {
                row: self.axis_row(*a, p),
                want: driven(*speed, *ramp, at).1,
                give: 0.0,
                within: Within::Range(-most * h, most * h),
            });
            who.push((From::Joint(a.joint), What::Motor, Some((*a, 1.0)), None));
        }
        for (a, most) in self.friction.iter().filter(|f| f.1 > 0.0) {
            slack.push(Slack {
                row: self.axis_row(*a, p),
                want: 0.0,
                give: 0.0,
                within: Within::Range(-most * h, most * h),
            });
            who.push((From::Joint(a.joint), What::Other, Some((*a, 1.0)), None));
        }
        for (a, lo, hi) in &self.limits {
            for (side, room) in [(1.0, read(*a) - lo), (-1.0, hi - read(*a))] {
                let first = matches!(half, Half::First);
                if !room.is_finite() || (!first && room > 1e-7) {
                    continue;
                }
                slack.push(Slack {
                    row: Row::default().plus(&self.axis_row(*a, p), side),
                    want: if first { -room / (2.0 * h) } else { 0.0 },
                    give: 0.0,
                    within: Within::Normal,
                });
                who.push((From::Joint(a.joint), What::Other, Some((*a, side)), None));
            }
        }
        for (pair, touch) in &now.touches {
            let (_, mu, bounce) = self.contacts[*pair];
            let want = match half {
                Half::First => -touch.gap.max(0.0) / (2.0 * h),
                Half::Second { .. } if touch.gap > RESTING => continue,
                Half::Second { came, .. } if came[*pair] > DEAD => bounce * came[*pair],
                Half::Second { .. } => 0.0,
            };
            let (s, r) = across(touch.normal);
            for (n, want, within) in [
                (touch.normal, want, Within::Normal),
                (s, 0.0, Within::Rub(mu)),
                (r, 0.0, Within::Pair),
            ] {
                if mu == 0.0 && !matches!(within, Within::Normal) {
                    continue;
                }
                slack.push(Slack {
                    row: self.touch_row(*pair, touch.at, n, p),
                    want,
                    give: 0.0,
                    within,
                });
                who.push((From::Contact(*pair), What::Other, None, Some(touch.at)));
            }
        }

        for a in &acts {
            a.row.answer(&now.heft).push(w, a.push);
        }
        let mut firm = vec![0.0; want.len()];
        let x = settle(&now.firm, want, &slack, &now.heft, w, &mut firm);
        for ((s, x), (from, what, along, at)) in slack.iter().zip(&x).zip(who) {
            acts.push(Act {
                at,
                ..act(s.row, *x, from, what, along)
            });
        }
        Pushed {
            acts,
            firm,
            damped: x[..dampers.min(x.len())].to_vec(),
        }
    }

    /// The firm rows' pushes, as acts.
    fn firm_acts(&self, now: &Now, pushed: &[f64], out: &mut Vec<Act>) {
        let mut k = 0;
        for item in &self.items {
            let (n, from, what, along) = match item {
                Item::Joint(i) => {
                    let n = self.joints[*i].kind.holds();
                    (n, From::Joint(*i), What::Stored, [None, None])
                }
                Item::Drive(d) => {
                    let a = self.drives[*d].0;
                    (1, From::Joint(a.joint), What::Motor, [Some((a, 1.0)), None])
                }
                Item::Link(l) => {
                    let (a, b, r) = self.links[*l];
                    let along = [Some((b, 1.0)), Some((a, -r))];
                    (1, From::Link(*l), What::Stored, along)
                }
            };
            for _ in 0..n {
                out.push(Act {
                    row: now.firm.rows[k],
                    push: pushed[k],
                    from,
                    what,
                    along,
                    at: None,
                });
                k += 1;
            }
        }
    }
    /// Which joint or motor a firm row belongs to, for a message.
    fn whose(&self, setup: &Setup, row: usize) -> String {
        let mut k = 0;
        for item in &self.items {
            let (n, name) = match item {
                Item::Joint(i) => {
                    let n = self.joints[*i].kind.holds();
                    (n, format!("the joint \"{}\"", setup.joints[*i].name))
                }
                Item::Drive(d) => {
                    let n = &setup.joints[self.drives[*d].0.joint].name;
                    (1, format!("the motor on \"{n}\""))
                }
                Item::Link(l) => {
                    let l = &setup.links[*l];
                    (
                        1,
                        format!("the {} between \"{}\" and \"{}\"", l.kind, l.a, l.b),
                    )
                }
            };
            if row < k + n {
                return name;
            }
            k += n;
        }
        "a joint".into()
    }
}

/// What was pushed around one written-down moment.
struct Books {
    /// Who pushes on which body, in this order everywhere.
    who: Vec<(From, usize)>,
    find: HashMap<(From, usize), usize>,
    /// Force, then torque about the centre of mass; world axes.
    total: Vec<Speed>,
    /// Where a contact pushes, weighed by how hard.
    at: Vec<(V, f64)>,
    turn: Vec<f64>,
    motor: Vec<f64>,
    power: Vec<f64>,
    /// Change of speed.
    gained: Vec<V>,
    halves: usize,
}

impl Books {
    fn new(m: &Machine) -> Books {
        let mut who = Vec::new();
        let mut on = |f: From, b: usize| {
            if b != 0 && !who.contains(&(f, b)) {
                who.push((f, b));
            }
        };
        for (i, j) in m.joints.iter().enumerate() {
            on(From::Joint(i), j.a);
            on(From::Joint(i), j.b);
        }
        for (i, (a, b, _)) in m.links.iter().enumerate() {
            for j in [a, b].map(|a| &m.joints[a.joint]) {
                on(From::Link(i), j.a);
                on(From::Link(i), j.b);
            }
        }
        for (i, s) in m.springs.iter().enumerate() {
            s.on.iter().for_each(|b| on(From::Spring(i), *b));
        }
        for (i, l) in m.loads.iter().enumerate() {
            on(From::Load(i), l.0);
        }
        for (i, c) in m.contacts.iter().enumerate() {
            c.0.iter().for_each(|b| on(From::Contact(i), *b));
        }
        let mut b = Books {
            find: who.iter().enumerate().map(|(i, w)| (*w, i)).collect(),
            total: vec![[0.0; 6]; who.len()],
            at: vec![([0.0; 3], 0.0); who.len()],
            who,
            turn: vec![0.0; m.joints.len()],
            motor: vec![0.0; m.joints.len()],
            power: vec![0.0; m.joints.len()],
            gained: vec![[0.0; 3]; m.bodies.len()],
            halves: 0,
        };
        b.clear();
        b
    }
    fn clear(&mut self) {
        self.total.iter_mut().for_each(|t| *t = [0.0; 6]);
        self.at.iter_mut().for_each(|t| *t = ([0.0; 3], 0.0));
        for l in [&mut self.turn, &mut self.motor, &mut self.power] {
            l.iter_mut().for_each(|t| *t = 0.0);
        }
        self.gained.iter_mut().for_each(|t| *t = [0.0; 3]);
        self.halves = 0;
    }
    fn enter(&mut self, m: &Machine, acts: &[Act], speed: &[Speed], from: &[Speed], to: &[Speed]) {
        for a in acts {
            for (b, t) in a.row.each().iter().filter(|t| t.0 != 0) {
                let i = self.find[&(a.from, *b)];
                (0..6).for_each(|k| self.total[i][k] += t[k] * a.push);
                if let Some(p) = a.at {
                    let k = a.push.abs();
                    self.at[i] = (add(self.at[i].0, scale(p, k)), self.at[i].1 + k);
                }
            }
            for (x, k) in a.along.iter().flatten() {
                let main = x.slide == (m.joints[x.joint].kind == Kind::Slider);
                if main {
                    self.turn[x.joint] += a.push * k;
                }
                if a.what == What::Motor {
                    if main {
                        self.motor[x.joint] += a.push * k;
                    }
                    self.power[x.joint] += a.push * a.row.rate(speed);
                }
            }
        }
        for (g, (a, b)) in self.gained.iter_mut().zip(from.iter().zip(to)) {
            *g = add(*g, sub(halves(b).0, halves(a).0));
        }
        self.halves += 1;
    }
}

/// Work done by motors, loads, friction and stops, from the speeds before and
/// after they pushed.
fn work(acts: &[Act], before: &[Speed], now: &[Speed]) -> f64 {
    acts.iter()
        .filter(|a| a.what != What::Stored)
        .map(|a| 0.5 * a.push * (a.row.rate(before) + a.row.rate(now)))
        .sum()
}

struct Written {
    places: Vec<Place>,
    joints: Vec<JointReport>,
    pushes: Vec<Push>,
    pull: Vec<Vec<[f32; 3]>>,
    drift: f64,
    notes: Vec<String>,
}

fn small(v: V) -> [f32; 3] {
    v.map(|x| x as f32)
}

/// Follow the machine for `frames` frames of `per` steps of `h`.
fn follow(
    m: &Machine,
    setup: &Setup,
    (frames, per, h): (usize, usize, f64),
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Written, Stop> {
    let n = m.bodies.len();
    let place = Place {
        x: m.bodies.iter().map(|b| b.centre).collect(),
        q: m.bodies.iter().map(|b| b.built).collect(),
        rot: m.bodies.iter().map(|b| matrix(b.built)).collect(),
    };
    let mut turns = vec![0.0; m.joints.len()];
    let mut notes = Vec::new();
    let mut w = vec![[0.0; 6]; n];
    for s in &setup.starts {
        if let Start::Part { part, mm_s, rpm } = s {
            let i = m.names.iter().position(|p| p == part).unwrap();
            if m.bodies[i].moving {
                w[i] = six(scale(*mm_s, 1e-3), scale(*rpm, si_speed(false)));
            }
        }
    }
    let mut now = Now::new(m, place, &w, h);
    // The speeds at the start are the nearest ones the joints allow.
    let mut rows = now.firm.rows.clone();
    let mut want = m.rates(rows.len(), 0.0);
    for s in &setup.starts {
        if let Start::Joint { joint, speed } = s {
            let (joint, slide) = setup.axis(joint).map_err(Stop::Lost)?;
            rows.push(m.axis_row(Axis { joint, slide }, &now.place));
            want.push(speed * si_speed(slide));
        }
    }
    let launched = w.clone();
    let start = Firm::new(rows, &now.heft);
    for _ in 0..3 {
        start.hold(&want, &mut w, &mut vec![0.0; want.len()]);
    }
    for (i, (r, t)) in start.rows.iter().zip(&want).enumerate() {
        if (r.rate(&w) - t).abs() > 1e-6 * (1.0 + t.abs()) {
            let who = if i < now.firm.rows.len() {
                m.whose(setup, i)
            } else {
                "start_speed()".into()
            };
            return Err(Stop::Lost(format!(
                "the parts cannot start at the speeds asked for: {who} is in the way"
            )));
        }
    }
    let changed = |i: usize| {
        let d = (0..3)
            .map(|k| (w[i][k] - launched[i][k]).abs())
            .fold(0.0, f64::max);
        launched[i] != [0.0; 6] && d > 1e-6
    };
    if (0..n).any(changed) {
        notes.push("launch() asked for a speed the joints do not allow; the parts start at the nearest one they do.".into());
    }
    let sudden = |d: &(Axis, f64, f64)| d.1 != 0.0 && d.2 == 0.0;
    if m.drives.iter().any(sudden) {
        notes.push("A motor without a ramp is at its speed from the start; what it took to get there is not in the figures.".into());
    }

    let mut books = Books::new(m);
    let mut out = Written {
        places: vec![now.place.clone()],
        joints: (setup.joints.iter())
            .map(|j| JointReport {
                name: j.name.clone(),
                kind: j.kind.name().into(),
                a: j.a.clone(),
                b: j.b.clone(),
                angle_or_mm: Vec::new(),
                speed: Vec::new(),
                force_n: Vec::new(),
                torque_nm: Vec::new(),
                power_w: Vec::new(),
                motor: Vec::new(),
                slide_mm: Vec::new(),
            })
            .collect(),
        pushes: (books.who.iter())
            .map(|(f, b)| Push {
                part: m.names[*b].clone(),
                from: match f {
                    From::Joint(i) => setup.joints[*i].name.clone(),
                    From::Link(i) => setup.links[*i].kind.clone(),
                    From::Spring(_) => "spring".into(),
                    From::Load(_) => "load".into(),
                    From::Contact(i) => {
                        let c = &setup.contacts[*i];
                        let other = if c.a == m.names[*b] { &c.b } else { &c.a };
                        format!("contact with {other}")
                    }
                },
                at_mm: Vec::new(),
                newtons: Vec::new(),
                newton_metres: Vec::new(),
            })
            .collect(),
        pull: vec![Vec::new(); n],
        drift: 0.0,
        notes,
    };
    /// Everything about one moment but the forces.
    fn sight(m: &Machine, p: &Place, w: &[Speed], turns: &[f64], out: &mut Written) {
        for (i, (j, r)) in m.joints.iter().zip(&mut out.joints).enumerate() {
            let read = |slide: bool| {
                let a = Axis { joint: i, slide };
                (m.reading(a, p, turns[i]), m.axis_row(a, p).rate(w))
            };
            let (far, fast) = match j.kind {
                Kind::Fixed => (0.0, 0.0),
                Kind::Ball => {
                    let trace: f64 = (0..3)
                        .map(|k| {
                            dot(
                                turned(&p.rot[j.a], j.ways[0][k]),
                                turned(&p.rot[j.b], j.ways[1][k]),
                            )
                        })
                        .sum();
                    let o = sub(halves(&w[j.b]).1, halves(&w[j.a]).1);
                    let angle = ((trace - 1.0) / 2.0).clamp(-1.0, 1.0).acos();
                    (angle / si(false), len(o) / si_speed(false))
                }
                k => {
                    let slide = k == Kind::Slider;
                    let (far, fast) = read(slide);
                    (far / si(slide), fast / si_speed(slide))
                }
            };
            r.angle_or_mm.push(far as f32);
            r.speed.push(fast as f32);
            if j.kind == Kind::Cylindrical {
                r.slide_mm.push((read(true).0 * 1e3) as f32);
            }
        }
    }
    /// The forces around the moment last written down.
    fn close(m: &Machine, p: &Place, books: &mut Books, h: f64, out: &mut Written) {
        let k = 1.0 / (books.halves as f64 * h / 2.0);
        // From the world to a part's own axes as built.
        let own = |b: usize, v: V| turned(&matrix(m.bodies[b].built), turned_back(&p.rot[b], v));
        for (i, j) in m.joints.iter().enumerate() {
            let body = if j.b == 0 { j.a } else { j.b };
            let side = usize::from(j.b != 0);
            let (f, t) = halves(&books.total[books.find[&(From::Joint(i), body)]]);
            let arm = turned(&p.rot[body], j.at[side]);
            let moment = sub(t, cross(arm, f));
            let r = &mut out.joints[i];
            r.force_n.push((len(f) * k) as f32);
            r.torque_nm.push(match j.kind {
                Kind::Hinge | Kind::Cylindrical => (books.turn[i] * k) as f32,
                _ => (len(moment) * k) as f32,
            });
            r.motor.push((books.motor[i] * k) as f32);
            r.power_w.push((books.power[i] * k) as f32);
        }
        for (i, (from, b)) in books.who.iter().enumerate() {
            let (f, t) = halves(&books.total[i]);
            let arm = match from {
                From::Joint(j) => {
                    let j = &m.joints[*j];
                    turned(&p.rot[*b], j.at[usize::from(j.b == *b)])
                }
                From::Link(_) => [0.0; 3],
                From::Spring(s) => {
                    let s = &m.springs[*s];
                    turned(&p.rot[*b], s.at[usize::from(s.on[1] == *b)])
                }
                From::Load(l) => turned(&p.rot[*b], m.loads[*l].1),
                From::Contact(_) if books.at[i].1 > 0.0 => {
                    sub(scale(books.at[i].0, 1.0 / books.at[i].1), p.x[*b])
                }
                From::Contact(_) => [0.0; 3],
            };
            let push = &mut out.pushes[i];
            let at = add(m.bodies[*b].centre, own(*b, arm));
            push.at_mm.push(small(scale(at, 1e3)));
            push.newtons.push(small(scale(own(*b, f), k)));
            let moment = scale(sub(t, cross(arm, f)), k);
            push.newton_metres.push(small(own(*b, moment)));
        }
        for b in (1..m.bodies.len()).filter(|b| m.bodies[*b].moving) {
            let felt = sub(m.gravity, scale(books.gained[b], k));
            out.pull[b].push(small(own(b, felt)));
        }
        books.clear();
    }

    sight(m, &now.place, &w, &turns, &mut out);
    let (e0, s0) = m.energy(&now.place, &w, &turns);
    let (mut put_in, mut worst, mut most) = (0.0, 0.0f64, e0);
    let steps = frames * per;
    for step in 0..steps {
        if step % 64 == 0 {
            if cancel.load(Ordering::Relaxed) {
                return Err(Stop::Cancelled);
            }
            progress(0.9 * step as f32 / steps as f32);
        }
        let (t0, t1) = (step as f64 * h, (step + 1) as f64 * h);
        let lost = |why: String| Stop::Lost(format!("at {t0:.4} s {why}"));

        // First half: push so that the joints fit where the parts end up.
        let before = w.clone();
        let want: Vec<f64> = (m.off(&now.place, &turns, t1).iter())
            .map(|g| -g / h)
            .collect();
        let mut done = m.push(&now, &turns, (t0, h / 2.0), &want, &Half::First, &mut w);
        let mut there;
        let mut last = f64::MAX;
        let mut tries = 0;
        loop {
            there = m.fly(&now.place, &w, &m.turning(&now.place, &w), h);
            let off = m.off(&there, &turns, t1);
            let (at, far) = (off.iter().map(|x| x.abs()).enumerate())
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or((0, 0.0));
            if far < 1e-13 || (far < 1e-10 && far > 0.3 * last) {
                break;
            }
            tries += 1;
            if tries > 40 || !far.is_finite() {
                return Err(lost(format!(
                    "{} could not be kept together",
                    m.whose(setup, at)
                )));
            }
            last = far;
            let b: Vec<f64> = off.iter().map(|g| -g / h).collect();
            for (i, x) in now.firm.solve(&b).into_iter().enumerate() {
                now.firm.answers[i].push(&mut w, x);
                done.firm[i] += x;
            }
        }
        m.firm_acts(&now, &done.firm, &mut done.acts);
        put_in += work(&done.acts, &before, &w);
        if step % per == 0 {
            books.enter(m, &done.acts, &before, &before, &w);
            close(m, &now.place, &mut books, h, &mut out);
        }
        let mut came = vec![0.0f64; m.contacts.len()];
        for a in &done.acts {
            if let (From::Contact(i), Some(_)) = (a.from, a.at)
                && a.push > 0.0
            {
                came[i] = came[i].max(-a.row.rate(&before));
            }
        }

        // The parts move, keeping their momentum.
        let l = m.turning(&now.place, &w);
        for i in 0..n {
            if m.bodies[i].moving {
                let own = turned_back(&there.rot[i], l[i]);
                let o = turned(
                    &there.rot[i],
                    [0, 1, 2].map(|k| own[k] / m.bodies[i].moments[k]),
                );
                w[i][3..].copy_from_slice(&o);
                if len(o) * h > 0.2 || !len(o).is_finite() {
                    return Err(lost(format!(
                        "\"{}\" turns too fast for the step",
                        m.names[i]
                    )));
                }
            }
        }
        for (i, t) in turns.iter_mut().enumerate() {
            let a = Axis {
                joint: i,
                slide: false,
            };
            if matches!(m.joints[i].kind, Kind::Hinge | Kind::Cylindrical) {
                *t = m.reading(a, &there, *t);
            }
        }
        now = Now::new(m, there, &w, h);

        // Second half: push so that the speeds fit the joints there.
        let before = w.clone();
        let want = m.rates(now.firm.rows.len(), t1);
        let half = Half::Second {
            damped: &done.damped,
            came: &came,
        };
        let mut done = m.push(&now, &turns, (t1, h / 2.0), &want, &half, &mut w);
        m.firm_acts(&now, &done.firm, &mut done.acts);
        put_in += work(&done.acts, &before, &w);
        let written = (step + 1) % per == 0;
        if written {
            books.enter(m, &done.acts, &w, &before, &w);
            sight(m, &now.place, &w, &turns, &mut out);
            out.places.push(now.place.clone());
        }
        let (moving, stored) = m.energy(&now.place, &w, &turns);
        most = most.max(moving).max((stored - s0).abs());
        worst = worst.max((moving + stored - e0 - s0 - put_in).abs());

        // Parts that sank into each other are moved apart, gently and
        // without giving them speed.
        if now.touches.iter().any(|t| t.1.gap < -5e-6) {
            let slack: Vec<Slack> = (now.touches.iter())
                .map(|(pair, t)| Slack {
                    row: m.touch_row(*pair, t.at, t.normal, &now.place),
                    want: if t.gap < -RESTING {
                        0.3 * (-t.gap - RESTING)
                    } else {
                        -t.gap.max(0.0)
                    },
                    give: 0.0,
                    within: Within::Normal,
                })
                .collect();
            let mut shift = vec![[0.0; 6]; n];
            let none = vec![0.0; want.len()];
            let firm = &now.firm;
            settle(
                firm,
                &none,
                &slack,
                &now.heft,
                &mut shift,
                &mut none.clone(),
            );
            let mut p = now.place.clone();
            for i in (0..n).filter(|i| m.bodies[*i].moving) {
                let (d, r) = halves(&shift[i]);
                p.x[i] = add(p.x[i], d);
                let a = len(r);
                if a > 0.0 {
                    p.q[i] = unit4(after(about(scale(r, 1.0 / a), a), p.q[i]));
                    p.rot[i] = matrix(p.q[i]);
                }
            }
            now = Now::new(m, p, &w, h);
        }
    }
    let end = out.places[frames].clone();
    close(m, &end, &mut books, h, &mut out);
    out.drift = if most > 0.0 { worst / most } else { 0.0 };
    Ok(out)
}

// ------------------------------------------------------------------ building it

fn build(model: &Model, setup: &Setup, notes: &mut Vec<String>) -> Result<Machine, String> {
    let names: Vec<&str> = model.parts.iter().map(|p| p.name.as_str()).collect();
    setup.check(&names)?;
    let mut used: HashSet<&str> = HashSet::new();
    used.extend(setup.joints.iter().flat_map(|j| [&*j.a, &*j.b]));
    used.extend(setup.springs.iter().flat_map(|j| [&*j.a, &*j.b]));
    used.extend(setup.contacts.iter().flat_map(|j| [&*j.a, &*j.b]));
    used.extend(setup.loads.iter().map(|j| &*j.part));
    used.extend(setup.starts.iter().filter_map(|s| match s {
        Start::Part { part, .. } => Some(&**part),
        Start::Joint { .. } => None,
    }));
    let held = |n: &str| n == GROUND || setup.fixed.iter().any(|f| f == n);

    // Close enough together to find the thinnest part inside another.
    let thin = (model.parts.iter())
        .map(|p| {
            let (lo, hi) = p.mesh.bounds();
            (0..3).map(|k| hi[k] - lo[k]).fold(f32::MAX, f32::min)
        })
        .fold(f32::MAX, f32::min);
    let mut bodies = vec![Body {
        centre: [0.0; 3],
        built: [0.0, 0.0, 0.0, 1.0],
        kg: 0.0,
        moments: [1.0; 3],
        moving: false,
        shape: None,
    }];
    let (mut plain, mut idle) = (Vec::new(), Vec::new());
    for p in &model.parts {
        let moving = used.contains(&*p.name) && !held(&p.name);
        let (volume, centre, inertia) = shape::mass(&p.mesh);
        if !(volume > 1e-9 && volume.is_finite()) {
            return Err(format!("Motion: the part \"{}\" has no volume.", p.name));
        }
        let density = match engineering::material(&p.material) {
            Some(m) => m.density,
            None => {
                if moving {
                    plain.push(format!("\"{}\"", p.name));
                }
                setup.other_density
            }
        };
        if !moving && !held(&p.name) {
            idle.push(format!("\"{}\"", p.name));
        }
        let (moments, axes) = shape::principal(inertia);
        // g/cm3 is a millionth of a kg per mm3; mm2 is a millionth of a m2.
        let kg = volume * density * 1e-6;
        let (lo, hi) = p.mesh.bounds();
        let long = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max);
        let spacing = f64::from((thin / 4.0).max(long / 60.0)) * 1e-3;
        bodies.push(Body {
            centre: scale(centre, 1e-3),
            built: quaternion(&axes),
            kg,
            moments: scale(moments, density * 1e-12),
            moving,
            shape: Some(Shape::new(&p.mesh, centre, &axes, spacing)),
        });
    }
    if !plain.is_empty() {
        notes.push(format!(
            "No material is given for {}, so {} g/cm3 was used; made_of() sets one.",
            plain.join(", "),
            setup.other_density
        ));
    }
    if !idle.is_empty() {
        notes.push(format!(
            "{} stood still: no joint, contact, spring or load names it.",
            idle.join(", ")
        ));
    }
    if bodies.iter().all(|b| !b.moving) {
        return Err(
            "Motion: nothing can move. Join a part with a joint, a contact or a load.".into(),
        );
    }
    let mut all = vec![GROUND.to_string()];
    all.extend(names.iter().map(|n| n.to_string()));
    let body = |n: &str| all[1..].iter().position(|p| p == n).map_or(0, |i| i + 1);
    let local = |b: usize, p: V| {
        turned_back(
            &matrix(bodies[b].built),
            sub(scale(p, 1e-3), bodies[b].centre),
        )
    };
    let joints: Vec<Hold> = (setup.joints.iter())
        .map(|j| {
            let on = [body(&j.a), body(&j.b)];
            let u = scale(j.axis, 1.0 / len(j.axis));
            let (s, t) = across(u);
            Hold {
                kind: j.kind,
                a: on[0],
                b: on[1],
                at: on.map(|b| local(b, j.at_mm)),
                ways: on.map(|b| [s, t, u].map(|v| turned_back(&matrix(bodies[b].built), v))),
            }
        })
        .collect();
    let axis = |n: &str| {
        let (joint, slide) = setup.axis(n)?;
        Ok::<_, String>(Axis { joint, slide })
    };
    let mut m = Machine {
        names: all.clone(),
        joints,
        links: Vec::new(),
        drives: Vec::new(),
        capped: Vec::new(),
        pushes: Vec::new(),
        curves: Vec::new(),
        limits: Vec::new(),
        friction: Vec::new(),
        twists: Vec::new(),
        springs: (setup.springs.iter())
            .map(|s| {
                let on = [body(&s.a), body(&s.b)];
                let at = [local(on[0], s.at_a_mm), local(on[1], s.at_b_mm)];
                Coil {
                    on,
                    at,
                    stiffness: s.stiffness * 1e3,
                    free: s.free_mm * 1e-3,
                    damping: s.damping * 1e3,
                }
            })
            .collect(),
        loads: (setup.loads.iter())
            .map(|l| {
                let b = body(&l.part);
                (b, local(b, l.at_mm), l.newtons, l.newton_metres)
            })
            .collect(),
        contacts: (setup.contacts.iter())
            .map(|c| ([body(&c.a), body(&c.b)], c.friction, c.bounce))
            .collect(),
        gravity: setup.gravity,
        items: Vec::new(),
        bodies,
    };
    for l in &setup.links {
        let (a, b) = (axis(&l.a)?, axis(&l.b)?);
        m.links.push((a, b, l.ratio * si(b.slide) / si(a.slide)));
    }
    for d in &setup.motors {
        let a = axis(&d.joint)?;
        let k = si_speed(a.slide);
        match &d.drive {
            Drive::Speed {
                speed,
                ramp_s,
                most: None,
            } => m.drives.push((a, speed * k, *ramp_s)),
            Drive::Speed {
                speed,
                ramp_s,
                most: Some(most),
            } => m.capped.push((a, speed * k, *ramp_s, *most)),
            Drive::Push { value } => m.pushes.push((a, *value)),
            Drive::Curve { points } => {
                let line = points.iter().map(|p| [p[0] * k, p[1]]).collect();
                m.curves.push((a, line));
            }
        }
    }
    for l in &setup.limits {
        let a = axis(&l.joint)?;
        m.limits.push((a, l.lo * si(a.slide), l.hi * si(a.slide)));
    }
    for f in &setup.friction {
        m.friction.push((axis(&f.joint)?, f.most));
    }
    for s in &setup.joint_springs {
        let a = axis(&s.joint)?;
        let k = if a.slide { 1e3 } else { 1.0 };
        let rest = s.rest * si(a.slide);
        m.twists.push((a, s.stiffness * k, rest, s.damping * k));
    }

    // Joints that share a part next to each other keep the solver's matrix thin.
    let mut left: VecDeque<usize> = (0..m.joints.len()).collect();
    let mut line: VecDeque<usize> = VecDeque::new();
    while let Some(j) = line.pop_front().or_else(|| left.pop_front()) {
        left.retain(|i| *i != j);
        m.items.push(Item::Joint(j));
        for (d, _) in m.drives.iter().enumerate().filter(|d| d.1.0.joint == j) {
            m.items.push(Item::Drive(d));
        }
        let on = [m.joints[j].a, m.joints[j].b];
        for i in &left {
            let other = [m.joints[*i].a, m.joints[*i].b];
            let shared = |b: &usize| m.bodies[*b].moving && other.contains(b);
            if on.iter().any(shared) && !line.contains(i) {
                line.push_back(*i);
            }
        }
    }
    m.items.extend((0..m.links.len()).map(Item::Link));
    Ok(m)
}

/// How long a step may be: short beside a turn and beside a spring's swing.
fn step_for(m: &Machine, setup: &Setup, p: &Place) -> f64 {
    let mut h = 5e-4f64;
    let mut fast = (m.drives.iter().map(|d| (d.0, d.1)))
        .chain(m.capped.iter().map(|d| (d.0, d.1)))
        .chain(m.curves.iter().map(|d| (d.0, d.1.last().unwrap()[0])))
        .filter(|d| !d.0.slide)
        .map(|d| d.1.abs())
        .fold(0.0, f64::max);
    for s in &setup.starts {
        fast = fast.max(match s {
            Start::Joint { joint, speed } if setup.axis(joint).is_ok_and(|a| !a.1) => {
                speed.abs() * si_speed(false)
            }
            Start::Joint { .. } => 0.0,
            Start::Part { rpm, .. } => len(*rpm) * si_speed(false),
        });
    }
    h = h.min(0.03 / fast.max(1e-9));
    let heft = m.heft(p);
    let mut swing = |row: Row, k: f64| {
        let mut moved = vec![[0.0; 6]; heft.len()];
        row.answer(&heft).push(&mut moved, 1.0);
        h = h.min(0.05 / (k * row.rate(&moved)).sqrt().max(1e-9));
    };
    for (i, s) in m.springs.iter().enumerate() {
        swing(m.spring_row(i, p).0, s.stiffness);
    }
    for (a, k, ..) in &m.twists {
        swing(m.axis_row(*a, p), *k);
    }
    h
}

/// Work out how the parts of a model move. `progress` gets 0 to 1.
pub fn run(
    model: &Model,
    setup: &Setup,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Report, Track), String> {
    let began = Instant::now();
    let mut notes = Vec::new();
    let mut withheld = Vec::new();
    let m = build(model, setup, &mut notes)?;
    let built = Place {
        x: m.bodies.iter().map(|b| b.centre).collect(),
        q: m.bodies.iter().map(|b| b.built).collect(),
        rot: m.bodies.iter().map(|b| matrix(b.built)).collect(),
    };

    // What the joints leave free.
    let held: Vec<bool> = {
        let rows = m.firm_rows(&built);
        let mut spare = solve::spare(&rows, &m.heft(&built));
        // A motor sets a movement; it does not take away a freedom.
        let mut k = 0;
        for item in &m.items {
            k += match item {
                Item::Joint(i) => m.joints[*i].kind.holds(),
                _ => 1,
            };
            if let Item::Drive(d) = item
                && spare[k - 1]
            {
                let n = &setup.joints[m.drives[*d].0.joint].name;
                notes.push(format!(
                    "The motor on \"{n}\" drives something other joints or motors already decide."
                ));
                spare[k - 1] = false;
            }
        }
        spare
    };
    let moving = m.bodies.iter().filter(|b| b.moving).count();
    let extra = held.iter().filter(|s| **s).count();
    let free = (6 * moving + extra + m.drives.len()).saturating_sub(held.len());
    notes.push(format!(
        "{moving} moving part{}, {free} way{} to move left by the joints.",
        if moving == 1 { "" } else { "s" },
        if free == 1 { "" } else { "s" },
    ));
    if free == 0 {
        notes.push("The joints lock the parts solid as built: check their axes.".into());
    }
    if extra > 0 {
        withheld.push(format!(
            "force_n, torque_nm: the joints hold {extra} movement{} more than once (as hinges in a flat linkage do), so how they share sideways force and moment depends on how stiff the parts are. The share given is the most even one; forces in the plane of a flat linkage are right.",
            if extra == 1 { "" } else { "s" }
        ));
    }
    if !m.links.is_empty() {
        withheld.push("force_n: gears, belts and racks pass on torque here, without the sideways push of teeth or belt tension on their bearings.".into());
    }
    let hanging = m
        .joints
        .iter()
        .any(|j| !m.bodies[j.a].moving || !m.bodies[j.b].moving);
    if !hanging && !m.bodies[1..].iter().any(|b| !b.moving) {
        notes.push(format!(
            "Nothing holds the parts, so all of them fall together: fix() one, or join one to \"{GROUND}\"."
        ));
    }

    let every = 1.0 / setup.frames_per_second;
    let frames = (setup.seconds / every).round().max(1.0) as usize;
    let mut h = setup.step_s.unwrap_or_else(|| step_for(&m, setup, &built));
    let mut attempt = 0;
    let (written, per) = loop {
        let per = (every / h - 1e-9).ceil().max(1.0) as usize;
        if frames as f64 * per as f64 > MOST_STEPS {
            return Err(format!(
                "Motion: this needs steps of {:.2e} s, too many for {} s. Run a shorter time, or soften the stiffest spring.",
                every / per as f64,
                setup.seconds
            ));
        }
        match follow(
            &m,
            setup,
            (frames, per, every / per as f64),
            cancel,
            progress,
        ) {
            Ok(w) => break (w, per),
            Err(Stop::Cancelled) => return Err(STOPPED.into()),
            Err(Stop::Lost(why)) if attempt == 3 || setup.step_s.is_some() => {
                return Err(format!(
                    "Motion: {why}. The joints and motors ask for something the parts cannot do there, such as a linkage stretched past its reach."
                ));
            }
            Err(Stop::Lost(_)) => {
                attempt += 1;
                h = every / per as f64 / 4.0;
            }
        }
    };
    let Written {
        places,
        joints,
        pushes,
        mut pull,
        drift,
        notes: more,
    } = written;
    notes.extend(more);
    notes.push(format!(
        "Solved in steps of {:.3} ms.",
        every / per as f64 * 1e3
    ));
    for (a, lo, hi) in &m.limits {
        let r = &joints[a.joint];
        let far = if a.slide && !r.slide_mm.is_empty() {
            &r.slide_mm
        } else {
            &r.angle_or_mm
        };
        let past = |x: &f32| {
            let x = f64::from(*x) * si(a.slide);
            x < lo - 1e-4 || x > hi + 1e-4
        };
        if far.iter().any(past) {
            notes.push(format!(
                "\"{}\" went past its stop: a motor without a largest torque does not give way.",
                r.name
            ));
        }
    }
    if drift > 0.01 {
        withheld.push(format!(
            "energy_drift: the energy strayed by {:.1} %, so treat speeds and forces as rough; motion_step() with a shorter step helps.",
            drift * 100.0
        ));
    }

    let hits = overlaps(&m, &places, every, &mut notes, cancel, progress)?;
    let parts = (model.parts.iter().zip(&m.bodies[1..]).enumerate())
        .filter(|(_, (_, b))| b.moving)
        .map(|(i, (p, b))| Moving {
            name: p.name.clone(),
            kg: b.kg,
            centre_mm: scale(b.centre, 1e3),
            pull: std::mem::take(&mut pull[i + 1]),
        })
        .collect();
    let track = Track {
        times: (0..places.len())
            .map(|i| (i as f64 * every) as f32)
            .collect(),
        parts: m.names[1..].to_vec(),
        poses: places
            .iter()
            .map(|p| {
                (1..m.bodies.len())
                    .map(|i| pose(&m.bodies[i], p, i))
                    .collect()
            })
            .collect(),
    };
    progress(1.0);
    Ok((
        Report {
            joints,
            hits,
            energy_drift: drift,
            seconds: began.elapsed().as_secs_f64(),
            notes,
            withheld,
            parts,
            pushes,
        },
        track,
    ))
}

fn pose(b: &Body, p: &Place, i: usize) -> [f32; 7] {
    if !b.moving {
        return [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    }
    let back = [-b.built[0], -b.built[1], -b.built[2], b.built[3]];
    let q = unit4(after(p.q[i], back));
    let at = scale(sub(p.x[i], turned(&matrix(q), b.centre)), 1e3);
    [at[0], at[1], at[2], q[0], q[1], q[2], q[3]].map(|x| x as f32)
}

/// Which parts run into each other. Parts that overlap as built are only told
/// of when they get deeper into each other.
fn overlaps(
    m: &Machine,
    places: &[Place],
    every: f64,
    notes: &mut Vec<String>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Vec<Hit>, String> {
    let n = m.bodies.len();
    let mut pairs = Vec::new();
    for a in 1..n {
        for b in a + 1..n {
            if m.bodies[a].moving || m.bodies[b].moving {
                pairs.push((a, b));
            }
        }
    }
    let done = AtomicUsize::new(0);
    let deep: Vec<Vec<f64>> = places
        .par_iter()
        .map(|p| {
            if cancel.load(Ordering::Relaxed) {
                return Vec::new();
            }
            let at = |k: usize| -> Pose { (p.x[k], p.rot[k]) };
            let shape = |k: usize| m.bodies[k].shape.as_ref().unwrap();
            let out = (pairs.iter())
                .map(|(a, b)| Shape::depth(shape(*a), &at(*a), shape(*b), &at(*b)) * 1e3)
                .collect();
            let k = done.fetch_add(1, Ordering::Relaxed);
            progress(0.9 + 0.1 * k as f32 / places.len() as f32);
            out
        })
        .collect();
    if cancel.load(Ordering::Relaxed) {
        return Err(STOPPED.into());
    }
    let mut hits = Vec::new();
    for (k, (a, b)) in pairs.iter().enumerate() {
        let built = deep[0][k];
        let (a, b) = (m.names[*a].clone(), m.names[*b].clone());
        if built > TOUCHING {
            notes.push(format!(
                "\"{a}\" and \"{b}\" are {built:.2} mm into each other as built; only going deeper counts as a hit."
            ));
        }
        let mut now: Option<Hit> = None;
        for (i, d) in deep.iter().enumerate() {
            if d[k] > built + TOUCHING {
                let hit = now.get_or_insert_with(|| Hit {
                    a: a.clone(),
                    b: b.clone(),
                    time: (i as f64 * every) as f32,
                    depth_mm: 0.0,
                });
                hit.depth_mm = hit.depth_mm.max(d[k] as f32);
            } else {
                hits.extend(now.take());
            }
        }
        hits.extend(now);
    }
    hits.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(hits)
}

/// What pushes on a part at one moment, for the stress check: the joints,
/// springs, contacts and loads on it, and its own weight and inertia, in the
/// part's axes as built. A moment is given as a pair of opposite pushes. The
/// weight and inertia along the part's z go in as `Weight`; what pulls it
/// sideways is spread over its surface as a push. How fast it spins up is not
/// in there, so the holds of the stress check take up that small moment.
pub fn loads_at(
    model: &Model,
    track: &Track,
    report: &Report,
    part: &str,
    time: f32,
) -> Vec<stress::Load> {
    let Some(p) = model.parts.iter().find(|p| p.name == part) else {
        return Vec::new();
    };
    let last = track.times.len().saturating_sub(1);
    let after = track.times.partition_point(|t| *t <= time).min(last);
    let before = after.saturating_sub(1);
    let gap = track.times[after] - track.times[before];
    let k = if gap > 0.0 {
        ((time - track.times[before]) / gap).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mix = |l: &[[f32; 3]]| [0, 1, 2].map(|i| l[before][i] * (1.0 - k) + l[after][i] * k);
    let size = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let (lo, hi) = p.mesh.bounds();
    let long = [0, 1, 2].map(|i| hi[i] - lo[i]);
    let patch = 0.1 * size(long);
    let force = |at: [f32; 3], newtons: [f32; 3], spread_mm: f32| stress::Load::Force {
        at,
        newtons,
        spread_mm,
    };
    let mut out = Vec::new();
    for push in report.pushes.iter().filter(|q| q.part == part) {
        let (at, f, t) = (
            mix(&push.at_mm),
            mix(&push.newtons),
            mix(&push.newton_metres),
        );
        if size(f) > 1e-6 {
            out.push(force(at, f, patch));
        }
        if size(t) > 1e-6 {
            // Two pushes across the moment, as far apart as the part is long.
            let way = (0..3)
                .map(|i| {
                    let mut e = [0.0; 3];
                    e[i] = 1.0;
                    let n = scale(t.map(f64::from), 1.0 / f64::from(size(t)));
                    let e = sub(e, scale(n, dot(e, n)));
                    let e = if len(e) > 0.3 {
                        scale(e, 1.0 / len(e))
                    } else {
                        [0.0; 3]
                    };
                    scale(e, f64::from(long[i]) / 4.0)
                })
                .max_by(|a, b| len(*a).total_cmp(&len(*b)))
                .unwrap();
            // N m over mm.
            let f = scale(cross(t.map(f64::from), way), 500.0 / dot(way, way));
            for s in [1.0, -1.0] {
                let at = add(at.map(f64::from), scale(way, s));
                out.push(force(small(at), small(scale(f, s)), patch));
            }
        }
    }
    if let Some(b) = report.parts.iter().find(|b| b.name == part) {
        let pull = mix(&b.pull);
        out.push(stress::Load::Weight {
            g: f64::from(-pull[2]) / 9.80665,
        });
        let side = [pull[0], pull[1], 0.0].map(|x| x * b.kg as f32);
        if size(side) > 1e-6 {
            out.push(force(small(b.centre_mm), side, 2.0 * size(long)));
        }
    }
    out
}
