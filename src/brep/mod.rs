//! Exact shapes: cylinders that are cylinders, not many flat strips.
//!
//! This stands beside the mesh solids of `script`: `exact` keeps the recipe of
//! each, and `build` makes it here. Shapes are made and combined by OpenCASCADE, through the `cadrum`
//! crate, which no other file may name: that keeps the engine replaceable.
//! Sizes are mm, angles degrees, and shapes sit where the script language puts
//! its own (centred in x and y, standing on z = 0).
//!
//! The engine can call a broken shape a success: rounding a 20 mm cube by
//! 15 mm gives back a cube that crosses itself. So everything it makes is
//! looked over before it is handed on (see `check`).
pub(crate) mod build;
mod check;
mod outline;
pub(crate) mod part21;
pub mod read;
mod tree;

use crate::import::Place;
use crate::mesh::Mesh;
use cadrum::{DVec3, Edge, Frame, Solid, Step, SurfaceKind, Tessellation, WriteAssembly};
pub use outline::{Outline, Path, Profile};
use std::collections::HashMap;
use std::sync::Arc;

pub type P = [f64; 3];

/// Sizes outside these are a mistake, and near the engine's own precision.
const LEAST: f64 = 1e-4;
const MOST: f64 = 1e7;
/// How near a point has to be to the edge or face it picks, in mm.
const NEAR: f64 = 0.05;
/// The most a facet turns, so small rounds stay round: 24 to a circle.
const TURN: f64 = std::f64::consts::PI / 12.0;

fn v(p: P) -> DVec3 {
    DVec3::from_array(p)
}

/// Runs the engine. Its own asserts become errors rather than a crash.
fn engine<T>(what: &str, f: impl FnOnce() -> Result<T, cadrum::Error>) -> Result<T, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(t)) => Ok(t),
        Ok(Err(e)) => Err(format!("{what} did not work ({e})")),
        Err(_) => Err(format!("{what} did not work (the engine failed)")),
    }
}

fn sizes(what: &str, all: &[f64]) -> Result<(), String> {
    if all.iter().all(|x| (LEAST..=MOST).contains(x)) {
        Ok(())
    } else {
        Err(format!("{what} needs sizes above 0"))
    }
}

fn numbers(what: &str, all: &[f64]) -> Result<(), String> {
    if all.iter().all(|x| x.abs() <= MOST) {
        Ok(())
    } else {
        Err(format!("{what} got a number that is out of reach"))
    }
}

/// What a face lies on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Flat,
    Cylinder { radius: f64 },
    Cone { half_angle: f64 },
    Sphere { radius: f64 },
    Torus { ring: f64, tube: f64 },
    Free,
}

#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub kind: Kind,
    pub area: f64,
    pub centre: P,
}

/// One or more exact solids.
#[derive(Clone)]
pub struct Shape(Vec<Solid>);

impl Shape {
    /// Checked, as every shape must be before anyone sees it.
    fn sound(what: &str, solids: Vec<Solid>) -> Result<Shape, String> {
        if solids.is_empty() {
            return Err(format!("{what} leaves nothing"));
        }
        for s in &solids {
            check::check(s).map_err(|e| format!("{what} gives a broken shape: {e}"))?;
        }
        Ok(Shape(solids))
    }

    // ---- Making ----

    pub fn cuboid(x: f64, y: f64, z: f64) -> Result<Shape, String> {
        sizes("a box", &[x, y, z])?;
        let (a, b) = ([-x / 2.0, -y / 2.0, 0.0], [x / 2.0, y / 2.0, z]);
        Shape::sound("a box", vec![Solid::cube(v(a), v(b))])
    }

    pub fn cylinder(r: f64, h: f64) -> Result<Shape, String> {
        sizes("a cylinder", &[r, h])?;
        Shape::sound("a cylinder", vec![Solid::cylinder(r, DVec3::Z * h)])
    }

