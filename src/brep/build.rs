//! Makes a recipe (`exact`) into true solids, holds them against the mesh
//! they stand for, and says what their faces and edges are.
use super::{P, Shape, Stored, check, engine, outline, sizes, v};
use crate::exact::flat::{Area, Loop, Side, grouped};
use crate::exact::run::{Edge, Face, Made, Task};
use crate::exact::{Step, near};
use cadrum::{DVec3, Frame, Solid, SurfaceKind, Tessellation};
use outline::{Outline, Profile};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

type Solids = Vec<Solid>;

pub(crate) fn build(t: &Task, kept: &[Stored]) -> Result<Made, String> {
    let mut made: Vec<Solids> = Vec::new();
    // Where rounds meet, and may be blended another way than in the mesh.
    let mut loose: Vec<Vec<(P, f64)>> = Vec::new();
    for s in &t.steps {
        loose.push(blends(s, &made, &loose));
        let one = step(s, &made, kept, t.off)?;
        made.push(one);
    }
    let loose = loose.pop().unwrap_or_default();
    let all = made.pop().unwrap_or_default();
    drop(made);
    if all.is_empty() {
        return Err("nothing is left of it".into());
    }
    let shape = Shape(all);
    let mut sum = (0.0, 0.0);
    let (mut verts, mut tris, mut of) = (Vec::new(), Vec::new(), Vec::new());
    let (mut faces, mut edges) = (Vec::new(), Vec::new());
    for s in &shape.0 {
        let m =
            check::looked(s, t.fine).map_err(|e| format!("it came out as a broken shape: {e}"))?;
        let n = verts.len() as u32;
        verts.extend(&m.verts);
        tris.extend(m.tris.iter().map(|t| t.map(|i| i + n)));
        // The engine names the face of each triangle. Copies of one face share
        // a name, and then the nearest of them is meant.
        let mut named: HashMap<u64, Vec<(usize, &cadrum::Face)>> = HashMap::new();
        for (i, f) in s.iter_face().enumerate() {
            named.entry(f.id()).or_default().push((faces.len() + i, f));
        }
        for (t, id) in m.tris.iter().zip(&m.of) {
            let l = named.get(id).map_or(&[][..], Vec::as_slice);
            let mid = t.iter().map(|i| v(verts[(*i + n) as usize])).sum::<DVec3>() / 3.0;
            // Looking for the nearest point is slow, being off a plane is not.
            let on = |f: &cadrum::Face| match f.surface() {
                Some(q) if q.kind == SurfaceKind::Plane => {
                    (mid - q.origin).dot(q.axis_z.normalize()).abs() < 1e-5
                }
                _ => true,
            };
            let far = |f: &cadrum::Face| f.project(mid).0.distance(mid);
            let mut may = l.iter().filter(|x| l.len() < 2 || on(x.1));
            let one = match (may.next(), may.next()) {
                (a, None) => a.or(l.first()),
                _ => l.iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1))),
            };
            of.push(one.ok_or("a triangle belongs to no face")?.0 as u32);
        }
        let from = faces.len();
        described(s, &mut faces, &mut edges)?;
        let (fill, skin) = summed(s, &m, &of[of.len() - m.tris.len()..], from, &mut faces);
        sum.0 += fill;
        sum.1 += skin;
    }
    // The way a flat face looks, which its surface alone doesn't say.
    let mut looks = vec![DVec3::ZERO; faces.len()];
    for (t, f) in tris.iter().zip(&of) {
        let [a, b, c] = t.map(|i| v(verts[i as usize]));
        looks[*f as usize] += (b - a).cross(c - a);
    }
    for (f, n) in faces.iter_mut().zip(looks) {
        if f.kind == "flat" && n.length() > 0.0 {
            f.axis = n.normalize().to_array();
        }
    }
    let mut blends = Vec::new();
    if let Some((v, m)) = &t.mesh {
        blends = same(sum, (&verts, &tris), (v, m), t.off, &loose)?;
    }
    Ok(Made {
        volume: sum.0,
        area: sum.1,
        centre: shape.centre(),
        faces,
        edges,
        verts,
        tris,
        of,
        blends,
        shape: shape.store()?,
    })
}

