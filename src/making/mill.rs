//! Milling on three axes: which ways a straight cutter gets at every face, how
//! many times the part is turned over for that, and what is too tight, too
//! deep or too thin on the way.
use super::shape::{OFF, Shape, arr, square_to, v3};
use super::*;
use crate::drawing::fit::{Kind, segment_loop};
use crate::faces::{cross, dot, size, unit};
use crate::inspect::Round;

/// "Recommended cavity depth: 4 times cavity width."
const POCKET: Limit = limit(4.0, HUBS);
/// Cavities deeper than "six times the tool diameter are considered deep".
const POCKET_DEEP: Limit = limit(6.0, HUBS);
/// "a tool diameter-to-cavity depth ratio of up to 30:1".
const POCKET_MOST: Limit = limit(30.0, HUBS);
/// Internal vertical corners: "Recommended: 1/3 times cavity depth (or larger)."
const CORNER: Limit = limit(1.0 / 3.0, HUBS);
/// Cutting length of an end mill: "typically 3-4 times their diameter".
const REACH: Limit = limit(4.0, HUBS);
/// "Most machine shops can accurately machine cavities and holes using tools
/// down to 2.5 mm."
const TOOL: Limit = limit(2.5, HUBS);
/// Walls: "Recommended: 0.8 mm (metals), 1.5 mm (plastics)", "Feasible: 0.5 mm
/// (metals), 1.0 mm (plastics)".
const WALL: [Limit; 2] = [limit(0.8, HUBS), limit(1.5, HUBS)];
const WALL_LEAST: [Limit; 2] = [limit(0.5, HUBS), limit(1.0, HUBS)];
/// Tall features: "The recommended maximum ratio is height / width is < 4."
const TALL: Limit = limit(4.0, HUBS_GUIDE);
/// Holes: "Recommended: 4 times nominal diameter", "Typical: 10 times",
/// "Feasible: 40 times".
const HOLE_TYPICAL: Limit = limit(10.0, HUBS);
const HOLE_MOST: Limit = limit(40.0, HUBS);
/// An end mill cuts a flat floor in a hole, and reaches this many diameters.
const FLAT_HOLE: Limit = REACH;
/// "CNC milling: 400 x 250 x 150 mm (typically)", and very large machines "up
/// to 2000 x 800 x 1000 mm". Longest side first.
const BED: [f64; 3] = [400.0, 250.0, 150.0];
const BED_MOST: [f64; 3] = [2000.0, 1000.0, 800.0];
/// T-slot cutters: undercut width "between 3 mm and 40 mm", "maximum depth: 2x
/// width".
const SLOT: [f64; 2] = [3.0, 40.0];
const SLOT_DEEP: Limit = limit(2.0, HUBS_GUIDE);

/// How a cutter from one side gets at a point.
#[derive(Clone, Copy)]
struct Reach {
    /// Depth over width of the pocket it stands in; 0 where nothing is near.
    ratio: f64,
    width: f64,
    depth: f64,
}

/// The part's own axes: the way most of its flat faces look, not the way it
/// happens to lie in the model.
fn frame(s: &Shape) -> [Vec3; 3] {
    let mut l: Vec<(Vec3, f64)> = Vec::new();
    for (t, n) in s.skin.normal.iter().enumerate() {
        if !s.skin.flat[s.skin.face[t] as usize] {
            continue;
        }
        match l.iter().position(|k| dot(k.0, *n).abs() > 0.9998) {
            Some(k) => l[k].1 += s.area[t],
            None if l.len() < 400 => l.push((*n, s.area[t])),
            None => {}
        }
    }
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    // A direction that is nearly one of the model's own is taken as that.
    let own = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(v3);
    let snap = |n: Vec3| {
        own.into_iter()
            .find(|o| dot(*o, n).abs() > 0.9998)
            .unwrap_or(n)
    };
    let Some(z) = l
        .first()
        .filter(|k| k.1 > 0.02 * s.total)
        .map(|k| snap(k.0))
    else {
        return own;
    };
    let across = |n: Vec3| dot(n, z).abs() < 0.02;
    let x = (l
        .iter()
        .find(|k| across(k.0) && k.1 > 0.01 * s.total)
        .map(|k| snap(k.0)))
    .or_else(|| own.into_iter().find(|o| across(*o)))
    .unwrap_or_else(|| square_to(z));
    [x, unit(cross(z, x)), z]
}

/// The ways a cutter might come: along the part's axes first, then square to
/// its slanted faces and along its holes.
fn ways(s: &Shape, f: &[Vec3; 3]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = [f[2], f[0], f[1]]
        .into_iter()
        .flat_map(|a| [a, a * -1.0])
        .collect();
    let mut add = |d: Vec3| {
        if out.len() < 60 && out.iter().all(|o| dot(*o, d) < 0.9998) {
            out.push(d);
        }
    };
    for r in s.rounds.iter().filter(|r| r.hole) {
        let d = unit(v3(r.to) - v3(r.from));
        add(d);
        add(d * -1.0);
    }
    let mut flats: Vec<usize> = (0..s.skin.tris.len())
        .filter(|t| s.skin.flat[s.skin.face[*t] as usize])
        .collect();
    flats.sort_by(|a, b| {
        let of = |t: usize| s.face_area[s.skin.face[t] as usize];
        of(*b).total_cmp(&of(*a))
    });
    let mut had = vec![false; s.skin.flat.len()];
    for t in flats {
        let f = s.skin.face[t] as usize;
        if !std::mem::replace(&mut had[f], true) && s.face_area[f] > 0.002 * s.total {
            add(s.skin.normal[t]);
        }
    }
    out
}

/// Evenly spread directions, to tell "from an angle" from "not at all".
fn around() -> Vec<Vec3> {
    let n = 300;
    (0..n)
        .map(|i| {
            let z = 1.0 - (2.0 * i as f64 + 1.0) / n as f64;
            let (r, a) = ((1.0 - z * z).sqrt(), i as f64 * 2.399_963_23);
            Vec3::new(r * a.cos(), r * a.sin(), z)
        })
        .collect()
}