    /// A cone, or a cut-off one; either radius may be 0.
    pub fn cone(bottom: f64, top: f64, h: f64) -> Result<Shape, String> {
        sizes("a cone", &[bottom.max(top), h])?;
        if bottom < 0.0 || top < 0.0 {
            return Err("a cone needs sizes above 0".into());
        }
        if (bottom - top).abs() < 1e-7 {
            return Shape::cylinder(bottom, h);
        }
        Shape::sound("a cone", vec![Solid::cone(bottom, top, DVec3::Z * h)])
    }

    /// Centred on the origin.
    pub fn sphere(r: f64) -> Result<Shape, String> {
        sizes("a sphere", &[r])?;
        Shape::sound("a sphere", vec![Solid::sphere(r)])
    }

    /// Centred on the origin, lying flat.
    pub fn torus(ring: f64, tube: f64) -> Result<Shape, String> {
        sizes("a torus", &[ring, tube])?;
        if tube >= ring {
            return Err("a torus needs a tube thinner than its ring".into());
        }
        Shape::sound("a torus", vec![Solid::torus(ring, tube, DVec3::Z)])
    }

    /// Straight up from z = 0.
    pub fn extrude(p: &Profile, h: f64) -> Result<Shape, String> {
        sizes("an extrusion", &[h])?;
        let edges = p.edges(&outline::Frame::flat(0.0))?;
        let s = engine("the extrusion", || Solid::extrude(&edges, DVec3::Z * h))?;
        Shape::sound("the extrusion", vec![s])
    }

    /// Around the z axis: the outline's x is the radius, its y becomes z.
    pub fn revolve(p: &Profile, degrees: f64) -> Result<Shape, String> {
        if !(degrees.abs() > 1e-3 && degrees.abs() <= 360.0) {
            return Err("a revolve needs an angle of up to 360 degrees".into());
        }
        let edges = p.edges(&outline::Frame::upright())?;
        let s = engine("the revolve", || {
            Solid::revolve(&edges, DVec3::ZERO, DVec3::Z, degrees.to_radians())
        })?;
        Shape::sound("the revolve", vec![s])
    }

    /// Along a path, square to it. At the start the outline's x lies level and
    /// its y points up; where the path starts straight up, they are x and y.
    pub fn sweep(p: &Profile, path: &Path) -> Result<Shape, String> {
        let spine = path.edges()?;
        let start = spine.first().ok_or("a sweep needs a path")?;
        let (at, along) = (start.start_point(), start.start_tangent().normalize());
        let bent = spine.windows(2).any(|w| {
            let (a, b) = (w[0].end_tangent(), w[1].start_tangent());
            a.angle_between(b) > 0.02
        });
        if bent {
            return Err("the path of a sweep has a sharp corner; round it with an arc".into());
        }
        let frame = outline::Frame::across(at, along);
        let turn = match outline::plane(&spine) {
            outline::Plane::Line => Frame::Fixed,
            outline::Plane::In(n) => Frame::Up(n),
            outline::Plane::None => Frame::Torsion,
        };
        let one = |o: &Outline| {
            let edges = o.edges(&frame)?;
            engine("the sweep", || Solid::sweep(&edges, &spine, turn))
        };
        let whole = Shape(vec![one(&p.outer)?]);
        if p.holes.is_empty() {
            return Shape::sound("the sweep", whole.0);
        }
        let holes = p.holes.iter().map(one).collect::<Result<_, _>>()?;
        whole.subtract(&Shape(holes))
    }

    /// From one outline to the next, each at its own height: smoothly through
    /// all of them, or `straight` from each to the next.
    pub fn loft(sections: &[(Outline, f64)], straight: bool) -> Result<Shape, String> {
        if sections.len() < 2 {
            return Err("a loft needs two outlines or more".into());
        }
        if sections.windows(2).any(|w| w[1].1 - w[0].1 < LEAST) {
            return Err("the outlines of a loft must go upwards".into());
        }
        let all = sections
            .iter()
            .map(|(o, z)| o.edges(&outline::Frame::flat(*z)))
            .collect::<Result<Vec<_>, _>>()?;
        let s = engine("the loft", || Solid::loft(&all, straight))?;
        Shape::sound("the loft", vec![s])
    }

