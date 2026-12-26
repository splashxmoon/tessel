//! The modelling language: Rhai scripts with solid-geometry functions.
//! Scripts are sandboxed (no files, no network) and limited in run time.
use crate::exact::{Body, Step, flat::Flat, flat::Op, flat::Pen};
use crate::faces::{self, cross, dot, size, unit};
use crate::files::{self, Curves};
use crate::goals::{self, Goal};
use crate::live;
use crate::mesh::{Mesh, facets};
use crate::motion::{self, Drive, Kind, Start};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Mat3x4, Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::polygon::triangulate;
use manifold_rust::types::{Box as Bounds, Error, MeshGL, OpType};
use rhai::{Array, Dynamic, Engine, EvalAltResult, Map, Position, Scope};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "sketch/lang.rs"]
pub mod drawn;
#[path = "features.rs"]
pub mod features;
#[path = "frame/lang.rs"]
mod framed;
#[path = "kit.rs"]
mod kit;
#[path = "sheet/lang.rs"]
mod sheeted;
use crate::sheet::kept;
#[path = "board/physical/script.rs"]
mod boarded;
#[path = "kit/words.rs"]
pub mod words;

thread_local! {
    /// What a script should hear about without being stopped for it.
    static NOTES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}
pub(crate) fn note(s: impl Into<String>) {
    let s = format!("Careful: {}", s.into());
    NOTES.with_borrow_mut(|n| {
        if n.len() < 20 && !n.contains(&s) {
            n.push(s);
        }
    });
}

/// What the language offers. Shown in the app's help and given to agents.
pub const LANGUAGE: &str = include_str!("language.md");
pub const DEFAULT_COLOR: [u8; 3] = [122, 162, 214];
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// A solid, and the marked pieces of the script that went into it.
#[derive(Clone)]
pub struct Solid(
    pub Arc<Manifold>,
    Arc<Vec<Piece>>,
    /// The imported part it still is, if it was only moved, turned or sized.
    Option<Arc<Curves>>,
    /// How to make it with true curves, or the step that can't be followed.
    Body,
    /// The catalogue item it still is, if it was only moved or turned.
    Option<Arc<words::Stock>>,
);

/// One marked piece of a script where it ended up in the model.
#[derive(Clone)]
pub struct Piece {
    /// The mark in the script, and the one around it.
    pub id: i64,
    pub within: Option<i64>,
    /// Whether it takes material away rather than adds it.
    pub cut: bool,
    pub shape: Arc<Manifold>,
    /// From where it is written to the model: turned by `lin`, then moved.
    pub lin: Turn,
    pub at: [f64; 3],
}
pub type Turn = [[f64; 3]; 3];
const HERE: Vec3 = Vec3 {
    x: 0.0,
    y: 0.0,
    z: 0.0,
};
const STILL: Turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// Lists far beyond this would only slow the view down.
const MOST_PIECES: usize = 3000;

impl Solid {
    /// The same change made to the solid and to every piece in it.
    fn place(&self, lin: Turn, d: Vec3, f: impl Fn(&Manifold) -> Manifold) -> Res<Solid> {
        let pieces = self.1.iter().map(|p| Piece {
            shape: Arc::new(f(&p.shape)),
            lin: turn(lin, p.lin),
            at: [0, 1, 2]
                .map(|r| (0..3).map(|k| lin[r][k] * p.at[k]).sum::<f64>() + [d.x, d.y, d.z][r]),
            ..p.clone()
        });
        let curves = self.2.as_ref();
        let curves = curves.map(|c| Arc::new(c.placed(lin, [d.x, d.y, d.z])));
        let out = Solid(
            solid(f(&self.0))?.0,
            Arc::new(pieces.collect()),
            curves,
            self.3.placed(lin, [d.x, d.y, d.z]),
            self.4.as_ref().and_then(|s| s.placed(lin, d)),
        );
        kept::placed(&self.0, &out.0, lin, [d.x, d.y, d.z]);
        Ok(out)
    }
    /// A solid made from this one, its pieces still where they were.
    fn keeps(&self, m: Manifold) -> Res<Solid> {
        let out = Solid(solid(m)?.0, self.1.clone(), None, Body::default(), None);
        kept::changed(&self.0, &out.0);
        Ok(out)
    }
    fn with(&self, other: &Solid, op: OpType) -> Res<Solid> {
        let body = match op {
            OpType::Add => Body::join([self.3.clone(), other.3.clone()]),
            OpType::Subtract => self.3.cut(&other.3),
            OpType::Intersect => self.3.common(&other.3),
        };
        let out = solid(self.0.boolean(&other.0, op))?.known(body);
        match op {
            OpType::Subtract => kept::cut(&self.0, &other.0, &out.0),
            OpType::Intersect => kept::changed(&self.0, &out.0),
            OpType::Add => {}
        }
        if self.1.is_empty() && other.1.is_empty() {
            return Ok(out);
        }
        let flip = matches!(op, OpType::Subtract);
        let theirs = other.1.iter().map(|p| Piece {
            cut: p.cut != flip,
            ..p.clone()
        });
        let all = self.1.iter().cloned().chain(theirs).take(MOST_PIECES);
        Ok(Solid(out.0, Arc::new(all.collect()), None, out.3, None))
    }
    /// The same solid with the recipe for its exact shape.
    fn known(mut self, b: Body) -> Solid {
        self.3 = b;
        self
    }
    /// A solid of the app's own making, whose mesh can't fail.
    fn made(m: Manifold, b: Body) -> Solid {
        Solid(Arc::new(m), Arc::default(), None, b, None)
    }
    /// The same solid, its exact shape lost at this step.
    fn lost(self, why: &str) -> Solid {
        self.known(Body::lost(why))
    }
}
fn turn(a: Turn, b: Turn) -> Turn {
    [0, 1, 2].map(|r| [0, 1, 2].map(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}
/// About x, then y, then z, in degrees, as rotate() does.
fn turning(x: f64, y: f64, z: f64) -> Turn {
    let [(a, b), (c, d), (e, f)] = [x, y, z].map(|v| {
        let (s, c) = v.to_radians().sin_cos();
        (s, c)
    });
    turn(
        [[f, -e, 0.0], [e, f, 0.0], [0.0, 0.0, 1.0]],
        turn(
            [[d, 0.0, c], [0.0, 1.0, 0.0], [-c, 0.0, d]],
            [[1.0, 0.0, 0.0], [0.0, b, -a], [0.0, a, b]],
        ),
    )
}
fn sizing(v: Vec3) -> Turn {
    [[v.x, 0.0, 0.0], [0.0, v.y, 0.0], [0.0, 0.0, v.z]]
}
#[derive(Clone)]
/// An outline, and for a drawn one where it lies.
pub struct Sketch(
    Arc<CrossSection>,
    Option<Arc<drawn::Drawn>>,
    /// The same outline in true lines, arcs and curves.
    Flat,
);

impl Sketch {
    /// With its true outline, which has to cover as much as the drawn one.
    fn known(mut self, f: Flat) -> Sketch {
        self.2 = f.beside(self.0.area());
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub whole: bool,
}

#[derive(Clone)]
pub struct Part {
    pub name: String,
    pub color: [u8; 3],
    /// Bought or only there to check a fit: seen and measured, never printed.
    pub aid: bool,
    /// What it is made of, from made_of(); empty for the material chosen for printing.
    pub material: String,
    pub mesh: Mesh,
}

/// A finished model: its parts for display and one merged solid for work.
#[derive(Clone)]
pub struct Model {
    pub parts: Vec<Part>,
    /// Each part as the kernel has it, in the same order.
    pub solids: Vec<Arc<Manifold>>,
    /// The imported part that each part still is, in the same order.
    pub curves: Vec<Option<Arc<Curves>>>,
    /// How to make each part with true curves, in the same order.
    pub bodies: Vec<Body>,
    pub solid: Arc<Manifold>,
    pub mesh: Mesh,
    pub params: Vec<Param>,
    pub log: Vec<String>,
    /// How the parts move, when the script says so.
    pub motion: Option<motion::Setup>,
    /// What the design must do, from goal().
    pub goals: Vec<Goal>,
    /// References, configurations, mates, and whether it was rolled back.
    pub extra: features::Extra,
}

type Res<T> = Result<T, Box<EvalAltResult>>;
fn err<T>(msg: impl Into<String>) -> Res<T> {
    let msg: String = msg.into();
    Err(EvalAltResult::ErrorRuntime(msg.into(), Position::NONE).into())
}

fn num(d: &Dynamic) -> Res<f64> {
    let v = match (d.as_float(), d.as_int()) {
        (Ok(f), _) => f,
        (_, Ok(i)) => i as f64,
        _ => return err(format!("expected a number, got {}", d.type_name())),
    };
    if v.is_finite() {
        Ok(v)
    } else {
        err("a size came out as infinite or not a number")
    }
}
fn pos(d: &Dynamic, what: &str) -> Res<f64> {
    let v = num(d)?;
    if v > 0.0 {
        Ok(v)
    } else {
        err(format!("{what} must be above zero (got {v})"))
    }
}

/// A count, written as 4 or as 4.0.
fn whole(d: &Dynamic) -> Res<i64> {
    let v = num(d)?;
    if v.fract().abs() < 1e-9 {
        Ok(v as i64)
    } else {
        err(format!("expected a whole number, got {v}"))
    }
}

const FARTHEST: f64 = 1e7;
fn solid(m: Manifold) -> Res<Solid> {
    if m.status() != Error::NoError {
        return err(format!(
            "that shape is not a valid solid ({:?})",
            m.status()
        ));
    }
    // Past this a view, a print and a test can no longer tell a millimetre.
    let b = m.bounding_box();
    let off = |v: f64| !v.is_finite() || v.abs() > FARTHEST;
    let far = [b.min, b.max]
        .iter()
        .any(|p| off(p.x) || off(p.y) || off(p.z));
    if far && !m.is_empty() {
        return err(
            "this reaches more than 10 km from the origin, which is too far to work with; check its sizes and moves",
        );
    }
    Ok(Solid(
        Arc::new(m),
        Arc::default(),
        None,
        Body::default(),
        None,
    ))
}
fn sketch(c: CrossSection) -> Sketch {
    Sketch(
        Arc::new(c),
        None,
        Flat::lost("a sketch drawn only as a mesh"),
    )
}
/// A changed outline that still lies where the first one did.
fn alike(s: &Sketch, c: CrossSection) -> Sketch {
    let lost = Flat::lost("a change to a sketch");
    Sketch(Arc::new(c), s.1.clone(), lost)
}
fn boxed(x: f64, y: f64, z: f64) -> Manifold {
    Manifold::cube(Vec3::new(x, y, z), false).translate(Vec3::new(-x / 2.0, -y / 2.0, 0.0))
}
fn block(x: f64, y: f64, z: f64) -> Res<Solid> {
    Ok(solid(boxed(x, y, z))?.known(Body::of(Step::Block([x, y, z]))))
}
/// A rectangle with round corners, which are as large as will fit.
fn rounded(w: f64, h: f64, r: f64) -> Sketch {
    let most = r.min(w / 2.0).min(h / 2.0);
    sketch(rounded_mesh(w, h, r)).known(Flat::rounded_rect(w, h, most))
}
fn rounded_mesh(w: f64, h: f64, r: f64) -> CrossSection {
    if r < 0.0 || r > w.min(h) / 2.0 + 1e-6 {
        note(format!(
            "a corner radius of {} does not fit {} x {}, so another was used",
            short(r),
            short(w),
            short(h)
        ));
    }
    let r = r.min(w / 2.0 - 1e-3).min(h / 2.0 - 1e-3);
    if r <= 0.0 {
        return CrossSection::square_vec2(Vec2::new(w, h), true);
    }
    let c = CrossSection::circle(r, facets(r));
    let (x, y) = (w / 2.0 - r, h / 2.0 - r);
    CrossSection::hull_cross_sections(
        &[(x, y), (-x, y), (x, -y), (-x, -y)].map(|(a, b)| c.translate(Vec2::new(a, b))),
    )
}
fn extrude(s: &Sketch, h: f64, twist: f64, top: f64) -> Res<Solid> {
    if s.0.is_empty() {
        return err("cannot extrude an empty sketch");
    }
    let steps = if twist == 0.0 {
        0
    } else {
        (twist.abs() / 6.0).ceil().min(2000.0) as i32
    };
    let up = Manifold::extrude(
        &s.0.to_polygons(),
        h.abs(),
        steps,
        twist,
        Vec2::new(top, top),
    );
    // Below zero it goes the other way, into the face it was drawn on.
    let up = if h < 0.0 {
        up.translate(Vec3::new(0.0, 0.0, h))
    } else {
        up
    };
    drawn::stood(s, solid(up)?.known(Body::extrude(&s.2, h, twist, top)))
}
fn tall(h: &Dynamic) -> Res<f64> {
    match num(h)? {
        0.0 => err("extrude height must not be zero"),
        h => Ok(h),
    }
}
/// Joins a list into one solid. A hull made so has to be marked `lost`.
fn gather(list: Array, f: impl Fn(&[Manifold]) -> Manifold) -> Res<Solid> {
    let list = list
        .into_iter()
        .map(|d| match d.try_cast::<Solid>() {
            Some(s) => Ok(s),
            None => err("the list must contain only solids"),
        })
        .collect::<Res<Vec<Solid>>>()?;
    let all: Vec<Manifold> = list.iter().map(|s| (*s.0).clone()).collect();
    let body = Body::join(list.iter().map(|s| s.3.clone()));
    let pieces = list.iter().flat_map(|s| s.1.iter().cloned());
    Ok(Solid(
        solid(f(&all))?.0,
        Arc::new(pieces.take(MOST_PIECES).collect()),
        None,
        body,
        None,
    ))
}
/// Many solids as one. Those that never meet cost nothing to join.
pub(crate) fn side_by_side(l: &[Manifold]) -> Manifold {
    crate::assembly::whole::together(l, &AtomicBool::new(false))
}
/// Copies of a solid, each put somewhere else, joined into one.
fn copies(s: &Solid, n: i64, at: impl Fn(f64) -> (Turn, Vec3)) -> Res<Solid> {
    if !(1..=2000).contains(&n) {
        return err("that takes 1 to 2000 copies");
    }
    let mut all = Array::new();
    for i in 0..n {
        let (t, d) = at(i as f64);
        let m = matrix(t, d);
        all.push(Dynamic::from(s.place(t, d, |x| x.transform(&m))?));
    }
    gather(all, side_by_side)
}
fn matrix(t: Turn, d: Vec3) -> Mat3x4 {
    let col = |c: usize| Vec3::new(t[0][c], t[1][c], t[2][c]);
    Mat3x4 {
        x: col(0),
        y: col(1),
        z: col(2),
        w: d,
    }
}

/// Skin between rings of equally many points, closed by flat ends. With no
/// ends the last ring runs on into the first.
fn skin(rings: &[Vec<Vec3>], first: &[Vec2], last: &[Vec2]) -> Res<Solid> {
    let n = rings[0].len();
    let cap = |end: &[Vec2]| triangulate(&vec![end.to_vec()], -1.0, true);
    let caps = [cap(first), cap(last)];
    if !first.is_empty() && caps.iter().any(|c| c.is_empty()) {
        return err("the end of that shape could not be closed");
    }
    let mut mesh = MeshGL {
        num_prop: 3,
        ..Default::default()
    };
    mesh.vert_properties = rings
        .iter()
        .flatten()
        .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let end = ((rings.len() - 1) * n) as u32;
    for t in &caps[0] {
        mesh.tri_verts.extend([t.z as u32, t.y as u32, t.x as u32]);
    }
    for t in &caps[1] {
        mesh.tri_verts
            .extend([end + t.x as u32, end + t.y as u32, end + t.z as u32]);
    }
    let around = rings.len() - usize::from(!first.is_empty());
    for r in 0..around {
        let next = (r + 1) % rings.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b) = ((r * n + i) as u32, (r * n + j) as u32);
            let (c, d) = ((next * n + i) as u32, (next * n + j) as u32);
            mesh.tri_verts.extend([a, b, d, a, d, c]);
        }
    }
    solid(Manifold::from_mesh_gl(&mesh))
}
fn outline(s: &Sketch, what: &str) -> Res<Vec<Vec2>> {
    let mut p = s.0.to_polygons();
    if p.len() != 1 {
        return err(format!(
            "{what} needs sketches with one outline and no holes; cut the hole afterwards"
        ));
    }
    Ok(p.remove(0))
}

/// How much each of four points in a row weighs on the curve between the
/// middle two (Catmull-Rom).
fn weights(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    ]
}

