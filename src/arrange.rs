//! How a model lies on the printer's bed: which pieces are printed, on which
//! side, how many times and where. It never changes the model itself.
//!
//! A `Plan` is what the person asked for. A `Plate` is the outcome, and the
//! only thing the check, the slicer, the files and the printer get to see.
use crate::export::{self, Item};
use crate::mesh::{Mesh, V3, dot, len, norm, sub};
use crate::print::{Machine, Survey};
use crate::script::Model;
use manifold_rust::linalg::{Mat3x4, Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{Error, MeshGL, OpType};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Rows of a turn.
pub type Turn = [[f64; 3]; 3];
pub const UPRIGHT: Turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// Between pieces, and from them to the edge of the bed: room for a brim.
const GAP: f64 = 6.0;
const EDGE: f64 = 5.0;
const MOST: u32 = 200;

/// What the person chose for one piece.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub copies: u32,
    pub turn: Turn,
}
impl Default for Choice {
    fn default() -> Self {
        Choice {
            copies: 1,
            turn: UPRIGHT,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    /// By `Body::key`, so choices survive a change to the model.
    pub pieces: HashMap<String, Choice>,
    pub scale: f64,
    /// Print parts that touch as pieces of their own.
    pub apart: bool,
}
impl Default for Plan {
    fn default() -> Self {
        Plan {
            pieces: HashMap::new(),
            scale: 1.0,
            apart: false,
        }
    }
}
impl Plan {
    fn choice(&self, b: &Body) -> Choice {
        self.pieces.get(&b.key).copied().unwrap_or_default()
    }
}

/// One thing that comes off the printer in one piece: a part, or parts that
/// touch each other.
pub struct Body {
    pub key: String,
    pub name: String,
    /// The model's parts it is made of.
    pub parts: Vec<(String, [u8; 3], Mesh)>,
    pub solid: Manifold,
    /// All of it as one skin.
    pub mesh: Mesh,
    pub(crate) survey: OnceLock<Survey>,
    sides: OnceLock<Vec<V3>>,
}

pub(crate) fn to_solid(m: &Mesh) -> Option<Manifold> {
    let s = Manifold::from_mesh_gl(&MeshGL {
        num_prop: 3,
        vert_properties: m.verts.iter().flatten().copied().collect(),
        tri_verts: m.tris.iter().flatten().copied().collect(),
        ..Default::default()
    });
    (s.status() == Error::NoError && !s.is_empty()).then_some(s)
}

fn touching(a: &(Mesh, Manifold), b: &(Mesh, Manifold)) -> bool {
    let ((al, ah), (bl, bh)) = (a.0.bounds(), b.0.bounds());
    if (0..3).any(|k| al[k] > bh[k] + 0.01 || bl[k] > ah[k] + 0.01) {
        return false;
    }
    a.1.min_gap(&b.1, 0.02) < 0.01 || a.1.boolean(&b.1, OpType::Intersect).volume() > 1e-3
}

/// The pieces of a model. Parts that touch come out as one, unless `apart`.
pub fn bodies(model: &Model, apart: bool) -> Result<Vec<Body>, String> {
    let model = &*model.printed();
    let n = model.parts.len();
    if n == 1 {
        return Ok(vec![body(
            vec![model.parts[0].clone()],
            (*model.solid).clone(),
        )]);
    }
    let solids: Vec<(Mesh, Manifold)> = model
        .parts
        .par_iter()
        .map(|p| {
            to_solid(&p.mesh)
                .map(|s| (p.mesh.clone(), s))
                .ok_or(format!(
                    "\"{}\" is not a closed solid, so it cannot be printed. Change it in Design.",
                    p.name
                ))
        })
        .collect::<Result<_, _>>()?;
    let mut group: Vec<usize> = (0..n).collect();
    if !apart {
        for a in 0..n {
            for b in a + 1..n {
                let (ga, gb) = (group[a], group[b]);
                if ga != gb && touching(&solids[a], &solids[b]) {
                    group.iter_mut().filter(|g| **g == gb).for_each(|g| *g = ga);
                }
            }
        }
    }
    let mut out: Vec<Body> = Vec::new();
    for g in 0..n {
        let of: Vec<usize> = (0..n).filter(|i| group[*i] == g).collect();
        let solid = match of[..] {
            [] => continue,
            [i] => solids[i].1.clone(),
            _ if of.len() == n => (*model.solid).clone(),
            _ => {
                let all: Vec<_> = of.iter().map(|i| solids[*i].1.clone()).collect();
                Manifold::batch_boolean(&all, OpType::Add)
            }
        };
        let mut b = body(of.iter().map(|i| model.parts[*i].clone()).collect(), solid);
        let same = out.iter().filter(|o| o.name == b.name).count();
        if same > 0 {
            b.key = format!("{}#{}", b.key, same + 1);
        }
        out.push(b);
    }
    Ok(out)
}

fn body(parts: Vec<crate::script::Part>, solid: Manifold) -> Body {
    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    let name = match names[..] {
        [a] => a.to_string(),
        [a, b] => format!("{a} and {b}"),
        _ => format!("{} and {} more", names[0], names.len() - 1),
    };
    Body {
        key: names.join("+"),
        name,
        mesh: if parts.len() == 1 {
            parts[0].mesh.clone()
        } else {
            Mesh::from_solid(&solid)
        },
        parts: parts
            .into_iter()
            .map(|p| (p.name, p.color, p.mesh))
            .collect(),
        solid,
        survey: OnceLock::new(),
        sides: OnceLock::new(),
    }
}

// ---------------------------------------------------------------- turning

fn times(a: &Turn, b: &Turn) -> Turn {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
fn apply(t: &Turn, p: V3) -> V3 {
    t.map(|r| (r[0] * p[0] as f64 + r[1] * p[1] as f64 + r[2] * p[2] as f64) as f32)
}
/// Numbers a hair from 0 or 1 become exact, so quarter turns stay quarter turns.
fn tidy(t: Turn) -> Turn {
    t.map(|r| {
        r.map(|v| {
            if (v - v.round()).abs() < 1e-9 {
                v.round()
            } else {
                v
            }
        })
    })
}
fn about(axis: usize, degrees: f64) -> Turn {
    let (s, c) = degrees.to_radians().sin_cos();
    let mut t = UPRIGHT;
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    t[a][a] = c;
    t[a][b] = -s;
    t[b][a] = s;
    t[b][b] = c;
    tidy(t)
}
/// The shortest turn that points `d` straight down.
pub(crate) fn downward(d: V3) -> Turn {
    let [x, y, z] = d.map(f64::from);
    if z > 1.0 - 1e-9 {
        return about(0, 180.0);
    }
    // Rodrigues, from d to (0, 0, -1): the axis is (-y, x, 0).
    let k = 1.0 / (1.0 - z);
    tidy([
        [1.0 - x * x * k, -x * y * k, x],
        [-x * y * k, 1.0 - y * y * k, y],
        [-x, -y, -z],
    ])
}

/// How to turn a piece, as asked for in the window.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lay {
    /// Its best side down.
    Best,
    /// This side down: a direction out of the piece as it lies now.
    Down(V3),
    /// A quarter turn or so: axis 0 to 2, and degrees.
    Turn(usize, f64),
}

pub fn lay(b: &Body, now: &Turn, how: &Lay) -> Result<Turn, String> {
    match how {
        Lay::Turn(axis, degrees) if *axis < 3 && degrees.is_finite() => {
            Ok(tidy(times(&about(*axis, *degrees), now)))
        }
        Lay::Turn(..) => Err("That is not a turn.".into()),
        Lay::Best => Ok(best(b, now).0),
        Lay::Down(d) => {
            let d = norm(*d);
            // Back into the piece's own axes.
            let own = [0, 1, 2].map(|j| (0..3).map(|i| now[i][j] as f32 * d[i]).sum::<f32>());
            // It can only stand on what sticks out: the nearest side of its hull.
            let side = b
                .sides()
                .iter()
                .max_by(|p, q| dot(**p, own).total_cmp(&dot(**q, own)))
                .filter(|s| dot(**s, own) > 0.97)
                .ok_or("It cannot stand on that face, because other parts of it stick out further. Pick another one.")?;
            let turn = squared(b, downward(*side));
            // One facet of a curve is flat too, but nothing stands on it.
            let wide = b.footing(&turn);
            if wide < 2.0 {
                return Err(format!(
                    "It would stand on a strip only {wide:.1} mm wide and fall over. Pick a flatter face."
                ));
            }
            Ok(turn)
        }
    }
}

/// Whether it stands by itself when turned like this.
pub(crate) fn lay_down(b: &Body, t: &Turn) -> bool {
    b.footing(t) >= 2.0
}

impl Body {
    /// The narrowest way across what touches the bed when turned like this.
    fn footing(&self, t: &Turn) -> f64 {
        let at = |v: &V3| [0, 1, 2].map(|i| (0..3).map(|j| t[i][j] * v[j] as f64).sum::<f64>());
        let pts: Vec<_> = self.mesh.verts.iter().map(at).collect();
        let low = pts.iter().fold(f64::MAX, |a, p| a.min(p[2]));
        (0..36)
            .map(|k| {
                let (s, c) = (k as f64 * 5.0).to_radians().sin_cos();
                let (lo, hi) = pts
                    .iter()
                    .filter(|p| p[2] < low + 0.05)
                    .map(|p| p[0] * c + p[1] * s)
                    .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
                hi - lo
            })
            .fold(f64::MAX, f64::min)
    }
    /// Every side it could stand on, the largest first.
    pub(crate) fn sides(&self) -> &[V3] {
        self.sides.get_or_init(|| {
            let pts: Vec<Vec3> = self
                .mesh
                .verts
                .iter()
                .map(|v| Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64))
                .collect();
            let hull = Mesh::from_solid(&Manifold::hull(&pts));
            let mut sides: Vec<(V3, f32)> = Vec::new();
            let mut seen: HashMap<[i32; 3], usize> = HashMap::new();
            for t in 0..hull.tris.len() {
                let raw = hull.face_normal(t);
                let (n, a) = (norm(raw), len(raw));
                if a < 1e-9 {
                    continue;
                }
                let at = *seen
                    .entry(n.map(|x| (x * 500.0).round() as i32))
                    .or_insert_with(|| {
                        sides.push((n, 0.0));
                        sides.len() - 1
                    });
                sides[at].1 += a;
            }
            sides.sort_by(|p, q| q.1.total_cmp(&p.1));
            sides.into_iter().map(|s| s.0).collect()
        })
    }
}

/// How much trouble it is to print with this side down: plastic hanging in the
/// air, a shaky stand, and height. Lower is better.
fn trouble(m: &Mesh, down: V3) -> f64 {
    let floor = m
        .verts
        .iter()
        .map(|v| dot(*v, down))
        .fold(f32::MIN, f32::max);
    let top = m
        .verts
        .iter()
        .map(|v| dot(*v, down))
        .fold(f32::MAX, f32::min);
    let (mut contact, mut hang) = (0.0f64, 0.0f64);
    for t in 0..m.tris.len() {
        let raw = m.face_normal(t);
        let l = len(raw);
        let lean = dot(raw, down) / l.max(1e-12);
        if lean < std::f32::consts::FRAC_1_SQRT_2 {
            continue;
        }
        let c = m.corners(t).map(|p| floor - dot(p, down));
        let area = l as f64 / 2.0;
        if lean > 0.99 && c.iter().all(|h| *h < 0.05) {
            contact += area;
        } else {
            let up = c.iter().sum::<f32>() as f64 / 3.0;
            hang += area * lean as f64 * (1.0 + up / 50.0);
        }
    }
    let high = (floor - top) as f64;
    let shaky = 1500.0 * (1.0 - contact / 25.0).max(0.0)
        + if high > 6.0 * contact.sqrt() {
            400.0
        } else {
            0.0
        };
    hang + shaky + high - 0.1 * contact
}

/// The best way up, how much trouble that is, and how much it is now.
pub fn best(b: &Body, now: &Turn) -> (Turn, f64, f64) {
    let under = |t: &Turn| [-t[2][0] as f32, -t[2][1] as f32, -t[2][2] as f32];
    let was = trouble(&b.mesh, under(now));
    let found = b.sides()[..b.sides().len().min(60)]
        .par_iter()
        .map(|s| (trouble(&b.mesh, *s), *s))
        .min_by(|p, q| p.0.total_cmp(&q.0));
    match found {
        // As good as a tie stays as it is.
        Some((c, side)) if c < was * 0.97 - 1.0 => (squared(b, downward(side)), c, was),
        _ => (*now, was, was),
    }
}

/// Spin about the upright axis so the piece lines up with the bed, when that
/// makes it take noticeably less room.
pub(crate) fn squared(b: &Body, t: Turn) -> Turn {
    let flat: Vec<Vec2> = b
        .mesh
        .verts
        .iter()
        .map(|v| {
            let p = apply(&t, *v);
            Vec2::new(p[0] as f64, p[1] as f64)
        })
        .collect();
    let ring = manifold_rust::cross_section::CrossSection::hull_points(&flat)
        .to_polygons()
        .into_iter()
        .next()
        .unwrap_or_default();
    let room = |angle: f64| {
        let (s, c) = angle.to_radians().sin_cos();
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &ring {
            for (k, v) in [p.x * c - p.y * s, p.x * s + p.y * c]
                .into_iter()
                .enumerate()
            {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
        (hi[0] - lo[0]) * (hi[1] - lo[1])
    };
    let (mut angle, mut area) = (0.0, room(0.0) * 0.98);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let edge = -(b.y - a.y).atan2(b.x - a.x).to_degrees();
        // The smallest turn that lays this edge along the bed.
        let edge = edge - (edge / 90.0).round() * 90.0;
        if room(edge) < area {
            (angle, area) = (edge, room(edge));
        }
    }
    tidy(times(&about(2, angle), &t))
}

// ---------------------------------------------------------------- the plate

/// A piece as it lies: turned, scaled, standing on z = 0 and centred on it.
pub struct Placed {
    pub body: usize,
    pub choice: Choice,
    pub mesh: Mesh,
    pub size: [f64; 3],
    /// Its middle in the model, before it was centred.
    mid: [f64; 3],
}

/// One copy on the bed, by its middle, measured from the front left corner.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Spot {
    /// Which of `Plate::pieces`.
    pub piece: usize,
    pub x: f64,
    pub y: f64,
    /// Turned a quarter to fit better.
    pub quarter: bool,
}

pub struct Plate {
    pub bodies: Arc<Vec<Body>>,
    pub plan: Plan,
    pub machine: Machine,
    /// The pieces that are printed at all.
    pub pieces: Vec<Placed>,
    pub spots: Vec<Spot>,
    /// Copies that found no room, for each of `pieces`.
    pub left: Vec<u32>,
    /// The largest scale at which each piece by itself fits the bed.
    pub fits_at: f64,
}

type Rect = [f64; 4]; // x0, y0, x1, y1

fn clear(a: &Rect, b: &Rect, gap: f64) -> bool {
    let e = gap - 1e-6;
    a[0] >= b[2] + e || b[0] >= a[2] + e || a[1] >= b[3] + e || b[1] >= a[3] + e
}

/// Rows from the front, each piece as far down and left as it goes.
fn pack(sizes: &[(usize, [f64; 2])], w: f64, h: f64) -> Vec<(usize, Rect, bool)> {
    let mut out: Vec<(usize, Rect, bool)> = Vec::new();
    // Once one copy finds no room, neither does the next one like it.
    let mut full: Vec<usize> = Vec::new();
    for &(id, s) in sizes {
        if full.contains(&id) {
            continue;
        }
        let mut spot: Option<(Rect, bool)> = None;
        for quarter in [false, true] {
            let [a, b] = if quarter { [s[1], s[0]] } else { s };
            if a > w + 1e-6 || b > h + 1e-6 {
                continue;
            }
            let mut xs: Vec<f64> = out.iter().map(|o| o.1[2] + GAP).chain([0.0]).collect();
            let mut ys: Vec<f64> = out.iter().map(|o| o.1[3] + GAP).chain([0.0]).collect();
            for v in [&mut xs, &mut ys] {
                v.sort_by(f64::total_cmp);
                v.dedup_by(|p, q| (*p - *q).abs() < 1e-6);
            }
            'find: for y in ys {
                for &x in &xs {
                    let r = [x, y, x + a, y + b];
                    if r[2] > w + 1e-6 || r[3] > h + 1e-6 {
                        continue;
                    }
                    if out.iter().all(|o| clear(&r, &o.1, GAP)) {
                        if spot.is_none_or(|s| r[3] < s.0[3] - 1e-6) {
                            spot = Some((r, quarter));
                        }
                        break 'find;
                    }
                }
            }
        }
        match spot {
            Some((r, quarter)) => out.push((id, r, quarter)),
            None => full.push(id),
        }
    }
    out
}