    // ---- Combining ----

    pub fn union(&self, other: &Shape) -> Result<Shape, String> {
        self.with("joining", other, |a, b| a + b)
    }
    pub fn subtract(&self, other: &Shape) -> Result<Shape, String> {
        self.with("cutting", other, |a, b| a - b)
    }
    pub fn intersect(&self, other: &Shape) -> Result<Shape, String> {
        self.with("the overlap", other, |a, b| a * b)
    }

    fn with<'a>(
        &'a self,
        what: &str,
        other: &'a Shape,
        f: impl FnOnce(
            cadrum::Boolean<'a, Solid>,
            cadrum::Boolean<'a, Solid>,
        ) -> cadrum::Boolean<'a, Solid>,
    ) -> Result<Shape, String> {
        let sum = |s: &'a Shape| s.0.iter().fold(Default::default(), |a, b| a + b);
        let made = engine(what, || f(sum(self), sum(other)).build_vec())?;
        // Faces that are one surface become one face again.
        let made = made
            .into_iter()
            .map(|s| match engine("", || s.clean()) {
                Ok(c) if (c.volume() / s.volume() - 1.0).abs() < 1e-9 => c,
                _ => s,
            })
            .collect();
        Shape::sound(what, made)
    }

    // ---- Edges and walls ----

    /// Rounds the edges nearest to these points.
    pub fn fillet(&self, at: &[P], r: f64) -> Result<Shape, String> {
        self.soften("rounding", Some((at, NEAR)), r, |s, e| s.fillet_edges(r, e))
    }
    pub fn fillet_all(&self, r: f64) -> Result<Shape, String> {
        self.soften("rounding", None, r, |s, e| s.fillet_edges(r, e))
    }
    /// The same for points that lie up to `near` off their edge, as those on
    /// the straight pieces of a curved one do.
    pub(crate) fn fillet_near(&self, at: &[P], r: f64, near: f64) -> Result<Shape, String> {
        let one =
            |r: f64| self.soften("rounding", Some((at, near)), r, |s, e| s.fillet_edges(r, e));
        // A round over the whole of a face leaves none of it, which the engine
        // can't do. A hair less leaves a hair of it.
        one(r).or_else(|e| one(r - 1e-3).map_err(|_| e))
    }
    /// Where three edges or more meet, the engine bevels the corner off as
    /// well. Cut one after another they leave it to the bevels themselves, as
    /// the mesh has it and as a file or a mill would.
    /// Where that fails, other orders may work.
    pub(crate) fn bevel(&self, at: &[P], d: f64, near: f64) -> Result<Shape, String> {
        let one = |s: &Shape, at: &[P]| {
            s.soften("the chamfer", Some((at, near)), d, |s, e| {
                s.chamfer_edges(d, e)
            })
        };
        let each = |at: &[P]| (at.iter()).try_fold(self.clone(), |s, p| one(&s, &[*p]));
        let (inside, outside): (Vec<P>, Vec<P>) = at.iter().partition(|p| self.inside(**p));
        let back = || each(&at.iter().rev().copied().collect::<Vec<_>>());
        let first = if self.meeting(at).iter().all(|m| m.1 < 3) {
            one(self, at)
        } else {
            each(at)
        };
        if first.is_ok() || at.len() < 2 {
            return first;
        }
        first
            .or_else(|e| each(&[&inside[..], &outside].concat()).map_err(|_| e))
            .or_else(|e| each(&[&outside[..], &inside].concat()).map_err(|_| e))
            .or_else(|e| back().map_err(|_| e))
            .or_else(|e| one(self, at).map_err(|_| e))
    }
    /// Is the edge nearest to this place an inside corner?
    fn inside(&self, p: P) -> bool {
        self.0.iter().any(|s| {
            let all = corners(s);
            let far = |e: &Edge| e.project(v(p)).0.distance(v(p));
            let Some(e) = all.into_iter().min_by(|a, b| far(a).total_cmp(&far(b))) else {
                return false;
            };
            let at = e.project(v(p)).0;
            let looks: Vec<DVec3> = (s.iter_face())
                .filter(|f| f.iter_edge().any(|o| named(o) == named(e)))
                .map(|f| f.project(at).1)
                .collect();
            let [a, b] = looks.as_slice() else {
                return false;
            };
            far(e) < 1.0 && s.contains(at + (*a - *b) * 1e-3) && s.contains(at + (*b - *a) * 1e-3)
        })
    }
    /// The ends of the edges nearest to these places, and how many of those
    /// edges share each.
    fn meeting(&self, at: &[P]) -> Vec<(DVec3, usize)> {
        let mut meet: Vec<(DVec3, usize)> = Vec::new();
        for p in at {
            let all = self.0.iter().flat_map(corners);
            let far = |e: &Edge| e.project(v(*p)).0.distance(v(*p));
            let Some(e) = all.min_by(|a, b| far(a).total_cmp(&far(b))) else {
                break;
            };
            for q in [e.start_point(), e.end_point()] {
                match meet.iter_mut().find(|m| m.0.distance(q) < 1e-6) {
                    Some(m) => m.1 += 1,
                    None => meet.push((q, 1)),
                }
            }
        }
        meet
    }
    /// Bevels the edges nearest to these points, taking `d` off each side.
    pub fn chamfer(&self, at: &[P], d: f64) -> Result<Shape, String> {
        self.soften("the chamfer", Some((at, NEAR)), d, |s, e| {
            s.chamfer_edges(d, e)
        })
    }
    pub fn chamfer_all(&self, d: f64) -> Result<Shape, String> {
        self.soften("the chamfer", None, d, |s, e| s.chamfer_edges(d, e))
    }

    fn soften(
        &self,
        what: &str,
        at: Option<(&[P], f64)>,
        size: f64,
        f: impl Fn(&Solid, Vec<&Edge>) -> Result<Solid, cadrum::Error>,
    ) -> Result<Shape, String> {
        sizes(what, &[size])?;
        let corners: Vec<Vec<&Edge>> = self
            .0
            .iter()
            .map(|s| engine(what, || Ok(corners(s))))
            .collect::<Result<_, _>>()?;
        let picked = match at {
            None => corners,
            Some((points, reach)) => {
                let mut picked = vec![Vec::new(); self.0.len()];
                for p in points {
                    numbers(what, p)?;
                    let near = engine(what, || {
                        let all = corners.iter().enumerate();
                        let far = |e: &Edge| e.project(v(*p)).0.distance(v(*p));
                        Ok(all
                            .flat_map(|(i, l)| l.iter().map(move |e| (i, *e, far(e))))
                            .min_by(|a, b| a.2.total_cmp(&b.2)))
                    })?;
                    let Some((i, e, _)) = near.filter(|n| n.2 <= reach) else {
                        return Err(format!("there is no edge at {p:?}"));
                    };
                    if !picked[i].iter().any(|o: &&Edge| named(o) == named(e)) {
                        picked[i].push(e);
                    }
                }
                picked
            }
        };
        if picked.iter().all(Vec::is_empty) {
            return Err(format!("{what} found no edges"));
        }
        let mut made = Vec::new();
        for (s, edges) in self.0.iter().zip(picked) {
            if edges.is_empty() {
                made.push(s.clone());
                continue;
            }
            let new = engine(what, || f(s, edges))?;
            // Softening an edge never makes a shape larger all round.
            if !check::fits(&new, s)? {
                return Err(format!("{size} mm is too much for this shape"));
            }
            made.push(new);
        }
        Shape::sound(what, made)
    }

    /// Hollows it to a wall of this thickness, the outside staying where it is.
    /// The faces nearest to `open` are left out; without any it is closed.
    pub fn shell(&self, wall: f64, open: &[P]) -> Result<Shape, String> {
        let what = "the shell";
        sizes(what, &[wall])?;
        let [s] = self.0.as_slice() else {
            return Err("only a shape in one piece can be hollowed".into());
        };
        let mut faces: Vec<&cadrum::Face> = Vec::new();
        for p in open {
            numbers(what, p)?;
            let near = engine(what, || {
                let far = |f: &cadrum::Face| f.project(v(*p)).0.distance(v(*p));
                Ok(s.iter_face()
                    .map(|f| (f, far(f)))
                    .min_by(|a, b| a.1.total_cmp(&b.1)))
            })?;
            let Some((f, _)) = near.filter(|n| n.1 <= NEAR) else {
                return Err(format!("there is no face at {p:?}"));
            };
            if !faces.iter().any(|o| o.id() == f.id()) {
                faces.push(f);
            }
        }
        let new = engine(what, || s.shell(-wall, faces))?;
        if new.volume() >= s.volume() * (1.0 - 1e-9) || !check::fits(&new, s)? {
            return Err(format!("a wall of {wall} mm is too thick for this shape"));
        }
        Shape::sound(what, vec![new])
    }

    // ---- Placing ----

    pub fn moved(&self, d: P) -> Result<Shape, String> {
        numbers("a move", &d)?;
        Ok(Shape(
            self.0.iter().map(|s| s.clone().translate(v(d))).collect(),
        ))
    }

    /// About the origin: x first, then y, then z.
    pub fn rotated(&self, degrees: P) -> Result<Shape, String> {
        numbers("a turn", &degrees)?;
        let [x, y, z] = degrees.map(f64::to_radians);
        engine("the turn", || {
            Ok(Shape(
                self.0
                    .iter()
                    .map(|s| s.clone().rotate_x(x).rotate_y(y).rotate_z(z))
                    .collect(),
            ))
        })
    }

    pub fn scaled(&self, k: f64) -> Result<Shape, String> {
        sizes("a scale", &[k])?;
        engine("the scale", || {
            Ok(Shape(
                self.0.iter().map(|s| s.scale(DVec3::ZERO, k)).collect(),
            ))
        })
    }

    /// Across the plane through the origin that this points out of.
    pub fn mirrored(&self, normal: P) -> Result<Shape, String> {
        numbers("a mirror", &normal)?;
        let n = v(normal)
            .try_normalize()
            .ok_or("a mirror needs a direction")?;
        engine("the mirror", || {
            Ok(Shape(
                self.0.iter().map(|s| s.mirror(DVec3::ZERO, n)).collect(),
            ))
        })
    }

    // ---- Asking ----

    pub fn pieces(&self) -> usize {
        self.0.len()
    }
    /// In mm³, from the surfaces themselves and not from triangles.
    pub fn volume(&self) -> f64 {
        self.0.iter().map(Solid::volume).sum()
    }
    /// In mm².
    pub fn area(&self) -> f64 {
        self.0.iter().map(Solid::area).sum()
    }
    /// The centre of mass, at one density throughout.
    pub fn centre(&self) -> P {
        let sum: DVec3 = self.0.iter().map(|s| s.center() * s.volume()).sum();
        (sum / self.volume()).to_array()
    }
    pub fn faces(&self) -> Vec<Face> {
        let kind = |f: &cadrum::Face| match f.surface().map(|s| s.kind) {
            Some(SurfaceKind::Plane) => Kind::Flat,
            Some(SurfaceKind::Cylinder { radius }) => Kind::Cylinder { radius },
            Some(SurfaceKind::Cone { semi_angle, .. }) => Kind::Cone {
                half_angle: semi_angle.abs().to_degrees(),
            },
            Some(SurfaceKind::Sphere { radius }) => Kind::Sphere { radius },
            Some(SurfaceKind::Torus {
                major_radius,
                minor_radius,
            }) => Kind::Torus {
                ring: major_radius,
                tube: minor_radius,
            },
            None => Kind::Free,
        };
        self.0
            .iter()
            .flat_map(|s| s.iter_face())
            .map(|f| Face {
                kind: kind(f),
                area: f.area(),
                centre: f.center().to_array(),
            })
            .collect()
    }

    /// Triangles no further than `tolerance` mm from the true surface, for the
    /// view, the slicer and the wind tunnel. Pieces don't share corners.
    pub fn mesh(&self, tolerance: f64) -> Result<Mesh, String> {
        let mut out = Mesh::default();
        for s in &self.0 {
            let t = triangles(s, tolerance)?;
            let n = out.verts.len() as u32;
            out.verts
                .extend(t.verts.iter().map(|p| p.map(|x| x as f32)));
            out.tris.extend(t.tris.iter().map(|t| t.map(|i| i + n)));
        }
        Ok(out)
    }

    // ---- Keeping ----

    /// The shape as bytes, to keep or to pass to another thread or program.
    pub fn store(&self) -> Result<Stored, String> {
        let mut data = Vec::new();
        engine("saving the shape", || Solid::write_brep(&self.0, &mut data))?;
        Ok(Stored {
            data: Arc::new(data),
            place: Place::HERE,
        })
    }

    /// Each solid as a STEP file of its own, for `step` to put together.
    pub(crate) fn step_files(&self) -> Result<Vec<Vec<u8>>, String> {
        let options = Step {
            assembly: WriteAssembly::Off,
            ..Default::default()
        };
        let one = |s: &Solid| {
            let _alone = read::STEP.lock().unwrap_or_else(|e| e.into_inner());
            let mut out = Vec::new();
            engine("writing STEP", || Solid::write_step([s], &mut out, options))?;
            Ok(out)
        };
        self.0.iter().map(one).collect()
    }
}

