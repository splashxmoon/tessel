//! Changing faces of a finished shape: tilting them for a mould, moving them
//! with what is beside them, adding ribs. Also what a picked face is, for mates
//! and measuring.
use super::*;
use crate::inspect::circle;

/// What a face is, as far as putting things against it goes.
#[derive(Clone, Copy, Debug)]
pub enum Form {
    Flat {
        p: Vec3,
        n: Vec3,
    },
    /// A cylinder, or a cone (whose radius then means nothing).
    Round {
        p: Vec3,
        axis: Vec3,
        r: f64,
        hole: bool,
        cone: bool,
    },
}

/// The face nearest `p` that looks to `n`, and what it is.
pub fn form(m: &Manifold, p: Vec3, n: Vec3) -> Result<Form, String> {
    form_on(&Skin::of(m), p, n)
}
/// The same on a surface that is sorted already.
pub fn form_on(s: &Skin, p: Vec3, n: Vec3) -> Result<Form, String> {
    let face = s.face_at(p, unit(n))?;
    let tris: Vec<usize> = (0..s.tris.len()).filter(|i| s.face[*i] == face).collect();
    if s.flat[face as usize] {
        let t = tris[0];
        let n = s.normal[t];
        let on = s.verts[s.tris[t][0]];
        // The picked point, brought onto the face as it is now.
        return Ok(Form::Flat {
            p: p + n * dot(on - p, n),
            n,
        });
    }
    let no = "that face is neither flat nor round";
    let ns: Vec<Vec3> = tris.iter().map(|t| s.normal[*t]).collect();
    // The normals of a cylinder or a cone end on a circle around its axis.
    let far = |a: Vec3| {
        ns.iter()
            .copied()
            .max_by(|x, y| size(*x - a).total_cmp(&size(*y - a)))
            .unwrap_or(a)
    };
    let (a, b) = (ns[0], far(ns[0]));
    let c = ns
        .iter()
        .copied()
        .max_by(|x, y| {
            let k = |v: &Vec3| size(cross(*v - a, b - a));
            k(x).total_cmp(&k(y))
        })
        .unwrap_or(a);
    let mut axis = cross(b - a, c - a);
    if size(axis) < 1e-5 {
        axis = cross(a, b);
    }
    if size(axis) < 1e-5 {
        return Err(no.into());
    }
    let mut axis = unit(axis);
    let lead = [axis.x, axis.y, axis.z]
        .into_iter()
        .fold(0.0f64, |m, v| if v.abs() > m.abs() + 1e-9 { v } else { m });
    if lead < 0.0 {
        axis *= -1.0;
    }
    let lean = dot(a, axis);
    if ns.iter().any(|n| (dot(*n, axis) - lean).abs() > 0.03) {
        return Err(no.into());
    }
    let u = stand_way(axis, Vec3::new(1.0, 0.0, 0.0));
    let v = cross(axis, u);
    let cone = lean.abs() > 0.03;
    let o = s.verts[s.tris[tris[0]][0]];
    let flat = |p: Vec3| [dot(p - o, u), dot(p - o, v)];
    let corners: Vec<Vec3> = tris
        .iter()
        .flat_map(|t| s.tris[*t])
        .map(|i| s.verts[i])
        .collect();
    let (mid, r) = if cone {
        // Every normal of a cone passes through its axis.
        let (mut m, mut k) = ([[0.0; 2]; 2], [0.0; 2]);
        for t in &tris {
            let n = s.normal[*t];
            let c = s.tris[*t].map(|i| s.verts[i]);
            let q = flat((c[0] + c[1] + c[2]) * (1.0 / 3.0));
            let d = [dot(n, u), dot(n, v)];
            let l = d[0].hypot(d[1]).max(1e-12);
            let w = [-d[1] / l, d[0] / l];
            let e = w[0] * q[0] + w[1] * q[1];
            for i in 0..2 {
                for j in 0..2 {
                    m[i][j] += w[i] * w[j];
                }
                k[i] += w[i] * e;
            }
        }
        let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        if det.abs() < 1e-9 {
            return Err(no.into());
        }
        let x = (k[0] * m[1][1] - k[1] * m[0][1]) / det;
        let y = (m[0][0] * k[1] - m[1][0] * k[0]) / det;
        ([x, y], 0.0)
    } else {
        let q: Vec<_> = corners.iter().map(|p| flat(*p)).collect();
        let (c, r) = circle(&q).ok_or(no)?;
        if q.iter()
            .any(|p| ((p[0] - c[0]).hypot(p[1] - c[1]) - r).abs() > 0.03 + r * 0.01)
        {
            return Err(no.into());
        }
        (c, r)
    };
    let on = o + u * mid[0] + v * mid[1];
    let here = on + axis * dot(p - on, axis);
    let out = corners[0] - (on + axis * dot(corners[0] - on, axis));
    Ok(Form::Round {
        p: here,
        axis,
        r,
        hole: dot(out, ns[0]) < 0.0,
        cone,
    })
}