/// Straight legs with true bends between them: places and the way to go.
fn bent(path: &[Vec3], r: f64) -> Res<Vec<(Vec3, Vec3)>> {
    let last = path.len() - 1;
    let mut line = vec![(path[0], unit(path[1] - path[0]))];
    let mut used = 0.0;
    for i in 1..last {
        let (a, b) = (unit(path[i] - path[i - 1]), unit(path[i + 1] - path[i]));
        let turn = dot(a, b).clamp(-1.0, 1.0).acos();
        if turn < 1e-6 {
            used = 0.0;
            continue;
        }
        let back = r * (turn / 2.0).tan();
        if turn > 3.1 || back + used > size(path[i] - path[i - 1]) + 1e-9 {
            return err(format!(
                "a bend of radius {} does not fit at point {} of that path",
                short(r),
                i + 1
            ));
        }
        used = back;
        let side = unit(b - a * dot(a, b));
        let from = path[i] - a * back;
        let steps = (turn.to_degrees() / 5.0).ceil() as i32;
        for k in 0..=steps {
            let (s, c) = (turn * f64::from(k) / f64::from(steps)).sin_cos();
            line.push((
                from + a * (r * s) + side * (r * (1.0 - c)),
                a * c + side * s,
            ));
        }
    }
    if used > size(path[last] - path[last - 1]) + 1e-9 {
        return err(format!(
            "a bend of radius {} does not fit before the end of that path",
            short(r)
        ));
    }
    line.push((path[last], unit(path[last] - path[last - 1])));
    line.dedup_by(|b, a| size(b.0 - a.0) < 1e-6);
    Ok(line)
}

/// Carry a sketch along a smooth curve through the points, or along straight
/// legs with bends of radius `bend`.
fn sweep(s: &Sketch, path: &[Vec3], bend: Option<f64>) -> Res<Solid> {
    let mut path: Vec<Vec3> = path
        .iter()
        .enumerate()
        .filter(|(i, p)| *i == 0 || size(**p - path[i - 1]) > 1e-6)
        .map(|(_, p)| *p)
        .collect();
    if path.len() < 2 {
        return err("sweep() needs a path of at least two different points");
    }
    // Back where it began: a ring without ends.
    let ring = bend.is_none() && path.len() > 3 && size(path[0] - path[path.len() - 1]) < 1e-6;
    if ring {
        path.pop();
    }
    let mut along: Vec<[f64; 3]> = path.iter().map(|p| [p.x, p.y, p.z]).collect();
    if ring {
        along.push(along[0]);
    }
    let body = Body::sweep(&s.2, along, bend);
    let shape = s.0.to_polygons();
    let reach = shape
        .iter()
        .flatten()
        .map(|p| p.x.hypot(p.y))
        .fold(0.0, f64::max);
    let line: Vec<(Vec3, Vec3)> = if let Some(r) = bend {
        if r < reach {
            return err(format!(
                "a bend of radius {} is tighter than the sketch, which reaches {} from its middle",
                short(r),
                short(reach)
            ));
        }
        bent(&path, r)?
    } else {
        let n = path.len();
        let at = |i: isize| -> Vec3 {
            if ring {
                path[i.rem_euclid(n as isize) as usize]
            } else if i < 0 {
                path[0] * 2.0 - path[1]
            } else {
                path.get(i as usize)
                    .copied()
                    .unwrap_or(path[n - 1] * 2.0 - path[n - 2])
            }
        };
        let mut line = vec![path[0]];
        let steps = if n == 2 { 1 } else { 16 };
        for i in 0..(if ring { n } else { n - 1 }) as isize {
            let near = [i - 1, i, i + 1, i + 2].map(at);
            for k in 1..=steps {
                let w = weights(f64::from(k) / f64::from(steps));
                line.push(near[0] * w[0] + near[1] * w[1] + near[2] * w[2] + near[3] * w[3]);
            }
        }
        if ring {
            line.pop();
        }
        let m = line.len();
        (0..m)
            .map(|i| {
                let (a, b) = if ring {
                    ((i + m - 1) % m, (i + 1) % m)
                } else {
                    (i.saturating_sub(1), (i + 1).min(m - 1))
                };
                (line[i], unit(line[b] - line[a]))
            })
            .collect()
    };
    let mut up = if line[0].1.z.abs() > 0.99 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let mut frames = Vec::new();
    let around = line.len() + usize::from(ring);
    for i in 0..around {
        let (p, t) = line[i % line.len()];
        let right = unit(cross(up, t));
        up = cross(t, right);
        frames.push((p, right, up));
        if i > 0 {
            let (q, before) = line[i - 1];
            let turn = dot(before, t).clamp(-1.0, 1.0).acos();
            if turn * reach > size(p - q) * 1.02 + 1e-9 {
                let most = (1..around).map(|i| {
                    let ((q, a), (p, b)) = (line[i - 1], line[i % line.len()]);
                    size(p - q) * 1.02 / dot(a, b).clamp(-1.0, 1.0).acos().max(1e-9)
                });
                let most = (most.fold(f64::INFINITY, f64::min) * 100.0).floor() / 100.0;
                return err(format!(
                    "that path bends too sharply: the sketch may reach {} mm from it, not {}. Use a smaller sketch or a gentler path",
                    short(most),
                    short(reach)
                ));
            }
        }
    }
    if ring {
        // Carried all round, the sketch comes back a little turned; share that out.
        let (_, r1, u1) = frames[frames.len() - 1];
        let (_, r0, _) = frames[0];
        let off = dot(r0, u1).atan2(dot(r0, r1));
        frames.pop();
        let n = frames.len() as f64;
        for (i, f) in frames.iter_mut().enumerate() {
            let (s, c) = (off * i as f64 / n).sin_cos();
            (f.1, f.2) = (f.1 * c + f.2 * s, f.2 * c - f.1 * s);
        }
    }
    let mut parts = Vec::new();
    for hole in [false, true] {
        for line in &shape {
            let area: f64 = (0..line.len())
                .map(|i| {
                    line[i].x * line[(i + 1) % line.len()].y
                        - line[(i + 1) % line.len()].x * line[i].y
                })
                .sum();
            if (area < 0.0) != hole {
                continue;
            }
            let mut end = line.clone();
            if hole {
                end.reverse();
            }
            let rings: Vec<Vec<Vec3>> = frames
                .iter()
                .map(|(p, r, u)| end.iter().map(|q| *p + *r * q.x + *u * q.y).collect())
                .collect();
            let ends: &[Vec2] = if ring { &[] } else { &end };
            parts.push((hole, skin(&rings, ends, ends)?));
        }
    }
    let mut out = Manifold::empty();
    for (hole, p) in parts {
        out = out.boolean(&p.0, if hole { OpType::Subtract } else { OpType::Add });
    }
    Ok(solid(out)?.known(body))
}

/// The same number of points on every outline, each lying where the skin
/// should join it to the next outline.
fn matched(lines: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
    let far = |a: Vec2, b: Vec2| (a.x - b.x).hypot(a.y - b.y);
    let middle = |p: &[Vec2]| {
        let (mut c, mut all) = (Vec2::new(0.0, 0.0), 0.0);
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            c += (a + b) * (0.5 * far(a, b));
            all += far(a, b);
        }
        c * (1.0 / all)
    };
    let sharp = |p: &[Vec2]| -> Vec<usize> {
        let n = p.len();
        (0..n)
            .filter(|i| {
                let (a, b, c) = (p[(i + n - 1) % n], p[*i], p[(i + 1) % n]);
                let (u, v) = (b - a, c - b);
                (u.x * v.y - u.y * v.x).atan2(u.x * v.x + u.y * v.y).abs() > 0.4
            })
            .collect()
    };
    // Where all have the same corners, corner goes to corner, turned the way
    // that moves them least; else they all start on their +x side.
    let corners: Vec<Vec<usize>> = lines.iter().map(|p| sharp(p)).collect();
    let k = corners[0].len();
    let same = k > 0 && corners.iter().all(|c| c.len() == k);
    let mut legs: Vec<Vec<Vec<Vec2>>> = Vec::new();
    let mut before: Option<Vec<Vec2>> = None;
    for (p, c) in lines.iter().zip(&corners) {
        let (n, mid) = (p.len(), middle(p));
        if !same {
            let mut start = (0, p[0], f64::MIN);
            for i in 0..n {
                let (a, b) = (p[i], p[(i + 1) % n]);
                if (a.y <= mid.y) != (b.y <= mid.y) {
                    let q = a + (b - a) * ((mid.y - a.y) / (b.y - a.y));
                    if q.x > start.2 {
                        start = (i + 1, q, q.x);
                    }
                }
            }
            let mut walk = vec![start.1];
            walk.extend((0..n).map(|k| p[(start.0 + k) % n]));
            walk.push(start.1);
            legs.push(vec![walk]);
            continue;
        }
        let at: Vec<Vec2> = c.iter().map(|i| p[*i] - mid).collect();
        let turn = before.as_ref().map_or(0, |b: &Vec<Vec2>| {
            // Squared, so a turned outline is not matched with neighbours swapped.
            let cost = |t: usize| {
                (0..k)
                    .map(|i| far(at[(i + t) % k], b[i]).powi(2))
                    .sum::<f64>()
            };
            (0..k)
                .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
                .unwrap_or(0)
        });
        before = Some((0..k).map(|i| at[(i + turn) % k]).collect());
        let leg = |i: usize| {
            let (a, b) = (c[(i + turn) % k], c[(i + turn + 1) % k]);
            let steps = (b + n - a - 1) % n + 1;
            (0..=steps).map(|j| p[(a + j) % n]).collect()
        };
        legs.push((0..k).map(leg).collect());
    }
    let along = |w: &[Vec2]| -> Vec<f64> {
        let mut at = vec![0.0];
        for s in w.windows(2) {
            at.push(at[at.len() - 1] + far(s[0], s[1]));
        }
        let all = at[at.len() - 1].max(1e-12);
        at.iter().map(|v| v / all).collect()
    };
    let mut out = vec![Vec::new(); lines.len()];
    for i in 0..legs[0].len() {
        // Every corner any outline has along this leg, and enough between
        // them for the skin to bend.
        let least = (120 / legs[0].len()).max(8);
        let marks: Vec<Vec<f64>> = legs.iter().map(|l| along(&l[i])).collect();
        let mut at: Vec<(f64, bool)> = marks.iter().flatten().map(|t| (*t, true)).collect();
        at.extend((0..least).map(|j| (j as f64 / least as f64, false)));
        at.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut keep: Vec<(f64, bool)> = Vec::new();
        for m in at {
            match keep.last() {
                Some(l) if m.0 - l.0 < 1e-7 => {}
                Some(l) if m.0 - l.0 < 2e-3 && !m.1 => {}
                Some(l) if m.0 - l.0 < 2e-3 && !l.1 => *keep.last_mut().unwrap() = m,
                _ => keep.push(m),
            }
        }
        while keep.last().is_some_and(|l| l.0 > 1.0 - 1e-7) {
            keep.pop();
        }
        for ((l, m), o) in legs.iter().zip(&marks).zip(&mut out) {
            let w = &l[i];
            o.extend(keep.iter().map(|(t, _)| {
                let j = m.partition_point(|v| v <= t).clamp(1, m.len() - 1);
                w[j - 1] + (w[j] - w[j - 1]) * ((t - m[j - 1]) / (m[j] - m[j - 1]).max(1e-12))
            }));
        }
    }
    out
}

