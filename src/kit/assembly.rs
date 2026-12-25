//! An assembly as things to get, check and put together: the bill of
//! materials, whether each screw holds and can be reached, what is in the way
//! of what, the order to build it in, and how it comes apart to be looked at.
use crate::catalogue::{self, Make};
use crate::inspect;
use crate::mesh::{Mesh, facets};
use crate::script::features::mates;
use crate::script::words::Stock;
use crate::script::{Model, short};
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

#[path = "fasten.rs"]
pub mod fasten;
#[path = "order.rs"]
pub mod order;
#[path = "said.rs"]
pub mod said;
#[path = "whole.rs"]
pub mod whole;

pub(crate) type P3 = [f64; 3];
pub(crate) fn plus(a: P3, b: P3, k: f64) -> P3 {
    [0, 1, 2].map(|i| a[i] + b[i] * k)
}
pub(crate) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn less(a: P3, b: P3) -> P3 {
    plus(a, b, -1.0)
}
pub(crate) fn vec(p: P3) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
pub(crate) fn boxes(m: &Model) -> Vec<(P3, P3)> {
    let one = |s: &Arc<Manifold>| {
        let b = s.bounding_box();
        ([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z])
    };
    m.solids.iter().map(one).collect()
}
/// Pairs of parts whose boxes come closer than `by`, found by sweeping along x.
pub(crate) fn near(b: &[(P3, P3)], by: f64) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..b.len()).collect();
    order.sort_by(|i, j| b[*i].0[0].total_cmp(&b[*j].0[0]));
    let mut out = Vec::new();
    for (k, i) in order.iter().enumerate() {
        for j in &order[k + 1..] {
            let (p, q) = (&b[*i], &b[*j]);
            if q.0[0] > p.1[0] + by {
                break;
            }
            if (1..3).all(|a| p.0[a] <= q.1[a] + by && q.0[a] <= p.1[a] + by) {
                out.push((*i.min(j), *i.max(j)));
            }
        }
    }
    out.sort_unstable();
    out
}

// ------------------------------------------------------ Bill of materials

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub name: String,
    /// What to order; empty for what is made.
    pub code: String,
    /// "made", "bought", or "stand-in" for what is only there to look at.
    pub kind: &'static str,
    pub count: usize,
    pub material: String,
    /// One of them; None when it cannot be known from the shape.
    pub grams: Option<f64>,
    pub note: String,
    /// What is approximate about it.
    pub rough: String,
    pub parts: Vec<usize>,
}

/// What two parts of one shape share, whichever way they stand: volume, area,
/// how it is spread, and which hand it is. The last is a number that changes
/// its sign in a mirror, so that a left part is not counted as a right one.
fn print_of(m: &Mesh) -> [f64; 4] {
    let tri: Vec<[P3; 3]> = (0..m.tris.len())
        .map(|t| m.corners(t).map(|p| p.map(f64::from)))
        .collect();
    let cross = |a: P3, b: P3| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let area_of = |t: &[P3; 3]| {
        let c = cross(less(t[1], t[0]), less(t[2], t[0]));
        dot(c, c).sqrt() / 2.0
    };
    let area: f64 = tri.iter().map(area_of).sum::<f64>().max(1e-12);
    let mut mid = [0.0; 3];
    for t in &tri {
        let c = plus(plus(t[0], t[1], 1.0), t[2], 1.0);
        mid = plus(mid, c, area_of(t) / 3.0 / area);
    }
    // Four places on each triangle, exact for sums up to the third power.
    let spots = [
        ([1.0 / 3.0; 3], -27.0 / 48.0),
        ([0.6, 0.2, 0.2], 25.0 / 48.0),
        ([0.2, 0.6, 0.2], 25.0 / 48.0),
        ([0.2, 0.2, 0.6], 25.0 / 48.0),
    ];
    let (mut spread, mut lean) = ([[0.0; 3]; 3], [0.0; 3]);
    for t in &tri {
        let a = area_of(t) / area;
        for (w, k) in spots {
            let p = less(
                plus(plus(plus([0.0; 3], t[0], w[0]), t[1], w[1]), t[2], w[2]),
                mid,
            );
            lean = plus(lean, p, a * k * dot(p, p));
            for i in 0..3 {
                spread[i] = plus(spread[i], p, a * k * p[i]);
            }
        }
    }
    let l2 = (spread[0][0] + spread[1][1] + spread[2][2]).max(1e-12);
    let by = |v: P3| [0, 1, 2].map(|i| dot(spread[i], v) / l2);
    let a = lean.map(|v| v / l2.powf(1.5));
    let (b, c) = (by(a), by(by(a)));
    [
        f64::from(m.volume() as f32),
        area,
        l2,
        dot(a, cross(b, c)).cbrt(),
    ]
}
/// "foot 1" and "foot 2" are both a foot.
fn common(names: &[&str]) -> String {
    let first = names[0];
    if names.iter().all(|n| *n == first) {
        return first.into();
    }
    let base = |n: &str| {
        let n = n.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace() || c == '#');
        n.strip_suffix(" copy").unwrap_or(n).to_string()
    };
    let b = base(first);
    if b.len() > 1 && names.iter().all(|n| base(n) == b) {
        return b;
    }
    let mut each: Vec<&str> = names.to_vec();
    each.sort_unstable();
    each.dedup();
    match each.len() {
        1 => first.into(),
        2 | 3 => each.join(", "),
        n => format!("{first} and {} more alike", n - 1),
    }
}