/// Volume and area. The engine's sums are true for plain faces and go wrong
/// (by a tenth, for a wing section) along a curve through very many points.
/// So where there are such curves its sums are held against the triangles,
/// bulged to the surface, and where the two disagree the triangles count.
fn summed(
    s: &Solid,
    m: &super::Triangles,
    of: &[u32],
    from: usize,
    faces: &mut [Face],
) -> (f64, f64) {
    let own = &mut faces[from..];
    let (fill, skin) = (s.volume(), s.area());
    let curved = own.iter().any(|f| f.kind == "free")
        || s.iter_edge()
            .any(|e| e.approximation_segments(FINE).len() > 24);
    if !curved {
        return (fill, skin);
    }
    const SAME: f64 = 5e-4;
    let (volume, each) = check::bulged(m);
    let mut areas = vec![0.0; own.len()];
    for (f, a) in of.iter().zip(each) {
        areas[*f as usize - from] += a;
    }
    for (f, a) in own.iter_mut().zip(areas) {
        if (a - f.area).abs() > SAME * a {
            f.area = a;
        }
    }
    let fill = if (volume - fill).abs() > SAME * volume {
        volume
    } else {
        fill
    };
    (fill, own.iter().map(|f| f.area).sum())
}

/// Refuses what is not the shape of the mesh.
fn same(
    (volume, area): (f64, f64),
    ours: (&[P], &[[u32; 3]]),
    mesh: (&[P], &[[u32; 3]]),
    off: f64,
    loose: &[(P, f64)],
) -> Result<Vec<P>, String> {
    let of_mesh: f64 = (mesh.1.iter())
        .map(|t| {
            let [a, b, c] = t.map(|i| v(mesh.0[i as usize]));
            a.dot(b.cross(c)) / 6.0
        })
        .sum();
    if (volume - of_mesh).abs() > off * area {
        return Err(format!(
            "it came out with {volume:.1} mm³ where the mesh has {of_mesh:.1}"
        ));
    }
    near::differ(mesh, ours, off, loose).map_err(|(p, d)| {
        format!(
            "it came out {d:.2} mm off the mesh near [{:.1}, {:.1}, {:.1}]",
            p[0], p[1], p[2]
        )
    })
}

/// The corners where edges softened so far meet, with their size.
fn blends(s: &Step<usize>, made: &[Solids], loose: &[Vec<(P, f64)>]) -> Vec<(P, f64)> {
    let mut all: Vec<(P, f64)> = (s.from().iter())
        .filter_map(|i| loose.get(**i))
        .flatten()
        .copied()
        .collect();
    match s {
        Step::Placed(_, lin, at) => {
            let p = crate::import::Place { lin: *lin, at: *at };
            let k = v([lin[0][0], lin[1][0], lin[2][0]]).length();
            for l in &mut all {
                *l = (p.of(l.0), l.1 * k);
            }
        }
        Step::Soft(a, at, r, _) => {
            if let Some(a) = made.get(*a) {
                let meet = Shape(shallow(a)).meeting(at);
                let meet = meet.iter().filter(|m| m.1 > 1);
                all.extend(meet.map(|m| (m.0.to_array(), *r)));
            }
        }
        _ => {}
    }
    all
}