/// A solid that changes from one sketch to the next on its way up.
fn loft(list: Vec<(f64, Sketch)>) -> Res<Solid> {
    if list.len() < 2 {
        return err("loft() needs at least two sketches");
    }
    if list.windows(2).any(|w| w[1].0 <= w[0].0) {
        return err("loft() needs heights that go up");
    }
    let mut lines = Vec::new();
    for (_, s) in &list {
        lines.push(outline(s, "loft()")?);
    }
    let rings: Vec<(f64, Vec<Vec2>)> = list.iter().map(|l| l.0).zip(matched(&lines)).collect();
    // Both ends are closed with the first outline's order, so each is cut to its own outline.
    let up: Vec<Vec<Vec3>> = rings
        .iter()
        .map(|(z, r)| r.iter().map(|p| Vec3::new(p.x, p.y, *z)).collect())
        .collect();
    let mut out = Manifold::empty();
    for k in 0..up.len() - 1 {
        out = out.boolean(
            &slab(&up[k], &rings[k].1, &up[k + 1], &rings[k + 1].1)?.0,
            OpType::Add,
        );
    }
    let body = Body::loft(
        &list
            .iter()
            .map(|(z, s)| (*z, s.2.clone()))
            .collect::<Vec<_>>(),
    );
    drawn::stood(&list[0].1, solid(out)?.known(body))
}
/// One storey of a loft.
fn slab(low: &[Vec3], a: &[Vec2], high: &[Vec3], b: &[Vec2]) -> Res<Solid> {
    let (n, mut mesh) = (
        low.len() as u32,
        MeshGL {
            num_prop: 3,
            ..Default::default()
        },
    );
    mesh.vert_properties = low
        .iter()
        .chain(high)
        .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    for t in triangulate(&vec![a.to_vec()], -1.0, true) {
        mesh.tri_verts.extend([t.z as u32, t.y as u32, t.x as u32]);
    }
    for t in triangulate(&vec![b.to_vec()], -1.0, true) {
        mesh.tri_verts
            .extend([n + t.x as u32, n + t.y as u32, n + t.z as u32]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.tri_verts.extend([i, j, n + j, i, n + j, n + i]);
    }
    solid(Manifold::from_mesh_gl(&mesh))
}

/// Hollow a solid out, leaving walls of the given thickness, closed all round.
fn shell(s: &Solid, wall: f64) -> Res<Solid> {
    if s.0.num_tri() > 3000 {
        return err(
            "that solid has too much detail for shell(): hollow it before adding holes, threads or rounded edges, or subtract a smaller copy of it",
        );
    }
    let ball = Manifold::sphere(wall, 12);
    let inside = s.0.minkowski_difference(&ball);
    if inside.is_empty() {
        return err("those walls fill the whole solid: use a thinner wall");
    }
    let body = Body::of(Step::Shell(s.3.clone(), wall, Vec::new()));
    Ok(s.keeps(s.0.boolean(&inside, OpType::Subtract))?.known(body))
}

/// Letters as a sketch, `size` being the height of a capital, centred.
fn text(words: &str, size: f64) -> Res<Sketch> {
    static FONT: &[u8] = include_bytes!("../assets/font/text.ttf");
    struct Pen {
        lines: Vec<Vec<Vec2>>,
        at: f64,
        k: f64,
    }
    impl Pen {
        fn last(&self) -> Vec2 {
            self.lines.last().and_then(|l| l.last()).copied().unwrap()
        }
        fn go(&mut self, p: Vec2) {
            self.lines.last_mut().unwrap().push(p);
        }
        fn at(&self, x: f32, y: f32) -> Vec2 {
            Vec2::new(self.at + f64::from(x) * self.k, f64::from(y) * self.k)
        }
    }
    impl ttf_parser::OutlineBuilder for Pen {
        fn move_to(&mut self, x: f32, y: f32) {
            let p = self.at(x, y);
            self.lines.push(vec![p]);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            let p = self.at(x, y);
            self.go(p);
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            let (a, b, c) = (self.last(), self.at(x1, y1), self.at(x, y));
            for i in 1..=8 {
                let t = f64::from(i) / 8.0;
                self.go(a * ((1.0 - t) * (1.0 - t)) + b * (2.0 * t * (1.0 - t)) + c * (t * t));
            }
        }
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
            self.line_to(x, y); // the letters have no such curves
        }
        fn close(&mut self) {}
    }
    let Ok(font) = ttf_parser::Face::parse(FONT, 0) else {
        return err("the letters could not be read");
    };
    let tall = f64::from(font.capital_height().unwrap_or(1433));
    let mut pen = Pen {
        lines: Vec::new(),
        at: 0.0,
        k: size / tall,
    };
    for c in words.chars().take(500) {
        let Some(g) = font.glyph_index(c) else {
            return err(format!("text() has no letter for \"{c}\""));
        };
        font.outline_glyph(g, &mut pen);
        pen.at += f64::from(font.glyph_hor_advance(g).unwrap_or(0)) * pen.k;
    }
    // Drawn clockwise in the font; a sketch goes the other way.
    pen.lines.iter_mut().for_each(|l| l.reverse());
    let s = CrossSection::from_polygons_fill(pen.lines);
    if s.is_empty() {
        return err("text() needs at least one letter");
    }
    let b = s.bounds();
    let s = s.translate(Vec2::new(-(b.min.x + b.max.x) / 2.0, -size / 2.0));
    let drawn = in_pieces("the letters of text()", &s);
    Ok(sketch(s).known(drawn))
}

/// The outline of something that is only ever drawn in short straight pieces.
fn in_pieces(what: &str, s: &CrossSection) -> Flat {
    let l: Vec<Vec<[f64; 2]>> = (s.to_polygons().iter())
        .map(|l| l.iter().map(|p| [p.x, p.y]).collect())
        .collect();
    Flat::pieces(what, &l)
}

/// A coil: `turns` of round wire, each `pitch` above the last, on the bed.
fn spring(big: f64, wire: f64, pitch: f64, turns: f64) -> Res<Solid> {
    if wire >= big {
        return err("a spring's wire must be thinner than its radius");
    }
    if pitch < 2.0 * wire {
        return err("a spring's pitch must be at least twice its wire radius, or the turns merge");
    }
    if !(0.1..=200.0).contains(&turns) {
        return err("a spring takes 0.1 to 200 turns");
    }
    let n = facets(wire);
    let round: Vec<Vec2> = (0..n)
        .map(|i| {
            let a = 2.0 * PI * f64::from(i) / f64::from(n);
            Vec2::new(a.cos() * wire, a.sin() * wire)
        })
        .collect();
    let steps = (turns * f64::from(facets(big))).ceil() as usize;
    let climb = pitch / (2.0 * PI);
    let rings: Vec<Vec<Vec3>> = (0..=steps)
        .map(|i| {
            let a = 2.0 * PI * turns * i as f64 / steps as f64;
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let along = unit(Vec3::new(-a.sin() * big, a.cos() * big, climb));
            let up = cross(out, along);
            let mid = out * big + Vec3::new(0.0, 0.0, wire + climb * a);
            round.iter().map(|q| mid - out * q.x + up * q.y).collect()
        })
        .collect();
    let body = Body::of(Step::Spring(big, wire, pitch, turns));
    Ok(skin(&rings, &round, &round)?.known(body))
}

/// An error from the face tools, as the script's own.
fn told<T>(r: Result<T, String>) -> Res<T> {
    r.or_else(err)
}
fn point(l: &Array) -> Res<Vec3> {
    match &l[..] {
        [x, y, z] => Ok(Vec3::new(num(x)?, num(y)?, num(z)?)),
        _ => err("a point is written [x, y, z]"),
    }
}
fn points(l: Array) -> Res<Vec<Vec3>> {
    if l.first().is_some_and(|d| !d.is_array()) {
        return Ok(vec![point(&l)?]);
    }
    l.into_iter()
        .map(|d| match d.into_array() {
            Ok(a) => point(&a),
            Err(_) => err("that takes a list of [x, y, z] points"),
        })
        .collect()
}
/// A length as a person would write it.
pub fn short(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// SVG path data as a sketch `width` wide, upright, centred on the origin.
fn svg(d: Dynamic, width: &Dynamic, view: Option<Array>) -> Res<Sketch> {
    let width = pos(width, "width")?;
    let paths: Vec<Dynamic> = match d.is_array() {
        true => d.into_array().unwrap_or_default(),
        false => vec![d],
    };
    let mut lines = Vec::new();
    for p in paths {
        let Ok(p) = p.into_string() else {
            return err("svg() takes path data as text, or a list of them");
        };
        match crate::svg::outlines(&p) {
            Ok(l) => lines.extend(l),
            Err(e) => return err(format!("svg(): {e}")),
        }
    }
    let [x, y, w, h] = match view {
        Some(v) if v.len() == 4 => [num(&v[0])?, num(&v[1])?, pos(&v[2], "w")?, pos(&v[3], "h")?],
        Some(_) => return err("svg() takes the viewBox as [x, y, w, h]"),
        None => {
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in lines.iter().flatten() {
                for i in 0..2 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]]
        }
    };
    if w <= 0.0 || lines.len() > 5000 {
        return err("svg(): that path is not an outline");
    }
    let k = width / w;
    let place = |p: &[f64; 2]| Vec2::new((p[0] - x - w / 2.0) * k, (y + h / 2.0 - p[1]) * k);
    let mut there = Vec::new();
    let mut back = Vec::new();
    for l in &lines {
        let l: Vec<Vec2> = l.iter().map(place).collect();
        back.push(l.iter().rev().copied().collect());
        there.push(l);
    }
    // Filled wherever the outlines wind around at all, either way: SVG's own rule.
    let s = CrossSection::from_polygons_fill(there).union(&CrossSection::from_polygons_fill(back));
    let drawn = in_pieces("the outline from svg()", &s);
    Ok(sketch(s).known(drawn))
}

/// Steps along each side of a wing section.
const FOIL: usize = 60;
/// Closer together at the nose and the tail, where it matters.
fn spaced(i: usize) -> f64 {
    0.5 * (1.0 - (PI * i as f64 / FOIL as f64).cos())
}