/// An exact shape kept as bytes, and where it goes. Unlike a `Shape` it can be
/// shared between threads and copied for nothing.
#[derive(Clone)]
pub struct Stored {
    data: Arc<Vec<u8>>,
    place: Place,
}

impl Stored {
    pub(crate) fn parts(&self) -> (&[u8], &Place) {
        (&self.data, &self.place)
    }
    pub(crate) fn new(data: Arc<Vec<u8>>, place: Place) -> Stored {
        Stored { data, place }
    }

    /// The same shape, moved to a place inside `outer`.
    pub(crate) fn within(&self, outer: &Place) -> Stored {
        Stored {
            data: self.data.clone(),
            place: self.place.within(outer),
        }
    }

    pub fn open(&self) -> Result<Shape, String> {
        let mut data = self.data.as_slice();
        let solids = engine("opening the shape", || Solid::read_brep(&mut data))?;
        Ok(Shape(placed(solids, &self.place)?))
    }
}

/// Solids moved to a place, which may turn, mirror and size but not stretch.
fn placed(solids: Vec<Solid>, p: &Place) -> Result<Vec<Solid>, String> {
    let col = |c: usize| DVec3::new(p.lin[0][c], p.lin[1][c], p.lin[2][c]);
    let (x, y, mut z) = (col(0), col(1), col(2));
    let k = x.length();
    if !p.even() {
        return Err("it is stretched, which an exact shape can't be".into());
    }
    let mirrored = p.mirrors();
    if mirrored {
        z = -z;
    }
    let turn = cadrum::DQuat::from_mat3(&cadrum::DMat3::from_cols(x / k, y / k, z / k));
    let (axis, angle) = turn.normalize().to_axis_angle();
    engine("placing the shape", || {
        Ok(solids
            .into_iter()
            .map(|mut s| {
                if mirrored {
                    s = s.mirror(DVec3::ZERO, DVec3::Z);
                }
                if (k - 1.0).abs() > 1e-9 {
                    s = s.scale(DVec3::ZERO, k);
                }
                if angle.abs() > 1e-12 {
                    s = s.rotate(DVec3::ZERO, axis, angle);
                }
                s.translate(v(p.at))
            })
            .collect())
    })
}