/// Does a straight cutter coming down along `d` touch this point?
fn reach(s: &Shape, i: usize, d: Vec3) -> Option<Reach> {
    let free = Reach {
        ratio: 0.0,
        width: 0.0,
        depth: 0.0,
    };
    let q = &s.samples[i];
    let c = dot(q.n, d);
    if c < -0.03 {
        return None;
    }
    if let Some(h) = s.hole[q.tri] {
        let r: &Round = &s.rounds[h as usize];
        if dot(unit(v3(r.to) - v3(r.from)), d).abs() < 0.9998 {
            return None;
        }
    }
    // A wall that leans by a hair, from facets, still counts as upright.
    let d = if c < 0.0 { unit(d - q.n * c) } else { d };
    // In a gap finer than the usual step off the surface, stay in the middle.
    let room = s
        .hit(q.p + q.n * 1e-5, q.n)
        .map_or(OFF, |h| (h.0 / 2.0).min(OFF));
    let p = q.p + q.n * room;
    if !s.open(p, d) {
        return None;
    }
    if c > 0.03 || s.hole[q.tri].is_some() {
        return Some(free);
    }
    // A wall: what stands across from it, and how deep down is this?
    let Some((w, n)) = s.hit(p, q.n) else {
        return Some(free);
    };
    if dot(n, q.n) > -0.5 {
        return Some(free);
    }
    // Where two walls close in on each other it is a corner, not a slot.
    let on = unit(cross(q.n, d)) * (w * 0.25).max(0.5);
    let even = |side: f64| {
        let v = s.hit(p + on * side, q.n).map_or(s.far, |h| h.0);
        v < 1.5 * w && v > w / 1.5
    };
    if !even(1.0) || !even(-1.0) {
        return Some(free);
    }
    let up = |p: Vec3| s.hit(p, d).map_or(0.0, |h| h.0);
    let top = up(q.p - q.n * OFF).min(up(p + q.n * (w + OFF)));
    let floor = s.hit(p + q.n * (w / 2.0), d * -1.0).map(|h| h.0);
    let down = floor.unwrap_or_else(|| s.hit(q.p - q.n * OFF, d * -1.0).map_or(0.0, |h| h.0));
    let (width, depth) = (w + OFF, top + down);
    Some(Reach {
        ratio: depth / width,
        width,
        depth,
    })
}

/// An inside corner between walls, seen along the cutter.
struct Corner {
    /// None where it is square.
    r: Option<f64>,
    x: f64,
    y: f64,
    lo: f64,
    hi: f64,
    /// Out of the two walls, flat.
    a: [f64; 2],
    b: [f64; 2],
}