/// An outline from its corners, whichever way round they run.
fn filled(mut out: Vec<Vec2>) -> Res<Sketch> {
    if out.len() < 3 {
        return err("a polygon needs at least three points");
    }
    let area: f64 = (0..out.len())
        .map(|i| {
            let (a, b) = (out[i], out[(i + 1) % out.len()]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        / 2.0;
    let flat = Flat::polygon(&out.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>());
    if area < 0.0 {
        out.reverse();
    }
    let c = CrossSection::from_polygons_fill(vec![out]);
    if c.area() > area.abs() * 1.001 + 1e-6 {
        note(
            "an outline crosses itself, so part of it was left out; check the order of its points",
        );
    }
    Ok(sketch(c).known(flat))
}

/// NACA 4- and 5-digit sections at chord 1, leading edge at x = 0: from the
/// upper trailing edge around the nose to the lower one.
fn aerofoil(code: &str) -> Res<Vec<Vec2>> {
    let d: Vec<f64> = code
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(f64::from)
        .collect();
    let n = d.len();
    if !(4..=5).contains(&n) || code.len() != n || d[n - 2] + d[n - 1] == 0.0 {
        return err("naca() needs a 4- or 5-digit code such as \"2412\" or \"23012\"");
    }
    let t = (d[n - 2] * 10.0 + d[n - 1]) / 100.0;
    // Height of the camber line, and its slope.
    let camber: std::boxed::Box<dyn Fn(f64) -> (f64, f64)> = if n == 4 {
        let (m, p) = (d[0] / 100.0, d[1] / 10.0);
        std::boxed::Box::new(move |x| {
            if m == 0.0 || p == 0.0 {
                return (0.0, 0.0);
            }
            let q = if x < p { p * p } else { (1.0 - p) * (1.0 - p) };
            let lift = if x < p { 0.0 } else { 1.0 - 2.0 * p };
            (m / q * (lift + 2.0 * p * x - x * x), 2.0 * m / q * (p - x))
        })
    } else {
        // Published numbers; one only looks like 1/pi.
        #[allow(clippy::approx_constant)]
        // r, k1 and k2/k1 for a design lift of 0.3.
        let (r, k, two) = match (d[1] as u8, d[2] as u8) {
            (1, 0) => (0.058, 361.4, None),
            (2, 0) => (0.126, 51.64, None),
            (3, 0) => (0.2025, 15.957, None),
            (4, 0) => (0.29, 6.643, None),
            (5, 0) => (0.391, 3.23, None),
            (2, 1) => (0.13, 51.99, Some(0.000764)),
            (3, 1) => (0.217, 15.793, Some(0.00677)),
            (4, 1) => (0.318, 6.52, Some(0.0303)),
            (5, 1) => (0.441, 3.191, Some(0.1355)),
            _ => {
                return err(format!(
                    "NACA {code} is not one of the 5-digit sections: the middle digits are 10 to 50 or 21 to 51"
                ));
            }
        };
        let k = k * d[0] / 2.0;
        let y = move |x: f64| match two {
            None if x < r => k / 6.0 * (x.powi(3) - 3.0 * r * x * x + r * r * (3.0 - r) * x),
            None => k * r.powi(3) / 6.0 * (1.0 - x),
            Some(b) => {
                let q = if x < r { 1.0 } else { b };
                k / 6.0
                    * (q * (x - r).powi(3) - b * (1.0 - r).powi(3) * x - r.powi(3) * x + r.powi(3))
            }
        };
        std::boxed::Box::new(move |x| (y(x), (y(x + 1e-6) - y(x - 1e-6)) / 2e-6))
    };
    let (mut up, mut low) = (Vec::new(), Vec::new());
    for i in 0..=FOIL {
        let x = spaced(i);
        let yt = 5.0
            * t
            * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                - 0.1015 * x.powi(4));
        let (yc, slope) = camber(x);
        let (s, c) = slope.atan().sin_cos();
        up.push(Vec2::new(x - yt * s, yc + yt * c));
        low.push(Vec2::new(x + yt * s, yc - yt * c));
    }
    up.reverse();
    up.extend(low.into_iter().skip(1));
    Ok(up)
}
fn naca(code: &str, chord: f64) -> Res<Sketch> {
    let line: Vec<Vec2> = aerofoil(code)?.iter().map(|p| *p * chord).collect();
    let flat = foil(&line);
    Ok(sketch(CrossSection::from_polygons_fill(vec![line])).known(flat))
}
/// The true outline of a wing section: one smooth curve and a blunt tail.
fn foil(line: &[Vec2]) -> Flat {
    let mut pen = Pen::at([line[0].x, line[0].y]);
    pen.curve(line.iter().map(|p| [p.x, p.y]).collect());
    pen.close()
}

/// Involute spur gear outline, 20° pressure angle.
fn gear(module: f64, teeth: i64) -> Res<Sketch> {
    toothed(module, teeth, 1.0, 1.25, 0.02)
}
/// Teeth `tip` modules above the pitch circle and `root` below, each thinner
/// by a little `play` so that a pair turns freely.
fn toothed(module: f64, teeth: i64, tip: f64, root: f64, play: f64) -> Res<Sketch> {
    if !(6..=300).contains(&teeth) {
        return err("gear() takes 6 to 300 teeth");
    }
    let z = teeth as f64;
    let alpha = 20f64.to_radians();
    let rp = module * z / 2.0;
    let (rb, ra, rf) = (rp * alpha.cos(), rp + tip * module, rp - root * module);
    let inv = |r: f64| {
        let a = (rb / r).min(1.0).acos();
        a.tan() - a
    };
    // Half the tooth angle at radius r, with a little backlash for printing.
    let half = |r: f64| PI / (2.0 * z) - play / z + (alpha.tan() - alpha) - inv(r.max(rb));
    let mut pts = Vec::new();
    let mut pen: Option<Pen> = None;
    for i in 0..teeth {
        let c = 2.0 * PI * i as f64 / z;
        let mut flank = vec![(rf, half(rb))];
        for k in 0..=10 {
            let r = rb.max(rf) + (ra - rb.max(rf)) * k as f64 / 10.0;
            flank.push((r, half(r).max(0.0)));
        }
        let on = |r: f64, a: f64| [r * a.cos(), r * a.sin()];
        let up: Vec<[f64; 2]> = flank.iter().map(|(r, a)| on(*r, c - a)).collect();
        let down: Vec<[f64; 2]> = flank.iter().rev().map(|(r, a)| on(*r, c + a)).collect();
        // Straight from the root, then the involute, over the top and back.
        let p = pen.get_or_insert_with(|| Pen::at(up[0]));
        p.line(up[0]);
        p.line(up[1]);
        p.curve(up[1..].to_vec());
        p.line(down[0]);
        p.curve(down[..11].to_vec());
        p.line(down[11]);
        pts.extend(
            flank
                .iter()
                .map(|(r, a)| Vec2::new(r * (c - a).cos(), r * (c - a).sin())),
        );
        pts.extend(
            flank
                .iter()
                .rev()
                .map(|(r, a)| Vec2::new(r * (c + a).cos(), r * (c + a).sin())),
        );
    }
    let flat = pen.map_or(Flat::lost("gear()"), Pen::close);
    Ok(sketch(CrossSection::from_polygons_fill(vec![pts])).known(flat))
}

fn parse_color(s: &str) -> Res<[u8; 3]> {
    let h = s.trim_start_matches('#');
    match u32::from_str_radix(h, 16) {
        Ok(v) if h.len() == 6 => Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8]),
        _ => err(format!("\"{s}\" is not a colour like \"#4a90d9\"")),
    }
}

#[derive(Default)]
struct State {
    params: Vec<Param>,
    parts: Vec<(String, [u8; 3], Solid)>,
    log: Vec<String>,
    /// Names of parts that are not printed.
    aids: Vec<String>,
    /// Parts named with what they are made of.
    made: Vec<(String, String)>,
    motion: Option<motion::Setup>,
    goals: Vec<Goal>,
    extra: features::Extra,
}