/// Everything in the model, the same things counted together: made parts
/// first, then what is bought, by its name.
pub fn bill(m: &Model) -> Vec<Row> {
    let kept = &m.extra.kept;
    let prints: Vec<[f64; 4]> = (0..m.parts.len())
        .into_par_iter()
        .map(|i| match kept.of(i) {
            Some(_) => [0.0; 4],
            None => print_of(&m.parts[i].mesh),
        })
        .collect();
    let told = |l: &[(String, String)], n: &str| {
        let f = l.iter().find(|b| b.0 == n);
        f.map(|b| b.1.clone()).unwrap_or_default()
    };
    let mut rows: Vec<(Row, [f64; 4])> = Vec::new();
    let mut codes: HashMap<String, usize> = HashMap::new();
    for (i, p) in m.parts.iter().enumerate() {
        let own = kept.of(i);
        let code = own.map_or_else(|| told(&kept.bought, &p.name), |s| s.code.clone());
        let made = crate::engineering::material(&p.material);
        let mut material = made.map_or(p.material.clone(), |m| m.name.to_string());
        if own.is_some() {
            // Good for the weight; a drawer of washers does not tell its grade.
            material = material
                .trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ')
                .into();
        }
        let note = told(&kept.remarks, &p.name);
        let same = |r: &(Row, [f64; 4])| {
            let near = |a: f64, b: f64| (a - b).abs() <= 2e-4 * a.abs().max(b.abs()) + 1e-9;
            r.0.code.is_empty()
                && r.0.material == material
                && (r.0.kind == "stand-in") == p.aid
                && (0..3).all(|k| near(r.1[k], prints[i][k]))
                && (r.1[3] - prints[i][3]).abs() < 0.01
        };
        let at = if code.is_empty() {
            rows.iter().position(same)
        } else {
            codes.get(&code).copied()
        };
        if let Some(at) = at {
            let r = &mut rows[at].0;
            r.count += 1;
            r.parts.push(i);
            if !note.is_empty() && !r.note.contains(&note) {
                r.note = if r.note.is_empty() {
                    note
                } else {
                    format!("{}; {note}", r.note)
                };
            }
            continue;
        }
        let item = own.and_then(Stock::item);
        let known = item.as_ref().is_none_or(|t| !t.family.stuff.is_empty());
        // The weight of something bought by a name alone is not in its shape.
        let weighs = known && (own.is_some() || kept.bought.iter().all(|b| b.0 != p.name));
        if !code.is_empty() {
            codes.insert(code.clone(), rows.len());
        }
        rows.push((
            Row {
                name: item.as_ref().map_or(p.name.clone(), |t| t.name()),
                kind: if !code.is_empty() {
                    "bought"
                } else if p.aid {
                    "stand-in"
                } else {
                    "made"
                },
                code,
                count: 1,
                grams: made
                    .filter(|_| weighs)
                    .map(|x| x.density * m.solids[i].volume() / 1000.0),
                material,
                note,
                rough: item.map_or(String::new(), |t| t.family.rough.into()),
                parts: vec![i],
            },
            prints[i],
        ));
    }
    let mut rows: Vec<Row> = rows.into_iter().map(|r| r.0).collect();
    for r in rows.iter_mut().filter(|r| r.code.is_empty()) {
        let l: Vec<&str> = r.parts.iter().map(|i| m.parts[*i].name.as_str()).collect();
        r.name = common(&l);
    }
    let rank = |r: &Row| match r.kind {
        "made" => 0,
        "bought" => 1,
        _ => 2,
    };
    rows.sort_by_key(rank);
    rows
}

// ---------------------------------------------------------------- Clashes