fn around(rects: impl Iterator<Item = Rect>) -> Rect {
    rects.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, r| {
        [
            a[0].min(r[0]),
            a[1].min(r[1]),
            a[2].max(r[2]),
            a[3].max(r[3]),
        ]
    })
}

impl Plate {
    pub fn new(bodies: Arc<Vec<Body>>, plan: &Plan, machine: &Machine) -> Plate {
        let mut plan = plan.clone();
        plan.scale = if plan.scale.is_finite() {
            plan.scale.clamp(0.01, 100.0)
        } else {
            1.0
        };
        let pieces: Vec<Placed> = bodies
            .par_iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let mut choice = plan.choice(b);
                choice.copies = choice.copies.min(MOST);
                (choice.copies > 0).then(|| place(i, b, choice, plan.scale))
            })
            .collect();
        let bed = machine.bed;
        let fits_at = pieces
            .iter()
            .map(|p| {
                let k = |a: f64, b: f64| {
                    ((bed[0] - 2.0 * EDGE) / a.max(1e-6)).min((bed[1] - 2.0 * EDGE) / b.max(1e-6))
                };
                let flat = k(p.size[0], p.size[1]).max(k(p.size[1], p.size[0]));
                plan.scale * flat.min(bed[2] / p.size[2].max(1e-6))
            })
            .fold(f64::MAX, f64::min);
        let mut plate = Plate {
            left: vec![0; pieces.len()],
            bodies,
            plan,
            machine: *machine,
            pieces,
            spots: Vec::new(),
            fits_at: if fits_at == f64::MAX { 1.0 } else { fits_at },
        };
        plate.spots = plate.as_drawn().unwrap_or_else(|| plate.packed());
        for (i, p) in plate.pieces.iter().enumerate() {
            let n = plate.spots.iter().filter(|s| s.piece == i).count() as u32;
            plate.left[i] = p.choice.copies - n;
        }
        plate
    }

    /// The turn on the spot, in degrees, that makes room for a piece too long
    /// for the bed the straight way.
    pub fn slanted(&self, i: usize) -> Option<f64> {
        let p = &self.pieces[i];
        let b = &self.bodies[p.body];
        if p.size[2] > self.machine.bed[2] {
            return None;
        }
        let flat: Vec<_> = (b.mesh.verts.iter())
            .map(|v| apply(&p.choice.turn, *v))
            .collect();
        let across = |deg: i32| {
            let (s, c) = (deg as f64).to_radians().sin_cos();
            let span = |x: f64, y: f64| {
                let (lo, hi) = flat
                    .iter()
                    .map(|v| v[0] as f64 * x + v[1] as f64 * y)
                    .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
                (hi - lo) * self.plan.scale
            };
            span(c, -s).max(span(s, c))
        };
        let deg = (1..180).min_by(|a, b| across(*a).total_cmp(&across(*b)))?;
        // Laid out for real, as some beds keep a corner free.
        let mut plan = Plan {
            scale: self.plan.scale,
            apart: self.plan.apart,
            ..Default::default()
        };
        for x in self.bodies.iter() {
            let copies = u32::from(x.key == b.key);
            let turn = times(&about(2, deg as f64), &p.choice.turn);
            plan.pieces.insert(x.key.clone(), Choice { copies, turn });
        }
        let then = Plate::new(self.bodies.clone(), &plan, &self.machine);
        (then.spots.len() == 1).then_some(deg as f64)
    }

    fn rect(&self, s: &Spot) -> Rect {
        let [w, d, _] = self.pieces[s.piece].size;
        let (w, d) = if s.quarter { (d, w) } else { (w, d) };
        [s.x - w / 2.0, s.y - d / 2.0, s.x + w / 2.0, s.y + d / 2.0]
    }

    /// Where the copies are on the bed, seen from above.
    pub fn rects(&self) -> Vec<Rect> {
        self.spots.iter().map(|s| self.rect(s)).collect()
    }

    /// The layout of the model itself, when it can be printed like that:
    /// everything stands on the same floor with room in between.
    fn as_drawn(&self) -> Option<Vec<Spot>> {
        let same = |p: &Placed| p.choice.copies == 1 && p.choice.turn == UPRIGHT;
        let floor = |p: &Placed| p.mid[2] - p.size[2] / 2.0;
        let first = self.pieces.first()?;
        if !self
            .pieces
            .iter()
            .all(|p| same(p) && (floor(p) - floor(first)).abs() < 0.02)
        {
            return None;
        }
        let spots: Vec<Spot> = (0..self.pieces.len())
            .map(|i| Spot {
                piece: i,
                x: self.pieces[i].mid[0],
                y: self.pieces[i].mid[1],
                quarter: false,
            })
            .collect();
        let r: Vec<Rect> = spots.iter().map(|s| self.rect(s)).collect();
        let apart = (0..r.len()).all(|a| (a + 1..r.len()).all(|b| clear(&r[a], &r[b], 2.0)));
        apart.then(|| self.settle(spots, EDGE)).flatten()
    }

    fn packed(&self) -> Vec<Spot> {
        let mut sizes: Vec<(usize, [f64; 2])> = self
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| p.size[2] <= self.machine.bed[2] + 1e-6)
            .flat_map(|(i, p)| vec![(i, [p.size[0], p.size[1]]); p.choice.copies as usize])
            .collect();
        // The big ones first; the small ones fill what is left.
        let area = |s: &[f64; 2]| s[0] * s[1];
        sizes.sort_by(|a, b| area(&b.1).total_cmp(&area(&a.1)).then(a.0.cmp(&b.0)));
        let [bw, bd, _] = self.machine.bed;
        let edge = if sizes.len() == 1 { 0.0 } else { EDGE };
        let (w, d) = (bw - 2.0 * edge, bd - 2.0 * edge);
        // A block about as wide as deep looks right and prints with less travel.
        let total: f64 = sizes
            .iter()
            .map(|s| area(&[s.1[0] + GAP, s.1[1] + GAP]))
            .sum();
        let mut wide = total.sqrt().min(w);
        let spots = loop {
            let got = pack(&sizes, wide, d);
            if wide >= w
                || (got.len() == sizes.len() && around(got.iter().map(|g| g.1))[3] <= wide * 1.3)
            {
                break got;
            }
            wide = (wide * 1.12).min(w);
        };
        let spots: Vec<Spot> = spots
            .into_iter()
            .map(|(piece, r, quarter)| Spot {
                piece,
                x: (r[0] + r[2]) / 2.0,
                y: (r[1] + r[3]) / 2.0,
                quarter,
            })
            .collect();
        if spots.is_empty() {
            return spots;
        }
        if let Some(s) = self.settle(spots.clone(), edge) {
            return s;
        }
        // Only the printer's own corner is in the way: do without what is on it.
        let mut spots = self.shift(spots, edge, 1.0, 1.0);
        let avoid = self.avoid();
        spots.retain(|s| clear(&self.rect(s), &avoid, 0.0));
        spots
    }

    fn avoid(&self) -> Rect {
        let [w, d] = self.machine.avoid;
        [-1.0, -1.0, w, d]
    }

    fn shift(&self, mut spots: Vec<Spot>, edge: f64, kx: f64, ky: f64) -> Vec<Spot> {
        let r = around(spots.iter().map(|s| self.rect(s)));
        let [bw, bd, _] = self.machine.bed;
        // 0 is the middle of the bed, 1 its back right corner.
        let to = |lo: f64, hi: f64, size: f64, k: f64| {
            (size - lo - hi) / 2.0 + k * ((size - (hi - lo)) / 2.0 - edge)
        };
        let (dx, dy) = (to(r[0], r[2], bw, kx), to(r[1], r[3], bd, ky));
        for s in &mut spots {
            s.x += dx;
            s.y += dy;
        }
        spots
    }

    /// In the middle of the bed, or clear of the corner the printer needs.
    fn settle(&self, spots: Vec<Spot>, edge: f64) -> Option<Vec<Spot>> {
        let r = around(spots.iter().map(|s| self.rect(s)));
        let [bw, bd, bh] = self.machine.bed;
        if r[2] - r[0] > bw - 2.0 * edge + 1e-6
            || r[3] - r[1] > bd - 2.0 * edge + 1e-6
            || self.pieces.iter().any(|p| p.size[2] > bh + 1e-6)
        {
            return None;
        }
        [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
            .into_iter()
            .map(|(x, y)| self.shift(spots.clone(), edge, x, y))
            .find(|s| s.iter().all(|s| clear(&self.rect(s), &self.avoid(), 0.0)))
    }

    /// The turn, scale and move of one copy, from the model to the bed.
    pub(crate) fn transform(&self, s: &Spot) -> (Turn, [f64; 3]) {
        let p = &self.pieces[s.piece];
        let q = if s.quarter { about(2, 90.0) } else { UPRIGHT };
        let t = times(&q, &p.choice.turn).map(|r| r.map(|v| v * self.plan.scale));
        let low = [p.mid[0], p.mid[1], p.mid[2] - p.size[2] / 2.0];
        let c = q.map(|r| r[0] * low[0] + r[1] * low[1] + r[2] * low[2]);
        (t, [s.x - c[0], s.y - c[1], -c[2]])
    }

    /// Everything on the bed as one solid, in the bed's own millimetres.
    pub fn solid(&self) -> Manifold {
        let all: Vec<Manifold> = self
            .spots
            .par_iter()
            .map(|s| {
                let (t, m) = self.transform(s);
                let col = |k: usize| Vec3::new(t[0][k], t[1][k], t[2][k]);
                self.bodies[self.pieces[s.piece].body]
                    .solid
                    .transform(&Mat3x4::from_cols(
                        col(0),
                        col(1),
                        col(2),
                        Vec3::new(m[0], m[1], m[2]),
                    ))
            })
            .collect();
        match all.len() {
            1 => all.into_iter().next().unwrap(),
            _ => Manifold::compose(&all),
        }
    }

    /// The millimetres of one copy, for files.
    fn on_bed(&self, s: &Spot, m: &Mesh) -> Mesh {
        let (t, d) = self.transform(s);
        Mesh {
            verts: m
                .verts
                .iter()
                .map(|v| {
                    let p = v.map(f64::from);
                    [0, 1, 2]
                        .map(|k| (t[k][0] * p[0] + t[k][1] * p[1] + t[k][2] * p[2] + d[k]) as f32)
                })
                .collect(),
            tris: m.tris.clone(),
        }
    }

    pub fn stl(&self) -> Vec<u8> {
        let mut all = Mesh::default();
        for s in &self.spots {
            let m = self.on_bed(s, &self.bodies[self.pieces[s.piece].body].mesh);
            let n = all.verts.len() as u32;
            all.verts.extend(m.verts);
            all.tris.extend(m.tris.iter().map(|t| t.map(|i| i + n)));
        }
        export::stl(&all)
    }

    pub fn threemf(&self) -> Vec<u8> {
        let items: Vec<Item> = self
            .spots
            .iter()
            .map(|s| Item {
                object: s.piece,
                place: self.transform(s),
            })
            .collect();
        let objects: Vec<_> = self
            .pieces
            .iter()
            .map(|p| &self.bodies[p.body])
            .map(|b| (b.name.as_str(), &b.parts[..]))
            .collect();
        export::threemf_of(&objects, &items)
    }

    /// Whether every copy asked for is on the bed.
    pub fn complete(&self) -> bool {
        !self.spots.is_empty() && self.left.iter().all(|n| *n == 0)
    }
}