fn step(s: &Step<usize>, made: &[Solids], kept: &[Stored], off: f64) -> Result<Solids, String> {
    let of = |i: &usize| made.get(*i).ok_or("a step is missing");
    let shape = |i: &usize| -> Result<Shape, String> { Ok(Shape(shallow(of(i)?))) };
    Ok(match s {
        Step::Nothing => Vec::new(),
        Step::Block([x, y, z]) => Shape::cuboid(*x, *y, *z)?.0,
        Step::SoftBlock([x, y, z], r) => {
            // Half the size leaves no edge to round: a hair less does.
            let r = r.min(x.min(*y).min(*z) / 2.0 - 1e-3);
            Shape::cuboid(*x, *y, *z)?.fillet_all(r)?.0
        }
        Step::Cylinder(r, h) => Shape::cylinder(*r, *h)?.0,
        Step::Cone(a, b, h) => Shape::cone(*a, *b, *h)?.0,
        Step::Ball(r) => Shape::sphere(*r)?.0,
        Step::Torus(a, b) => Shape::torus(*a, *b)?.0,
        Step::Extrude(a, h, top) => {
            let up = (*h).min(0.0);
            sizes("an extrusion", &[h.abs()])?;
            solid_of(a, &|p| {
                if *top == 1.0 {
                    let edges = p.edges(&outline::Frame::flat(up))?;
                    let s = engine("the extrusion", || {
                        Solid::extrude(&edges, DVec3::Z * h.abs())
                    })?;
                    return Ok(vec![s]);
                }
                let one = |o: &Outline| {
                    let ends = [
                        o.edges(&outline::Frame::flat(up))?,
                        o.scaled(*top).edges(&outline::Frame::flat(up + h.abs()))?,
                    ];
                    engine("the tapered extrusion", || Solid::loft(&ends, true)).map(flattened)
                };
                let holes = p.holes.iter().map(one).collect::<Result<Vec<_>, _>>()?;
                bool3(&[one(&p.outer)?], &holes, Op3::Cut)
            })?
        }
        Step::Revolve(a, degrees) => solid_of(a, &|p| {
            let edges = p.edges(&outline::Frame::upright())?;
            let s = engine("the revolve", || {
                Solid::revolve(&edges, DVec3::ZERO, DVec3::Z, degrees.to_radians())
            })?;
            Ok(vec![s])
        })?,
        Step::Sweep(a, path, bend) => {
            let spine = outline::spine(path, *bend)?;
            let at = spine.first().ok_or("a sweep needs a path")?;
            let along = at.start_tangent().normalize();
            // As the mesh stands its sketch: y up, or along y where it starts upright.
            let up = if along.z.abs() > 0.99 {
                DVec3::Y
            } else {
                DVec3::Z
            };
            let x = up.cross(along).normalize();
            let frame = outline::Frame {
                at: at.start_point(),
                x,
                y: along.cross(x),
            };
            let turn = match outline::plane(&spine) {
                outline::Plane::Line => Frame::Fixed,
                outline::Plane::In(n) => Frame::Up(n),
                outline::Plane::None => Frame::Torsion,
            };
            solid_of(a, &|p| {
                let one = |o: &Outline| {
                    let edges = o.edges(&frame)?;
                    engine("the sweep", || Solid::sweep(&edges, &spine, turn))
                };
                let holes = p.holes.iter().map(one).collect::<Result<Vec<_>, _>>()?;
                bool3(&[one(&p.outer)?], &holes, Op3::Cut)
            })?
        }
        Step::Loft(l) => {
            let mut all = Vec::new();
            for (a, z) in l {
                let Some([o]) = a.loops() else {
                    return Err("a loft between sketches with more than one outline".into());
                };
                all.push((Outline::of(o), *z));
            }
            Shape::loft(&all, true)?
                .0
                .into_iter()
                .map(flattened)
                .collect()
        }
        Step::Spring(r, wire, pitch, turns) => {
            let s = engine("the spring", || {
                let line = cadrum::Edge::helix(*r, *pitch, pitch * turns, DVec3::Z, DVec3::X)?;
                let ring = cadrum::Edge::circle(*wire, line.start_tangent())?;
                let ring = ring.translate(line.start_point());
                Solid::sweep(&[ring], &[line], Frame::Up(DVec3::Z))
            })?;
            vec![s.translate(DVec3::Z * *wire)]
        }
        Step::Join(l) => {
            let mut all = Vec::new();
            for i in l {
                all.extend(shallow(of(i)?));
            }
            joined(all)?
        }
        Step::Cut(a, l) => {
            let mut all = Vec::new();
            for i in l {
                all.extend(shallow(of(i)?));
            }
            bool3(of(a)?, &all, Op3::Cut)?
        }
        Step::Common(a, b) => bool3(of(a)?, of(b)?, Op3::Common)?,
        Step::Placed(a, lin, at) => super::placed(
            shallow(of(a)?),
            &crate::import::Place { lin: *lin, at: *at },
        )?,
        Step::Soft(a, at, r, round) => {
            let s = shape(a)?;
            if *round {
                s.fillet_near(at, *r, off)?.0
            } else {
                s.bevel(at, *r, off)?.0
            }
        }
        Step::Shell(a, wall, open) => {
            let open: Vec<P> = open.iter().copied().collect();
            shape(a)?.shell(*wall, &open)?.0
        }
        Step::Half(a, p, n) => {
            let s = of(a)?;
            let n = v(*n).try_normalize().ok_or("a cut needs a direction")?;
            let far = (s.iter().flat_map(Solid::bounding_box))
                .map(|c| c.distance(v(*p)))
                .fold(1.0, f64::max)
                * 1.5;
            let turn = cadrum::DQuat::from_rotation_arc(DVec3::Z, n);
            let (axis, angle) = turn.to_axis_angle();
            let block = Solid::cube(DVec3::new(-far, -far, 0.0), DVec3::new(far, far, far));
            let block = block.rotate(DVec3::ZERO, axis, angle).translate(v(*p));
            bool3(s, &[block], Op3::Common)?
        }
        Step::Push(a, p, n, d) => {
            let s = of(a)?;
            let n = v(*n).try_normalize().ok_or("a face needs a direction")?;
            if *d == 0.0 {
                return Ok(shallow(s));
            }
            let slab = engine("moving the face", || {
                let face = (s.iter().flat_map(|s| s.iter_face()))
                    .map(|f| (f, f.project(v(*p))))
                    .filter(|(_, q)| q.0.distance(v(*p)) <= off && q.1.dot(n) > 0.99)
                    .min_by(|a, b| a.1.0.distance(v(*p)).total_cmp(&b.1.0.distance(v(*p))));
                face.map(|(f, _)| Solid::extrude(f.iter_edge(), n * *d))
                    .transpose()
            })?;
            let slab = slab.ok_or("there is no flat face at that point")?;
            let op = if *d > 0.0 { Op3::Join } else { Op3::Cut };
            bool3(s, &[slab], op)?
        }
        Step::Kept(i) => kept.get(*i).ok_or("a part is missing")?.open()?.0,
        Step::Imported(_) => return Err("an imported part went missing".into()),
    })
}