/// An edge told from every other. The engine's own name for it is not enough:
/// the top of an extrusion is its bottom in another place, name and all.
type Name = (u64, [i64; 3]);
fn named(e: &Edge) -> Name {
    let mid = (e.start_point() + e.end_point()) * 5e5;
    (e.id(), mid.to_array().map(|x| x.round() as i64))
}

/// The edges where two faces meet at an angle: not the seam down the side of a
/// cylinder, and not where a round already runs smoothly into a face.
fn corners(s: &Solid) -> Vec<&Edge> {
    let mut beside: HashMap<Name, Vec<&cadrum::Face>> = HashMap::new();
    for f in s.iter_face() {
        for e in f.iter_edge() {
            beside.entry(named(e)).or_default().push(f);
        }
    }
    s.iter_edge()
        .filter(|e| {
            let Some([a, b]) = beside.get(&named(e)).map(Vec::as_slice) else {
                return false;
            };
            let line = e.approximation_segments(Tessellation {
                deflection_linear: 1.0,
                deflection_angular: 0.5,
                relative_linear: false,
            });
            if line.len() < 2 {
                return false;
            }
            // Between two of its points, so not at a corner of the shape.
            let k = line.len() / 2;
            let mid = e.project((line[k - 1] + line[k]) / 2.0).0;
            a.project(mid).1.angle_between(b.project(mid).1) > 0.02
        })
        .collect()
}

