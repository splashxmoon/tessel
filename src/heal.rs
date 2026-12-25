//! Taking faces off a shape and closing the gap, giving a face a thickness,
//! walls of different thickness, and what a face looks like flat. These read
//! the same faces a person clicks.
use super::*;

type Poly = Vec<[f64; 2]>;

/// The directions a sketch on a face has: right, up and out.
pub fn frame(n: Vec3) -> [Vec3; 3] {
    [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
        .map(|(a, b, c)| stand_way(n, Vec3::new(a, b, c)))
}
/// The shape as seen from the plane through `p` facing `n`: the plane is z = 0.
pub fn laid(m: &Manifold, p: Vec3, n: Vec3) -> Manifold {
    let [x, y, z] = frame(n);
    m.transform(&Mat3x4 {
        x: Vec3::new(x.x, y.x, z.x),
        y: Vec3::new(x.y, y.y, z.y),
        z: Vec3::new(x.z, y.z, z.z),
        w: Vec3::new(-dot(x, p), -dot(y, p), -dot(z, p)),
    })
}

/// The edges of some triangles that no second one of them shares, the way round the triangles have them.
fn rim(s: &Skin, on: &dyn Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut open: HashMap<(usize, usize), ()> = HashMap::new();
    for (i, t) in s.tris.iter().enumerate().filter(|(i, _)| on(*i)) {
        let _ = i;
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if open.remove(&(b, a)).is_none() {
                open.insert((a, b), ());
            }
        }
    }
    let mut out: Vec<_> = open.into_keys().collect();
    out.sort_unstable();
    out
}

/// The outline of a flat face with its holes, in the directions `frame` gives.
/// Also a point of the plane and the way it faces.
pub fn outline(m: &Manifold, p: Vec3, n: Vec3) -> Result<(Vec<Poly>, Vec3, Vec3), String> {
    let s = Skin::of(m);
    let face = s.face_at(p, unit(n))?;
    if !s.flat[face as usize] {
        return Err("that face is curved, so it has no flat outline; choose a flat face".into());
    }
    let first = s.face.iter().position(|f| *f == face).unwrap_or(0);
    let n = tidy(s.normal[first]);
    let on = s.verts[s.tris[first][0]];
    let p = p + n * dot(on - p, n);
    let [x, y, _] = frame(n);
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    for (a, b) in rim(&s, &|i| s.face[i] == face) {
        next.entry(a).or_default().push(b);
    }
    let mut out = Vec::new();
    while let Some(start) = next.keys().min().copied() {
        let (mut line, mut at) = (Vec::new(), start);
        while let Some(l) = next.get_mut(&at) {
            let to = l.pop().unwrap_or(start);
            if l.is_empty() {
                next.remove(&at);
            }
            let v = s.verts[at] - p;
            line.push([dot(v, x), dot(v, y)]);
            at = to;
            if at == start {
                break;
            }
        }
        if line.len() > 2 {
            out.push(line);
        }
    }
    Ok((out, p, n))
}
/// A direction that is all but along an axis, along it.
fn tidy(n: Vec3) -> Vec3 {
    let r = |v: f64| {
        if (v - v.round()).abs() < 1e-7 {
            v.round()
        } else {
            v
        }
    };
    unit(Vec3::new(r(n.x), r(n.y), r(n.z)))
}

/// A face made into a plate of its own, `d` thick, outwards or, below zero, inwards.
pub fn thicken(m: &Manifold, faces: &[(Vec3, Vec3)], d: f64) -> Result<Manifold, String> {
    if d.abs() < 1e-6 {
        return Err("the thickness cannot be zero".into());
    }
    let s = Skin::of(m);
    let mut on = vec![false; s.flat.len()];
    for (p, n) in faces {
        on[s.face_at(*p, unit(*n))? as usize] = true;
    }
    // Each corner goes square to the chosen faces that meet in it.
    let mut ways: HashMap<usize, Vec<Vec3>> = HashMap::new();
    for (i, t) in s
        .tris
        .iter()
        .enumerate()
        .filter(|(i, _)| on[s.face[*i] as usize])
    {
        for v in t {
            let l = ways.entry(*v).or_default();
            if !l.iter().any(|n| dot(*n, s.normal[i]) > 0.99999) {
                l.push(s.normal[i]);
            }
        }
    }
    let go: HashMap<usize, Vec3> = ways
        .into_iter()
        .map(|(v, l)| (v, reshape::settle(l.iter().map(|n| (*n, d)))))
        .collect();
    slab(&s, &on, &go, d)
}