/// A loft makes even its flat sides as free surfaces. Those that are flat all
/// the same become planes, as another CAD program would want them.
fn flattened(s: Solid) -> Solid {
    let faces: Vec<&cadrum::Face> = s.iter_face().collect();
    let mut any = false;
    let made = engine("flattening a side", || {
        let mut out = Vec::new();
        for f in &faces {
            let on: Vec<DVec3> = (f.iter_edge())
                .flat_map(|e| e.approximation_segments(FINE))
                .chain([f.project(f.center()).0])
                .collect();
            let (mid, n) = f.project(f.center());
            let size = on.iter().map(|p| p.distance(mid)).fold(0.0, f64::max);
            let flat = on
                .iter()
                .all(|p| (*p - mid).dot(n).abs() < 1e-7 * size.max(1.0));
            if f.surface().is_some() || !flat || n.length() < 0.5 {
                out.push(None);
                continue;
            }
            any = true;
            let surface = cadrum::Surface {
                origin: mid,
                axis_z: n,
                axis_x: n.any_orthonormal_vector(),
                kind: SurfaceKind::Plane,
            };
            out.push(Some(cadrum::Face::face(&surface, f.iter_edge())?));
        }
        let all = out.iter().zip(&faces).map(|(n, f)| n.as_ref().unwrap_or(f));
        Solid::sew(all, 1e-6)
    });
    match made {
        Ok(m)
            if any && (m.volume() / s.volume() - 1.0).abs() < 1e-6 && check::check(&m).is_ok() =>
        {
            m
        }
        _ => s,
    }
}

fn shallow(l: &[Solid]) -> Solids {
    l.iter().map(Solid::shallow).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Op3 {
    Join,
    Cut,
    Common,
}

/// One boolean. Unlike `Shape`'s own it may leave nothing: a later step can
/// still add to that.
fn bool3(a: &[Solid], b: &[Solid], op: Op3) -> Result<Solids, String> {
    if a.is_empty() || b.is_empty() {
        return Ok(match op {
            Op3::Join => shallow(if a.is_empty() { b } else { a }),
            Op3::Cut => shallow(a),
            Op3::Common => Vec::new(),
        });
    }
    let what = match op {
        Op3::Join => "joining",
        Op3::Cut => "cutting",
        Op3::Common => "the overlap",
    };
    fn sum(l: &[Solid]) -> cadrum::Boolean<'_, Solid> {
        l.iter().fold(Default::default(), |a, b| a + b)
    }
    let made = engine(what, || {
        let (x, y) = (sum(a), sum(b));
        match op {
            Op3::Join => x + y,
            Op3::Cut => x - y,
            Op3::Common => x * y,
        }
        .build_vec()
    })?;
    Ok(cleaned(made))
}
/// Faces that are one surface become one face again.
fn cleaned(l: Solids) -> Solids {
    l.into_iter()
        .map(|s| match engine("", || s.clean()) {
            Ok(c) if (c.volume() / s.volume() - 1.0).abs() < 1e-9 => c,
            _ => s,
        })
        .collect()
}