fn engine(state: Arc<Mutex<State>>, set: HashMap<String, f64>, cancel: Arc<AtomicBool>) -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(20_000_000);
    e.set_max_expr_depths(128, 64);
    e.set_max_array_size(100_000);
    e.set_max_string_size(100_000);
    // 10 / 4 is 2.5 here: whole-number division is a trap when modelling.
    e.set_fast_operators(false);
    e.register_fn("/", |a: i64, b: i64| a as f64 / b as f64);
    // CAD files opened in the app. Scripts never read the disk themselves.
    for one in [false, true] {
        let stop = cancel.clone();
        let take = move |file: &str, part: Option<&str>| -> Res<Solid> {
            let (all, curves) = files::part(file, part, &stop).or_else(err)?;
            let all: Vec<Manifold> = all.iter().map(|m| (**m).clone()).collect();
            let mut s = solid(match all.as_slice() {
                [m] => m.clone(),
                _ => side_by_side(&all),
            })?;
            s.3 = match &curves {
                Some(c) => Body::imported(c),
                None => Body::lost("import_part() of several parts at once; name one"),
            };
            s.2 = curves.map(Arc::new);
            Ok(s)
        };
        if one {
            e.register_fn("import_part", move |f: &str, p: &str| take(f, Some(p)));
        } else {
            e.register_fn("import_part", move |f: &str| take(f, None));
        }
    }
    // An SVG as an outline, at its own size or as wide as asked.
    let stop = cancel.clone();
    let outline = move |f: &str| files::flat(f, &stop).or_else(err);
    let own = outline.clone();
    e.register_fn("import_sketch", move |f: &str| own(f).map(sketch));
    e.register_fn("import_sketch", move |f: &str, width: Dynamic| {
        let s = outline(f)?;
        let k = pos(&width, "width")? / s.bounds().size().x;
        Ok::<_, Box<EvalAltResult>>(sketch(s.scale(Vec2::new(k, k))))
    });
    let start = Instant::now();
    e.on_progress(move |_| {
        (cancel.load(Ordering::Relaxed) || start.elapsed() > TIME_LIMIT)
            .then(|| "stopped: the script ran too long or was cancelled".into())
    });
    e.register_type_with_name::<Solid>("Solid")
        .register_type_with_name::<Sketch>("Sketch");

    // Parameters, parts and messages.
    let set = Arc::new(set);
    for whole in [false, true] {
        let (st, set) = (state.clone(), set.clone());
        e.register_fn(
            if whole { "count" } else { "param" },
            move |name: &str, d: Dynamic, lo: Dynamic, hi: Dynamic| -> Res<Dynamic> {
                let (d, lo, hi) = (num(&d)?, num(&lo)?, num(&hi)?);
                if lo > hi {
                    return err(format!(
                        "parameter \"{name}\": the minimum is above the maximum"
                    ));
                }
                if d < lo || d > hi {
                    note(format!(
                        "\"{name}\" starts at {}, outside its own limits {} to {}",
                        short(d),
                        short(lo),
                        short(hi)
                    ));
                }
                let mut st = st.lock().unwrap();
                let d = features::configured(&st, &set, name)?.unwrap_or(d);
                let mut v = set.get(name).copied().unwrap_or(d).clamp(lo, hi);
                if whole {
                    v = v.round();
                }
                if !st.params.iter().any(|p| p.name == name) {
                    st.params.push(Param {
                        name: name.into(),
                        value: v,
                        min: lo,
                        max: hi,
                        whole,
                    });
                }
                Ok(if whole {
                    Dynamic::from(v as i64)
                } else {
                    Dynamic::from(v)
                })
            },
        );
    }
    let st = state.clone();
    e.register_fn("part", move |name: &str, s: Solid| {
        st.lock()
            .unwrap()
            .parts
            .push((name.into(), DEFAULT_COLOR, s));
    });
    let st = state.clone();
    e.register_fn(
        "part",
        move |name: &str, s: Solid, color: &str| -> Res<()> {
            let c = parse_color(color)?;
            st.lock().unwrap().parts.push((name.into(), c, s));
            Ok(())
        },
    );
    for (named, coloured) in [(false, false), (false, true), (true, false), (true, true)] {
        let st = state.clone();
        let set = move |name: &str, nth: i64, s: Solid, color: Option<&str>| -> Res<()> {
            let color = color.map(parse_color).transpose()?;
            let mut st = st.lock().unwrap();
            let i = nth_part(&st, name, nth)?;
            st.parts[i].2 = s;
            if let Some(c) = color {
                st.parts[i].1 = c;
            }
            Ok(())
        };
        match (named, coloured) {
            (false, false) => e.register_fn("redo", move |n: &str, s: Solid| set(n, 1, s, None)),
            (false, true) => e.register_fn("redo", move |n: &str, s: Solid, c: &str| {
                set(n, 1, s, Some(c))
            }),
            (true, false) => {
                e.register_fn("redo", move |n: &str, k: i64, s: Solid| set(n, k, s, None))
            }
            (true, true) => e.register_fn("redo", move |n: &str, k: i64, s: Solid, c: &str| {
                set(n, k, s, Some(c))
            }),
        };
    }
    let get = |state: &Arc<Mutex<State>>| {
        let st = state.clone();
        move |name: &str, nth: i64| -> Res<Solid> {
            let st = st.lock().unwrap();
            Ok(st.parts[nth_part(&st, name, nth)?].2.clone())
        }
    };
    let made = get(&state);
    e.register_fn("made", move |name: &str| made(name, 1));
    e.register_fn("made", get(&state));
    let drop = |state: &Arc<Mutex<State>>| {
        let st = state.clone();
        move |name: &str, nth: i64| -> Res<()> {
            let mut st = st.lock().unwrap();
            let i = nth_part(&st, name, nth)?;
            st.parts.remove(i);
            Ok(())
        }
    };
    let gone = drop(&state);
    e.register_fn("drop_part", move |name: &str| gone(name, 1));
    e.register_fn("drop_part", drop(&state));
    let st = state.clone();
    e.register_fn(
        "rename_part",
        move |name: &str, nth: i64, to: &str| -> Res<()> {
            let mut st = st.lock().unwrap();
            let i = nth_part(&st, name, nth)?;
            st.parts[i].0 = to.into();
            if st.aids.iter().any(|a| a == name) {
                st.aids.push(to.into());
            }
            if let Some(m) = st.made.iter().find(|m| m.0 == name).map(|m| m.1.clone()) {
                st.made.push((to.into(), m));
            }
            // With another part still called that, motion means the other one.
            if !st.parts.iter().any(|p| p.0 == name)
                && let Some(m) = &mut st.motion
            {
                m.rename(name, to);
            }
            if !st.parts.iter().any(|p| p.0 == name) {
                let old = name.to_lowercase();
                for g in st
                    .goals
                    .iter_mut()
                    .filter(|g| g.part().to_lowercase() == old)
                {
                    g.ask["part"] = to.into();
                }
            }
            Ok(())
        },
    );
    let st = state.clone();
    e.register_fn("not_printed", move |name: &str| {
        st.lock().unwrap().aids.push(name.into());
    });
    let st = state.clone();
    e.register_fn("made_of", move |name: &str, stuff: &str| -> Res<()> {
        let m = crate::engineering::material(stuff).ok_or_else(|| {
            format!(
                "Tessel does not know the material \"{stuff}\". {}",
                crate::engineering::meant(stuff)
            )
        });
        let m = m.or_else(err)?;
        st.lock().unwrap().made.push((name.into(), m.name.into()));
        Ok(())
    });
    features::add(&mut e, &state);
    sheeted::add(&mut e);
    framed::add(&mut e);
    words::add(&mut e, &state);
    moving(&mut e, &state);
    must(&mut e, &state);
    crate::calc::add(&mut e);
    boarded::add(&mut e, &state);
    // A mark the app puts around a piece to find it in the model again.
    e.register_fn("keep__", |id: i64, d: Dynamic| -> Dynamic {
        let Some(s) = d.clone().try_cast::<Solid>() else {
            return d;
        };
        let mut all: Vec<Piece> = s.1.to_vec();
        for p in &mut all {
            p.within.get_or_insert(id);
        }
        all.push(Piece {
            id,
            within: None,
            cut: false,
            shape: s.0.clone(),
            lin: STILL,
            at: [0.0; 3],
        });
        Dynamic::from(Solid(s.0, Arc::new(all), s.2, s.3, s.4))
    });
    e.on_print(move |s| {
        let mut st = state.lock().unwrap();
        if st.log.len() < 200 {
            st.log.push(s.into());
        }
    });

    // Maths in degrees, next to Rhai's own radians.
    e.register_fn("sind", |a: Dynamic| -> Res<f64> {
        Ok(num(&a)?.to_radians().sin())
    });
    e.register_fn("cosd", |a: Dynamic| -> Res<f64> {
        Ok(num(&a)?.to_radians().cos())
    });
    e.register_fn("tand", |a: Dynamic| -> Res<f64> {
        Ok(num(&a)?.to_radians().tan())
    });

    // Solids. Everything sits on z = 0 and is centred in x and y.
    e.register_fn("box", |x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
        block(
            pos(&x, "box width")?,
            pos(&y, "box depth")?,
            pos(&z, "box height")?,
        )
    });
    e.register_fn(
        "rounded_box",
        |x: Dynamic, y: Dynamic, z: Dynamic, r: Dynamic| -> Res<Solid> {
            let s = rounded(pos(&x, "width")?, pos(&y, "depth")?, num(&r)?);
            extrude(&s, pos(&z, "height")?, 0.0, 1.0)
        },
    );
    e.register_fn(
        "soft_box",
        |x: Dynamic, y: Dynamic, z: Dynamic, r: Dynamic| -> Res<Solid> {
            let (x, y, z) = (pos(&x, "width")?, pos(&y, "depth")?, pos(&z, "height")?);
            let r = pos(&r, "radius")?.min(x.min(y).min(z) / 2.0 - 1e-3);
            let ball = Manifold::sphere(r, facets(r).min(64));
            let mut at = Vec::new();
            for i in 0..8 {
                let s = |bit: i32, d: f64| {
                    if i & bit == 0 {
                        d / 2.0 - r
                    } else {
                        r - d / 2.0
                    }
                };
                at.push(ball.translate(Vec3::new(s(1, x), s(2, y), s(4, z) + z / 2.0)));
            }
            let body = Body::of(Step::SoftBlock([x, y, z], r));
            Ok(solid(Manifold::hull_manifolds(&at))?.known(body))
        },
    );
    e.register_fn("cylinder", |r: Dynamic, h: Dynamic| -> Res<Solid> {
        let r = pos(&r, "cylinder radius")?;
        let h = pos(&h, "cylinder height")?;
        let body = Body::of(Step::Cylinder(r, h));
        Ok(solid(Manifold::cylinder(h, r, r, facets(r)))?.known(body))
    });
    e.register_fn("cone", |a: Dynamic, b: Dynamic, h: Dynamic| -> Res<Solid> {
        let below = num(&a)? < 0.0 || num(&b)? < 0.0;
        let (a, b, h) = (
            num(&a)?.max(0.0),
            num(&b)?.max(0.0),
            pos(&h, "cone height")?,
        );
        if below {
            note("a cone's radius came out below zero and was taken as a point");
        }
        if a == 0.0 && b == 0.0 {
            return err("a cone needs at least one radius above zero");
        }
        let body = Body::of(Step::Cone(a, b, h));
        let n = facets(a.max(b));
        // The kernel needs the wide end first when the other is a point.
        if a == 0.0 {
            let up = Manifold::cylinder(h, b, 0.0, n);
            let up = up.rotate(180.0, 0.0, 0.0).translate(Vec3::new(0.0, 0.0, h));
            return Ok(solid(up)?.known(body));
        }
        Ok(solid(Manifold::cylinder(h, a, b, n))?.known(body))
    });
    e.register_fn("tube", |o: Dynamic, i: Dynamic, h: Dynamic| -> Res<Solid> {
        let (o, i, h) = (
            pos(&o, "outer radius")?,
            pos(&i, "inner radius")?,
            pos(&h, "height")?,
        );
        if i >= o {
            return err("a tube's inner radius must be smaller than its outer radius");
        }
        let s = CrossSection::circle(o, facets(o)).difference(&CrossSection::circle(i, facets(i)));
        let flat = Flat::circle(o).with(&Flat::circle(i), Op::Cut);
        extrude(&sketch(s).known(flat), h, 0.0, 1.0)
    });
    e.register_fn("sphere", |r: Dynamic| -> Res<Solid> {
        let r = pos(&r, "sphere radius")?;
        let body = Body::of(Step::Ball(r));
        Ok(solid(Manifold::sphere(r, facets(r).min(128)))?.known(body))
    });
    e.register_fn("torus", |big: Dynamic, small: Dynamic| -> Res<Solid> {
        let (big, small) = (pos(&big, "torus radius")?, pos(&small, "torus thickness")?);
        if small >= big {
            return err("a torus needs its ring radius larger than its tube radius");
        }
        let c = CrossSection::circle(small, facets(small)).translate(Vec2::new(big, 0.0));
        let body = Body::of(Step::Torus(big, small));
        Ok(solid(Manifold::revolve(&c.to_polygons(), facets(big), 360.0))?.known(body))
    });
    e.register_fn(
        "screw_thread",
        |d: Dynamic, pitch: Dynamic, l: Dynamic| -> Res<Solid> {
            let (d, p, l) = (
                pos(&d, "diameter")?,
                pos(&pitch, "pitch")?,
                pos(&l, "length")?,
            );
            let depth = 0.6 * p;
            if depth * 2.0 >= d || l / p > 200.0 {
                return err("that thread's pitch does not suit its diameter or length");
            }
            let c = CrossSection::circle(d / 2.0 - depth / 2.0, 48)
                .translate(Vec2::new(depth / 2.0, 0.0));
            Ok(extrude(&sketch(c), l, 360.0 * l / p, 1.0)?.lost("screw_thread()"))
        },
    );
    e.register_fn(
        "gyroid",
        |x: Dynamic, y: Dynamic, z: Dynamic, cell: Dynamic, wall: Dynamic| -> Res<Solid> {
            let (x, y, z) = (pos(&x, "width")?, pos(&y, "depth")?, pos(&z, "height")?);
            let (cell, wall) = (pos(&cell, "cell")?, pos(&wall, "wall")?);
            let edge = (cell / 14.0).min(wall);
            if x * y * z / edge.powi(3) > 4.0e6 {
                return err("that gyroid is too fine: use a larger cell or a smaller block");
            }
            let k = 2.0 * PI / cell;
            let f = move |p: Vec3| {
                let (a, b, c) = (p.x * k, p.y * k, p.z * k);
                let g = a.sin() * b.cos() + b.sin() * c.cos() + c.sin() * a.cos();
                wall / 2.0 - g.abs() / (k * 1.5)
            };
            let b = Bounds {
                min: Vec3::new(-x / 2.0 - edge, -y / 2.0 - edge, -edge),
                max: Vec3::new(x / 2.0 + edge, y / 2.0 + edge, z + edge),
            };
            // Sampled a little large, then trimmed, for clean flat sides.
            let m = Manifold::level_set(f, b, edge).boolean(&boxed(x, y, z), OpType::Intersect);
            Ok(solid(m)?.lost("gyroid()"))
        },
    );
    e.register_fn("shell", |s: Solid, wall: Dynamic| {
        shell(&s, pos(&wall, "wall")?)
    });
    shaping(&mut e);
    kit::add(&mut e);
    drawn::add(&mut e);
    e.register_fn("loft", |sketches: Array, heights: Array| -> Res<Solid> {
        if sketches.len() != heights.len() {
            return err("loft() needs one height for each sketch");
        }
        let list = sketches
            .into_iter()
            .zip(&heights)
            .map(|(s, z)| match s.try_cast::<Sketch>() {
                Some(s) => Ok((num(z)?, s)),
                None => err("loft() takes a list of sketches and a list of heights"),
            });
        loft(list.collect::<Res<_>>()?)
    });
    e.register_fn("sweep", |s: Sketch, path: Array| -> Res<Solid> {
        let path = path.into_iter().map(|p| match p.into_array() {
            Ok(a) if a.len() == 3 => Ok(Vec3::new(num(&a[0])?, num(&a[1])?, num(&a[2])?)),
            _ => err("sweep() takes a list of [x, y, z] points"),
        });
        sweep(&s, &path.collect::<Res<Vec<_>>>()?, None)
    });
    e.register_fn("sweep", |s: Sketch, path: Array, bend: Dynamic| {
        sweep(&s, &points(path)?, Some(pos(&bend, "bend radius")?))
    });
    e.register_fn("hull", |l: Array| -> Res<Dynamic> {
        if l.iter().all(|d| d.is::<Sketch>()) && !l.is_empty() {
            let all = l.into_iter().filter_map(|d| d.try_cast::<Sketch>());
            let all: Vec<_> = all.map(|s| (*s.0).clone()).collect();
            let one = CrossSection::hull_cross_sections(&all);
            let one = sketch(one).known(Flat::lost("hull()"));
            return Ok(Dynamic::from(one));
        }
        let one = gather(l, Manifold::hull_manifolds)?;
        Ok(Dynamic::from(one.lost("hull()")))
    });
    e.register_fn("union", |l: Array| -> Res<Solid> {
        gather(l, side_by_side)
    });

    // Combining and placing solids.
    for (names, op) in [
        (["+", "add"], OpType::Add),
        (["-", "cut"], OpType::Subtract),
        (["&", "intersect"], OpType::Intersect),
    ] {
        for n in names {
            e.register_fn(n, move |a: Solid, b: Solid| a.with(&b, op));
        }
    }
    e.register_fn(
        "move",
        |s: Solid, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            let d = Vec3::new(num(&x)?, num(&y)?, num(&z)?);
            s.place(STILL, d, |m| m.translate(d))
        },
    );
    e.register_fn(
        "rotate",
        |s: Solid, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            let (x, y, z) = (num(&x)?, num(&y)?, num(&z)?);
            s.place(turning(x, y, z), HERE, |m| m.rotate(x, y, z))
        },
    );
    e.register_fn("scale", |s: Solid, k: Dynamic| -> Res<Solid> {
        let k = pos(&k, "scale")?;
        let k = Vec3::new(k, k, k);
        s.place(sizing(k), HERE, |m| m.scale(k))
    });
    e.register_fn(
        "scale",
        |s: Solid, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            let k = Vec3::new(pos(&x, "scale")?, pos(&y, "scale")?, pos(&z, "scale")?);
            s.place(sizing(k), HERE, |m| m.scale(k))
        },
    );
    e.register_fn("mirror_x", |s: Solid| {
        s.place(sizing(Vec3::new(-1.0, 1.0, 1.0)), HERE, |m| {
            m.mirror(Vec3::new(1.0, 0.0, 0.0))
        })
    });
    e.register_fn("mirror_y", |s: Solid| {
        s.place(sizing(Vec3::new(1.0, -1.0, 1.0)), HERE, |m| {
            m.mirror(Vec3::new(0.0, 1.0, 0.0))
        })
    });
    e.register_fn("mirror_z", |s: Solid| {
        s.place(sizing(Vec3::new(1.0, 1.0, -1.0)), HERE, |m| {
            m.mirror(Vec3::new(0.0, 0.0, 1.0))
        })
    });
    e.register_fn("on_bed", |s: Solid| {
        let b = s.0.bounding_box();
        let d = Vec3::new(
            -(b.min.x + b.max.x) / 2.0,
            -(b.min.y + b.max.y) / 2.0,
            -b.min.z,
        );
        s.place(STILL, d, |m| m.translate(d))
    });
    e.register_fn(
        "repeat",
        |s: Solid, n: Dynamic, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            let n = whole(&n)?;
            let d = Vec3::new(num(&x)?, num(&y)?, num(&z)?);
            copies(&s, n, |i| (STILL, d * i))
        },
    );
    e.register_fn("around", |s: Solid, n: Dynamic| -> Res<Solid> {
        let n = whole(&n)?;
        copies(&s, n, |i| {
            let a = 360.0 * i / n as f64;
            (turning(0.0, 0.0, a), Vec3::new(0.0, 0.0, 0.0))
        })
    });
    for (k, (size, lo, hi)) in [
        ("width", "min_x", "max_x"),
        ("depth", "min_y", "max_y"),
        ("height", "min_z", "max_z"),
    ]
    .into_iter()
    .enumerate()
    {
        let ends = move |s: &Solid| {
            let b = s.0.bounding_box();
            [(b.min.x, b.max.x), (b.min.y, b.max.y), (b.min.z, b.max.z)][k]
        };
        e.register_get(size, move |s: &mut Solid| ends(s).1 - ends(s).0);
        e.register_get(lo, move |s: &mut Solid| ends(s).0);
        e.register_get(hi, move |s: &mut Solid| ends(s).1);
    }
    e.register_get("volume", |s: &mut Solid| s.0.volume());

    // Sketches: flat outlines to extrude or spin.
    e.register_fn("circle", |r: Dynamic| -> Res<Sketch> {
        let r = pos(&r, "circle radius")?;
        Ok(sketch(CrossSection::circle(r, facets(r))).known(Flat::circle(r)))
    });
    e.register_fn("rect", |w: Dynamic, h: Dynamic| -> Res<Sketch> {
        let v = Vec2::new(pos(&w, "width")?, pos(&h, "height")?);
        Ok(sketch(CrossSection::square_vec2(v, true)).known(Flat::rounded_rect(v.x, v.y, 0.0)))
    });
    e.register_fn(
        "rounded_rect",
        |w: Dynamic, h: Dynamic, r: Dynamic| -> Res<Sketch> {
            Ok(rounded(pos(&w, "width")?, pos(&h, "height")?, num(&r)?))
        },
    );
    e.register_fn("polygon", |pts: Array| -> Res<Sketch> {
        let mut out = Vec::new();
        for p in pts {
            match p.into_array() {
                Ok(a) if a.len() == 2 => out.push(Vec2::new(num(&a[0])?, num(&a[1])?)),
                _ => return err("polygon() takes a list of [x, y] points"),
            }
        }
        filled(out)
    });
    e.register_fn("svg", |d: Dynamic, w: Dynamic| svg(d, &w, None));
    e.register_fn("svg", |d: Dynamic, w: Dynamic, view: Array| {
        svg(d, &w, Some(view))
    });
    e.register_fn("naca", |code: &str, c: Dynamic| {
        naca(code, pos(&c, "chord")?)
    });
    e.register_fn("gear", |m: Dynamic, teeth: Dynamic| {
        gear(pos(&m, "gear module")?, whole(&teeth)?)
    });
    e.register_fn("+", |a: Sketch, b: Sketch| {
        alike(&a, a.0.union(&b.0)).known(a.2.with(&b.2, Op::Join))
    });
    e.register_fn("-", |a: Sketch, b: Sketch| {
        alike(&a, a.0.difference(&b.0)).known(a.2.with(&b.2, Op::Cut))
    });
    e.register_fn("&", |a: Sketch, b: Sketch| {
        alike(&a, a.0.intersection(&b.0)).known(a.2.with(&b.2, Op::Common))
    });
    e.register_fn("move", |s: Sketch, x: Dynamic, y: Dynamic| -> Res<Sketch> {
        let (x, y) = (num(&x)?, num(&y)?);
        Ok(alike(&s, s.0.translate(Vec2::new(x, y))).known(s.2.moved(x, y)))
    });
    e.register_fn("rotate", |s: Sketch, a: Dynamic| -> Res<Sketch> {
        let a = num(&a)?;
        Ok(alike(&s, s.0.rotate(a)).known(s.2.turned(a)))
    });
    e.register_fn("offset", |s: Sketch, d: Dynamic| -> Res<Sketch> {
        let d = num(&d)?;
        Ok(alike(&s, s.0.offset_with_params(d, 1, 2.0, 64)).known(s.2.offset(d)))
    });
    e.register_fn("fillet", |s: Sketch, r: Dynamic| {
        fillet(&s, pos(&r, "fillet radius")?)
    });
    e.register_fn("extrude", |s: Sketch, h: Dynamic| {
        extrude(&s, tall(&h)?, 0.0, 1.0)
    });
    e.register_fn(
        "extrude",
        |s: Sketch, h: Dynamic, twist: Dynamic, top: Dynamic| {
            extrude(&s, tall(&h)?, num(&twist)?, num(&top)?.max(0.0))
        },
    );
    e.register_fn("revolve", |s: Sketch| spin(&s, 360.0));
    e.register_fn("revolve", |s: Sketch, a: Dynamic| {
        spin(&s, num(&a)?.clamp(1.0, 360.0))
    });
    e
}