/// What bounds the gap that a removed face leaves.
enum Side {
    /// The material lies behind these planes.
    Behind(Vec<(Vec3, f64)>),
    /// It lies in front of this one.
    Front(Vec3, f64),
    /// It lies all round a hollow with these walls.
    Around(Vec<(Vec3, f64)>),
}

/// Takes faces away and lets the ones beside them run on until they meet: a
/// hole or a pocket closes, a boss goes, a rounded or bevelled edge is sharp
/// again.
pub fn delete_faces(m: &Manifold, picks: &[(Vec3, Vec3)]) -> Result<Manifold, String> {
    let s = Skin::of(m);
    let count = s.flat.len();
    let mut on = vec![false; count];
    for (p, n) in picks {
        on[s.face_at(*p, unit(*n))? as usize] = true;
    }
    let mut owner: HashMap<(usize, usize), usize> = HashMap::new();
    for (i, t) in s.tris.iter().enumerate() {
        for k in 0..3 {
            owner.insert((t[k], t[(k + 1) % 3]), i);
        }
    }
    let mut beside: Vec<Vec<u32>> = vec![Vec::new(); count];
    for ((a, b), i) in &owner {
        if let Some(j) = owner.get(&(*b, *a)) {
            let (f, g) = (s.face[*i], s.face[*j]);
            if f != g && !beside[f as usize].contains(&g) {
                beside[f as usize].push(g);
            }
        }
    }
    // The floor of a hole and the top of a boss go with their walls.
    loop {
        let more: Vec<usize> = (0..count)
            .filter(|f| !on[*f] && !beside[*f].is_empty())
            .filter(|f| beside[*f].iter().all(|g| on[*g as usize]))
            .collect();
        if more.is_empty() {
            break;
        }
        more.into_iter().for_each(|f| on[f] = true);
    }
    if on.iter().all(|f| *f) {
        return Err(
            "nothing would be left to close the shape with; choose the faces of one hole, pocket, boss or rounding"
                .into(),
        );
    }
    let mut out = m.clone();
    let mut done = vec![false; count];
    for first in 0..count {
        if !on[first] || done[first] {
            continue;
        }
        let (mut group, mut k) = (vec![first as u32], 0);
        done[first] = true;
        while k < group.len() {
            for g in &beside[group[k] as usize] {
                if on[*g as usize] && !done[*g as usize] {
                    done[*g as usize] = true;
                    group.push(*g);
                }
            }
            k += 1;
        }
        let (change, op) = gap(m, &s, &owner, &group)?;
        out = out.boolean(&change, op);
    }
    if out.is_empty() {
        return Err("nothing would be left of the shape".into());
    }
    Ok(out)
}