/// All of them as one. Those clear of every other need no work.
fn joined(all: Solids) -> Result<Solids, String> {
    let boxes: Vec<[DVec3; 2]> = all.iter().map(Solid::bounding_box).collect();
    let mut group: Vec<usize> = (0..all.len()).collect();
    fn root(g: &[usize], mut i: usize) -> usize {
        while g[i] != i {
            i = g[i];
        }
        i
    }
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            let ([a, b], [c, d]) = (boxes[i], boxes[j]);
            if a.cmple(d).all() && c.cmple(b).all() {
                let (x, y) = (root(&group, i), root(&group, j));
                group[y.max(x)] = x.min(y);
            }
        }
    }
    let mut out = Vec::new();
    let mut sets: Vec<(usize, Solids)> = Vec::new();
    for (i, s) in all.into_iter().enumerate() {
        let r = root(&group, i);
        match sets.iter_mut().find(|x| x.0 == r) {
            Some(x) => x.1.push(s),
            None => sets.push((r, vec![s])),
        }
    }
    for (_, mut l) in sets {
        if l.len() == 1 {
            out.append(&mut l);
        } else {
            let rest = l.split_off(1);
            out.extend(bool3(&l, &rest, Op3::Join)?);
        }
    }
    Ok(out)
}

/// The solids of an outline, `f` making one of each closed line and its holes.
/// What was only joined or cut on paper is joined or cut here.
fn solid_of(a: &Area, f: &dyn Fn(&Profile) -> Result<Solids, String>) -> Result<Solids, String> {
    match a {
        Area::Plain(l) | Area::Pieces(_, l) => {
            let mut out = Vec::new();
            for (o, holes) in grouped(l) {
                let holes = holes.iter().map(Outline::of).collect();
                out.extend(f(&Profile::new(Outline::of(&o), holes))?);
            }
            Ok(out)
        }
        Area::Join(l) => {
            let mut all = Vec::new();
            for a in l {
                all.extend(solid_of(a, f)?);
            }
            joined(all)
        }
        Area::Cut(a, b) => bool3(&solid_of(a, f)?, &solid_of(b, f)?, Op3::Cut),
        Area::Common(a, b) => bool3(&solid_of(a, f)?, &solid_of(b, f)?, Op3::Common),
    }
}

impl Outline {
    fn of(l: &Loop) -> Outline {
        use outline::Side as S;
        let one = |s: &Side| match s {
            Side::Line(a, b) => S::Line(*a, *b),
            Side::Arc { a, b, c, turn } => {
                let r = (a[0] - c[0]).hypot(a[1] - c[1]);
                if turn.abs() > std::f64::consts::TAU - 1e-9 {
                    return S::Circle(*c, r);
                }
                if r * (1.0 - (turn / 2.0).cos()) < 1e-7 {
                    return S::Line(*a, *b);
                }
                let (s, k) = (turn / 2.0).sin_cos();
                let d = [a[0] - c[0], a[1] - c[1]];
                let m = [c[0] + d[0] * k - d[1] * s, c[1] + d[0] * s + d[1] * k];
                S::Arc(*a, m, *b)
            }
            Side::Curve(l) => S::Curve(l.clone()),
            Side::Ring(l) => S::Ring(l.clone()),
        };
        Outline(l.iter().map(one).collect())
    }
}