/// Outlines the catalogue makes its parts from.
pub(crate) fn gear_flat(module: f64, teeth: i64) -> Result<CrossSection, String> {
    let s = gear(module, teeth).map_err(|e| e.to_string())?;
    Ok((*s.0).clone())
}
pub(crate) fn rounded_flat(w: f64, h: f64, r: f64) -> CrossSection {
    rounded_mesh(w, h, r)
}

/// Rounds every corner of a sketch, outside and in.
fn fillet(s: &Sketch, r: f64) -> Res<Sketch> {
    let o = |c: &CrossSection, d| c.offset_with_params(d, 1, 2.0, 64);
    let inner = o(&s.0, -r);
    if inner.is_empty() && !s.0.is_empty() {
        return err(format!(
            "fillet({}) is more than the whole sketch: it is nowhere {} wide",
            short(r),
            short(2.0 * r)
        ));
    }
    // A corner loses a sliver no longer than about its radius. Anything longer
    // was a part of the sketch too thin for that radius.
    let lost = s.0.difference(&o(&inner, r + 1e-3)).to_polygons();
    let long = lost.iter().any(|p| {
        let far = |f: fn(&Vec2) -> f64| {
            p.iter().map(f).fold(f64::MIN, f64::max) - p.iter().map(f).fold(f64::MAX, f64::min)
        };
        far(|q| q.x).max(far(|q| q.y)) > 3.0 * r
    });
    if long {
        note(format!(
            "fillet({}) took away part of a sketch that is thinner than {} mm; use a smaller radius or fillet before joining",
            short(r),
            short(2.0 * r)
        ));
    }
    Ok(alike(s, o(&o(&inner, 2.0 * r), -r)).known(s.2.rounded(r)))
}

/// The place of the nth part of that name, counting from 1. An empty part is
/// no part: it never shows.
fn nth_part(st: &State, name: &str, nth: i64) -> Res<usize> {
    let mut all = st
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.0 == name && !p.2.0.is_empty());
    match usize::try_from(nth - 1).ok().and_then(|n| all.nth(n)) {
        Some((i, _)) => Ok(i),
        None => err(format!("there is no part \"{name}\" number {nth} so far")),
    }
}

/// More shapes, and the tools that work on one face or edge of a solid.
fn shaping(e: &mut Engine) {
    e.register_fn("nothing", || -> Res<Solid> {
        Ok(solid(Manifold::empty())?.known(Body::of(Step::Nothing)))
    });
    e.register_fn(
        "wedge",
        |x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            let (x, y, z) = (
                pos(&x, "wedge width")?,
                pos(&y, "wedge depth")?,
                pos(&z, "wedge height")?,
            );
            let side = [(0.0, 0.0), (x, 0.0), (0.0, z)].map(|(a, b)| Vec2::new(a, b));
            let s = Manifold::extrude(&vec![side.to_vec()], y, 0, 0.0, Vec2::new(1.0, 1.0));
            let flat = Flat::polygon(&[[0.0, 0.0], [x, 0.0], [0.0, z]]);
            let body = Body::extrude(&flat, y, 0.0, 1.0)
                .placed(turning(90.0, 0.0, 0.0), [-x / 2.0, y / 2.0, 0.0]);
            let s = s.rotate(90.0, 0.0, 0.0);
            Ok(solid(s.translate(Vec3::new(-x / 2.0, y / 2.0, 0.0)))?.known(body))
        },
    );
    e.register_fn(
        "pyramid",
        |sides: Dynamic, r: Dynamic, h: Dynamic| -> Res<Solid> {
            let sides = whole(&sides)?;
            if !(3..=100).contains(&sides) {
                return err("a pyramid takes 3 to 100 sides");
            }
            let (h, r) = (pos(&h, "height")?, pos(&r, "radius")?);
            let m = Manifold::cylinder(h, r, 0.0, sides as i32);
            // A block cut by the plane of each side, which leaves the point.
            let mut body = Body::of(Step::Block([2.0 * r, 2.0 * r, h]));
            let step = 2.0 * PI / sides as f64;
            for i in 0..sides {
                let (s, c) = ((i as f64 + 0.5) * step).sin_cos();
                let n = [-c * h, -s * h, -r * (step / 2.0).cos()];
                body = Body::of(Step::Half(body, [0.0, 0.0, h], n));
            }
            let a = -90.0 + 180.0 / sides as f64;
            let body = body.placed(turning(0.0, 0.0, a), [0.0; 3]);
            // A flat side to the front, as a box has.
            Ok(solid(m.rotate(0.0, 0.0, a))?.known(body))
        },
    );
    e.register_fn(
        "spring",
        |r: Dynamic, wire: Dynamic, pitch: Dynamic, turns: Dynamic| {
            spring(
                pos(&r, "spring radius")?,
                pos(&wire, "wire radius")?,
                pos(&pitch, "pitch")?,
                pos(&turns, "turns")?,
            )
        },
    );
    e.register_fn("text", |t: &str, size: Dynamic| {
        text(t, pos(&size, "text size")?)
    });

    e.register_fn(
        "push_face",
        |s: Solid, p: Array, n: Array, d: Dynamic| -> Res<Solid> {
            let (p, n) = (point(&p)?, point(&n)?);
            let d = num(&d)?;
            let body = Body::of(Step::Push(s.3.clone(), three(p), three(n), d));
            Ok(s.keeps(told(faces::push_face(&s.0, p, n, d))?)?.known(body))
        },
    );
    for (name, round) in [("round_edges", true), ("bevel_edges", false)] {
        e.register_fn(name, move |s: Solid, at: Array, r: Dynamic| -> Res<Solid> {
            let r = pos(&r, "the size of the edge")?;
            soft(&s, &points(at)?, r, round)
        });
    }
    let drill = |s: &Solid, p: Array, n: Array, k: faces::Drill| -> Res<Solid> {
        let (mut m, n) = (s.0.clone(), point(&n)?);
        let mut body = s.3.clone();
        for p in points(p)? {
            let b = m.bounding_box();
            let through = size(b.max - b.min) + size(p - (b.min + b.max) * 0.5) + 1.0;
            let (out, up) = told(faces::drilled(&m, p, n, &k))?;
            body = body.cut(&bored(&k, up, through).placed(standing(n), three(p)));
            m = Arc::new(out);
        }
        Ok(s.keeps((*m).clone())?.known(body))
    };
    let bit = |d: &Dynamic, depth: &Dynamic| -> Res<faces::Drill> {
        Ok(faces::Drill {
            d: pos(d, "hole diameter")?,
            depth: num(depth)?.max(0.0),
            bore: None,
            sink: None,
        })
    };
    e.register_fn("hole", move |s: Solid, p: Array, n: Array, d: Dynamic| {
        drill(&s, p, n, bit(&d, &Dynamic::from(0.0))?)
    });
    e.register_fn(
        "hole",
        move |s: Solid, p: Array, n: Array, d: Dynamic, depth: Dynamic| {
            drill(&s, p, n, bit(&d, &depth)?)
        },
    );
    e.register_fn(
        "counterbore",
        move |s: Solid,
              p: Array,
              n: Array,
              d: Dynamic,
              depth: Dynamic,
              wide: Dynamic,
              deep: Dynamic|
              -> Res<Solid> {
            let mut k = bit(&d, &depth)?;
            let wide = pos(&wide, "counterbore diameter")?;
            if wide <= k.d {
                return err("a counterbore must be wider than its hole");
            }
            k.bore = Some((wide, pos(&deep, "counterbore depth")?));
            drill(&s, p, n, k)
        },
    );
    e.register_fn(
        "countersink",
        move |s: Solid,
              p: Array,
              n: Array,
              d: Dynamic,
              depth: Dynamic,
              wide: Dynamic|
              -> Res<Solid> {
            let mut k = bit(&d, &depth)?;
            let wide = pos(&wide, "countersink diameter")?;
            if wide <= k.d {
                return err("a countersink must be wider than its hole");
            }
            k.sink = Some(wide);
            drill(&s, p, n, k)
        },
    );
    e.register_fn("keep_side", |s: Solid, p: Array, n: Array| -> Res<Solid> {
        let (p, n) = (point(&p)?, unit(point(&n)?));
        let out = s.0.trim_by_plane(n, dot(p, n));
        if out.is_empty() {
            return err("there is nothing on that side of the cut");
        }
        let body = Body::of(Step::Half(s.3.clone(), three(p), three(n)));
        Ok(s.keeps(out)?.known(body))
    });
}