/// What has to be added or cut so that these faces are gone.
fn gap(
    m: &Manifold,
    s: &Skin,
    owner: &HashMap<(usize, usize), usize>,
    group: &[u32],
) -> Result<(Manifold, OpType), String> {
    let no = "the faces beside it do not meet when they run on, so the gap stays open. Choose all the faces of the hole, pocket, boss or rounding";
    let gone = |i: usize| group.contains(&s.face[i]);
    let old: Vec<usize> = (0..s.tris.len()).filter(|i| gone(*i)).collect();
    let mut points: Vec<usize> = old.iter().flat_map(|i| s.tris[*i]).collect();
    points.sort_unstable();
    points.dedup();
    let points: Vec<Vec3> = points.into_iter().map(|v| s.verts[v]).collect();
    let mut walls: HashMap<u32, Vec<(Vec3, f64)>> = HashMap::new();
    for (a, b) in rim(s, &gone) {
        let Some(t) = owner.get(&(b, a)) else {
            continue;
        };
        let n = s.normal[*t];
        let l = walls.entry(s.face[*t]).or_default();
        if !l.iter().any(|(k, _)| dot(*k, n) > 0.999999) {
            l.push((n, dot(n, s.verts[a])));
        }
    }
    let eps = 0.02;
    let mut sides = Vec::new();
    let mut trims = false;
    let mut walls: Vec<_> = walls.into_iter().collect();
    walls.sort_by_key(|w| w.0);
    for (face, planes) in walls {
        let off = |(n, d): &(Vec3, f64), p: &Vec3| dot(*n, *p) - d;
        if planes
            .iter()
            .all(|w| points.iter().all(|p| off(w, p) <= eps))
        {
            sides.push(Side::Behind(planes));
        } else if s.flat[face as usize] {
            let (n, d) = planes[0];
            if points.iter().any(|p| off(&planes[0], p) < -eps) {
                return Err(no.into());
            }
            trims = true;
            sides.push(Side::Front(n, d));
        } else if points
            .iter()
            .all(|p| planes.iter().any(|w| off(w, p) <= eps))
        {
            sides.push(Side::Around(planes));
        } else {
            return Err(
                "a curved face beside it cannot run on to close the gap; undo the step that made it in History instead"
                    .into(),
            );
        }
    }
    if sides.is_empty() {
        return Err(no.into());
    }
    let b = m.bounding_box();
    let far = size(b.max - b.min) + 10.0;
    let mid = (b.min + b.max) * 0.5;
    let all = Manifold::cube(Vec3::new(4.0 * far, 4.0 * far, 4.0 * far), true).translate(mid);
    let mut room = all.clone();
    for side in &sides {
        room = match side {
            Side::Behind(l) => l
                .iter()
                .fold(room, |r, (n, d)| r.trim_by_plane(*n * -1.0, -d)),
            Side::Front(n, d) => room.trim_by_plane(*n, *d),
            Side::Around(l) => {
                let hollow = l
                    .iter()
                    .fold(all.clone(), |r, (n, d)| r.trim_by_plane(*n, *d));
                room.boolean(&hollow, OpType::Subtract)
            }
        };
    }
    let op = if trims { OpType::Subtract } else { OpType::Add };
    let room = if trims {
        room.boolean(m, OpType::Intersect)
    } else {
        room.boolean(m, OpType::Subtract)
    };
    // Every side of what is added or cut lies on a face that goes or on one
    // that runs on. Anything else means it reached into another part.
    let planes: Vec<(Vec3, f64)> = sides
        .iter()
        .flat_map(|s| match s {
            Side::Behind(l) | Side::Around(l) => l.clone(),
            Side::Front(n, d) => vec![(*n, *d)],
        })
        .collect();
    let on_old = |c: Vec3, n: Vec3| {
        old.iter().any(|i| {
            dot(s.normal[*i], n).abs() > 0.99
                && to_triangle(c, s.tris[*i].map(|v| s.verts[v])) < 5e-3
        })
    };
    let mut parts = Vec::new();
    for piece in room.decompose() {
        let (verts, tris) = crate::mesh::welded(&piece);
        let (mut touches, mut strays) = (0.0, 0.0);
        for t in tris {
            let c = t.map(|v| verts[v]);
            let k = cross(c[1] - c[0], c[2] - c[0]);
            let area = size(k) / 2.0;
            if area < 1e-6 {
                continue;
            }
            let (mid, n) = ((c[0] + c[1] + c[2]) * (1.0 / 3.0), unit(k));
            if on_old(mid, n) {
                touches += area;
            } else if !planes
                .iter()
                .any(|(w, d)| dot(*w, n).abs() > 0.999 && (dot(*w, mid) - d).abs() < 0.01)
            {
                strays += area;
            }
        }
        if touches > 1e-5 {
            if strays > 1e-3 + touches * 1e-3 {
                return Err(no.into());
            }
            parts.push(piece);
        }
    }
    if parts.is_empty() {
        return Err(no.into());
    }
    Ok((Manifold::batch_boolean(&parts, OpType::Add), op))
}