/// What every face and edge of a solid is.
fn described(s: &Solid, faces: &mut Vec<Face>, edges: &mut Vec<Edge>) -> Result<(), String> {
    let mut beside: HashMap<super::Name, usize> = HashMap::new();
    for f in s.iter_face() {
        let mut own = HashSet::new();
        for e in f.iter_edge() {
            if own.insert(super::named(e)) {
                *beside.entry(super::named(e)).or_default() += 1;
            }
        }
        let mut one = Face {
            kind: "free".into(),
            area: f.area(),
            ..Default::default()
        };
        if let Some(q) = f.surface() {
            one.at = q.origin.to_array();
            one.axis = q.axis_z.to_array();
            let (kind, r, r2) = match q.kind {
                SurfaceKind::Plane => ("flat", None, None),
                SurfaceKind::Cylinder { radius } => ("cylinder", Some(radius), None),
                SurfaceKind::Cone { semi_angle, .. } => {
                    ("cone", None, Some(semi_angle.abs().to_degrees()))
                }
                SurfaceKind::Sphere { radius } => ("sphere", Some(radius), None),
                SurfaceKind::Torus {
                    major_radius,
                    minor_radius,
                } => ("torus", Some(minor_radius), Some(major_radius)),
            };
            one.kind = kind.into();
            (one.r, one.other) = (r, r2);
        }
        faces.push(one);
    }
    let mut seen = HashSet::new();
    for e in s.iter_edge() {
        // A seam down the side of a cylinder is no edge of the shape.
        if beside.get(&super::named(e)) != Some(&2) || !seen.insert(super::named(e)) {
            continue;
        }
        edges.push(engine("looking at an edge", || Ok(edge(e)))?);
    }
    Ok(())
}

fn edge(e: &cadrum::Edge) -> Edge {
    // All of these lie on the edge itself.
    let on = e.approximation_segments(FINE);
    let l = &on;
    let mut out = Edge {
        kind: "free".into(),
        pts: l.iter().map(|p| p.to_array()).collect(),
        ..Default::default()
    };
    let (a, b) = (e.start_point(), e.end_point());
    let whole = a.distance(b) < 1e-6;
    let way = (b - a).normalize_or_zero();
    let size = on.iter().map(|p| p.distance(a)).fold(0.0, f64::max);
    let fits = 1e-6 * size.max(1.0);
    if !whole && on.iter().all(|p| (*p - a).cross(way).length() < fits) {
        out.kind = "line".into();
        out.axis = way.to_array();
        out.at = a.to_array();
        out.length = a.distance(b);
        return out;
    }
    let (p, q) = (on[on.len() / 3], on[2 * on.len() / 3]);
    let (u, w) = (p - a, q - a);
    let n = u.cross(w);
    if n.length() > 1e-9 * size * size {
        let mid = a
            + (n.cross(u) * w.length_squared() + w.cross(n) * u.length_squared())
                / (2.0 * n.length_squared());
        let (n, r) = (n.normalize(), mid.distance(a));
        let round =
            |p: &DVec3| (p.distance(mid) - r).abs() < fits && (*p - mid).dot(n).abs() < fits;
        if on.iter().all(round) {
            let turn = if whole {
                std::f64::consts::TAU
            } else {
                let (x, y) = ((a - mid) / r, n.cross((a - mid) / r));
                (b - mid)
                    .dot(y)
                    .atan2((b - mid).dot(x))
                    .rem_euclid(std::f64::consts::TAU)
            };
            out.kind = "circle".into();
            out.at = mid.to_array();
            out.axis = n.to_array();
            out.r = Some(r);
            out.length = r * turn;
            out.whole = whole;
            return out;
        }
    }
    let long = e.approximation_segments(Tessellation {
        deflection_linear: 1e-3,
        deflection_angular: 0.02,
        relative_linear: false,
    });
    out.length = long.windows(2).map(|w| w[0].distance(w[1])).sum();
    out
}
const FINE: Tessellation = Tessellation {
    deflection_linear: 0.02,
    deflection_angular: 0.1,
    relative_linear: false,
};

/// What the helper is asked and answers: words as JSON, bodies as they are.
pub(super) fn answer(d: &[u8]) -> Result<Vec<u8>, String> {
    const ODD: &str = "the helper was asked something it does not know";
    let mut d = d;
    let head = super::read::block(&mut d).ok_or(ODD)?;
    let t: Task = serde_json::from_slice(&head).map_err(|_| ODD)?;
    let mut kept = Vec::new();
    for p in &t.places {
        let data = super::read::block(&mut d).ok_or(ODD)?;
        kept.push(Stored::new(
            Arc::new(data),
            crate::import::Place { lin: p.0, at: p.1 },
        ));
    }
    let made = build(&t, &kept)?;
    let mut out = Vec::new();
    let head = serde_json::to_vec(&made).map_err(|e| e.to_string())?;
    for b in [&head, &*made.shape.data] {
        out.extend((b.len() as u64).to_le_bytes());
        out.extend(b);
    }
    Ok(out)
}