#[derive(Clone, Debug, Serialize)]
pub struct Touch {
    pub a: usize,
    pub b: usize,
    pub gap: f64,
    pub clash_mm3: f64,
    /// Where: the box around it.
    pub lo: P3,
    pub hi: P3,
    /// Why an overlap is as it should be: a thread cut into its hole.
    pub meant: &'static str,
}
/// Every two parts that share space or are closer than `least`, the worst
/// first. Threads in their holes and inserts in theirs are told apart.
pub fn touches(m: &Model, least: f64) -> Vec<Touch> {
    let b = boxes(m);
    let mut out: Vec<Touch> = near(&b, least)
        .into_par_iter()
        .filter_map(|(i, j)| {
            let both = m.solids[i].intersection(&m.solids[j]);
            let shared = both.volume();
            if shared > 0.01 {
                let c = both.bounding_box();
                return Some(Touch {
                    a: i,
                    b: j,
                    gap: 0.0,
                    clash_mm3: shared,
                    lo: [c.min.x, c.min.y, c.min.z],
                    hi: [c.max.x, c.max.y, c.max.z],
                    meant: meant(m, i, j, &both),
                });
            }
            let gap = m.solids[i].min_gap(&m.solids[j], least + 1e-6);
            (gap < least).then(|| {
                // Somewhere in what the two boxes have in common.
                let lo = [0, 1, 2].map(|k| b[i].0[k].max(b[j].0[k]));
                let hi = [0, 1, 2].map(|k| b[i].1[k].min(b[j].1[k]));
                Touch {
                    a: i,
                    b: j,
                    gap: if gap < 1e-3 { 0.0 } else { gap },
                    clash_mm3: 0.0,
                    lo: [0, 1, 2].map(|k| lo[k].min(hi[k])),
                    hi: [0, 1, 2].map(|k| lo[k].max(hi[k])),
                    meant: "",
                }
            })
        })
        .collect();
    out.sort_by(|a, b| {
        (a.meant.len().min(1).cmp(&b.meant.len().min(1)))
            .then(b.clash_mm3.total_cmp(&a.clash_mm3))
            .then(a.gap.total_cmp(&b.gap))
    });
    out
}
fn meant(m: &Model, i: usize, j: usize, both: &Manifold) -> &'static str {
    let ring = |s: &Stock, least: f64, most: f64| {
        let z = s.axis();
        let (verts, _) = crate::mesh::welded(both);
        verts.iter().all(|v| {
            let d = less([v.x, v.y, v.z], s.at);
            let h = dot(d, z);
            let r = less(d, z.map(|k| k * h));
            let r = dot(r, r).sqrt();
            // Where a head or a rim rests on its face, slivers do not count.
            h.abs() < 0.011 || (h < 0.0 && r > least && r < most)
        })
    };
    for (own, other) in [(i, j), (j, i)] {
        let Some((s, t)) = m.extra.kept.of(own).and_then(|s| Some((s, s.item()?))) else {
            continue;
        };
        let v = t.row.1;
        if t.family.screw() && ring(s, v[0] / 2.0 - v[1] * 0.75, v[0] / 2.0 + 0.02) {
            // Only what is outside the core of the screw, below its head.
            return "thread";
        }
        if t.family.make == Make::Insert
            && m.extra.kept.of(other).is_none()
            && ring(s, v[1] / 2.0 - 0.25, v[2] / 2.0 + 0.02)
        {
            return "insert";
        }
    }
    ""
}

// ------------------------------------------------------------- Pulled apart