/// The shape with some corners put elsewhere. Refused when a face would turn
/// over, for then the shape would run through itself.
fn moved(s: &Skin, to: &HashMap<usize, Vec3>) -> Result<Manifold, String> {
    let mut verts = s.verts.clone();
    for (i, p) in to {
        verts[*i] = *p;
    }
    for t in &s.tris {
        if !t.iter().any(|v| to.contains_key(v)) {
            continue;
        }
        let area = |l: &[Vec3]| cross(l[t[1]] - l[t[0]], l[t[2]] - l[t[0]]);
        let (was, is) = (area(&s.verts), area(&verts));
        // Slivers turn over without harm.
        if size(was) > 1e-3 && dot(was, is) < -1e-6 {
            return Err(
                "a face would run into another one there; use a smaller amount, or do it before the holes and roundings"
                    .into(),
            );
        }
    }
    made(&verts, &s.tris)
}

/// Tilts faces for a mould: they lean by `deg` about where they meet the plane
/// through `at`, narrowing along `pull`. Below zero they widen.
pub fn draft(
    m: &Manifold,
    faces: &[(Vec3, Vec3)],
    at: Vec3,
    pull: Vec3,
    deg: f64,
) -> Result<Manifold, String> {
    if size(pull) < 1e-9 {
        return Err("the pull direction cannot be [0, 0, 0]".into());
    }
    if deg.abs() > 60.0 {
        return Err("a draft angle goes up to 60 degrees".into());
    }
    let (s, pull) = (Skin::of(m), unit(pull));
    let mut on = vec![false; s.flat.len()];
    for (p, n) in faces {
        on[s.face_at(*p, unit(*n))? as usize] = true;
    }
    let (sin, cos) = deg.to_radians().sin_cos();
    // The planes that meet in each corner, tilted ones as they will be.
    let mut planes: HashMap<usize, Vec<(Vec3, Vec3, f64)>> = HashMap::new();
    for (i, t) in s.tris.iter().enumerate() {
        if on[s.face[i] as usize] {
            for v in t {
                planes.entry(*v).or_default();
            }
        }
    }
    for (i, t) in s.tris.iter().enumerate() {
        let (f, p) = (s.normal[i], s.verts[t[0]]);
        let (n, d) = if on[s.face[i] as usize] {
            let along = pull - f * dot(f, pull);
            if size(along) < 0.2 {
                return Err(
                    "that face looks along the pull direction; draft goes on the faces beside it"
                        .into(),
                );
            }
            let hinge = p + along * (dot(pull, at - p) / dot(pull, along));
            let n = f * cos + unit(along) * sin;
            (n, dot(n, hinge))
        } else {
            (f, dot(f, p))
        };
        for v in t {
            if let Some(l) = planes.get_mut(v)
                && !l.iter().any(|q| dot(q.0, f) > 0.99999)
            {
                l.push((f, n, d));
            }
        }
    }
    let mut to = HashMap::new();
    for (v, l) in planes {
        let p = s.verts[v];
        let go = settle(l.iter().map(|(_, n, d)| (*n, d - dot(*n, p))));
        let q = p + go;
        let off = l
            .iter()
            .map(|(_, n, d)| (dot(*n, q) - d).abs())
            .fold(0.0, f64::max);
        if off > 0.02 + 0.05 * size(go) {
            return Err(
                "the faces beside it are rounded and cannot follow; put the draft on before the rounding"
                    .into(),
            );
        }
        to.insert(v, q);
    }
    moved(&s, &to)
}

/// The shortest way that brings a point onto all these planes, or as near as
/// it gets: each is a normal and how far off the plane is along it.
pub(super) fn settle(planes: impl Iterator<Item = (Vec3, f64)>) -> Vec3 {
    let mut m = [[0.0; 4]; 3];
    for (n, k) in planes {
        let n = [n.x, n.y, n.z];
        for r in 0..3 {
            for c in 0..3 {
                m[r][c] += n[r] * n[c];
            }
            m[r][3] += n[r] * k;
        }
    }
    for r in 0..3 {
        m[r][r] += 1e-9;
    }
    for i in 0..3 {
        let pivot = m[i];
        for (r, row) in m.iter_mut().enumerate() {
            if r != i {
                let k = row[i] / pivot[i];
                for c in 0..4 {
                    row[c] -= k * pivot[c];
                }
            }
        }
    }
    let x = [0, 1, 2].map(|i| m[i][3] / m[i][i]);
    Vec3::new(x[0], x[1], x[2])
}