fn three(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
/// The turn that stands a shape made around the z axis on a face.
fn standing(n: Vec3) -> Turn {
    let [a, b, c] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        .map(|v| faces::stand_way(n, Vec3::new(v[0], v[1], v[2])));
    [[a.x, b.x, c.x], [a.y, b.y, c.y], [a.z, b.z, c.z]]
}
/// What `faces::drill` takes out, with true curves.
fn bored(k: &faces::Drill, up: f64, through: f64) -> Body {
    let rod = |d: f64, h: f64| Body::of(Step::Cylinder(d / 2.0, h + up)).moved(0.0, 0.0, -h);
    let deep = if k.depth > 0.0 { k.depth } else { through };
    let mut all = vec![rod(k.d, deep)];
    if let Some((w, h)) = k.bore {
        all.push(rod(w, h));
    }
    if let Some(w) = k.sink {
        let h = (w - k.d) / 2.0;
        all.push(Body::of(Step::Cone(k.d / 2.0, w / 2.0, h)).moved(0.0, 0.0, -h));
        all.push(rod(w, 0.0));
    }
    Body::join(all)
}
/// Rounds or bevels edges. Where the mesh has no way to do it, the exact shape
/// may: then the mesh is made from that.
fn soft(s: &Solid, at: &[Vec3], r: f64, round: bool) -> Res<Solid> {
    let body = s.3.soft(at.iter().map(|p| three(*p)).collect(), r, round);
    let why = match faces::soften(&s.0, at, r, round) {
        Ok(m) => return Ok(s.keeps(m)?.known(body)),
        Err(e) => e,
    };
    #[cfg(feature = "exact")]
    if let Some(m) = crate::exact::run::meshed(&body) {
        return Ok(s.keeps(m)?.known(body));
    }
    err(why)
}

/// What the design must do. The words are read at once, so that a wrong unit
/// or setting is an error on its own line.
fn must(e: &mut Engine, state: &Arc<Mutex<State>>) {
    let st = state.clone();
    let add = move |title: &str, text: &str, ask: Option<Map>| -> Res<()> {
        let ask = ask.map(|m| plain(&Dynamic::from_map(m))).transpose()?;
        let g = Goal::read(title, text, ask.unwrap_or_default()).or_else(err)?;
        st.lock().unwrap().goals.push(g);
        Ok(())
    };
    let f = add.clone();
    e.register_fn("goal", move |text: &str| f("", text, None));
    let f = add.clone();
    e.register_fn("goal", move |text: &str, ask: Map| f("", text, Some(ask)));
    let f = add.clone();
    e.register_fn("goal", move |title: &str, text: &str| f(title, text, None));
    e.register_fn("goal", move |title: &str, text: &str, ask: Map| {
        add(title, text, Some(ask))
    });
}

/// A value of the script as JSON.
pub(crate) fn plain(d: &Dynamic) -> Res<serde_json::Value> {
    if let Some(m) = d.read_lock::<Map>() {
        let all = m.iter().map(|(k, v)| Ok((k.to_string(), plain(v)?)));
        return Ok(serde_json::Value::Object(all.collect::<Res<_>>()?));
    }
    if let Some(l) = d.read_lock::<Array>() {
        return Ok(l.iter().map(plain).collect::<Res<Vec<_>>>()?.into());
    }
    if let Ok(b) = d.as_bool() {
        return Ok(b.into());
    }
    if let Ok(i) = d.as_int() {
        return Ok(i.into());
    }
    if let Some(s) = d.read_lock::<rhai::ImmutableString>() {
        return Ok(s.as_str().into());
    }
    num(d).map(Into::into)
}

/// How parts move: joints, motors, springs, loads and contact, by part name.
fn moving(e: &mut Engine, state: &Arc<Mutex<State>>) {
    type Say = Arc<dyn Fn(&dyn Fn(&mut motion::Setup)) + Send + Sync>;
    let st = state.clone();
    let say: Say = Arc::new(move |f| f(st.lock().unwrap().motion.get_or_insert_default()));
    let three = |a: &Array| point(a).map(|p| [p.x, p.y, p.z]);
    /// Zero or more.
    fn least(d: &Dynamic, what: &str) -> Res<f64> {
        let v = num(d)?;
        if v >= 0.0 {
            Ok(v)
        } else {
            err(format!("{what} cannot be below zero (got {v})"))
        }
    }

    let s = say.clone();
    e.register_fn("fix", move |part: &str| {
        s(&|m| m.fixed.push(part.into()));
    });
    for (word, kind) in [
        ("hinge", Kind::Hinge),
        ("slider", Kind::Slider),
        ("cylindrical", Kind::Cylindrical),
        ("weld", Kind::Fixed),
        ("ball", Kind::Ball),
    ] {
        let s = say.clone();
        let join = move |name: &str, a: &str, b: &str, p: [f64; 3], axis: [f64; 3]| {
            s(&|m| {
                m.joints.push(motion::Joint {
                    name: name.into(),
                    kind,
                    a: a.into(),
                    b: b.into(),
                    at_mm: p,
                    axis,
                });
            });
        };
        if matches!(kind, Kind::Fixed | Kind::Ball) {
            e.register_fn(
                word,
                move |name: &str, a: &str, b: &str, p: Array| -> Res<()> {
                    join(name, a, b, three(&p)?, [0.0, 0.0, 1.0]);
                    Ok(())
                },
            );
        } else {
            e.register_fn(
                word,
                move |name: &str, a: &str, b: &str, p: Array, axis: Array| -> Res<()> {
                    join(name, a, b, three(&p)?, three(&axis)?);
                    Ok(())
                },
            );
        }
    }

    let link = |say: &Say| {
        let s = say.clone();
        move |kind: &str, a: &str, b: &str, ratio: f64| {
            s(&|m| {
                m.links.push(motion::Link {
                    kind: kind.into(),
                    a: a.into(),
                    b: b.into(),
                    ratio,
                });
            });
        }
    };
    let l = link(&say);
    e.register_fn(
        "gear_pair",
        move |a: &str, b: &str, ta: Dynamic, tb: Dynamic| -> Res<()> {
            let (ta, tb) = (num(&ta)?, num(&tb)?);
            if ta == 0.0 || tb == 0.0 {
                return err("gear_pair() takes the teeth of both gears");
            }
            l("gears", a, b, -ta / tb);
            Ok(())
        },
    );
    let l = link(&say);
    e.register_fn(
        "belt_pair",
        move |a: &str, b: &str, da: Dynamic, db: Dynamic| -> Res<()> {
            let ratio = pos(&da, "a pulley's diameter")? / pos(&db, "a pulley's diameter")?;
            l("belt", a, b, ratio);
            Ok(())
        },
    );
    let l = link(&say);
    e.register_fn(
        "rack_pair",
        move |a: &str, b: &str, r: Dynamic| -> Res<()> {
            l("rack", a, b, num(&r)?.to_radians());
            Ok(())
        },
    );
    let l = link(&say);
    e.register_fn("screw_pair", move |a: &str, lead: Dynamic| -> Res<()> {
        l("screw", a, &format!("{a}:slide"), num(&lead)? / 360.0);
        Ok(())
    });

    let motor = |say: &Say| {
        let s = say.clone();
        move |joint: &str, drive: Drive| {
            s(&|m| {
                m.motors.push(motion::Motor {
                    joint: joint.into(),
                    drive: drive.clone(),
                });
            });
        }
    };
    let d = motor(&say);
    e.register_fn("motor_speed", move |j: &str, v: Dynamic| -> Res<()> {
        let speed = num(&v)?;
        d(
            j,
            Drive::Speed {
                speed,
                ramp_s: 0.0,
                most: None,
            },
        );
        Ok(())
    });
    let d = motor(&say);
    e.register_fn(
        "motor_speed",
        move |j: &str, v: Dynamic, ramp: Dynamic| -> Res<()> {
            let (speed, ramp_s) = (num(&v)?, least(&ramp, "a motor's ramp")?);
            d(
                j,
                Drive::Speed {
                    speed,
                    ramp_s,
                    most: None,
                },
            );
            Ok(())
        },
    );
    let d = motor(&say);
    e.register_fn(
        "motor_speed",
        move |j: &str, v: Dynamic, ramp: Dynamic, most: Dynamic| -> Res<()> {
            let (speed, ramp_s) = (num(&v)?, least(&ramp, "a motor's ramp")?);
            let most = Some(pos(&most, "a motor's largest torque")?);
            d(
                j,
                Drive::Speed {
                    speed,
                    ramp_s,
                    most,
                },
            );
            Ok(())
        },
    );
    let d = motor(&say);
    e.register_fn("motor_torque", move |j: &str, t: Dynamic| -> Res<()> {
        let value = num(&t)?;
        d(j, Drive::Push { value });
        Ok(())
    });
    let d = motor(&say);
    e.register_fn("motor_curve", move |j: &str, l: Array| -> Res<()> {
        let mut points = Vec::new();
        for p in l {
            match p.into_array().as_deref() {
                Ok([v, t]) => points.push([num(v)?, num(t)?]),
                _ => return err("motor_curve() takes a list of [speed, torque], slowest first"),
            }
        }
        d(j, Drive::Curve { points });
        Ok(())
    });

    let s = say.clone();
    e.register_fn(
        "joint_limits",
        move |j: &str, lo: Dynamic, hi: Dynamic| -> Res<()> {
            let (lo, hi) = (num(&lo)?, num(&hi)?);
            s(&|m| {
                m.limits.push(motion::Limit {
                    joint: j.into(),
                    lo,
                    hi,
                });
            });
            Ok(())
        },
    );
    let s = say.clone();
    e.register_fn("joint_friction", move |j: &str, f: Dynamic| -> Res<()> {
        let most = least(&f, "friction")?;
        s(&|m| {
            m.friction.push(motion::Friction {
                joint: j.into(),
                most,
            });
        });
        Ok(())
    });
    let s = say.clone();
    e.register_fn(
        "joint_spring",
        move |j: &str, k: Dynamic, rest: Dynamic, c: Dynamic| -> Res<()> {
            let k = least(&k, "a spring's stiffness")?;
            let (rest, c) = (num(&rest)?, least(&c, "damping")?);
            s(&|m| {
                m.joint_springs.push(motion::JointSpring {
                    joint: j.into(),
                    stiffness: k,
                    rest,
                    damping: c,
                });
            });
            Ok(())
        },
    );
    let s = say.clone();
    e.register_fn(
        "spring_between",
        move |a: &str,
              p: Array,
              b: &str,
              q: Array,
              k: Dynamic,
              free: Dynamic,
              c: Dynamic|
              -> Res<()> {
            let (p, q) = (three(&p)?, three(&q)?);
            let k = least(&k, "a spring's stiffness")?;
            let (free, c) = (least(&free, "a length")?, least(&c, "damping")?);
            s(&|m| {
                m.springs.push(motion::Spring {
                    a: a.into(),
                    at_a_mm: p,
                    b: b.into(),
                    at_b_mm: q,
                    stiffness: k,
                    free_mm: free,
                    damping: c,
                });
            });
            Ok(())
        },
    );
    let s = say.clone();
    e.register_fn("push_on", move |a: &str, p: Array, f: Array| -> Res<()> {
        let (p, f) = (three(&p)?, three(&f)?);
        s(&|m| {
            m.loads.push(motion::Load {
                part: a.into(),
                at_mm: p,
                newtons: f,
                newton_metres: [0.0; 3],
            });
        });
        Ok(())
    });
    let s = say.clone();
    e.register_fn("twist_on", move |a: &str, t: Array| -> Res<()> {
        let t = three(&t)?;
        s(&|m| {
            m.loads.push(motion::Load {
                part: a.into(),
                at_mm: [0.0; 3],
                newtons: [0.0; 3],
                newton_metres: t,
            });
        });
        Ok(())
    });
    let touch = |say: &Say| {
        let s = say.clone();
        move |a: &str, b: &str, friction: f64, bounce: f64| {
            s(&|m| {
                m.contacts.push(motion::Contact {
                    a: a.into(),
                    b: b.into(),
                    friction,
                    bounce,
                });
            });
        }
    };
    let c = touch(&say);
    e.register_fn("contact", move |a: &str, b: &str, f: Dynamic| -> Res<()> {
        c(a, b, least(&f, "friction")?, 0.0);
        Ok(())
    });
    let c = touch(&say);
    e.register_fn(
        "contact",
        move |a: &str, b: &str, f: Dynamic, bounce: Dynamic| -> Res<()> {
            c(a, b, least(&f, "friction")?, num(&bounce)?);
            Ok(())
        },
    );
    let s = say.clone();
    e.register_fn("start_speed", move |j: &str, v: Dynamic| -> Res<()> {
        let speed = num(&v)?;
        s(&|m| {
            m.starts.push(Start::Joint {
                joint: j.into(),
                speed,
            });
        });
        Ok(())
    });
    let s = say.clone();
    e.register_fn("launch", move |a: &str, v: Array, w: Array| -> Res<()> {
        let (v, w) = (three(&v)?, three(&w)?);
        s(&|m| {
            m.starts.push(Start::Part {
                part: a.into(),
                mm_s: v,
                rpm: w,
            });
        });
        Ok(())
    });
    let s = say.clone();
    e.register_fn("gravity", move |g: Array| -> Res<()> {
        let g = three(&g)?;
        s(&|m| m.gravity = g);
        Ok(())
    });
    let s = say.clone();
    e.register_fn("motion_time", move |t: Dynamic| -> Res<()> {
        let t = pos(&t, "the time")?;
        s(&|m| m.seconds = t);
        Ok(())
    });
    let s = say.clone();
    e.register_fn("motion_time", move |t: Dynamic, f: Dynamic| -> Res<()> {
        let (t, f) = (pos(&t, "the time")?, pos(&f, "frames per second")?);
        s(&|m| (m.seconds, m.frames_per_second) = (t, f));
        Ok(())
    });
    e.register_fn("motion_step", move |ms: Dynamic| -> Res<()> {
        let h = pos(&ms, "the step")? / 1000.0;
        say(&|m| m.step_s = Some(h));
        Ok(())
    });
}

fn spin(s: &Sketch, angle: f64) -> Res<Solid> {
    if s.0.is_empty() || s.0.bounds().max.x <= 0.0 {
        return err("revolve() spins the part of a sketch at x > 0; this one has none");
    }
    let r = s.0.bounds().max.x;
    let body = Body::revolve(&s.2, angle);
    let m = Manifold::revolve(&s.0.to_polygons(), facets(r), angle);
    drawn::spun(s, solid(m)?.known(body))
}

/// Every way the language guide writes a function, such as `box(x, y, z)`.
fn written(name: &str) -> Vec<&'static str> {
    let mut out: Vec<&str> = Vec::new();
    for (i, _) in LANGUAGE.match_indices(&format!("{name}(")) {
        let before = LANGUAGE[..i].chars().next_back().unwrap_or(' ');
        if before.is_alphanumeric() || before == '_' {
            continue;
        }
        let rest = &LANGUAGE[i..];
        let mut depth = 0;
        let end = rest.char_indices().find(|(_, c)| {
            depth += i32::from(matches!(c, '(' | '[')) - i32::from(matches!(c, ')' | ']'));
            *c == '\n' || (depth == 0 && *c == ')')
        });
        let from = i - usize::from(before == '.');
        if let Some((n, ')')) = end
            && !out.contains(&&LANGUAGE[from..=i + n])
        {
            out.push(&LANGUAGE[from..=i + n]);
        }
    }
    out.truncate(4);
    out
}

