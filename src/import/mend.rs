//! Mending a mesh on request. Every step that changes something says so, and
//! a shape that had to be made up is called a guess. The file itself is never
//! touched: what comes out is kept as a new one.
use super::*;

/// How far apart corners that belong together may be, of the part's size.
const NEAR: [f64; 3] = [1e-6, 1e-5, 1e-4];
/// Bodies that touch along an edge are parted by this, in mm, as one edge
/// can't belong to two solids. Far below what any machine makes.
const PART: f32 = 0.001;
/// How far from flat the rim of a hole may be, of its size, to call it flat.
const FLAT: f64 = 1e-3;

type Tri = [u32; 3];
type Pairs = Vec<(u32, u32, bool)>;

pub(super) struct Mended {
    pub mesh: Mesh,
    pub did: Vec<String>,
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
fn span(m: &Mesh) -> f64 {
    let (lo, hi) = m.bounds();
    let d = sub(hi, lo);
    (dot(d, d) as f64).sqrt()
}

/// Every side of every triangle by its edge: low end, high end, triangle, and
/// whether the triangle runs from low to high.
fn sides(tris: &[Tri]) -> Vec<(u32, u32, u32, bool)> {
    let mut l: Vec<_> = (0..tris.len())
        .flat_map(|n| {
            let t = tris[n];
            (0..3).map(move |k| {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                (a.min(b), a.max(b), n as u32, a < b)
            })
        })
        .collect();
    l.par_sort_unstable();
    l
}
fn by_edge(s: &[(u32, u32, u32, bool)]) -> impl Iterator<Item = &[(u32, u32, u32, bool)]> {
    s.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
}

/// Corners on open edges that nearly meet are made one.
fn weld(m: &mut Mesh, far: f64) -> usize {
    let s = sides(&m.tris);
    let mut rim: Vec<u32> = by_edge(&s)
        .filter(|e| e.len() == 1)
        .flat_map(|e| [e[0].0, e[0].1])
        .collect();
    rim.sort_unstable();
    rim.dedup();
    let cell = |v: V3| v.map(|x| (x as f64 / far).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut to: Vec<u32> = (0..m.verts.len() as u32).collect();
    let mut joined = 0;
    for i in rim {
        let v = m.verts[i as usize];
        let c = cell(v);
        let mut best = (far * far, None);
        for n in 0..27i64 {
            let near = [c[0] + n % 3 - 1, c[1] + n / 3 % 3 - 1, c[2] + n / 9 - 1];
            for &o in grid.get(&near).into_iter().flatten() {
                let d = sub(v, m.verts[o as usize]);
                let d = dot(d, d) as f64;
                if d <= best.0 {
                    best = (d, Some(o));
                }
            }
        }
        match best.1 {
            Some(o) => {
                to[i as usize] = o;
                joined += 1;
            }
            None => grid.entry(c).or_default().push(i),
        }
    }
    if joined > 0 {
        m.tris
            .iter_mut()
            .for_each(|t| *t = t.map(|i| to[i as usize]));
        m.tris.retain(whole);
    }
    joined
}

/// Triangles on the same three corners. One and its reverse make a sheet
/// without thickness, and both go.
fn single(tris: &mut Vec<Tri>) -> usize {
    let mut seen: HashMap<Tri, i64> = HashMap::new();
    let sorted = |t: &Tri| {
        let mut s = *t;
        s.sort_unstable();
        // Whether it runs the way the sorted corners do.
        let k = t.iter().position(|v| *v == s[0]).unwrap_or(0);
        (s, if t[(k + 1) % 3] == s[1] { 1 } else { -1 })
    };
    for t in tris.iter() {
        let (s, way) = sorted(t);
        *seen.entry(s).or_default() += way;
    }
    let before = tris.len();
    if seen.len() == before {
        return 0;
    }
    tris.retain(|t| {
        let (s, way) = sorted(t);
        match seen.get_mut(&s) {
            Some(n) if n.signum() == way => {
                *n = 0;
                true
            }
            _ => false,
        }
    });
    before - tris.len()
}

/// Triangles that hang on an edge which has enough without them.
fn flaps(tris: &mut Vec<Tri>) -> usize {
    let before = tris.len();
    for _ in 0..50 {
        let mut marks = vec![0u8; tris.len()];
        let s = sides(tris);
        for e in by_edge(&s) {
            let bit = match e.len() {
                1 => 1,
                2 => 0,
                n if n % 2 == 1 => 2,
                _ => 0,
            };
            e.iter().for_each(|x| marks[x.2 as usize] |= bit);
        }
        if !marks.contains(&3) {
            break;
        }
        let mut i = 0;
        tris.retain(|_| {
            i += 1;
            marks[i - 1] != 3
        });
    }
    before - tris.len()
}

/// Which triangles are neighbours, and whether they agree on which side is
/// out. Around an edge of several bodies, those with solid between them.
fn neighbours(m: &Mesh) -> (Pairs, Vec<(u32, u32)>, usize) {
    let (mut out, mut touching, mut unclear) = (Vec::new(), Vec::new(), 0);
    let s = sides(&m.tris);
    for e in by_edge(&s) {
        match e {
            [_] => {}
            [p, q] => out.push((p.2, q.2, p.3 != q.3)),
            _ => {
                let (a, b) = (m.verts[e[0].0 as usize], m.verts[e[0].1 as usize]);
                let along = crate::mesh::norm(sub(b, a));
                let third = |t: u32| {
                    let t = m.tris[t as usize];
                    let c = t.iter().find(|v| **v != e[0].0 && **v != e[0].1);
                    let d = sub(m.verts[*c.unwrap_or(&t[0]) as usize], a);
                    let k = dot(d, along);
                    [0, 1, 2].map(|i| d[i] - along[i] * k)
                };
                let x = crate::mesh::norm(third(e[0].2));
                let y = cross(along, x);
                let mut round: Vec<(f32, u32, bool)> = e
                    .iter()
                    .map(|s| {
                        let d = third(s.2);
                        (dot(d, y).atan2(dot(d, x)), s.2, s.3)
                    })
                    .collect();
                round.sort_by(|a, b| a.0.total_cmp(&b.0));
                let n = round.len();
                // One that runs along the edge has its solid behind it.
                let pairs: Vec<_> = (0..n)
                    .filter(|&i| round[i].2 && !round[(i + n - 1) % n].2)
                    .map(|i| (round[i].1, round[(i + n - 1) % n].1, true))
                    .collect();
                if pairs.len() * 2 == n {
                    touching.push((e[0].0, e[0].1));
                    out.extend(pairs);
                } else {
                    unclear += 1;
                }
            }
        }
    }
    (out, touching, unclear)
}

/// Turns triangles so that neighbours agree, the fewest in each run. None for
/// a surface with only one side, as a Moebius strip has.
fn agree(tris: &mut [Tri], pairs: &Pairs) -> Option<usize> {
    let mut next: Vec<Vec<(u32, bool)>> = vec![Vec::new(); tris.len()];
    for &(a, b, same) in pairs {
        next[a as usize].push((b, same));
        next[b as usize].push((a, same));
    }
    let mut way: Vec<Option<bool>> = vec![None; tris.len()];
    let mut turned = 0;
    for seed in 0..tris.len() {
        if way[seed].is_some() {
            continue;
        }
        way[seed] = Some(false);
        let mut run = vec![seed as u32];
        let mut at = 0;
        while let Some(&t) = run.get(at) {
            at += 1;
            let mine = way[t as usize] == Some(true);
            for &(o, same) in &next[t as usize] {
                let want = mine == same;
                match way[o as usize] {
                    None => {
                        way[o as usize] = Some(want);
                        run.push(o);
                    }
                    Some(w) if w != want => return None,
                    _ => {}
                }
            }
        }
        let against = run.iter().filter(|t| way[**t as usize] == Some(true));
        let against = against.count();
        let most = against * 2 > run.len();
        for &t in &run {
            if (way[t as usize] == Some(true)) != most {
                tris[t as usize].swap(1, 2);
                turned += 1;
            }
        }
    }
    Some(turned)
}

/// Gives every sheet of triangles around a corner a corner of its own.
fn part(m: &mut Mesh, touching: &[(u32, u32)]) {
    let (pairs, _, _) = neighbours(m);
    let mut same = Joined::new(m.tris.len() * 3);
    let corner = |t: u32, v: u32| {
        let k = m.tris[t as usize].iter().position(|x| *x == v);
        k.map(|k| t * 3 + k as u32)
    };
    for &(a, b, _) in &pairs {
        for v in m.tris[a as usize] {
            if let (Some(x), Some(y)) = (corner(a, v), corner(b, v)) {
                same.join(x, y);
            }
        }
    }
    let edge: HashSet<u32> = touching.iter().flat_map(|e| [e.0, e.1]).collect();
    let mut made: HashMap<u32, u32> = HashMap::new();
    let mut verts: Vec<V3> = Vec::with_capacity(m.verts.len());
    // For those on a shared edge: which way their own triangles lie.
    let mut lean: Vec<V3> = Vec::new();
    let mut out = Vec::with_capacity(m.tris.len());
    for (n, t) in m.tris.iter().enumerate() {
        out.push([0, 1, 2].map(|k| {
            let class = same.of((n * 3 + k) as u32);
            let i = *made.entry(class).or_insert_with(|| {
                verts.push(m.verts[t[k] as usize]);
                lean.push([0.0; 3]);
                verts.len() as u32 - 1
            });
            if edge.contains(&t[k]) {
                for o in [t[(k + 1) % 3], t[(k + 2) % 3]] {
                    let d = crate::mesh::norm(sub(m.verts[o as usize], m.verts[t[k] as usize]));
                    (0..3).for_each(|x| lean[i as usize][x] += d[x]);
                }
            }
            i
        }));
    }
    for (v, d) in verts.iter_mut().zip(lean) {
        if d != [0.0; 3] {
            let d = crate::mesh::norm(d);
            (0..3).for_each(|k| v[k] += d[k] * PART);
        }
    }
    (m.verts, m.tris) = (verts, out);
}

/// Closes the holes: how many, how many without a flat rim, and their area.
fn close(m: &mut Mesh) -> (usize, usize, f64) {
    let mut after: HashMap<u32, u32> = HashMap::new();
    let s = sides(&m.tris);
    for e in by_edge(&s).filter(|e| e.len() == 1) {
        let (a, b, _, up) = e[0];
        // The other way round from the triangle that is there.
        let (from, to) = if up { (b, a) } else { (a, b) };
        after.insert(from, to);
    }
    let mut starts: Vec<u32> = after.keys().copied().collect();
    starts.sort_unstable();
    let (mut holes, mut bent, mut filled) = (0, 0, 0.0);
    for s in starts {
        let mut rim = Vec::new();
        let mut at = s;
        while let Some(n) = after.remove(&at) {
            rim.push(at);
            at = n;
        }
        if at != s || rim.len() < 3 {
            continue;
        }
        let p: Vec<[f64; 3]> = rim
            .iter()
            .map(|i| m.verts[*i as usize].map(f64::from))
            .collect();
        let n = p.len();
        let mid = [0, 1, 2].map(|k| p.iter().map(|v| v[k]).sum::<f64>() / n as f64);
        let mut up = [0.0f64; 3];
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            for k in 0..3 {
                let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                up[k] += (a[u] - mid[u]) * (b[v] - mid[v]) - (a[v] - mid[v]) * (b[u] - mid[u]);
            }
        }
        let size = up.iter().map(|x| x * x).sum::<f64>().sqrt();
        let wide = p
            .iter()
            .map(|v| (0..3).map(|k| (v[k] - mid[k]).powi(2)).sum::<f64>().sqrt())
            .fold(0.0, f64::max);
        let off = p
            .iter()
            .map(|v| (0..3).map(|k| (v[k] - mid[k]) * up[k]).sum::<f64>().abs() / size.max(1e-30))
            .fold(0.0, f64::max);
        holes += 1;
        filled += size / 2.0;
        let flat = size > 1e-12 && off <= FLAT * wide;
        // A slit without any width is closed, not filled.
        bent += usize::from(!flat && size > 1e-6 * wide * wide);
        let cut = if flat { meshes::cut_up(&p) } else { Vec::new() };
        if cut.len() == n - 2 {
            m.tris
                .extend(cut.iter().map(|t| t.map(|i| rim[i as usize])));
        } else {
            let c = m.verts.len() as u32;
            m.verts.push(mid.map(|x| x as f32));
            m.tris.extend((0..n).map(|i| [rim[i], rim[(i + 1) % n], c]));
        }
    }
    (holes, bent, filled)
}

/// Bodies that face inwards though they are no hollow of another.
fn outwards(m: &mut Mesh) -> usize {
    let mut group = Joined::new(m.verts.len());
    for t in &m.tris {
        group.join(t[0], t[1]);
        group.join(t[1], t[2]);
    }
    let mut bodies: HashMap<u32, (Body, Vec<usize>)> = HashMap::new();
    for (n, t) in m.tris.iter().enumerate() {
        let c = t.map(|i| m.verts[i as usize]);
        let b = bodies
            .entry(group.of(t[0]))
            .or_insert_with(|| (Body::new(c[0]), Vec::new()));
        b.0.take(c, false);
        b.1.push(n);
    }
    let all: Vec<_> = bodies.into_values().collect();
    let within = |a: &Body, b: &Body| (0..3).all(|k| b.lo[k] <= a.lo[k] && a.hi[k] <= b.hi[k]);
    let wrong: Vec<usize> = (0..all.len())
        .filter(|&i| {
            let b = &all[i].0;
            let out = |o: &(Body, Vec<usize>)| o.0.volume > -b.volume && within(b, &o.0);
            b.volume < 0.0 && !all.iter().any(out)
        })
        .collect();
    for &i in &wrong {
        all[i].1.iter().for_each(|t| m.tris[*t].swap(1, 2));
    }
    wrong.len()
}

/// Makes a closed solid of a mesh, or says why it can't be done.
pub(super) fn mend(mesh: &Mesh, cancel: &AtomicBool) -> Result<Mended, String> {
    let mut m = mesh.clone();
    let mut did = Vec::new();
    m.tris.retain(whole);
    let size = span(&m);
    let surface = |m: &Mesh| -> f64 {
        let one = |t: &Tri| {
            let [a, b, c] = t.map(|i| m.verts[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            (dot(n, n) as f64).sqrt() / 2.0
        };
        m.tris.iter().map(one).sum()
    };
    let open = |m: &Mesh| by_edge(&sides(&m.tris)).any(|e| e.len() == 1);
    let mut joined = (0, 0.0);
    for near in NEAR {
        go_on(cancel)?;
        if !open(&m) {
            break;
        }
        let n = weld(&mut m, size * near);
        if n > 0 {
            joined = (joined.0 + n, size * near);
        }
    }
    if joined.0 > 0 {
        did.push(format!(
            "Joined {} that nearly met, up to {} mm apart.",
            count(joined.0, "corner", "corners"),
            short(joined.1)
        ));
    }
    let twice = single(&mut m.tris);
    if twice > 0 {
        did.push(format!(
            "Took out {} that lay on another.",
            count(twice, "triangle", "triangles")
        ));
    }
    let loose = flaps(&mut m.tris);
    if loose > 0 {
        did.push(format!(
            "Took out {} that hung loose on the surface.",
            count(loose, "triangle", "triangles")
        ));
    }
    if m.tris.is_empty() {
        return Err("nothing was left of it that has an inside".into());
    }
    go_on(cancel)?;
    let turned = {
        // Only edges of two tell who agrees; around the others it is looked
        // up once they do.
        let two: Pairs = by_edge(&sides(&m.tris))
            .filter(|e| e.len() == 2)
            .map(|e| (e[0].2, e[1].2, e[0].3 != e[1].3))
            .collect();
        agree(&mut m.tris, &two).ok_or("its surface has only one side, so it has no inside")?
    };
    if turned > 0 {
        did.push(format!(
            "Turned {} to face the same way as those around.",
            count(turned, "triangle", "triangles")
        ));
    }
    let inside = outwards(&mut m);
    go_on(cancel)?;
    let (_, touching, unclear) = neighbours(&m);
    if unclear > 0 {
        return Err(format!(
            "{} where it is not clear which side is inside",
            count(
                unclear,
                "edge joins several surfaces,",
                "edges join several surfaces,"
            )
        ));
    }
    part(&mut m, &touching);
    if !touching.is_empty() {
        did.push(format!(
            "Parted {} where bodies touch, by {} mm.",
            count(touching.len(), "edge", "edges"),
            PART
        ));
    }
    go_on(cancel)?;
    let all = surface(&m);
    let (holes, bent, filled) = close(&mut m);
    if holes > 0 {
        let share = 100.0 * filled / all.max(1e-30);
        let share = if share < 1.0 {
            "less than 1".into()
        } else {
            format!("{share:.0}")
        };
        did.push(format!(
            "Closed {}, {share}% of the surface.",
            count(holes, "hole", "holes")
        ));
    }
    if bent > 0 {
        did.push(format!(
            "{} no flat rim, so the shape there is a guess. Look at it before you use it.",
            count(bent, "of the holes had", "of the holes had")
        ));
    }
    let turned = inside + outwards(&mut m);
    if turned > 0 {
        did.push(format!(
            "Turned {} that {} inside out.",
            count(turned, "body", "bodies"),
            if turned == 1 { "was" } else { "were" }
        ));
    }
    Ok(Mended { mesh: m, did })
}