/// Moves a face any way. The faces beside a flat one stretch along; a round
/// hole or a boss moves as a whole.
pub fn move_face(m: &Manifold, p: Vec3, n: Vec3, d: Vec3) -> Result<Manifold, String> {
    let s = Skin::of(m);
    let face = s.face_at(p, unit(n))?;
    if s.flat[face as usize] {
        let mut to = HashMap::new();
        for (i, t) in s.tris.iter().enumerate() {
            if s.face[i] == face {
                t.iter().for_each(|v| {
                    to.insert(*v, s.verts[*v] + d);
                });
            }
        }
        return moved(&s, &to);
    }
    // What is inside the wall, closed off at its rims.
    let (mut verts, mut index) = (Vec::new(), HashMap::new());
    let (mut tris, mut open) = (Vec::new(), HashMap::new());
    for (i, t) in s.tris.iter().enumerate() {
        if s.face[i] != face {
            continue;
        }
        let k = t.map(|v| {
            *index.entry(v).or_insert_with(|| {
                verts.push(s.verts[v]);
                verts.len() - 1
            })
        });
        tris.push(k);
        for j in 0..3 {
            let (a, b) = (k[j], k[(j + 1) % 3]);
            if open.remove(&(b, a)).is_none() {
                open.insert((a, b), ());
            }
        }
    }
    let mut rim: HashMap<usize, usize> = open.into_keys().collect();
    let Form::Round { axis, hole, .. } = form(m, p, n)? else {
        return Err("only flat and round faces can be moved".into());
    };
    while let Some(first) = rim.keys().min().copied() {
        let (mut ring, mut at) = (vec![first], first);
        while let Some(next) = rim.remove(&at) {
            at = next;
            if at == first {
                break;
            }
            ring.push(at);
        }
        let height = |v: usize| dot(verts[v], axis);
        let level = height(ring[0]);
        if at != first || ring.len() < 3 || ring.iter().any(|v| (height(*v) - level).abs() > 0.02) {
            return Err("only a round hole or boss with flat ends can be moved".into());
        }
        let mid = ring
            .iter()
            .fold(Vec3::new(0.0, 0.0, 0.0), |a, v| a + verts[*v])
            * (1.0 / ring.len() as f64);
        verts.push(mid);
        let c = verts.len() - 1;
        for j in 0..ring.len() {
            tris.push([ring[(j + 1) % ring.len()], ring[j], c]);
        }
    }
    if hole {
        tris.iter_mut().for_each(|t| t.swap(0, 1));
    }
    let plug = made(&verts, &tris)?;
    let there = plug.translate(d);
    let out = if hole {
        m.boolean(&plug, OpType::Add)
            .boolean(&there, OpType::Subtract)
    } else {
        m.boolean(&plug, OpType::Subtract)
            .boolean(&there, OpType::Add)
    };
    if hole && (m.volume() - out.volume()).abs() > plug.volume() * 0.9 {
        return Err("the hole would leave the part there".into());
    }
    Ok(out)
}

/// A web of even thickness, from a line down to whatever it meets.
pub fn rib(m: &Manifold, line: &[Vec3], way: Vec3, wide: f64) -> Result<Manifold, String> {
    if line.len() < 2 {
        return Err("a rib needs a line of two points or more".into());
    }
    if size(way) < 1e-9 {
        return Err("the direction of a rib cannot be [0, 0, 0]".into());
    }
    let b = m.bounding_box();
    let (way, far) = (
        unit(way),
        size(b.max - b.min) + size(line[0] - (b.min + b.max) * 0.5) + 10.0,
    );
    let mut out = m.clone();
    for w in line.windows(2) {
        let (p, q) = (w[0], w[1]);
        let side = cross(q - p, way);
        if size(side) < 1e-6 * size(q - p).max(1e-9) || size(q - p) < 1e-6 {
            return Err("the rib's line runs along its own direction".into());
        }
        let t = unit(side) * (wide / 2.0);
        // Both ends reach a little into what they lean on.
        let l = unit(q - p) * 0.01;
        let (p, q) = (p - l, q + l);
        let box8 = [
            p - t,
            q - t,
            q + t,
            p + t,
            p - t + way * far,
            q - t + way * far,
            q + t + way * far,
            p + t + way * far,
        ];
        let web = Manifold::hull(&box8);
        let rest = web.boolean(m, OpType::Subtract);
        let mut got = false;
        for piece in rest.decompose() {
            let (verts, _) = crate::mesh::welded(&piece);
            let (near, end) = verts.iter().fold((f64::MAX, f64::MIN), |(a, b), v| {
                (a.min(dot(*v, way)), b.max(dot(*v, way)))
            });
            let start = dot(p, way).min(dot(q, way));
            // Behind the first wall it meets there is more space, not rib.
            if near > dot(p, way).max(dot(q, way)) + 0.02 {
                continue;
            }
            if end > start + far - 1.0 {
                return Err(
                    "the rib does not meet the part everywhere below its line; bring the ends onto the part or turn the direction"
                        .into(),
                );
            }
            out = out.boolean(&piece, OpType::Add);
            got = true;
        }
        if !got {
            return Err("there is no room for a rib between that line and the part".into());
        }
    }
    Ok(out)
}