/// The error, and how the thing is written when it was called wrongly.
fn explained(e: &EvalAltResult) -> String {
    let mut inner = e;
    while let EvalAltResult::ErrorInFunctionCall(_, _, e, _) = inner {
        inner = e;
    }
    let said = e.to_string();
    let EvalAltResult::ErrorFunctionNotFound(sign, _) = inner else {
        return said;
    };
    let name = sign.split([' ', '(']).next().unwrap_or("");
    let ways = written(name);
    if !ways.is_empty() {
        return format!("{said}. It is written {}", ways.join(" or "));
    }
    let hint = match name {
        "fillet" | "chamfer" | "round" => {
            "Solids have .round_edges(...) and .bevel_edges(...); .fillet(r) is for sketches"
        }
        "translate" => "Use .move(x, y, z)",
        "difference" | "subtract" => "Use a - b",
        "intersection" => "Use a & b",
        "cube" => "Use box(x, y, z)",
        "assert" => "Use check(condition, \"message\")",
        "color" | "colour" => "Give a part its colour with part(\"name\", solid, \"#e08a3c\")",
        _ => "There is no such function; the language guide lists them all",
    };
    format!("{said}. {hint}")
}

/// Run a script to its parts, or only as far as `upto`.
fn run(
    src: &str,
    upto: Option<usize>,
    set: &HashMap<String, f64>,
    cancel: Arc<AtomicBool>,
) -> Result<State, String> {
    let (src, rolled) = features::cut(src, upto);
    let state = Arc::new(Mutex::new(State::default()));
    state.lock().unwrap().extra.rolled = rolled;
    files::ready(src, &cancel);
    NOTES.take();
    kept::clear();
    #[cfg(feature = "exact")]
    crate::exact::run::stop_with(&cancel);
    let e = engine(state.clone(), set.clone(), cancel);
    let mut scope = Scope::new();
    scope.push_constant("PI", PI);
    // A kernel panic on odd geometry must not take the app (or a job) down.
    let last = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.eval_with_scope::<Dynamic>(&mut scope, src)
    }))
    .map_err(|_| {
        "the geometry kernel failed on this shape; try slightly different sizes".to_string()
    })?
    .map_err(|e| explained(&e))?;
    drop(e);
    let mut st = std::mem::take(&mut *state.lock().unwrap());
    if let Some(a) = st
        .aids
        .iter()
        .find(|a| !st.parts.iter().any(|p| p.0 == **a))
    {
        // A renamed part leaves its old name behind.
        if !src.contains("rename_part") {
            note(format!("not_printed(\"{a}\") names no part"));
        }
    }
    st.log.extend(NOTES.take());
    if let Some(s) = last.try_cast::<Solid>() {
        let name = if st.parts.is_empty() {
            "Model"
        } else {
            "Result"
        };
        st.parts.push((name.into(), DEFAULT_COLOR, s));
    }
    st.parts.retain(|p| !p.2.0.is_empty());
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        features::finish(&mut st, &scope, src)
    }))
    .map_err(|_| "the geometry kernel failed while placing the parts".to_string())??;
    let kinds = st.parts.iter().enumerate();
    let kinds = kinds.filter_map(|(i, p)| Some((i, kept::find(&p.2.0)?)));
    st.extra.work = crate::sheet::Work(kinds.collect());
    kept::clear();
    if st.parts.is_empty() {
        return Err(
            "The script made no solid. End it with a shape, or call part(\"name\", shape).".into(),
        );
    }
    if let Some(m) = &st.motion
        && st.extra.rolled.is_none()
    {
        let names: Vec<&str> = st.parts.iter().map(|p| p.0.as_str()).collect();
        m.check(&names)?;
    }
    if st.extra.rolled.is_none() {
        let names: Vec<&str> = st.parts.iter().map(|p| p.0.as_str()).collect();
        goals::settle(&mut st.goals, &names, st.motion.is_some())?;
    }
    Ok(st)
}

/// The marked pieces of a script, with the number of the part each is in.
pub fn pieces(
    src: &str,
    set: &HashMap<String, f64>,
    cancel: Arc<AtomicBool>,
) -> Result<Vec<(usize, Piece)>, String> {
    pieces_upto(src, None, set, cancel)
}
/// The same for a script that is rolled back.
pub fn pieces_upto(
    src: &str,
    upto: Option<usize>,
    set: &HashMap<String, f64>,
    cancel: Arc<AtomicBool>,
) -> Result<Vec<(usize, Piece)>, String> {
    let st = run(src, upto, set, cancel)?;
    let all = st.parts.iter().enumerate();
    Ok(all
        .flat_map(|(i, p)| p.2.1.iter().map(move |q| (i, q.clone())))
        .filter(|(_, q)| !q.shape.is_empty())
        .collect())
}

/// Run a script and build its model. `set` overrides parameter values.
pub fn build(
    src: &str,
    set: &HashMap<String, f64>,
    cancel: Arc<AtomicBool>,
) -> Result<Model, String> {
    build_upto(src, None, set, cancel)
}

/// The same, rolled back: only the script's first `upto` bytes are built.
pub fn build_upto(
    src: &str,
    upto: Option<usize>,
    set: &HashMap<String, f64>,
    cancel: Arc<AtomicBool>,
) -> Result<Model, String> {
    let mut st = run(src, upto, set, cancel.clone())?;
    if st.extra.rolled.is_some() {
        // Joints and goals may speak of parts that are not made yet.
        st.motion = None;
        st.goals.clear();
    }
    let whole = if st.parts.len() == 1 {
        st.parts[0].2.0.clone()
    } else {
        let all: Vec<_> = st.parts.iter().map(|p| (*p.2.0).clone()).collect();
        let whole = crate::assembly::whole::together(&all, &cancel);
        if cancel.load(Ordering::Relaxed) {
            return Err("Script terminated".into());
        }
        Arc::new(whole)
    };
    let solids = st.parts.iter().map(|p| p.2.0.clone()).collect();
    let curves = st.parts.iter().map(|p| p.2.2.clone()).collect();
    let bodies = st.parts.iter().map(|p| p.2.3.clone()).collect();
    let aids = st.aids;
    let made = st.made;
    let parts = st
        .parts
        .into_iter()
        .map(|(name, color, s)| Part {
            aid: aids.contains(&name),
            material: made
                .iter()
                .rev()
                .find(|m| m.0 == name)
                .map(|m| m.1.clone())
                .unwrap_or_default(),
            name,
            color,
            mesh: Mesh::from_solid(&s.0),
        })
        .collect();
    Ok(Model {
        parts,
        solids,
        curves,
        bodies,
        mesh: Mesh::from_solid(&whole),
        solid: whole,
        params: st.params,
        log: st.log,
        motion: st.motion,
        goals: st.goals,
        extra: features::Extra {
            stuff: crate::materials::changes(),
            ..st.extra
        },
    })
}

impl Model {
    /// Without what is only there to look at. When nothing is meant to be
    /// printed, everything counts.
    pub fn printed(&self) -> Cow<'_, Model> {
        let keep: Vec<usize> = (0..self.parts.len())
            .filter(|i| !self.parts[*i].aid)
            .collect();
        if keep.is_empty() || keep.len() == self.parts.len() {
            return Cow::Borrowed(self);
        }
        let solids: Vec<_> = keep.iter().map(|i| self.solids[*i].clone()).collect();
        let all: Vec<_> = solids.iter().map(|s| (**s).clone()).collect();
        let whole = Arc::new(crate::assembly::whole::together(
            &all,
            &AtomicBool::new(false),
        ));
        Cow::Owned(Model {
            parts: keep.iter().map(|i| self.parts[*i].clone()).collect(),
            solids,
            curves: keep.iter().map(|i| self.curves[*i].clone()).collect(),
            bodies: keep.iter().map(|i| self.bodies[*i].clone()).collect(),
            mesh: Mesh::from_solid(&whole),
            solid: whole,
            params: self.params.clone(),
            log: self.log.clone(),
            // It may speak of parts that are left out here.
            motion: None,
            goals: Vec::new(),
            extra: features::Extra {
                threads: (self.extra.threads.iter())
                    .filter_map(|t| {
                        let part = keep.iter().position(|i| *i == t.part)?;
                        let mut t = t.clone();
                        t.part = part;
                        Some(t)
                    })
                    .collect(),
                work: crate::sheet::Work(
                    (keep.iter().enumerate())
                        .filter_map(|(n, i)| Some((n, self.extra.work.of(*i)?.clone())))
                        .collect(),
                ),
                ..self.extra.clone()
            },
        })
    }
}

/// Told apart while they are being made; the finished model has its own colours.
const TONES: [[u8; 3]; 6] = [
    DEFAULT_COLOR,
    [232, 163, 98],
    [120, 184, 150],
    [201, 134, 176],
    [214, 194, 110],
    [150, 140, 214],
];

/// The solids standing after an unfinished script, and which one its last
/// statement worked on. Sketches show as thin plates.
pub fn preview(src: &str, cancel: Arc<AtomicBool>) -> Result<(Vec<Part>, Option<usize>), String> {
    files::ready(src, &cancel);
    kept::clear();
    let state = Arc::new(Mutex::new(State::default()));
    let e = engine(state.clone(), HashMap::new(), cancel);
    let mut scope = Scope::new();
    scope.push_constant("PI", PI);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.run_with_scope(&mut scope, src)
    }))
    .map_err(|_| "the geometry kernel failed".to_string())?
    .map_err(|e| e.to_string())?;
    drop(e);
    let ends = live::statements(src);
    let mut list: Vec<&str> = ends
        .iter()
        .enumerate()
        .map(|(i, e)| &src[if i == 0 { 0 } else { ends[i - 1] }..*e])
        .collect();
    // A closing brace at the very end may look unfinished; here it is not.
    list.push(&src[ends.last().copied().unwrap_or(0)..]);
    list.retain(|s| !s.trim().is_empty());
    let now = list.last().map_or(Vec::new(), |s| live::changed(s));
    let mut found = std::mem::take(&mut *state.lock().unwrap()).parts;
    let mut active = (!found.is_empty() && now.is_empty()).then(|| found.len() - 1);
    let mut made = 0;
    for (name, _, value) in scope.iter() {
        // By order of making, so a piece keeps its tone from step to step.
        let shape = value.is::<Solid>() || value.is::<Sketch>();
        let tone = TONES[made % TONES.len()];
        made += usize::from(shape);
        let current = now.contains(&name);
        // What went into something else has stepped aside.
        if !live::standing(&list, name) {
            continue;
        }
        let solids: Vec<Solid> = if let Some(s) = value.clone().try_cast::<Solid>() {
            vec![s]
        } else if let Some(s) = value.clone().try_cast::<Sketch>() {
            extrude(&s, 0.4, 0.0, 1.0).into_iter().collect()
        } else if let Some(l) = value.try_cast::<Array>() {
            l.into_iter()
                .filter_map(|d| d.try_cast::<Solid>())
                .collect()
        } else {
            continue;
        };
        for s in solids {
            if s.0.is_empty() || found.iter().any(|f| Arc::ptr_eq(&f.2.0, &s.0)) {
                continue;
            }
            if current {
                active = Some(found.len());
            }
            found.push((name.into(), tone, s));
        }
    }
    let parts = found
        .into_iter()
        .map(|(name, color, s)| Part {
            name,
            color,
            aid: false,
            material: String::new(),
            mesh: Mesh::from_solid(&s.0),
        })
        .collect();
    Ok((parts, active))
}

pub fn build_simple(src: &str) -> Result<Model, String> {
    build(src, &HashMap::new(), Arc::new(AtomicBool::new(false)))
}

/// Write a slider's value back into the script, so the script stays the one
/// source of truth. Returns None if the default there is not a plain number.
pub fn bake_param(src: &str, p: &Param) -> Option<String> {
    let func = if p.whole { "count" } else { "param" };
    let quoted = format!("\"{}\"", p.name);
    let mut from = 0;
    while let Some(i) = src[from..].find(&quoted) {
        let at = from + i;
        from = at + quoted.len();
        let line = &src[src[..at].rfind('\n').map_or(0, |n| n + 1)..at];
        let called = src[..at]
            .trim_end()
            .strip_suffix('(')
            .is_some_and(|s| s.trim_end().ends_with(func));
        if line.contains("//") || !called {
            continue;
        }
        let comma = from + src[from..].find(',')?;
        let end = comma + 1 + src[comma + 1..].find(',')?;
        let old = &src[comma + 1..end];
        old.trim().parse::<f64>().ok()?;
        let new = if p.whole {
            format!("{}", p.value as i64)
        } else {
            let s = format!("{:.3}", p.value);
            let s = s.trim_end_matches('0');
            if s.ends_with('.') {
                format!("{s}0")
            } else {
                s.to_string()
            }
        };
        return Some(format!("{} {}{}", &src[..comma + 1], new, &src[end..]));
    }
    None
}