fn place(body: usize, b: &Body, choice: Choice, scale: f64) -> Placed {
    let t = choice.turn.map(|r| r.map(|v| v * scale));
    let mut mesh = Mesh {
        verts: b.mesh.verts.iter().map(|v| apply(&t, *v)).collect(),
        tris: b.mesh.tris.clone(),
    };
    let (lo, hi) = mesh.bounds();
    let mid = [0, 1, 2].map(|k| (lo[k] as f64 + hi[k] as f64) / 2.0);
    let base = [mid[0] as f32, mid[1] as f32, lo[2]];
    for v in &mut mesh.verts {
        *v = sub(*v, base);
    }
    Placed {
        body,
        choice,
        mesh,
        size: [0, 1, 2].map(|k| (hi[k] - lo[k]) as f64),
        mid,
    }
}

impl Placed {
    /// A place in the model, where it is on the piece as it lies.
    pub(crate) fn placed(&self, p: [f64; 3], scale: f64) -> [f64; 3] {
        let base = [self.mid[0], self.mid[1], self.mid[2] - self.size[2] / 2.0];
        let t = &self.choice.turn;
        [0, 1, 2].map(|i| (0..3).map(|j| t[i][j] * p[j]).sum::<f64>() * scale - base[i])
    }
    /// And the other way about.
    pub(crate) fn unplaced(&self, p: [f64; 3], scale: f64) -> [f64; 3] {
        let base = [self.mid[0], self.mid[1], self.mid[2] - self.size[2] / 2.0];
        let q = [0, 1, 2].map(|i| (p[i] + base[i]) / scale);
        [0, 1, 2].map(|j| (0..3).map(|i| self.choice.turn[i][j] * q[i]).sum())
    }
    /// One of its parts, turned and centred like the whole.
    pub fn part(&self, m: &Mesh, scale: f64) -> Mesh {
        let t = self.choice.turn.map(|r| r.map(|v| v * scale));
        let base = [
            self.mid[0] as f32,
            self.mid[1] as f32,
            (self.mid[2] - self.size[2] / 2.0) as f32,
        ];
        Mesh {
            verts: m.verts.iter().map(|v| sub(apply(&t, *v), base)).collect(),
            tris: m.tris.clone(),
        }
    }
    /// The solid like `mesh`, for looking at its layers.
    pub fn solid(&self, b: &Body, scale: f64) -> Manifold {
        let t = self.choice.turn.map(|r| r.map(|v| v * scale));
        let col = |k: usize| Vec3::new(t[0][k], t[1][k], t[2][k]);
        b.solid.transform(&Mat3x4::from_cols(
            col(0),
            col(1),
            col(2),
            Vec3::new(-self.mid[0], -self.mid[1], self.size[2] / 2.0 - self.mid[2]),
        ))
    }
}