/// A solid's triangles, in double precision and with corners shared.
pub(crate) struct Triangles {
    pub verts: Vec<P>,
    pub tris: Vec<[u32; 3]>,
    /// The engine's name for the face of each.
    pub of: Vec<u64>,
    /// Which way the true surface looks at each corner of each.
    pub looks: Vec<[DVec3; 3]>,
}

pub(crate) fn triangles(s: &Solid, tolerance: f64) -> Result<Triangles, String> {
    sizes("a tolerance", &[tolerance])?;
    let options = Tessellation {
        deflection_linear: tolerance,
        deflection_angular: TURN,
        relative_linear: false,
    };
    let m = engine("making triangles", || Solid::mesh([s], options))?;
    // Faces come with corners of their own; where they meet they are one.
    const SAME: f64 = 1e-6;
    const CELL: f64 = 8.0 * SAME;
    let mut cells: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut verts: Vec<P> = Vec::new();
    let to: Vec<u32> = m
        .vertices
        .iter()
        .map(|p| {
            let cell = |d: f64| p.to_array().map(|x| ((x + d) / CELL).floor() as i64);
            let (lo, hi) = (cell(-SAME), cell(SAME));
            for i in 0..8 {
                let c = [0, 1, 2].map(|k| if i >> k & 1 == 0 { lo[k] } else { hi[k] });
                let near = cells.get(&c).into_iter().flatten();
                for &n in near {
                    if v(verts[n as usize]).distance(*p) <= SAME {
                        return n;
                    }
                }
            }
            verts.push(p.to_array());
            let n = verts.len() as u32 - 1;
            cells.entry(cell(0.0)).or_default().push(n);
            n
        })
        .collect();
    let mut out = Triangles {
        verts,
        tris: Vec::new(),
        of: Vec::new(),
        looks: Vec::new(),
    };
    for (t, id) in m.indices.chunks_exact(3).zip(m.face_ids) {
        let one = [to[t[0]], to[t[1]], to[t[2]]];
        if one[0] != one[1] && one[1] != one[2] && one[2] != one[0] {
            out.tris.push(one);
            out.of.push(id);
            out.looks
                .push([m.normals[t[0]], m.normals[t[1]], m.normals[t[2]]]);
        }
    }
    Ok(out)
}