/// Inside corners that run along `d`, read from slices across it. True when
/// some inside curves were neither lines nor arcs.
fn corners(s: &Shape, d: Vec3) -> (Vec<Corner>, bool, impl Fn(f64, f64, f64) -> Vec3 + use<>) {
    let (m, back) = s.stood(d);
    let mut z: Vec<f64> = Vec::new();
    for (t, n) in s.skin.normal.iter().enumerate() {
        if dot(*n, d).abs() > 0.9998 && s.skin.flat[s.skin.face[t] as usize] {
            z.push(dot(s.skin.verts[s.skin.tris[t][0]], d));
        }
    }
    z.extend([m.bounding_box().min.z, m.bounding_box().max.z]);
    z.sort_by(f64::total_cmp);
    z.dedup_by(|a, b| *a - *b < 0.05);
    let mut slabs: Vec<(f64, f64)> = z.windows(2).map(|w| (w[0], w[1])).collect();
    if slabs.len() > 40 {
        slabs.sort_by(|a, b| (b.1 - b.0).total_cmp(&(a.1 - a.0)));
        slabs.truncate(40);
        slabs.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let seen: Vec<(Vec<Corner>, bool)> = slabs
        .par_iter()
        .map(|(lo, hi)| {
            let [(a, fa), (b, fb)] = [0.35, 0.65].map(|k| inside(&m, *lo, *hi, k));
            // What is there at both heights is upright; the rest is a slope.
            let same = |c: &Corner| {
                b.iter().any(|e| {
                    (e.x - c.x).hypot(e.y - c.y) < 0.03
                        && (e.r.unwrap_or(0.0) - c.r.unwrap_or(0.0)).abs() < 0.03
                })
            };
            (a.into_iter().filter(same).collect(), fa && fb)
        })
        .collect();
    let free = seen.iter().any(|x| x.1);
    let mut out: Vec<Corner> = Vec::new();
    for c in seen.into_iter().flat_map(|x| x.0) {
        let on = out.iter_mut().find(|o| {
            (o.x - c.x).hypot(o.y - c.y) < 0.05
                && (o.r.unwrap_or(0.0) - c.r.unwrap_or(0.0)).abs() < 0.05
                && (o.hi - c.lo).abs() < 0.06
        });
        match on {
            Some(o) => o.hi = c.hi,
            None => out.push(c),
        }
    }
    (out, free, back)
}

fn inside(m: &Manifold, lo: f64, hi: f64, k: f64) -> (Vec<Corner>, bool) {
    let mut out = Vec::new();
    let mut free = false;
    for r in m.slice(lo + (hi - lo) * k).to_polygons() {
        let mut p: Vec<[f64; 3]> = Vec::with_capacity(r.len() + 1);
        for v in &r {
            if p.last()
                .is_none_or(|q| (q[0] - v.x).hypot(q[1] - v.y) > 2e-3)
            {
                p.push([v.x, v.y, 0.0]);
            }
        }
        while p.len() > 1 && (p[0][0] - p[p.len() - 1][0]).hypot(p[0][1] - p[p.len() - 1][1]) < 2e-3
        {
            p.pop();
        }
        // A slice also has points halfway along flat facets, which lie inside
        // the curve the corners are on.
        let n = p.len();
        let bends = |i: usize| {
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let l = u[0].hypot(u[1]) * v[0].hypot(v[1]);
            (u[0] * v[1] - u[1] * v[0]).abs() > 2e-3 * l || u[0] * v[0] + u[1] * v[1] < 0.0
        };
        let mut p: Vec<[f64; 3]> = (0..n).filter(|i| bends(*i)).map(|i| p[i]).collect();
        if p.len() < 3 {
            continue;
        }
        p.push(p[0]);
        let (l, _) = segment_loop(&mut p, 0.01, 0.05);
        let way = |a: usize, b: usize| {
            let (x, y) = (p[b][0] - p[a][0], p[b][1] - p[a][1]);
            let n = x.hypot(y).max(1e-12);
            [x / n, y / n]
        };
        // The solid is on the left, so out of a wall is to its right.
        let out_of = |w: [f64; 2]| [w[1], -w[0]];
        for (i, s) in l.iter().enumerate() {
            let first = way(s.from, s.from + 1);
            let last = way(s.to - 1, s.to);
            match &s.kind {
                Kind::Arc(c) if c.n[2] < 0.0 => {
                    let (a, b) = (out_of(first), out_of(last));
                    let turn: f64 = (s.from..s.to)
                        .map(|j| 2.0 * (way_len(&p, j) / (2.0 * c.r)).min(1.0).asin())
                        .sum();
                    // Half a turn or more is the end of a slot or a hole,
                    // which is as wide as its cutter.
                    if (0.2..2.95).contains(&turn) {
                        let mid = p[(s.from + s.to) / 2];
                        out.push(Corner {
                            r: Some(c.r),
                            x: mid[0],
                            y: mid[1],
                            lo,
                            hi,
                            a,
                            b,
                        });
                    }
                }
                Kind::Free => free = true,
                _ => {}
            }
            let next = &l[(i + 1) % l.len()];
            let then = way(next.from, next.from + 1);
            let turn = last[0] * then[1] - last[1] * then[0];
            // 25 degrees: more than one facet of any curve turns.
            if turn < -0.42 || (turn < 0.0 && last[0] * then[0] + last[1] * then[1] < 0.0) {
                let (a, b) = (out_of(last), out_of(then));
                out.push(Corner {
                    r: None,
                    x: p[s.to][0],
                    y: p[s.to][1],
                    lo,
                    hi,
                    a,
                    b,
                });
            }
        }
    }
    (out, free)
}
fn way_len(p: &[[f64; 3]], j: usize) -> f64 {
    (p[j + 1][0] - p[j][0]).hypot(p[j + 1][1] - p[j][1])
}

/// The nearest size drills are commonly sold in: steps of 0.05 mm from 1 to 3,
/// 0.1 to 14 and 0.25 to 25 (DRILLS). Above that holes are bored or milled.
fn drill(d: f64) -> Option<f64> {
    let step = match d {
        d if d < 0.975 || d > 25.1 => return None,
        d if d < 2.975 => 0.05,
        d if d < 13.95 => 0.1,
        _ => 0.25,
    };
    Some((d / step).round() * step)
}

/// Round holes, whoever cuts them: `turned` ones run along the lathe's axis.
pub(super) fn holes(s: &Shape, turned: Option<(Vec3, Vec3)>, out: &mut Found) {
    for (i, r) in s.rounds.iter().enumerate().filter(|r| r.1.hole) {
        let (from, to, d) = (v3(r.from), v3(r.to), r.diameter);
        let (long, axis) = (size(to - from), unit(to - from));
        if let Some((c, a)) = turned {
            let off = from - c;
            if dot(a, axis).abs() < 0.9998 || size(off - a * dot(off, a)) > 0.05 {
                continue;
            }
        }
        let tris: Vec<usize> = (0..s.hole.len())
            .filter(|t| s.hole[*t] == Some(i as u32))
            .collect();
        let at = (from + to) * 0.5;
        let ratio = long / d;
        if ratio > HOLE_TYPICAL.v {
            let most = ratio > HOLE_MOST.v;
            out.add("deep hole", "Hole too deep for its width", "times its width", HUBS, Place {
                level: if most { "stop" } else { "cost" },
                bad: ratio,
                measured: Some(ratio),
                limit: Some(if most { HOLE_MOST.v } else { HOLE_TYPICAL.v }),
                at,
                tris: tris.clone(),
                detail: format!(
                    "A {} mm hole runs {} mm deep, {} times its width. {}",
                    mm(d), mm(long), times(ratio),
                    if most { "Even special drills stop at about 40 times." } else { "Usual drills go to 10 times; past that takes a long drill and patience." }
                ),
                fix: format!("Make it {} mm wide or more, stop it at {} mm, or drill from both sides.", mm((long / HOLE_TYPICAL.v * 10.0).ceil() / 10.0), mm(d * HOLE_TYPICAL.v)),
            });
        }
        if d < TOOL.v - 0.02 {
            out.add("small hole", "Hole smaller than usual tools", "mm", HUBS, Place {
                level: "look",
                bad: -d,
                measured: Some(d),
                limit: Some(TOOL.v),
                at,
                tris: tris.clone(),
                detail: format!("A hole is {} mm across. Many shops work with tools down to 2.5 mm; smaller ones break easily.", mm(d)),
                fix: "Make it 2.5 mm or more, unless it is for a small thread.".into(),
            });
        }
        if let Some(near) = drill(d)
            && (near - d).abs() > 0.02
        {
            out.add("drill size", "Not a standard drill size", "mm", DRILLS, Place {
                level: "look",
                bad: (near - d).abs(),
                measured: Some(d),
                limit: Some(near),
                at,
                tris: tris.clone(),
                detail: format!("A hole is {} mm across, and no common drill is. It has to be milled, bored or reamed to size.", tidy(d)),
                fix: format!("Make it {} mm, unless the fit needs this size.", tidy(near)),
            });
        }
        // Square floors: only where the hole is deeper than it is wide, as a
        // shallower one is a pocket for a head or a bearing.
        for (end, way) in [(from, axis * -1.0), (to, axis)] {
            let floor = s.hit(end - way * 0.05, way);
            let flat = floor.is_some_and(|(h, n)| h < 0.1 && dot(n, way) < -0.999);
            if flat && ratio > 1.0 {
                let far = ratio > FLAT_HOLE.v;
                out.add("square hole", "Hole with a square bottom", "times its width", HUBS, Place {
                    level: if far { "cost" } else { "look" },
                    bad: ratio,
                    measured: Some(ratio),
                    limit: Some(FLAT_HOLE.v),
                    at: end,
                    tris: tris.clone(),
                    detail: format!(
                        "A {} mm hole ends in a flat floor {} mm down. A drill leaves a cone. {}",
                        mm(d), mm(long),
                        if far { "It is too deep for a usual end mill to flatten." } else { "An end mill can flatten it in a second step." }
                    ),
                    fix: "Let it end in a drill's cone, or go right through, unless something has to sit on the floor.".into(),
                });
            }
        }
    }
}

/// Walls and floors too thin to stand up to a cutter.
pub(super) fn thin(
    s: &Shape,
    thick: &[Option<f64>],
    stuff: Stuff,
    up: Vec3,
    use_: impl Fn(usize) -> bool,
    out: &mut Found,
) {
    let k = stuff.plastic as usize;
    let l: Vec<usize> = (0..s.samples.len())
        .filter(|i| thick[*i].is_some_and(|t| t < WALL[k].v - 0.01) && use_(*i))
        .collect();
    // Both sides of one wall are one wall.
    let mut told: Vec<(Vec3, f64)> = Vec::new();
    for g in s.groups(&l) {
        let worst = g.iter().copied().min_by(|a, b| {
            thick[*a]
                .unwrap_or(9.0)
                .total_cmp(&thick[*b].unwrap_or(9.0))
        });
        let Some(w) = worst else { continue };
        let (q, t) = (s.samples[w], thick[w].unwrap_or(0.0));
        if s.area_of(&g) < 4.0 * t * t {
            continue;
        }
        // The tip of a wedge is thin without being a wall.
        let mut all: Vec<f64> = g.iter().filter_map(|i| thick[*i]).collect();
        all.sort_by(f64::total_cmp);
        if t < 0.6 * all[all.len() / 2] {
            out.add("edge", "Edge that tapers to nothing", "mm", HUBS, Place {
                level: "look",
                bad: -t,
                measured: Some(t),
                limit: Some(WALL_LEAST[k].v),
                at: q.p,
                tris: s.faces(&g),
                detail: format!("It gets thinner towards the edge, down to {} mm. Below about {} mm the edge bends or breaks off while it is cut.", mm(t), mm(WALL_LEAST[k].v)),
                fix: format!("End it {} mm thick or more, with a small flat or a round.", mm(WALL_LEAST[k].v)),
            });
            continue;
        }
        if told
            .iter()
            .any(|(p, o)| (o - t).abs() < 0.02 && dot(*p - q.p, q.n).abs() < t + 0.05)
        {
            continue;
        }
        told.push((q.p, t));
        let floor = dot(q.n, up).abs() > 0.9;
        let stop = t < WALL_LEAST[k].v - 0.01;
        let what = if stuff.plastic { "plastic" } else { "metal" };
        out.add("thin", if floor { "Floor too thin" } else { "Wall too thin" }, "mm", HUBS, Place {
            level: if stop { "stop" } else { "cost" },
            bad: -t,
            measured: Some(t),
            limit: Some(if stop { WALL_LEAST[k].v } else { WALL[k].v }),
            at: q.p,
            tris: s.faces(&g),
            detail: format!(
                "It is {} mm thick. In {what}, {} mm is recommended and {} mm is about the least that can be cut; thinner ones shake and bend.",
                mm(t), mm(WALL[k].v), mm(WALL_LEAST[k].v)
            ),
            fix: format!("Make it {} mm or thicker.", mm(WALL[k].v)),
        });
    }
}

pub fn check(s: &Shape, stuff: Stuff) -> Way {
    let mut w = Way::new("mill");
    let mut out = Found::default();
    let f = frame(s);
    let dirs = ways(s, &f);
    let n = s.samples.len();
    let grid: Vec<Vec<Option<Reach>>> = (0..n)
        .into_par_iter()
        .map(|i| dirs.iter().map(|d| reach(s, i, *d)).collect())
        .collect();
    // A side is good enough for a point when no other is much better. One at
    // an angle only counts where no straight one gets there at all.
    let ok = |i: usize, d: usize| {
        let least =
            |l: &[Option<Reach>]| l.iter().flatten().map(|r| r.ratio).fold(f64::MAX, f64::min);
        let straight = least(&grid[i][..6]);
        if d >= 6 && straight < f64::MAX {
            return false;
        }
        let best = if d < 6 { straight } else { least(&grid[i]) };
        grid[i][d].is_some_and(|r| r.ratio <= POCKET.v.max(best * 1.25))
    };
    let good: Vec<Vec<bool>> = (0..n)
        .map(|i| (0..dirs.len()).map(|d| ok(i, d)).collect())
        .collect();

    // Setups: always the side that adds the most, straight ones first.
    let mut left: Vec<bool> = good.iter().map(|g| g.contains(&true)).collect();
    let mut picked: Vec<usize> = Vec::new();
    for tilted in [false, true] {
        loop {
            let worth = |d: usize| {
                let l: Vec<usize> = (0..n).filter(|i| left[*i] && good[*i][d]).collect();
                // Or a whole face, however small.
                let whole = || {
                    (s.on.iter())
                        .any(|on| on.len() > 1 && on.iter().all(|j| good[*j][d] && left[*j]))
                };
                let a = s.area_of(&l);
                (a > 0.003 * s.total
                    || l.iter().any(|i| s.hole[s.samples[*i].tri].is_some())
                    || whole())
                .then(|| {
                    // Cutting straight down on a face beats running along it
                    // with the side of the cutter.
                    let down = (l.iter())
                        .filter(|i| dot(s.samples[**i].n, dirs[d]) > 0.9)
                        .map(|i| s.samples[*i].area);
                    a + 2.0 * down.sum::<f64>()
                })
            };
            let best = (if tilted { 6..dirs.len() } else { 0..6 })
                .filter(|d| !picked.contains(d))
                // Turned right over before on its side, all else being equal.
                .filter_map(|d| {
                    let over = picked.iter().any(|p| dot(dirs[*p], dirs[d]) < -0.9998);
                    Some((d, worth(d)? * if over { 1.5 } else { 1.0 }))
                })
                .fold(None, |b: Option<(usize, f64)>, x| {
                    if b.is_none_or(|b| x.1 > b.1 * 1.001) {
                        Some(x)
                    } else {
                        b
                    }
                });
            let Some((d, _)) = best else { break };
            picked.push(d);
            (0..n).filter(|i| good[*i][d]).for_each(|i| left[i] = false);
        }
    }

    // Inside corners, and whether they can be cut from the side instead.
    let mut lines: Vec<usize> = Vec::new();
    for d in &picked {
        if lines.iter().all(|l| dot(dirs[*l], dirs[*d]).abs() < 0.9998) {
            lines.push(*d);
        }
    }
    let mut odd = false;
    for l in lines {
        let d = dirs[l];
        let (list, free, back) = corners(s, d);
        odd |= free;
        for c in list {
            let [a, b] = [c.a, c.b].map(|v| back(v[0], v[1], 0.0));
            let mid = back(c.x, c.y, (c.lo + c.hi) / 2.0);
            let p = mid + (a + b) * 0.05;
            if !s.open(p, d) && !s.open(p, d * -1.0) {
                continue;
            }
            let side = |e: &Vec3| {
                let (x, y) = (dot(a, *e), dot(b, *e));
                dot(*e, d).abs() < 0.05
                    && x > -0.03
                    && y > -0.03
                    && x.max(y) > 0.999
                    && s.open(p, *e)
            };
            if picked.iter().any(|e| side(&dirs[*e])) {
                continue;
            }
            if let Some(e) = (0..6).find(|e| side(&dirs[*e])) {
                picked.push(e);
                continue;
            }
            let slanted = (6..dirs.len()).any(|e| side(&dirs[e]));
            let deep = c.hi - c.lo;
            let need = deep * CORNER.v;
            let tris = || {
                s.beside(
                    back(c.x, c.y, c.lo),
                    back(c.x, c.y, c.hi),
                    0.05 + c.r.unwrap_or(0.0) * 0.8,
                )
            };
            if c.r.is_none() && slanted {
                out.add("corner at an angle", "Square corner cut only at an angle", "mm", HUBS, Place {
                    level: "cost",
                    bad: deep,
                    measured: Some(0.0),
                    limit: Some(need),
                    at: mid,
                    tris: tris(),
                    detail: format!("Two walls meet at a sharp inside corner {} mm deep. It only comes out sharp with the part clamped at an angle, one more setup for each such side.", mm(deep)),
                    fix: format!("Round it to {} mm or more, a third of the depth, and it is cut from above with the rest.", mm((need * 10.0).ceil() / 10.0)),
                });
                continue;
            }
            let Some(r) = c.r else {
                out.add("corner", "Square inside corner", "mm", HUBS, Place {
                    level: "stop",
                    bad: deep,
                    measured: Some(0.0),
                    limit: Some(need),
                    at: mid,
                    tris: tris(),
                    detail: format!("Two walls meet at a sharp inside corner {} mm deep. A cutter is round and always leaves a radius there.", mm(deep)),
                    fix: format!("Round it to {} mm or more, a third of the depth. If something square has to fit in, cut a round relief into the corner.", mm((need * 10.0).ceil() / 10.0)),
                });
                continue;
            };
            let ratio = deep / (2.0 * r);
            if r + 0.02 >= need {
                continue;
            }
            let level = match ratio {
                x if x > POCKET_MOST.v => "stop",
                x if x > REACH.v || 2.0 * r < TOOL.v => "cost",
                _ => "look",
            };
            out.add("corner", "Inside corner too tight for its depth", "mm", HUBS, Place {
                level,
                bad: ratio,
                measured: Some(r),
                limit: Some(need),
                at: mid,
                tris: tris(),
                detail: format!(
                    "The corner has a {} mm radius and is {} mm deep. The cutter that fits is {} mm across and would have to reach {} times that; {}.",
                    mm(r), mm(deep), mm(2.0 * r), times(ratio),
                    match level {
                        "stop" => "even special ones stop at 30",
                        "cost" => "usual ones cut to 3 or 4 times",
                        _ => "a radius of a third of the depth is recommended",
                    }
                ),
                fix: format!("Round it to {} mm or more, or make the pocket shallower.", mm((need * 10.0).ceil() / 10.0)),
            });
        }
    }

    // What no straight cutter gets at from any of those sides.
    let missed: Vec<usize> = (0..n).filter(|i| !good[*i].contains(&true)).collect();
    let every = around();
    let shy: Vec<bool> = missed
        .par_iter()
        .map(|i| {
            !every
                .iter()
                .any(|d| dot(s.samples[*i].n, *d) > 0.03 && reach(s, *i, *d).is_some())
        })
        .collect();
    // A face that is partly out of reach is out of reach.
    let mut dark = vec![false; s.skin.flat.len()];
    for (i, _) in missed.iter().zip(&shy).filter(|x| *x.1) {
        dark[s.face_of(*i)] = true;
    }
    let (hidden, angled): (Vec<usize>, Vec<usize>) =
        missed.iter().partition(|i| dark[s.face_of(**i)]);
    for g in s.groups(&hidden) {
        let shell = s.shell[s.samples[g[0]].tri];
        let void = (0..n)
            .filter(|i| s.shell[s.samples[*i].tri] == shell)
            .all(|i| missed.contains(&i));
        // One stray point beside an edge is no undercut.
        if !void && (g.len() < 2 || s.area_of(&g) < 1e-4 * s.total) {
            continue;
        }
        let at = s.samples[g[g.len() / 2]].p;
        let place = |level, detail: String, fix: &str, measured, limit| Place {
            level,
            bad: s.area_of(&g),
            measured,
            limit,
            at,
            tris: s.faces(&g),
            detail,
            fix: fix.into(),
        };
        if void {
            out.add(
                "hidden",
                "Closed space inside",
                "",
                "",
                place(
                    "stop",
                    "There is a hollow with no way in, so no tool can cut it.".into(),
                    "Open it to the outside, make the part from two pieces, or print it.",
                    None,
                    None,
                ),
            );
        } else if let Some((d, depth, long)) = ring(s, &g) {
            out.add("groove", "Groove or thread inside a round hole", "mm", "", place("look",
                format!("Something is cut into the wall of a round hole, {} mm across, {} mm deep and {} mm long. A straight cutter can't get at it: a thread is tapped, a groove needs its own cutter.", mm(d), mm(depth), mm(long)),
                "If it is a thread, model the hole at its drill size and name the thread on the drawing. If it is a ring groove, keep it to a standard ring's size.", None, None));
        } else if let Some((wide, depth)) = slot(s, &g, &dirs) {
            out.add("undercut", "Undercut that needs a special cutter", "mm", HUBS_GUIDE, place("cost",
                format!("A groove runs {} mm in under the edge and is {} mm wide. A T-slot cutter can do it, in a step of its own.", mm(depth), mm(wide)),
                "Open it to one side if you can. Otherwise use a standard T-slot or dovetail size.", Some(depth), Some(SLOT_DEEP.v * wide)));
        } else {
            out.add("hidden", "No tool can reach this", "", "", place("stop",
                "From every side something else is in the way of a straight cutter.".into(),
                "Open it up so that a cutter gets straight at it, make the part from two pieces, or print it.", None, None));
        }
    }
    let straight = picked.iter().filter(|d| **d < 6).count();
    let tilted = picked.len() - straight;
    let mut slanted: Vec<usize> = (0..n)
        .filter(|i| good[*i].contains(&true) && !picked.iter().any(|d| *d < 6 && good[*i][*d]))
        .collect();
    // Stray points beside edges on an otherwise straight part.
    if tilted == 0 {
        slanted.clear();
    }
    slanted.extend(angled.iter().copied());
    for g in s.groups(&slanted) {
        if g.len() < 2 || s.area_of(&g) < 1e-3 * s.total && s.hole[s.samples[g[0]].tri].is_none() {
            continue;
        }
        out.add("five axes", "Only reached at an angle", "", "", Place {
            level: "cost",
            bad: s.area_of(&g),
            measured: None,
            limit: None,
            at: s.samples[g[g.len() / 2]].p,
            tris: s.faces(&g),
            detail: "No side square to the part gets at this. It has to be clamped at an angle, or cut on a machine with five axes.".into(),
            fix: "Turn the feature square to the part if it works as well that way.".into(),
        });
    }

    // Pockets too deep for their width, by the side they are cut from.
    let from = |i: usize| {
        picked
            .iter()
            .filter_map(|d| Some((*d, grid[i][*d]?)))
            .min_by(|a, b| a.1.ratio.total_cmp(&b.1.ratio))
    };
    let own: Vec<Option<(usize, Reach)>> = (0..n).map(from).collect();
    let at = |i: &usize| own[*i].map_or(free_reach(), |r| r.1);
    let deep: Vec<usize> = (0..n).filter(|i| at(i).ratio > POCKET.v).collect();
    let mut told: Vec<(Vec3, f64)> = Vec::new();
    for g in s.groups(&deep) {
        let Some(i) = g
            .iter()
            .copied()
            .max_by(|a, b| at(a).ratio.total_cmp(&at(b).ratio))
        else {
            continue;
        };
        let r = at(&i);
        // The other wall of a slot already told about.
        let mid = s.samples[i].p + s.samples[i].n * (r.width / 2.0);
        let d = own[i].map_or(f[2], |o| dirs[o.0]);
        let flat = mid - d * dot(mid, d);
        if told.iter().any(|(p, w)| {
            (w - r.width).abs() < 0.05
                && size(*p - flat) < size(s.hi - s.lo)
                && dot(*p - flat, s.samples[i].n).abs() < 0.1
        }) || g.len() < 2
        {
            continue;
        }
        told.push((flat, r.width));
        let level = match r.ratio {
            x if x > POCKET_MOST.v => "stop",
            x if x > POCKET_DEEP.v => "cost",
            _ => "look",
        };
        let past = match level {
            "stop" => POCKET_MOST,
            "cost" => POCKET_DEEP,
            _ => POCKET,
        };
        // A sliver nobody meant to cut: widening it to suit is no advice.
        let sliver = level == "stop" && r.width < TOOL.v;
        out.add(
            if sliver { "gap" } else { "deep" },
            if sliver {
                "Gap too thin to cut"
            } else {
                "Pocket too deep for its width"
            },
            "times its width",
            HUBS,
            Place {
                level,
                bad: r.ratio,
                measured: Some(r.ratio),
                limit: Some(past.v),
                at: s.samples[i].p,
                tris: s.faces(&g),
                detail: format!(
                    "It is {} mm deep and {} mm wide, {} times its width. {}",
                    mm(r.depth),
                    mm(r.width),
                    times(r.ratio),
                    match level {
                        "stop" => "Even special cutters stop at 30 times.",
                        "cost" => "Past 6 times it takes long, thin cutters and slow passes.",
                        _ => "Up to 4 times is recommended.",
                    }
                ),
                fix: if sliver {
                    "Fill it in so that the two sides are one, or move them well apart.".into()
                } else {
                    format!(
                        "Make it {} mm wide or more, or {} mm deep or less.",
                        mm((r.depth / POCKET.v * 10.0).ceil() / 10.0),
                        mm(r.width * POCKET.v)
                    )
                },
            },
        );
    }
    let narrow: Vec<usize> = (0..n)
        .filter(|i| {
            at(i).width > 0.0
                && at(i).width < TOOL.v - 0.02
                && at(i).depth > 0.1
                && at(i).ratio <= POCKET.v
        })
        .collect();
    for g in s.groups(&narrow) {
        let Some(i) = g
            .iter()
            .copied()
            .min_by(|a, b| at(a).width.total_cmp(&at(b).width))
        else {
            continue;
        };
        if g.len() < 2 {
            continue;
        }
        out.add("narrow", "Slot narrower than usual cutters", "mm", HUBS, Place {
            level: "look",
            bad: -at(&i).width,
            measured: Some(at(&i).width),
            limit: Some(TOOL.v),
            at: s.samples[i].p,
            tris: s.faces(&g),
            detail: format!("It is {} mm wide. Many shops work with cutters down to 2.5 mm; smaller ones are slow and break easily.", mm(at(&i).width)),
            fix: "Make it 2.5 mm wide or more.".into(),
        });
    }

    let thick = s.thick();
    thin(s, &thick, stuff, f[2], |_| true, &mut out);
    // Walls and posts that stand tall beside their thickness.
    let tall: Vec<Option<(f64, f64)>> = (0..n)
        .into_par_iter()
        .map(|i| {
            let (q, t) = (s.samples[i], thick[i]?);
            // What is left beside a hole is not a wall.
            let far = s.meet(q.p - q.n * OFF, q.n * -1.0)?.1;
            if s.hole[q.tri].is_some() || s.hole[far].is_some() {
                return None;
            }
            // Whichever way it stands out the least is the way it is held.
            dirs[..6]
                .iter()
                .filter(|d| dot(q.n, **d).abs() < 0.05)
                .filter_map(|d| stands(s, q.p, q.n, t, *d))
                .min_by(f64::total_cmp)
                .filter(|h| h / t > TALL.v)
                .map(|h| (h, t))
        })
        .collect();
    let list: Vec<usize> = (0..n).filter(|i| tall[*i].is_some()).collect();
    let mut told: Vec<(Vec3, f64)> = Vec::new();
    for g in s.groups(&list) {
        let of = |i: &usize| tall[*i].map_or(0.0, |x| x.0 / x.1);
        let Some(i) = g.iter().copied().max_by(|a, b| of(a).total_cmp(&of(b))) else {
            continue;
        };
        let (Some((h, t)), q) = (tall[i], s.samples[i]) else {
            continue;
        };
        // One that tapers to an edge is judged by its usual thickness.
        let mut all: Vec<f64> = g.iter().map(of).collect();
        all.sort_by(f64::total_cmp);
        if h / t > 2.5 * all[all.len() / 2] {
            continue;
        }
        if g.len() < 2
            || told
                .iter()
                .any(|(p, o)| (o - t).abs() < 0.05 && dot(*p - q.p, q.n).abs() < t + 0.1)
        {
            continue;
        }
        told.push((q.p, t));
        out.add("tall", "Tall, thin wall", "times its thickness", HUBS_GUIDE, Place {
            level: "look",
            bad: h / t,
            measured: Some(h / t),
            limit: Some(TALL.v),
            at: q.p,
            tris: s.faces(&g),
            detail: format!("It stands {} mm tall and is {} mm thick, {} times. Past 4 times a wall shakes under the cutter and comes out rough or off size.", mm(h), mm(t), times(h / t)),
            fix: format!("Make it {} mm thick or more, lower it, or tie it to its neighbours with a rib.", mm((h / TALL.v * 10.0).ceil() / 10.0)),
        });
    }

    holes(s, None, &mut out);
    let span = f.map(|a| {
        let l: Vec<f64> = s.skin.verts.iter().map(|v| dot(*v, a)).collect();
        l.iter().copied().fold(f64::MIN, f64::max) - l.iter().copied().fold(f64::MAX, f64::min)
    });
    let mut big = span;
    big.sort_by(|a, b| b.total_cmp(a));
    if (0..3).any(|k| big[k] > BED[k] + 0.01) {
        let most = (0..3).any(|k| big[k] > BED_MOST[k] + 0.01);
        let lim = if most { BED_MOST } else { BED };
        let k = (0..3)
            .max_by(|a, b| (big[*a] / lim[*a]).total_cmp(&(big[*b] / lim[*b])))
            .unwrap_or(0);
        out.add("size", "Larger than usual machines take", "mm", HUBS_GUIDE, Place {
            level: if most { "stop" } else { "cost" },
            bad: 0.0,
            measured: Some(big[k]),
            limit: Some(lim[k]),
            at: (s.lo + s.hi) * 0.5,
            tris: Vec::new(),
            detail: format!(
                "It is {} by {} by {} mm. {} take about {} by {} by {} mm.",
                mm(big[0]), mm(big[1]), mm(big[2]),
                if most { "Very large machines" } else { "Usual ones" }, mm(lim[0]), mm(lim[1]), mm(lim[2])
            ),
            fix: "Make it from pieces that bolt together, or ask for a shop with a large machine.".into(),
        });
    }

    let curved: f64 = (0..n)
        .filter(|i| {
            !s.skin.flat[s.face_of(*i)]
                && own[*i].is_some_and(|(d, _)| {
                    (0.05..0.999).contains(&dot(s.samples[*i].n, dirs[d]).abs())
                })
        })
        .map(|i| s.samples[i].area)
        .sum::<f64>()
        / s.total;
    w.fact("Setups", setups(&picked, &dirs, straight));
    let stock = [mm(big[0]), mm(big[1]), mm(big[2])].join(" × ");
    let block = span.iter().product::<f64>().max(1e-9);
    w.fact(
        "Block it is cut from",
        format!(
            "{stock} mm, {:.0}% of it becomes chips",
            (1.0 - s.volume / block).max(0.0) * 100.0
        ),
    );
    w.basis = Some(cost::Basis {
        process: "mill".into(),
        setups: picked.len(),
        chips_cm3: (block - s.volume).max(0.0) / 1000.0,
        skin_cm2: s.total / 100.0,
        curved_cm2: if curved > 0.02 {
            curved * s.total / 100.0
        } else {
            0.0
        },
        ..cost::Basis::default()
    });
    if curved > 0.02 {
        w.fact(
            "Curved faces",
            format!(
                "{:.0}% of the surface, cut in fine passes with a round-nosed cutter",
                curved * 100.0
            ),
        );
    }
    w.findings = out.done(s);
    w.judge("A three-axis mill can cut it.");
    w.unknown.push("Tolerances, threads, surface finish and how the part is clamped are not in the shape, so they were not judged.".into());
    if w.findings
        .iter()
        .any(|f| f.count >= 12 && ["corner", "deep", "narrow"].contains(&f.kind))
    {
        w.unknown.push("If the many small cuts are gear teeth, they are made on a gear-cutting machine, which has rules of its own.".into());
    }
    if odd {
        w.unknown.push("Some inside curves are neither straight nor round. Their tightest radius was not measured.".into());
    }
    if curved > 0.02 {
        w.unknown.push("On sloping and curved faces, only whether a cutter can touch them was checked, not how small the hollows between them are.".into());
    }
    w
}

fn free_reach() -> Reach {
    Reach {
        ratio: 0.0,
        width: 0.0,
        depth: 0.0,
    }
}

/// How far a wall stands free above what it grows from: the lower of its two
/// sides. None when it is the whole height of the part.
fn stands(s: &Shape, p: Vec3, n: Vec3, t: f64, d: Vec3) -> Option<f64> {
    let up = |q: Vec3| s.hit(q, d).map_or(0.0, |h| h.0);
    let top = up(p - n * (t / 2.0));
    let side = |q: Vec3| {
        s.hit(q, d * -1.0)
            .filter(|h| h.1.x * d.x + h.1.y * d.y + h.1.z * d.z > 0.5)
            .map(|h| h.0 + top)
    };
    // A little way off, past the fillet at its foot.
    let off = (t * 0.25).clamp(0.05, 1.0);
    // Its end has to be free on both sides, or it is held there too.
    if !s.open(p + n * off, d) || !s.open(p - n * (t + off), d) {
        return None;
    }
    let (a, b) = (side(p + n * off), side(p - n * (t + off)));
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// A groove or a thread in the wall of a round hole: its width across, how far
/// it goes in and how long it is.
fn ring(s: &Shape, g: &[usize]) -> Option<(f64, f64, f64)> {
    let tris = s.faces(g);
    let pts: Vec<Vec3> = tris
        .iter()
        .flat_map(|t| s.skin.tris[*t])
        .map(|v| s.skin.verts[v])
        .collect();
    let (mut lo, mut hi) = (v3([f64::MAX; 3]), v3([f64::MIN; 3]));
    for p in &pts {
        lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    let mut axes: Vec<(Vec3, Vec3)> = (s.rounds.iter())
        .map(|r| (v3(r.from), unit(v3(r.to) - v3(r.from))))
        .collect();
    let mid = (lo + hi) * 0.5;
    axes.extend([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| (mid, v3(a))));
    axes.into_iter().find_map(|(c, a)| {
        let far = |p: Vec3| {
            let d = p - c;
            size(d - a * dot(d, a))
        };
        let (r0, r1) = pts
            .iter()
            .map(|p| far(*p))
            .fold((f64::MAX, 0.0f64), |(l, h), r| (l.min(r), h.max(r)));
        let x = square_to(a);
        let y = cross(a, x);
        let mut seen = [false; 12];
        let (mut z0, mut z1) = (f64::MAX, f64::MIN);
        for p in &pts {
            let d = *p - c;
            let turn = dot(d, y).atan2(dot(d, x)) / std::f64::consts::TAU + 0.5;
            seen[((turn * 12.0) as usize).min(11)] = true;
            z0 = z0.min(dot(d, a));
            z1 = z1.max(dot(d, a));
        }
        // Its walls must look inwards, or it is a groove round the outside.
        // And look straight at the axis, which the sides of a square do not.
        let inward = g.iter().filter(|i| {
            let q = &s.samples[**i];
            let (d, m) = (q.p - c, q.n - a * dot(q.n, a));
            let away = d - a * dot(d, a);
            size(m) < 0.05 || dot(m, away) < -0.985 * size(m) * size(away)
        });
        (r0 > 0.6 * r1 && !seen.contains(&false) && inward.count() * 10 > g.len() * 9).then_some((
            2.0 * r0,
            r1 - r0,
            z1 - z0,
        ))
    })
}

/// An undercut a T-slot cutter reaches: how wide the groove is and how far in
/// under the edge it goes.
fn slot(s: &Shape, g: &[usize], dirs: &[Vec3]) -> Option<(f64, f64)> {
    let mut worst: Option<(f64, f64)> = None;
    for i in g {
        let q = &s.samples[*i];
        let found = dirs[..6]
            .iter()
            .filter(|d| dot(q.n, **d).abs() < 0.05)
            .find_map(|d| {
                let p = q.p + q.n * OFF;
                let up = s.hit(p, *d)?.0;
                let wide = up + s.hit(p, *d * -1.0)?.0;
                // Out from under the edge, a hundredth of the way at a time.
                let room = s.hit(p, q.n).map_or(s.far, |h| h.0);
                let most = (SLOT_DEEP.v * wide).min(room);
                let out = (1..=100)
                    .map(|k| most * k as f64 / 100.0)
                    .find(|u| s.open(p + q.n * *u, *d))?;
                (SLOT[0]..=SLOT[1]).contains(&wide).then_some((wide, out))
            });
        match found {
            Some(f) if worst.is_none_or(|w| f.1 > w.1) => worst = Some(f),
            Some(_) => {}
            // The faces above and below have no bottom of their own.
            None if dirs[..6].iter().any(|d| dot(q.n, *d).abs() > 0.95) => {}
            None => return None,
        }
    }
    worst
}

/// "2: from the top and the bottom", in the model's own words.
fn setups(picked: &[usize], dirs: &[Vec3], straight: usize) -> String {
    let name = |d: Vec3| {
        let v = arr(d);
        let k = (0..3)
            .max_by(|a, b| v[*a].abs().total_cmp(&v[*b].abs()))
            .unwrap_or(2);
        if v[k].abs() < 0.9998 {
            return "at an angle".to_string();
        }
        let l = [
            ["the left", "the right"],
            ["the front", "the back"],
            ["below", "the top"],
        ];
        l[k][(v[k] > 0.0) as usize].to_string()
    };
    let mut l: Vec<String> = picked
        .iter()
        .filter(|d| **d < 6)
        .map(|d| name(dirs[*d]))
        .collect();
    let square = l.iter().all(|x| x != "at an angle");
    l.retain(|x| x != "at an angle");
    let tilted = picked.len() - straight;
    let mut t = format!("{}", picked.len());
    if square && !l.is_empty() {
        t += &format!(": from {}", l.join(", "));
    }
    if tilted > 0 {
        t += &format!(
            "{} {tilted} at an angle",
            if square && !l.is_empty() {
                " and"
            } else {
                ", of them"
            }
        );
    }
    t
}