/// How far each part goes when the assembly is pulled apart. What sits in a
/// hole leaves along that hole, further than what it holds; the rest leaves
/// by the shortest way out.
pub fn apart(m: &Model) -> Vec<P3> {
    let b = boxes(m);
    let kept = &m.extra.kept;
    let up = |i: usize| -> Option<(usize, P3)> {
        let s = kept.of(i)?;
        let on = m.extra.tied.as_ref()?.seat(i)?;
        Some((on, s.axis()))
    };
    let seats: Vec<Option<(usize, P3)>> = (0..b.len()).map(up).collect();
    let rest: Vec<usize> = (0..b.len()).filter(|i| seats[*i].is_none()).collect();
    let far = inspect::spread(&rest.iter().map(|i| b[*i]).collect::<Vec<_>>());
    let mut out = vec![[0.0; 3]; b.len()];
    for (k, i) in rest.iter().enumerate() {
        out[*i] = far[k];
    }
    let whole = {
        let k = |f: fn(f64, f64) -> f64, s: usize| {
            [0, 1, 2].map(|k| {
                let v = b.iter().map(|b| if s == 0 { b.0[k] } else { b.1[k] });
                v.reduce(f).unwrap_or(0.0)
            })
        };
        let d = less(k(f64::max, 1), k(f64::min, 0));
        dot(d, d).sqrt()
    };
    let room = whole * 0.04 + 1.0;
    // From what holds to what is held, however long the chain.
    let mut done: Vec<bool> = seats.iter().map(Option::is_none).collect();
    for _ in 0..12 {
        let mut more = false;
        for i in 0..b.len() {
            if let (false, Some((on, z))) = (done[i], seats[i])
                && done[on]
            {
                let long = (0..3)
                    .map(|k| (b[i].1[k] - b[i].0[k]) * z[k].abs())
                    .sum::<f64>();
                out[i] = plus(out[on], z, long + room);
                done[i] = true;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    out
}

// ------------------------------------------------------------------ Calls

fn list<T: serde::de::DeserializeOwned>(a: &Value, k: &str) -> Result<T, String> {
    serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}"))
}
/// Small pictures of catalogue items, made once.
fn picture(id: &str, size: &str) -> Result<Value, String> {
    use std::sync::Mutex;
    type Seen = Vec<(String, Value)>;
    static SEEN: Mutex<Seen> = Mutex::new(Vec::new());
    let it = catalogue::find(id, size)?;
    let key = it.code();
    if let Some(s) = SEEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|s| s.0 == key)
    {
        return Ok(s.1.clone());
    }
    let s = it.build()?;
    let mesh = Mesh::from_solid(&s);
    let (skin, b) = (crate::faces::Skin::of(&s), s.bounding_box());
    let lines: Vec<[[f64; 3]; 2]> = (skin.edges.iter())
        .map(|e| [e.a, e.b].map(|i| [skin.verts[i].x, skin.verts[i].y, skin.verts[i].z]))
        .collect();
    let v = json!({"svg": sketch(&mesh, &lines), "size": [b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z]});
    let mut l = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    l.insert(0, (key, v.clone()));
    l.truncate(300);
    Ok(v)
}
/// A shaded drawing of a small part as SVG paths, which follow the colours of
/// the window: `c0` to `c5` from light to dark, and `e` for its edges.
fn sketch(m: &Mesh, lines: &[[P3; 2]]) -> String {
    let unit = |v: P3| v.map(|k| k / dot(v, v).sqrt());
    // Seen from the front right, a little above.
    let (right, eye) = (unit([0.8, 0.6, 0.0]), unit([0.5, -0.67, 0.55]));
    let up = [
        eye[1] * right[2] - eye[2] * right[1],
        eye[2] * right[0] - eye[0] * right[2],
        eye[0] * right[1] - eye[1] * right[0],
    ];
    let flat = |p: P3| [dot(p, right), -dot(p, up)];
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for v in &m.verts {
        let q = flat(v.map(f64::from));
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let k = 88.0 / (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);
    let off = [0, 1].map(|i| 48.0 - (lo[i] + hi[i]) / 2.0 * k);
    let put = |p: P3| {
        let q = flat(p);
        [q[0] * k + off[0], q[1] * k + off[1]]
    };
    // Nearest last, on a small grid of depth to hide the edges behind.
    const N: usize = 192;
    let mut deep = vec![f64::MIN; N * N];
    let mut tris: Vec<(f64, usize, [[f64; 2]; 3])> = Vec::new();
    for t in 0..m.tris.len() {
        let n = m.face_normal(t).map(f64::from);
        let l = dot(n, n).sqrt();
        if l < 1e-12 || dot(n, eye) <= 0.0 {
            continue;
        }
        let c = m.corners(t).map(|p| p.map(f64::from));
        let light = (dot(n, unit([-0.2, -0.55, 0.9])) / l).max(0.0);
        let q = c.map(put);
        let z = c.map(|p| dot(p, eye));
        let half = |v: f64| v * N as f64 / 96.0;
        let r = |i: usize, f: fn(f64, f64) -> f64| half(f(f(q[0][i], q[1][i]), q[2][i]));
        let det =
            (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
        if det.abs() > 1e-9 {
            for y in r(1, f64::min).max(0.0) as usize..=(r(1, f64::max) as usize).min(N - 1) {
                for x in r(0, f64::min).max(0.0) as usize..=(r(0, f64::max) as usize).min(N - 1) {
                    let p = [x, y].map(|v| (v as f64 + 0.5) * 96.0 / N as f64);
                    let u = ((p[0] - q[0][0]) * (q[2][1] - q[0][1])
                        - (q[2][0] - q[0][0]) * (p[1] - q[0][1]))
                        / det;
                    let w = ((q[1][0] - q[0][0]) * (p[1] - q[0][1])
                        - (p[0] - q[0][0]) * (q[1][1] - q[0][1]))
                        / det;
                    if u >= 0.0 && w >= 0.0 && u + w <= 1.0 {
                        let d = &mut deep[y * N + x];
                        *d = d.max(z[0] + (z[1] - z[0]) * u + (z[2] - z[0]) * w);
                    }
                }
            }
        }
        tris.push(((z[0] + z[1] + z[2]) / 3.0, 5 - (light * 5.99) as usize, q));
    }
    tris.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = String::new();
    let mut open = usize::MAX;
    for (_, c, q) in &tris {
        if *c != open {
            if open != usize::MAX {
                out.push_str("\"/>");
            }
            out.push_str(&format!("<path class=\"c{c}\" d=\""));
            open = *c;
        }
        let [a, b, c] = q.map(|p| format!("{:.1} {:.1}", p[0], p[1]));
        out.push_str(&format!("M{a}L{b}L{c}Z"));
    }
    if open != usize::MAX {
        out.push_str("\"/>");
    }
    let size = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    out.push_str("<path class=\"e\" d=\"");
    for [a, b] in lines {
        let mid = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.0);
        let q = put(mid).map(|v| ((v * N as f64 / 96.0) as usize).min(N - 1));
        // One cell of slack each way: an edge lies on the rim of its faces.
        let seen = (-1..=1).any(|dy: i64| {
            (-1..=1).any(|dx: i64| {
                let (x, y) = (q[0] as i64 + dx, q[1] as i64 + dy);
                (0..N as i64).contains(&x)
                    && (0..N as i64).contains(&y)
                    && dot(mid, eye) > deep[y as usize * N + x as usize] - size * 0.02
            })
        });
        if seen {
            let (a, b) = (put(*a), put(*b));
            out.push_str(&format!("M{:.1} {:.1}L{:.1} {:.1}", a[0], a[1], b[0], b[1]));
        }
    }
    out.push_str("\"/>");
    out
}

/// What the window asks for: `{"do": …}`.
pub fn call(model: impl Fn() -> Result<Arc<Model>, String>, a: &Value) -> Result<Value, String> {
    match a["do"].as_str().unwrap_or("") {
        "catalogue" => Ok(catalogue::list()),
        "picture" => picture(&list::<String>(a, "family")?, &list::<String>(a, "size")?),
        // What fits a place on the model, and what goes with it.
        "fit" => fasten::fit(
            &*model()?,
            &list::<String>(a, "family")?,
            list(a, "wish")?,
            list(a, "part")?,
            list(a, "p")?,
            list(a, "n")?,
        )
        .map(|f| json!(f)),
        "bill" => Ok(json!(bill(&*model()?))),
        "touches" => Ok(json!(touches(&*model()?, list(a, "least")?))),
        "screws" => Ok(json!(fasten::check(&*model()?))),
        "order" => Ok(json!(order::steps(&*model()?))),
        "drag" => {
            let m = model()?;
            let t = m.extra.tied.as_ref().ok_or("No mate holds that part.")?;
            t.drag(
                list(a, "part")?,
                list(a, "grab")?,
                list(a, "to")?,
                a["fresh"] == true,
            )
            .map(|l| json!(l))
        }
        "rest" => {
            let m = model()?;
            Ok(json!(m.extra.tied.as_ref().map(|t| t.rest())))
        }
        // Models this one took parts from, to see whether they changed.
        "linked" => {
            let l: Vec<String> = list(a, "paths")?;
            let read = |p: &String| {
                let small = std::fs::metadata(p).is_ok_and(|m| m.len() < 4_000_000);
                (p.ends_with(".rhai") && small).then(|| std::fs::read_to_string(p).ok())?
            };
            Ok(json!(l.iter().map(read).collect::<Vec<_>>()))
        }
        // The lines of the mates that keep a script from building.
        "faults" => {
            let src: String = list(a, "script")?;
            let e = crate::script::build_simple(&src).err();
            let lines = mates::faults();
            Ok(json!({"lines": lines, "error": e}))
        }
        k => Err(format!("An assembly cannot do \"{k}\".")),
    }
}
/// A cylinder from `p` along `z`.
pub(crate) fn along(p: P3, z: P3, r: f64, long: f64) -> Manifold {
    let c = Manifold::cylinder(long, r, r, facets(r));
    crate::faces::stand(&c, vec(p), vec(z))
}
pub(crate) fn say(v: f64) -> String {
    short((v * 10.0).round() / 10.0 + 0.0)
}
