//! What goes in a hole, and whether it holds: the screw that fits a place that
//! was clicked, with its washer, nut and holes; and a check of every screw in
//! the model for its length, its hold and whether a tool gets to it.
use super::*;
use crate::catalogue::{
    BOARDS, CLEAR, Family, Fits, Item, Role, family, role_of, screw_for, size_for,
};
use crate::inspect::{Round, rounds};

/// A round wall on a line: how deep below a point it starts and ends.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bore {
    pub part: usize,
    pub d: f64,
    pub from: f64,
    pub to: f64,
}
/// Solid stuff on a line, by depth.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    pub part: usize,
    pub from: f64,
    pub to: f64,
}

/// The surfaces of a model, measured once for all its screws. Parts of one
/// kind in the catalogue are not measured at all: their sizes are known.
pub(crate) struct Prep<'a> {
    pub m: &'a Model,
    pub boxes: Vec<(P3, P3)>,
    rounds: Vec<std::sync::OnceLock<Vec<Round>>>,
}
impl<'a> Prep<'a> {
    pub fn new(m: &'a Model) -> Self {
        Prep {
            m,
            boxes: boxes(m),
            rounds: m.parts.iter().map(|_| Default::default()).collect(),
        }
    }
    pub fn rounds(&self, i: usize) -> &[Round] {
        self.rounds[i].get_or_init(|| rounds(&self.m.parts[i].mesh))
    }
    /// Parts whose box a thick line runs through, `z` being the way up.
    fn on_line(&self, p: P3, z: P3, up: f64, down: f64, r: f64) -> Vec<usize> {
        let (a, b) = (plus(p, z, up), plus(p, z, -down));
        (0..self.boxes.len())
            .filter(|i| {
                let (lo, hi) = self.boxes[*i];
                // The slab test, on a box made thicker by the radius.
                let (mut from, mut to) = (0.0f64, 1.0f64);
                (0..3).all(|k| {
                    let d = b[k] - a[k];
                    let (l, h) = (lo[k] - r - a[k], hi[k] + r - a[k]);
                    if d.abs() < 1e-9 {
                        return l <= 0.0 && h >= 0.0;
                    }
                    let (s, t) = (l / d, h / d);
                    from = from.max(s.min(t));
                    to = to.min(s.max(t));
                    from <= to
                })
            })
            .collect()
    }
    /// The holes on one line with an axis, the highest first.
    pub fn bores(&self, p: P3, z: P3, long: f64, skip: &[usize]) -> Vec<Bore> {
        let mut out = Vec::new();
        for i in self.on_line(p, z, long, long, 0.0) {
            if skip.contains(&i) {
                continue;
            }
            for r in self.rounds(i).iter().filter(|r| r.hole) {
                let w = less(r.to, r.from);
                let l = dot(w, w).sqrt();
                if l < 1e-6 || dot(w, z).abs() / l < 0.9995 {
                    continue;
                }
                let g = less(r.from, p);
                let off = less(g, z.map(|k| k * dot(g, z)));
                if dot(off, off).sqrt() > 0.25 {
                    continue;
                }
                let (a, b) = (-dot(g, z), -dot(less(r.to, p), z));
                out.push(Bore {
                    part: i,
                    d: r.diameter,
                    from: a.min(b),
                    to: a.max(b),
                });
            }
        }
        out.sort_by(|a, b| a.from.total_cmp(&b.from));
        out
    }
    /// What a thin line runs through, down from `up` above the point.
    pub fn pierced(&self, p: P3, z: P3, up: f64, down: f64, skip: &[usize]) -> Vec<Span> {
        let mut out = Vec::new();
        for i in self.on_line(p, z, up, down, 0.0) {
            if skip.contains(&i) {
                continue;
            }
            let mesh = &self.m.parts[i].mesh;
            let mut hits: Vec<(f64, bool)> = Vec::new();
            for t in 0..mesh.tris.len() {
                let c = mesh.corners(t).map(|q| less(q.map(f64::from), p));
                let (e, f) = (less(c[1], c[0]), less(c[2], c[0]));
                let n = [
                    e[1] * f[2] - e[2] * f[1],
                    e[2] * f[0] - e[0] * f[2],
                    e[0] * f[1] - e[1] * f[0],
                ];
                let k = dot(n, z);
                if k.abs() < 1e-12 {
                    continue;
                }
                let h = dot(n, c[0]) / k;
                let q = z.map(|v| v * h);
                let inside = (0..3).all(|j| {
                    let (a, b) = (c[j], c[(j + 1) % 3]);
                    let (u, v) = (less(b, a), less(q, a));
                    let x = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    dot(x, n) >= 0.0
                });
                if inside {
                    hits.push((-h, k > 0.0));
                }
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut open = None;
            for (h, enters) in hits {
                match (enters, open) {
                    (true, None) => open = Some(h),
                    (false, Some(from)) => {
                        open = None;
                        if h > -up && from < down && h - from > 1e-3 {
                            out.push(Span {
                                part: i,
                                from,
                                to: h,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        out.sort_by(|a, b| a.from.total_cmp(&b.from));
        out
    }
    /// How far a round thing of radius `r` can go up from a point before it
    /// meets something, and what.
    pub fn blocked(&self, p: P3, z: P3, r: f64, far: f64, skip: &[usize]) -> Vec<(f64, usize)> {
        let near: Vec<usize> = self
            .on_line(p, z, far, 0.0, r)
            .into_iter()
            .filter(|i| !skip.contains(i))
            .collect();
        if near.is_empty() {
            return Vec::new();
        }
        let way = along(plus(p, z, 0.05), z, r, far);
        let mut out: Vec<(f64, usize)> = near
            .into_iter()
            .filter_map(|i| {
                let both = way.intersection(&self.m.solids[i]);
                if both.volume() < 0.05 {
                    return None;
                }
                let (v, _) = crate::mesh::welded(&both);
                let low = v.iter().map(|v| dot(less([v.x, v.y, v.z], p), z));
                Some((low.fold(f64::MAX, f64::min), i))
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }
}
/// The line a little beside an axis, so that it does not run through the
/// corner where all the triangles of a round floor meet.
fn beside(p: P3, z: P3) -> P3 {
    let x = crate::faces::stand_way(vec(z), Vec3::new(0.013, 0.017, 0.0));
    plus(p, [x.x, x.y, x.z], 1.0)
}

/// How much thread should be engaged, by what it is cut in: one diameter in
/// steel, two in aluminium and in plastic. The usual rule of thumb, as in
/// Shigley's and Machinery's Handbook; not a strength calculation.
fn hold(d: f64, material: &str) -> f64 {
    match crate::engineering::material(material) {
        Some(m) if m.density > 4.0 => d,
        _ => 2.0 * d,
    }
}
/// Hex keys and how long their short arm is at most: ISO 2936.
const KEYS: &[(f64, f64)] = &[
    (1.5, 15.5),
    (2.0, 18.0),
    (2.5, 20.5),
    (3.0, 23.0),
    (4.0, 29.0),
    (5.0, 33.0),
    (6.0, 38.0),
    (8.0, 44.0),
    (10.0, 50.0),
    (14.0, 70.0),
    (17.0, 80.0),
];
/// The tool a screw takes: what it is called, how wide it is, and how much
/// room it needs above the head at the very least.
fn tool(it: &Item) -> (String, f64, f64) {
    let key = it.dim("key").unwrap_or(0.0);
    match it.family.make {
        Make::Hex => (
            format!("{} mm socket", say(key)),
            // The outside of a socket is about 1.4 times what it turns.
            key * 0.7 + 1.0,
            it.row.1[3] + 25.0,
        ),
        Make::Pan => (format!("PH{key:.0} screwdriver"), 1.5 + key * 1.5, 60.0),
        _ => {
            let arm = KEYS
                .iter()
                .min_by(|a, b| (a.0 - key).abs().total_cmp(&(b.0 - key).abs()));
            let name = if it.family.inch() {
                let n = (key / 25.4 * 64.0).round() as i64;
                let (mut a, mut b) = (n, 64);
                while a % 2 == 0 && a > 0 {
                    (a, b) = (a / 2, b / 2);
                }
                format!("{a}/{b} in hex key")
            } else {
                format!("{} mm hex key", crate::script::short(key))
            };
            (name, key / 3f64.sqrt() + 0.1, arm.map_or(20.0, |a| a.1))
        }
    }
}
pub(crate) fn tool_name(it: &Item) -> String {
    tool(it).0
}
/// What a screw does on its way down a stack of holes.
#[derive(Clone, Copy, Debug)]
struct Grip {
    /// Where the thread that holds it starts and ends, and in which part.
    hold: Option<(f64, f64, usize, &'static str)>,
    /// Where the last hole on its way opens.
    exit: f64,
    /// Solid stuff that stops it.
    floor: Option<(f64, usize)>,
}
fn grip(k: &Prep, d: f64, pitch: f64, p: P3, z: P3, skip: &[usize], far: f64) -> Grip {
    let kept = &k.m.extra.kept;
    let mut found: Option<(f64, f64, usize, &'static str)> = None;
    let mut exit = 0.0f64;
    for b in k.bores(p, z, far, skip) {
        if b.to < 0.05 {
            continue;
        }
        let own = kept.of(b.part).and_then(Stock::item);
        let what = match own.as_ref().map(|t| (t.family.make, t.row.1[0])) {
            Some((Make::Nut | Make::Lock, t)) => ((t - d).abs() < 0.01).then_some("nut"),
            Some((Make::Insert, t)) => ((t - d).abs() < 0.01).then_some("insert"),
            _ => match role_of(d, pitch, b.d) {
                Some(Role::Thread) => Some("thread"),
                _ => None,
            },
        };
        if b.d < d * 3.0 {
            exit = exit.max(b.to);
        }
        if let Some(w) = what
            && found.is_none()
        {
            found = Some((b.from.max(0.0), b.to, b.part, w));
        }
    }
    let floor = k
        .pierced(beside(p, z), z, 0.0, far, skip)
        .into_iter()
        .find(|s| s.to > 0.05)
        .map(|s| (s.from.max(0.0), s.part));
    Grip {
        hold: found,
        exit,
        floor,
    }
}
/// The length out of those sold that suits: long enough to hold, short
/// enough not to meet the bottom.
fn length(f: &Family, row: &(&'static str, &'static [f64]), want: f64, most: f64) -> Option<f64> {
    let l = f.lengths(row);
    let fits = || l.iter().copied().filter(|l| *l <= most + 1e-6);
    fits()
        .find(|v| *v >= want - 1e-6)
        .or_else(|| fits().next_back())
}
/// How long a screw should be here, and the longest it may be.
fn wanted(k: &Prep, g: &Grip, d: f64, pitch: f64, under: f64, nut: Option<f64>) -> (f64, f64) {
    let most = g.floor.map_or(f64::MAX, |f| f.0 + under - 0.3);
    if let Some(h) = nut {
        return (g.exit + under + h + pitch, most);
    }
    match g.hold {
        Some((from, to, _, "nut")) => (from.max(to) + under + pitch, most),
        Some((_, to, _, "insert")) => (to + under, most),
        Some((from, to, part, _)) => {
            let least = hold(d, &k.m.parts[part].material);
            (under + (from + least).min(to), most)
        }
        None => (g.exit.max(d) + under, most),
    }
}

// ------------------------------------------------------------- What fits

/// One thing to put in, and what it is mated to.
#[derive(Clone, Debug, Serialize)]
pub struct Put {
    pub family: &'static str,
    pub size: String,
    pub name: String,
    /// The part it goes on, or the item before in this list.
    pub on: Option<usize>,
    pub on_item: Option<usize>,
    /// Where on that, as the script makes it.
    pub q: P3,
    pub m: P3,
    pub flipped: bool,
    /// Where it stands, for what must not turn: `rests_at`.
    pub rest: Option<[P3; 2]>,
}
/// A hole to drill for it, in the place of the part as the script makes it.
#[derive(Clone, Debug, Serialize)]
pub struct Cut {
    pub part: usize,
    pub p: P3,
    pub n: P3,
    pub d: f64,
    /// 0 goes right through.
    pub depth: f64,
    /// For a groove: the inside of the ring that is cut; 0 for a hole.
    pub inner: f64,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Fit {
    pub put: Vec<Put>,
    pub cut: Vec<Cut>,
    /// What it goes into, in words.
    pub found: String,
    /// The ways to hold it that work here, the one taken first.
    pub hows: Vec<&'static str>,
    pub washer: bool,
    pub can_washer: bool,
    pub notes: Vec<String>,
    /// Other empty holes like the one clicked, on the same face.
    pub alike: Vec<Spot>,
}
/// A place on the model as it stands.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Spot {
    pub p: P3,
    pub n: P3,
}
/// How the person wants it, where there is a choice.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Wish {
    pub size: Option<String>,
    /// "nut", "insert" or "thread".
    pub how: Option<String>,
    pub washer: bool,
}

/// A place on the model as the part was made, before its mates moved it.
fn own(m: &Model, part: usize, p: P3, n: P3) -> (P3, P3) {
    let name = &m.parts[part].name;
    let Some(f) = m.extra.free.iter().find(|f| f.part == *name) else {
        return (p, n);
    };
    let back = |v: P3| [0, 1, 2].map(|c| (0..3).map(|r| f.lin[r][c] * v[r]).sum::<f64>());
    let tidy = |v: P3| v.map(|v| (v * 1e4).round() / 1e4 + 0.0);
    let fine = |v: P3| v.map(|v| (v * 1e7).round() / 1e7 + 0.0);
    (tidy(back(less(p, f.at))), fine(back(n)))
}
fn round4(v: P3) -> P3 {
    v.map(|v| (v * 1e4).round() / 1e4 + 0.0)
}

/// The mouth of the hole, or the end of the shaft, that a click means.
struct Mouth {
    p: P3,
    z: P3,
    d: f64,
    hole: bool,
}
fn mouth(k: &Prep, part: usize, p: P3, n: P3, deepest: bool) -> Option<Mouth> {
    let mut best: Option<(f64, Mouth, usize)> = None;
    for (at, r) in k.rounds(part).iter().enumerate() {
        let w = less(r.to, r.from);
        let l = dot(w, w).sqrt();
        if l < 1e-6 {
            continue;
        }
        let axis = w.map(|v| v / l);
        let h = dot(less(p, r.from), axis);
        let off = less(less(p, r.from), axis.map(|v| v * h));
        let off = dot(off, off).sqrt();
        let rad = r.diameter / 2.0;
        let lean = dot(n, axis);
        // On its wall, or on the flat around its mouth.
        let wall =
            (off - rad).abs() < 0.05 + rad * 0.02 && h > -0.05 && h < l + 0.05 && lean.abs() < 0.1;
        let (end, z) = if wall {
            let up = h > l / 2.0;
            (
                if up { r.to } else { r.from },
                if up { axis } else { axis.map(|v| -v) },
            )
        } else if lean.abs() > 0.999 {
            let up = lean > 0.0;
            let end = if up { r.to } else { r.from };
            let near = (dot(less(p, end), axis)).abs() < 0.05;
            let reach = if r.hole { rad * 1.6 + 1.5 } else { rad + 0.05 };
            if !near || off > reach {
                continue;
            }
            (end, n)
        } else {
            continue;
        };
        let score = if wall { 0.0 } else { off };
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((
                score,
                Mouth {
                    p: end,
                    z,
                    d: r.diameter,
                    hole: r.hole,
                },
                at,
            ));
        }
    }
    let mut out = best?.1;
    // A screw goes on down through a wider mouth to the hole it was made for.
    if deepest && out.hole {
        for b in k.bores(out.p, out.z, 1e4, &[]) {
            if b.part == part && b.from > -0.05 && b.d < out.d - 0.05 {
                out.p = plus(out.p, out.z, -b.from);
                out.d = b.d;
                break;
            }
        }
    }
    Some(out)
}
/// The clearance hole for a thread, normal fit.
fn clear(d: f64) -> f64 {
    let c = CLEAR.iter().find(|c| (c.0 - d).abs() < 0.02);
    c.map_or(d * 1.1, |c| c.2)
}
/// The drill for a thread: its size less its pitch.
fn drill(d: f64, pitch: f64) -> f64 {
    ((d - pitch) * 20.0).round() / 20.0
}
/// Holes that go with something flat on a face: where from its middle, how
/// wide, and how deep.
fn pattern(it: &Item) -> Vec<([f64; 2], f64, f64)> {
    let v = it.row.1;
    match it.family.make {
        Make::Stepper => {
            let h = v[1] / 2.0;
            let mut l: Vec<_> = [[-h, -h], [h, -h], [h, h], [-h, h]]
                .map(|p| (p, clear(v[6]), 0.0))
                .into();
            l.push(([0.0; 2], v[4] + 0.5, 0.0));
            l
        }
        Make::Board => {
            let list = BOARDS.iter().find(|b| b.0 == it.row.0);
            let l = list.map_or(&[][..], |b| b.1);
            (l.iter())
                .map(|p| ([p[0] - v[0] / 2.0, p[1] - v[1] / 2.0], v[3], 0.0))
                .collect()
        }
        Make::Rail => {
            let n = (it.length / v[2]).floor().max(1.0);
            let first = -(n - 1.0) * v[2] / 2.0;
            // The holes let M2 or M3 through; the part under it holds them.
            let t = if v[3] < 3.0 { (2.0, 0.4) } else { (3.0, 0.5) };
            (0..n as i32)
                .map(|i| {
                    (
                        [first + f64::from(i) * v[2], 0.0],
                        drill(t.0, t.1),
                        t.0 * 2.5,
                    )
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// What fits a place on the model, with everything that goes with it.
pub fn fit(m: &Model, id: &str, wish: Wish, part: usize, p: P3, n: P3) -> Result<Fit, String> {
    if part >= m.parts.len() {
        return Err("That part is gone.".into());
    }
    let k = Prep::new(m);
    let mut out = fit_one(&k, id, wish, part, p, n)?;
    out.alike = alike(&k, part, p, n);
    Ok(out)
}
fn alike(k: &Prep, part: usize, p: P3, n: P3) -> Vec<Spot> {
    let Some(s) = mouth(k, part, p, n, false).filter(|s| s.hole) else {
        return Vec::new();
    };
    // How far a place is from the line of a hole, and along it.
    let off = |a: P3, b: P3| {
        let w = less(a, b);
        let h = dot(w, s.z);
        let r = less(w, s.z.map(|v| v * h));
        (dot(r, r).sqrt(), h)
    };
    let mut out: Vec<Spot> = Vec::new();
    for r in k.rounds(part) {
        if !r.hole || (r.diameter - s.d).abs() > 0.02 {
            continue;
        }
        for end in [r.from, r.to] {
            let (far, h) = off(end, s.p);
            let along = off(if end == r.from { r.to } else { r.from }, end);
            // On the same level, going the same way down, and not listed yet.
            if far < 0.05
                || h.abs() > 0.05
                || along.0 > 0.01
                || along.1 > 0.0
                || out.iter().any(|o| off(o.p, end).0 < 0.05)
                || (k.m.extra.kept.stock.iter())
                    .any(|(_, t)| dot(t.axis(), s.z).abs() > 0.999 && off(t.at, end).0 < 0.1)
            {
                continue;
            }
            out.push(Spot { p: end, n: s.z });
        }
    }
    out
}
fn fit_one(k: &Prep, id: &str, wish: Wish, part: usize, p: P3, n: P3) -> Result<Fit, String> {
    let m = k.m;
    let f = family(id)?;
    let l = dot(n, n).sqrt().max(1e-9);
    let n = n.map(|v| v / l);
    let asked = wish.size.as_deref().map(|s| catalogue::find(id, s));
    // A size without a length is asked for when only the length is to be found.
    let row = wish
        .size
        .as_deref()
        .and_then(|s| f.rows.iter().find(|r| r.0 == s));
    let given = match asked {
        Some(Ok(i)) => Some(i),
        Some(Err(e)) if row.is_none() => return Err(e),
        _ => None,
    };
    let row = row.or(given.as_ref().map(|i| i.row));
    if f.screw() {
        return screw(k, f, row, given.map(|i| i.length), &wish, part, p, n);
    }
    let mut out = Fit::default();
    let spot = mouth(k, part, p, n, f.fits == Fits::Over);
    let far = |r: &'static _, length: f64| Item {
        family: f,
        row: r,
        length,
    };
    let some_length = |r: &(&'static str, &'static [f64]), want: f64| {
        let l = f.lengths(r);
        (l.iter().copied())
            .min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()))
            .unwrap_or(0.0)
    };
    let place = |it: &Item, p: P3, z: P3, flipped: bool| {
        let (q, m) = own(m, part, p, z);
        Put {
            family: f.id,
            size: it.size(),
            name: it.name(),
            on: Some(part),
            on_item: None,
            q,
            m,
            flipped,
            rest: None,
        }
    };
    let what = |s: &Mouth| format!("{} mm {}", say(s.d), if s.hole { "hole" } else { "shaft" });
    if f.fits != Fits::No
        && let Some(s) = &spot
    {
        let best = size_for(f, s.d, s.hole);
        let Some(r) = row.or(best.map(|b| b.0)) else {
            return Err(format!(
                "No {} in the catalogue goes with a {}.",
                f.name.to_lowercase(),
                what(s)
            ));
        };
        let deep = k
            .bores(s.p, s.z, 1e4, &[])
            .iter()
            .find(|b| b.part == part && (b.d - s.d).abs() < 0.05)
            .map_or(s.d, |b| b.to);
        let l = given.as_ref().map_or_else(
            || {
                some_length(
                    r,
                    if f.make == Make::Pin {
                        deep.min(s.d * 3.0) * 2.0
                    } else {
                        100.0
                    },
                )
            },
            |i| i.length,
        );
        let it = far(r, l);
        match best {
            Some((b, play)) if b.0 == r.0 && f.fits != Fits::Over => {
                if play < -0.005 {
                    out.notes.push(format!(
                        "A press fit: the {} is {} mm tighter.",
                        if s.hole { "hole" } else { "part" },
                        crate::script::short((-play * 100.0).round() / 100.0)
                    ));
                }
            }
            Some(_) => {}
            None => out
                .notes
                .push(format!("This size does not go with the {}.", what(s))),
        }
        if f.make == Make::Insert && deep < r.1[3] + 0.5 {
            out.notes.push(format!("The hole is {} mm deep. This insert needs {} mm, and a little more for the plastic it pushes down.", say(deep), say(r.1[3])));
        }
        out.found = what(s);
        // What is built up from its own floor goes back along the shaft.
        let down = !s.hole && matches!(f.make, Make::Gear | Make::Pulley);
        out.put.push(place(&it, s.p, s.z, down));
        return Ok(out);
    }
    let r = row.unwrap_or(&f.rows[f.rows.len() / 2]);
    let it = far(
        r,
        given
            .as_ref()
            .map_or_else(|| some_length(r, 200.0), |i| i.length),
    );
    let into = matches!(f.make, Make::Stepper | Make::Servo);
    // It stands with its own x along the face.
    let z = if into { n.map(|v| -v) } else { n };
    let [x, y, w] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| {
        let v = crate::faces::stand_way(vec(z), vec(v));
        [v.x, v.y, v.z]
    });
    let lin = [0, 1, 2].map(|i| [x[i], y[i], w[i]]);
    let mut one = place(&it, p, n, into);
    if f.fits == Fits::No {
        one.rest = Some([round4(p), round4(mates::drag::angles(&lin))]);
    }
    out.put.push(one);
    out.found = "flat face".into();
    for (at, d, depth) in pattern(&it) {
        let c = plus(plus(p, x, at[0]), y, at[1]);
        let (q, m) = own(m, part, c, n);
        out.cut.push(Cut {
            part,
            p: q,
            n: m,
            d,
            depth,
            inner: 0.0,
        });
    }
    let (q, nn) = own(m, part, p, n);
    let v = r.1;
    match f.fits {
        // A pocket or a hole for it, as wide as it is.
        Fits::Bore(c) => out.cut.push(Cut {
            part,
            p: q,
            n: nn,
            d: v[c],
            depth: match f.make {
                Make::Insert => v[3] + 1.0,
                Make::Pin => it.length / 2.0,
                Make::Bearing | Make::Tube => v[2],
                _ => 0.0,
            },
            inner: 0.0,
        }),
        _ if f.make == Make::Oring => {
            // Pressed from inside, the ring rests on the outer wall.
            let outer = v[0] + 2.0 * v[1];
            out.cut.push(Cut {
                part,
                p: q,
                n: nn,
                d: outer,
                depth: v[2],
                inner: outer - 2.0 * v[3],
            });
        }
        _ => {}
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn screw(
    k: &Prep,
    f: &'static Family,
    row: Option<&'static (&'static str, &'static [f64])>,
    given: Option<f64>,
    wish: &Wish,
    part: usize,
    p: P3,
    n: P3,
) -> Result<Fit, String> {
    let m = k.m;
    let mut out = Fit::default();
    let spot = mouth(k, part, p, n, true).filter(|s| s.hole);
    let (mut p, z) = spot.as_ref().map_or((p, n), |s| (s.p, s.z));
    let row = match (&spot, row) {
        (_, Some(r)) => r,
        (Some(s), None) => screw_for(f, s.d).map(|r| r.0).ok_or_else(|| {
            let l = f.rows;
            format!(
                "No {} suits a {} mm hole. They go from {} to {}.",
                f.name.to_lowercase(),
                say(s.d),
                l[0].0,
                l[l.len() - 1].0
            )
        })?,
        (None, None) => (f.rows.iter().find(|r| (r.1[0] - 3.0).abs() < 0.2)).unwrap_or(&f.rows[0]),
    };
    let (d, pitch, head) = (row.1[0], row.1[1], row.1[2]);
    if f.make == Make::Sunk && spot.is_some() {
        // Its head ends level with the face around the sink.
        let top = (0..6)
            .filter_map(|i| {
                let a = f64::from(i) * 1.047 + 0.3;
                let r = head / 2.0 + 0.3;
                let o = crate::faces::stand_way(vec(z), Vec3::new(r * a.cos(), r * a.sin(), 0.0));
                let q = plus(p, [o.x, o.y, o.z], 1.0);
                let s = k.pierced(q, z, head, 0.5, &[]);
                s.iter().find(|s| s.part == part).map(|s| -s.from)
            })
            .fold(f64::MIN, f64::max);
        if top > 0.0 && top < head {
            p = plus(p, z, top);
        } else {
            out.notes.push("The hole has no countersink, so the head stands proud. Sink it to the head's width.".into());
        }
    }
    let far = 1e4;
    let mut g = grip(k, d, pitch, p, z, &[], far);
    if spot.is_none() {
        // Straight through what lies together under the click.
        let spans = k.pierced(beside(p, z), z, 0.0, far, &[]);
        let mut stack: Vec<Span> = Vec::new();
        for s in spans.into_iter().filter(|s| s.to > 0.05) {
            if s.from - stack.last().map_or(0.0, |l| l.to) > 0.1 {
                break;
            }
            stack.push(s);
        }
        let Some(last) = stack.last().copied() else {
            return Err("There is nothing under that place for a screw to hold in.".into());
        };
        // A nut wants the far side open, and a screw that long to be had.
        let longest = f.lengths(row).last().copied().unwrap_or(0.0);
        let nut = f.fits == Fits::Screw && last.to + 1.5 * d < longest;
        let own_way = if f.inch() { "thread" } else { "insert" };
        out.hows = if nut {
            vec!["nut", own_way, "thread"]
        } else {
            vec![own_way, "thread"]
        };
        out.hows.dedup();
        if !f.inch() && family("RX")?.rows.iter().all(|r| (r.1[0] - d).abs() > 0.01) {
            out.hows.retain(|h| *h != "insert");
        }
        if f.fits == Fits::Thread {
            out.hows.retain(|h| *h != "nut");
        }
        take(&mut out.hows, wish.how.as_deref());
        let how = out.hows[0];
        let ins = family("RX")?
            .rows
            .iter()
            .find(|r| (r.1[0] - d).abs() < 0.01);
        let sits = if how == "nut" {
            0.0
        } else {
            last.from.max(0.0)
        };
        for s in &stack {
            let from = s.from.max(0.0);
            let ends = s.part == last.part && s.from == last.from;
            let (wide, depth) = match (how, ends) {
                ("insert", true) => ins.map_or((d, 0.0), |r| (r.1[1], (r.1[3] + 1.0).max(2.0 * d))),
                ("thread", true) => (drill(d, pitch), 2.0 * d + 2.0 * pitch),
                _ => (clear(d), 0.0),
            };
            let depth = if depth > 0.0 && depth > s.to - from - 0.8 {
                0.0
            } else {
                depth
            };
            let (q, nn) = own(m, s.part, plus(p, z, -from), z);
            out.cut.push(Cut {
                part: s.part,
                p: q,
                n: nn,
                d: wide,
                depth,
                inner: 0.0,
            });
            if ends && how != "nut" {
                let end = if depth > 0.0 { from + depth } else { s.to };
                g.hold = Some((from, end, s.part, "thread"));
                g.floor = (depth > 0.0).then_some((end, s.part));
            }
        }
        if how == "nut" {
            g = Grip {
                hold: None,
                exit: last.to,
                floor: None,
            };
        }
        if f.make == Make::Sunk {
            out.notes
                .push(format!("Sink the hole to {} mm for the head.", say(head)));
        }
        out.found = match stack.len() {
            1 => format!(
                "flat face, {} mm of \"{}\"",
                say(last.to),
                m.parts[last.part].name
            ),
            n => format!("flat face, {n} parts and {} mm together", say(last.to)),
        };
        if how == "insert"
            && let Some(r) = ins
        {
            let (q, nn) = own(m, last.part, plus(p, z, -sits), z);
            let it = Item {
                family: family("RX")?,
                row: r,
                length: 0.0,
            };
            out.put.push(Put {
                family: "RX",
                size: it.size(),
                name: it.name(),
                on: Some(last.part),
                on_item: None,
                q,
                m: nn,
                flipped: false,
                rest: None,
            });
            g.hold = Some((sits, sits + r.1[3], last.part, "insert"));
        }
    } else if let Some(s) = &spot {
        out.found = match g.hold {
            Some((.., "nut")) => format!("{} mm hole with a nut behind it", say(s.d)),
            Some((.., "insert")) => format!("{} mm hole with an insert", say(s.d)),
            Some(_) => format!("{} mm hole for a thread", say(s.d)),
            None => format!("{} mm hole, {} mm through", say(s.d), say(g.exit)),
        };
        match role_of(d, pitch, s.d) {
            None if s.d < d => out.notes.push(format!(
                "{} does not go into a {} mm hole.",
                row.0,
                say(s.d)
            )),
            None => out.notes.push(format!(
                "A {} mm hole is wide for {}: normal is {} mm.",
                say(s.d),
                row.0,
                say(clear(d))
            )),
            Some(Role::Insert) if g.hold.is_none() => {
                // The hole waits for its insert.
                if let Some(r) = family("RX")?
                    .rows
                    .iter()
                    .find(|r| (r.1[0] - d).abs() < 0.01)
                {
                    let (q, nn) = own(m, part, p, z);
                    let it = Item {
                        family: family("RX")?,
                        row: r,
                        length: 0.0,
                    };
                    out.put.push(Put {
                        family: "RX",
                        size: it.size(),
                        name: it.name(),
                        on: Some(part),
                        on_item: None,
                        q,
                        m: nn,
                        flipped: false,
                        rest: None,
                    });
                    g.hold = Some((0.0, r.1[3], part, "insert"));
                    out.found = format!("{} mm hole for an insert", say(s.d));
                }
            }
            _ => {}
        }
        if g.hold.is_none() && g.floor.is_none() && f.fits == Fits::Screw {
            out.hows = vec!["nut", "none"];
            take(&mut out.hows, wish.how.as_deref());
        }
    }
    let nuts = family(if f.inch() { "ASME B18.2.2" } else { "ISO 4032" })?;
    let washers = family(if f.inch() {
        "ASME B18.21.1"
    } else {
        "ISO 7089"
    })?;
    let of = |f: &'static Family| f.rows.iter().find(|r| (r.1[0] - d).abs() < 0.01);
    let (nut, washer) = (of(nuts), of(washers));
    out.can_washer = f.fits == Fits::Screw && f.make != Make::Sunk && washer.is_some();
    let thick = washer.map_or(0.0, |w| w.1[3]);
    out.washer = wish.washer && out.can_washer;
    let with_nut = out.hows.first() == Some(&"nut") && nut.is_some();
    let under = if out.washer { thick } else { 0.0 };
    let back = if with_nut {
        nut.map(|x| x.1[2] + under)
    } else {
        None
    };
    let (want, most) = wanted(k, &g, d, pitch, under, back);
    let l = match given {
        Some(l) => l,
        None => length(f, row, want, most).ok_or_else(|| {
            format!(
                "Nothing as short as this place needs: {} mm at most.",
                say(most)
            )
        })?,
    };
    if given.is_none() && l < want - 0.05 {
        out.notes.push(if g.floor.is_some() {
            format!(
                "The hole ends after {} mm, so this holds on less thread than it should.",
                say(most - under + 0.3)
            )
        } else {
            format!(
                "{} mm would be right. {} is not made that long.",
                say(want),
                row.0
            )
        });
    }
    if given.is_some_and(|l| l > most) {
        out.notes.push(format!(
            "Too long: it meets the bottom after {} mm.",
            say(most)
        ));
    } else if given.is_some_and(|l| l < want - 0.05) {
        out.notes.push(format!(
            "Short: {} mm or more would hold as it should.",
            say(want)
        ));
    }
    let (q, nn) = own(m, part, p, z);
    let mut put =
        |f: &'static Family, row, length, on: Option<usize>, on_item, q, m, first: bool| {
            let it = Item {
                family: f,
                row,
                length,
            };
            let one = Put {
                family: f.id,
                size: it.size(),
                name: it.name(),
                on,
                on_item,
                q,
                m,
                flipped: false,
                rest: None,
            };
            if first {
                out.put.insert(0, one)
            } else {
                out.put.push(one)
            }
        };
    let up = [0.0, 0.0, 1.0];
    // The screw first in the list; a washer on the part, the screw on that.
    if let (Some(w), true) = (washer, wish.washer && under > 0.0) {
        put(washers, w, 0.0, Some(part), None, q, nn, false);
        let at = out.put.len() - 1;
        let it = Item {
            family: f,
            row,
            length: l,
        };
        out.put.push(Put {
            family: f.id,
            size: it.size(),
            name: it.name(),
            on: None,
            on_item: Some(at),
            q: [0.0, 0.0, thick],
            m: up,
            flipped: false,
            rest: None,
        });
    } else {
        put(f, row, l, Some(part), None, q, nn, false);
    }
    if let (Some(x), true) = (nut, with_nut) {
        // On the far side, looking the other way.
        let end = plus(p, z, -g.exit);
        let last = if spot.is_some() {
            let b = k.bores(p, z, far, &[]);
            let b = b
                .iter()
                .filter(|b| b.d < d * 3.0)
                .max_by(|a, b| a.to.total_cmp(&b.to));
            b.map_or(part, |b| b.part)
        } else {
            out.cut.last().map_or(part, |c| c.part)
        };
        let (q, nn) = own(m, last, end, z.map(|v| -v));
        let mut push = |f: &'static Family, row, on, on_item, q, m| {
            let it = Item {
                family: f,
                row,
                length: 0.0,
            };
            out.put.push(Put {
                family: f.id,
                size: it.size(),
                name: it.name(),
                on,
                on_item,
                q,
                m,
                flipped: false,
                rest: None,
            });
        };
        if let (Some(w), true) = (washer, under > 0.0) {
            push(washers, w, Some(last), None, q, nn);
            let at = out.put.len() - 1;
            let it = Item {
                family: nuts,
                row: x,
                length: 0.0,
            };
            out.put.push(Put {
                family: nuts.id,
                size: it.size(),
                name: it.name(),
                on: None,
                on_item: Some(at),
                q: [0.0, 0.0, thick],
                m: up,
                flipped: false,
                rest: None,
            });
        } else {
            push(nuts, x, Some(last), None, q, nn);
        }
    }
    let it = Item {
        family: f,
        row,
        length: l,
    };
    let (name, r, room) = tool(&it);
    let top = plus(
        p,
        z,
        under
            + if matches!(f.make, Make::Sunk | Make::Grub) {
                0.0
            } else {
                row.1[3]
            },
    );
    if let Some((h, by)) = k.blocked(top, z, r, 120.0, &[]).first() {
        let who = &m.parts[*by].name;
        out.notes.push(if *h < room {
            format!("\"{who}\" is {} mm above the head, too close for a {name}. Put the screw in first.", say(*h))
        } else {
            format!("A short {name} fits under \"{who}\", {} mm above the head.", say(*h))
        });
    }
    Ok(out)
}
/// Puts the way that was asked for first.
fn take(l: &mut [&'static str], want: Option<&str>) {
    if let Some(i) = want.and_then(|w| l.iter().position(|h| *h == w)) {
        l[..=i].rotate_right(1);
    }
}

// ------------------------------------------------------- Checking screws

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub part: usize,
    /// "good", "note" for what to know, "bad" for what will not work.
    pub state: &'static str,
    /// What holds it: "nut", "insert", "thread", or nothing.
    pub held: &'static str,
    /// Thread engaged, mm.
    pub engaged: f64,
    pub says: Vec<String>,
    /// The size that would be right.
    pub better: Option<String>,
    /// Parts that keep the tool out once they are on.
    pub before: Vec<usize>,
    pub tool: String,
}
/// Every screw from the catalogue: whether it holds, is the right length, and
/// can be reached.
pub fn check(m: &Model) -> Vec<Report> {
    let k = Prep::new(m);
    let kept = &m.extra.kept;
    let all: Vec<(usize, &Stock, Item)> = kept
        .stock
        .iter()
        .filter_map(|(i, s)| Some((*i, s, s.item()?)))
        .filter(|s| s.2.family.screw())
        .collect();
    all.par_iter()
        .map(|(i, s, it)| one(&k, *i, s, it))
        .collect()
}
fn one(k: &Prep, i: usize, s: &Stock, it: &Item) -> Report {
    let m = k.m;
    let v = it.row.1;
    let (d, pitch, l) = (v[0], v[1], it.length);
    let (p, z) = (s.at, s.axis());
    let g = grip(k, d, pitch, p, z, &[i], l + 60.0);
    let mut out = Report {
        part: i,
        state: "good",
        held: g.hold.map_or("", |h| h.3),
        engaged: 0.0,
        says: Vec::new(),
        better: None,
        before: Vec::new(),
        tool: String::new(),
    };
    let name = |i: usize| &m.parts[i].name;
    let (want, most) = wanted(k, &g, d, pitch, 0.0, None);
    let mut bad = |t: String| {
        out.state = "bad";
        out.says.push(t);
    };
    match g.hold {
        None => {
            let other = k.bores(p, z, l, &[i]).into_iter().find_map(|b| {
                let t = m.extra.kept.of(b.part)?.item()?;
                matches!(t.family.make, Make::Nut | Make::Lock | Make::Insert).then_some(t)
            });
            bad(match other {
                Some(t) => format!("{} does not go into {}.", it.row.0, t.name()),
                None => {
                    "Nothing holds it: there is no nut, insert or threaded hole on its line.".into()
                }
            });
        }
        Some((from, to, part, what)) => {
            let engaged = (l.min(to) - from).max(0.0);
            out.engaged = engaged;
            let need = match what {
                "nut" | "insert" => to - from,
                _ => hold(d, &m.parts[part].material).min(to - from),
            };
            if engaged <= 0.05 {
                out.state = "bad";
                out.says.push(format!(
                    "Too short: it ends {} mm before \"{}\".",
                    say(from - l),
                    name(part)
                ));
            } else if engaged < need - 0.05 {
                out.state = if engaged < d * 0.8 { "bad" } else { "note" };
                out.says.push(match what {
                    "thread" => format!(
                        "Holds on {} mm of thread. The usual rule for this material is {} mm.",
                        say(engaged),
                        say(need)
                    ),
                    w => format!(
                        "Ends {} mm inside the {w} instead of going through it.",
                        say(to - l)
                    ),
                });
            }
        }
    }
    if let Some((f, by)) = g.floor
        && l > f + 0.02
    {
        out.state = "bad";
        out.says.push(format!(
            "Too long: it meets \"{}\" after {} mm.",
            name(by),
            say(f)
        ));
    }
    if !out.says.is_empty() && g.hold.is_some() {
        let right = length(it.family, it.row, want, most).filter(|b| (b - l).abs() > 0.05);
        out.better = right.map(|length| {
            Item {
                length,
                ..it.clone()
            }
            .size()
        });
    }
    let (tool, r, room) = tool(it);
    let top = plus(
        p,
        z,
        if matches!(it.family.make, Make::Sunk | Make::Grub) {
            0.0
        } else {
            v[3]
        },
    );
    // The screw has to come in along the same way as its tool.
    let need = room.max(l);
    let wide = r.max(
        if it.family.make == Make::Grub {
            d
        } else {
            v[2]
        } / 2.0
            - 0.05,
    );
    let mut before: Vec<(f64, usize)> = k.blocked(top, z, r, room, &[i]);
    before.extend(k.blocked(top, z, wide, need, &[i]));
    before.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, b) in &before {
        if !out.before.contains(b) {
            out.before.push(*b);
        }
    }
    out.tool = tool;
    out
}