/// Hollows a shape out. The faces in `open` are left off, and those in `own`
/// get a wall of their own.
pub fn shell(
    m: &Manifold,
    wall: f64,
    open: &[(Vec3, Vec3)],
    own: &[(Vec3, Vec3, f64)],
) -> Result<Manifold, String> {
    if m.num_tri() > 3000 {
        return Err("that shape has too much detail to hollow: do it before adding holes, threads or rounded edges".into());
    }
    let s = Skin::of(m);
    // Said about the shape as it is, before anything moves.
    let mut faces = Vec::new();
    for (p, n, to) in open
        .iter()
        .map(|(p, n)| (*p, *n, None))
        .chain(own.iter().map(|(p, n, w)| (*p, *n, Some(*w))))
    {
        let f = s.face_at(p, unit(n))?;
        if !s.flat[f as usize] {
            return Err("only flat faces can be left open or have a wall of their own".into());
        }
        if faces.iter().any(|(g, _, _, _)| *g == f) {
            return Err("the same face is named twice for the shell".into());
        }
        let first = s.face.iter().position(|g| *g == f).unwrap_or(0);
        let t = s.tris[first];
        let mid = (s.verts[t[0]] + s.verts[t[1]] + s.verts[t[2]]) * (1.0 / 3.0);
        faces.push((f, mid, s.normal[first], to));
    }
    let ball = Manifold::sphere(wall, 12);
    let hollow = |w: f64| {
        m.minkowski_difference(&if w == wall {
            ball.clone()
        } else {
            Manifold::sphere(w, 12)
        })
    };
    let mut inside = hollow(wall);
    if inside.is_empty() {
        let best = most(wall, |w| !hollow(w).is_empty());
        return Err(format!(
            "walls of {} mm fill the whole shape{}",
            short(wall),
            best.map_or(String::new(), |b| format!("; up to {} mm works", short(b)))
        ));
    }
    for (_, _, n, to) in &faces {
        let by = to.map_or(wall + 1.0, |w| wall - w);
        if by.abs() < 1e-9 {
            continue;
        }
        // The matching face of the hollow is the one furthest that way.
        let k = Skin::of(&inside);
        let at = (0..k.tris.len())
            .filter(|i| dot(k.normal[*i], *n) > 0.9999)
            .max_by(|a, b| {
                let h = |i: &usize| dot(k.verts[k.tris[*i][0]], *n);
                h(a).total_cmp(&h(b))
            });
        let Some(i) = at else {
            return Err("the hollow has no face behind one of those; use a thinner wall".into());
        };
        let t = k.tris[i];
        let mid = (k.verts[t[0]] + k.verts[t[1]] + k.verts[t[2]]) * (1.0 / 3.0);
        inside = push_face(&inside, mid, *n, by).map_err(|_| {
            format!(
                "a wall of {} mm leaves no hollow behind it",
                short(to.unwrap_or(wall))
            )
        })?;
    }
    let out = m.boolean(&inside, OpType::Subtract);
    if out.is_empty() {
        return Err("nothing would be left of the shape".into());
    }
    Ok(out)
}

/// The largest value below one that failed for which it does work, to two
/// figures, so that an error can say what to use instead.
pub fn most(failed: f64, works: impl Fn(f64) -> bool) -> Option<f64> {
    let (mut lo, mut hi) = (0.0, failed);
    for _ in 0..7 {
        let mid = (lo + hi) / 2.0;
        if works(mid) { lo = mid } else { hi = mid }
    }
    if lo <= 0.0 {
        return None;
    }
    let step = 10f64.powf(lo.log10().floor() - 1.0);
    let v = (lo / step).floor() * step;
    // Rounding down can only make it smaller, but it is said, so it is tried.
    (v > 0.0 && works(v)).then_some(v)
}

/// How far a round face reaches along its axis: what it is, and its low and
/// high end measured from the point `form` gives.
pub fn run_of(m: &Manifold, p: Vec3, n: Vec3) -> Result<(reshape::Form, f64, f64), String> {
    let f = reshape::form(m, p, n)?;
    let reshape::Form::Round { p: on, axis, .. } = f else {
        return Ok((f, 0.0, 0.0));
    };
    let s = Skin::of(m);
    let face = s.face_at(p, unit(n))?;
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for (i, t) in s.tris.iter().enumerate() {
        if s.face[i] == face {
            for v in t {
                let h = dot(s.verts[*v] - on, axis);
                (lo, hi) = (lo.min(h), hi.max(h));
            }
        }
    }
    Ok((f, lo, hi))
}
