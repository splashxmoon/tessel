//! Sheet metal: is it one thickness throughout, are the bends and flanges ones
//! a press brake can make, and does it lie flat when it is unfolded? Parts
//! with no bends at all are cut from plate.
use super::shape::{OFF, Shape, flood, v3};
use super::*;
use crate::faces::{cross, dot, size, unit};
use crate::sheet::flat::Flat;
use crate::sheet::{self, Sheet, bend};
use crate::slicer::grow;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;
use std::collections::HashMap;

/// "a sheet metal thickness range between 0.5-10 mm for laser cutting", "0.5-6
/// mm for bending".
const SHEET: [f64; 2] = [0.5, 6.0];
const PLATE: Limit = limit(10.0, HUBS_SHEET);
/// "designed with the interior bend radius to be the same size or greater than
/// the material thickness".
const RADIUS: Limit = limit(1.0, HUBS_SHEET);
/// "Minimum flange length on sheet metal parts must be at least 4 times the
/// material thickness."
const FLANGE: Limit = limit(4.0, PROTO_SHEET);
/// Bend height "H = 2t + r": less and the die has nothing to hold.
const HEIGHT: Limit = limit(2.0, GEOMIQ_SHEET);
/// "Holes and slots should be a minimum of material thickness in diameter."
const HOLE: Limit = limit(1.0, PROTO_SHEET);
/// "Ensure holes are at least 2 times the sheet thickness from the start of
/// the bend radius."
const TO_BEND: Limit = limit(2.0, HUBS_SHEET);
/// "Space holes at least 2 times the sheet thickness apart", "at least the
/// sheet's thickness from the edge".
const APART: Limit = limit(2.0, HUBS_SHEET);
const TO_EDGE: Limit = limit(1.0, HUBS_SHEET);
type P2 = [f64; 2];

/// A flat piece of the sheet, seen from one side.
struct Panel {
    n: Vec3,
    /// A place on it and two directions along it.
    o: Vec3,
    u: Vec3,
    v: Vec3,
    tris: Vec<usize>,
    /// Its outline, then the holes in it.
    rings: Vec<Vec<Vec3>>,
}
impl Panel {
    fn flat(&self, p: Vec3) -> P2 {
        [dot(p - self.o, self.u), dot(p - self.o, self.v)]
    }
}

struct Bend {
    a: usize,
    b: usize,
    /// The line it starts from on `a`, and the one it ends at on `b`.
    from: (Vec3, Vec3),
    to: (Vec3, Vec3),
    /// Radians. Above zero the side that was read is the outside of it.
    turn: f64,
    /// On the inside.
    r: f64,
    tris: Vec<usize>,
}

impl Bend {
    /// Out of the bend and into one of its panels, along that panel. Lines run
    /// with the first panel on their left and the second on their right.
    fn into(&self, p: usize, on: &Panel) -> Vec3 {
        let (l, side) = if p == self.a {
            (self.from, 1.0)
        } else {
            (self.to, -1.0)
        };
        unit(cross(on.n, l.1 - l.0)) * side
    }
}

pub struct Read {
    /// The thickness most of it has.
    t: f64,
    /// How much of the solid that thickness and its faces account for: 1 for a
    /// sheet, whatever its outline.
    fill: f64,
    /// Samples on the two broad sides.
    skin: Vec<bool>,
    panels: Vec<Panel>,
    bends: Vec<Bend>,
    /// Why it could not be read as panels and bends.
    lost: Option<String>,
}

pub fn read(s: &Shape) -> Read {
    let thick = s.thick();
    let mut l: Vec<(f64, f64)> = (thick.iter().zip(&s.samples))
        .filter_map(|(t, q)| Some(((*t)?, q.area)))
        .collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The thickness with the most surface within a few percent of it.
    let slack = |t: f64| 0.03 + 0.04 * t;
    let mut best = (0.0, 0.0);
    let (mut j, mut sum) = (0, 0.0);
    for i in 0..l.len() {
        sum += l[i].1;
        while l[i].0 - l[j].0 > slack(l[i].0) {
            sum -= l[j].1;
            j += 1;
        }
        if sum > best.1 {
            best = (l[(i + j) / 2].0, sum);
        }
    }
    let t = best.0;
    let skin: Vec<bool> = thick
        .iter()
        .map(|x| x.is_some_and(|x| (x - t).abs() < slack(t)))
        .collect();
    let mut r = Read {
        t,
        fill: best.1 / 2.0 * t / s.volume.max(1e-9),
        skin,
        panels: Vec::new(),
        bends: Vec::new(),
        lost: None,
    };
    if t > 0.0 && (0.85..1.15).contains(&r.fill) && t < 0.34 * size(s.hi - s.lo) {
        r.lost = panels(s, &mut r).err();
    } else {
        r.lost = Some("it is not one thickness throughout".into());
    }
    r
}

/// A patch next to another, along what line, and how sharply it turns there.
struct Meet {
    to: usize,
    line: (Vec3, Vec3),
    turn: f64,
}

/// The way two neighbours turn: positive where the surface folds outwards.
fn fold(s: &Shape, a: usize, b: usize, along: Vec3) -> f64 {
    let (n, m) = (s.skin.normal[a], s.skin.normal[b]);
    dot(cross(n, m), along).atan2(dot(n, m))
}

/// Where a bend stops being gentle: facets of a curve turn less than this.
const SOFT: f64 = 0.6;

fn panels(s: &Shape, r: &mut Read) -> Result<(), String> {
    let t = r.t;
    let tris = s.skin.tris.len();
    // Flat patches, finer than faces: every facet of a bend is one.
    let same = |a: usize, b: usize| dot(s.skin.normal[a], s.skin.normal[b]) > 0.999_98;
    let (patch, count) = flood(tris, |i| s.near[i].to_vec(), same);
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (i, p) in patch.iter().enumerate() {
        of[*p as usize].push(i);
    }
    // Is a patch on a broad side? Asked at a few places over it. A facet that
    // a hole cuts into has less behind it, so less is asked of those.
    let broad: Vec<bool> = of
        .par_iter()
        .map(|l| {
            let all: f64 = l.iter().map(|i| s.area[*i]).sum();
            let mut yes = 0.0;
            for i in l.iter().filter(|i| s.area[**i] > all * 0.002) {
                let [a, b, c] = s.skin.tris[*i].map(|v| s.skin.verts[v]);
                let n = s.skin.normal[*i];
                let k = [[0.34, 0.33], [0.7, 0.16], [0.15, 0.7], [0.15, 0.15]];
                let on = k.iter().filter(|k| {
                    let p = a + (b - a) * k[0] + (c - a) * k[1];
                    s.hit(p - n * OFF, n * -1.0).is_some_and(|h| {
                        (h.0 + OFF - t).abs() < 0.05 + 0.06 * t && dot(h.1, n) < -0.9
                    })
                });
                yes += s.area[*i] * on.count() as f64 / 4.0;
            }
            let curve = l.iter().any(|i| {
                s.near[*i].iter().any(|j| {
                    let d = dot(s.skin.normal[*i], s.skin.normal[*j]);
                    d < 0.999_98 && d > SOFT.cos()
                })
            });
            // Round a hem the inside is far narrower than the outside, and only
            // straight behind the middle of a facet.
            let mid = || {
                let sum = (l.iter()).fold(v3([0.0; 3]), |c, i| {
                    let [a, b, d] = s.skin.tris[*i].map(|v| s.skin.verts[v]);
                    c + (a + b + d) * (s.area[*i] / 3.0)
                });
                let n = s.skin.normal[l[0]];
                s.hit(sum * (1.0 / all) - n * OFF, n * -1.0)
                    .is_some_and(|h| (h.0 + OFF - t).abs() < 0.05 + 0.06 * t && dot(h.1, n) < -0.9)
            };
            yes > if curve { 0.15 } else { 0.45 } * all || (curve && mid())
        })
        .collect();
    // The wall of a cut that runs through a bend has metal behind it too, as
    // far off as the sheet is thick. It gives itself away by joining the two
    // sides of the sheet: it is no wider than that, between faces that look
    // opposite ways.
    let wall: Vec<bool> = (0..count)
        .map(|p| {
            let mut l: Vec<(Vec3, f64)> = Vec::new();
            for &i in &of[p] {
                for k in 0..3 {
                    let j = s.near[i][k];
                    let (m, n) = (s.skin.normal[i], s.skin.normal[j]);
                    if broad[patch[j] as usize] && dot(m, n) < 0.999_98 {
                        let t = s.skin.tris[i];
                        l.push((n, size(s.skin.verts[t[(k + 1) % 3]] - s.skin.verts[t[k]])));
                    }
                }
            }
            let all: f64 = of[p].iter().map(|i| s.area[*i]).sum();
            // Half of it on either side.
            let long = l.iter().map(|x| x.1).sum::<f64>() / 2.0;
            let sum = |on: &dyn Fn(f64) -> bool, n: Vec3| -> f64 {
                l.iter().filter(|y| on(dot(n, y.0))).map(|y| y.1).sum()
            };
            all < 2.0 * t * long
                && l.iter()
                    .any(|x| sum(&|d| d > 0.5, x.0).min(sum(&|d| d < -0.5, x.0)) > 0.2 * long)
        })
        .collect();
    let on = |i: usize| {
        let p = patch[i] as usize;
        // The inside of a hem is round as well, but runs along the sheet.
        let hole = s.hole[i].is_some_and(|h| {
            let r = &s.rounds[h as usize];
            size(v3(r.to) - v3(r.from)) < 4.0 * t
        });
        broad[p] && !wall[p] && !hole
    };
    let (side, sides) = flood(tris, |i| s.near[i].to_vec(), |a, b| on(a) && on(b));
    let mut area = vec![0.0; sides];
    for i in (0..tris).filter(|i| on(*i)) {
        area[side[i] as usize] += s.area[i];
    }
    let mut l: Vec<usize> = (0..sides).filter(|k| area[*k] > 0.0).collect();
    l.sort_by(|a, b| area[*b].total_cmp(&area[*a]));
    let two = l.len() > 1 && area[l[1]] > 0.6 * area[l[0]];
    if !two || l.get(2).is_some_and(|k| area[*k] > 0.05 * area[l[0]]) {
        return Err("its two broad sides could not be told apart".into());
    }
    let it = l[0] as u32;

    let mut lines: HashMap<(usize, usize), Vec<(Vec3, Vec3)>> = HashMap::new();
    let mut turns: HashMap<(usize, usize), f64> = HashMap::new();
    for i in (0..tris).filter(|i| on(*i) && side[*i] == it) {
        for k in 0..3 {
            let j = s.near[i][k];
            let (p, q) = (patch[i] as usize, patch[j] as usize);
            if p == q || !on(j) {
                continue;
            }
            let (a, b) = (
                s.skin.verts[s.skin.tris[i][k]],
                s.skin.verts[s.skin.tris[i][(k + 1) % 3]],
            );
            lines.entry((p, q)).or_default().push((a, b));
            turns.insert((p, q), fold(s, i, j, unit(b - a)));
        }
    }
    let mut meets: Vec<Vec<Meet>> = (0..count).map(|_| Vec::new()).collect();
    for ((p, q), l) in lines {
        // Pieces of one line, from end to end.
        let d = unit(l[0].1 - l[0].0);
        meets[p].push(Meet {
            to: q,
            line: span(l.iter().flat_map(|e| [e.0, e.1]), l[0].0, d),
            turn: turns[&(p, q)],
        });
    }
    for m in &mut meets {
        m.sort_by_key(|m| m.to);
    }
    // How far a patch reaches across a line, whatever is cut out of it.
    let wide = |p: usize, d: Vec3| {
        let across = cross(s.skin.normal[of[p][0]], d);
        let l = of[p].iter().flat_map(|i| s.skin.tris[*i]);
        let (lo, hi) = l
            .map(|v| dot(s.skin.verts[v], across))
            .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        hi - lo
    };
    let soft = |m: &&Meet| m.turn.abs() < SOFT;
    // A facet of a bend is as narrow as the facets next to it.
    let strip: Vec<bool> = (0..count)
        .map(|p| {
            let l: Vec<&Meet> = meets[p].iter().filter(soft).collect();
            l.iter().any(|m| {
                let d = unit(m.line.1 - m.line.0);
                let (w, next) = (wide(p, d), wide(m.to, d));
                let far = l.iter().any(|n| {
                    let e = n.line.0 - m.line.0;
                    size(e - d * dot(e, d)) > 0.5 * w
                });
                w < 1.15 * next && (w < 0.9 * t || (far && (next - w).abs() < 0.12 * w))
            })
        })
        .collect();
    let mut name = vec![usize::MAX; count];
    let mut on_side: Vec<usize> = (0..tris)
        .filter(|i| on(*i) && side[*i] == it)
        .map(|i| patch[i] as usize)
        .collect();
    on_side.sort_unstable();
    on_side.dedup();
    for &p in on_side.iter().filter(|p| !strip[**p]) {
        let n = s.skin.normal[of[p][0]];
        let u = meets[p]
            .first()
            .map_or_else(|| super::shape::square_to(n), |m| unit(m.line.1 - m.line.0));
        name[p] = r.panels.len();
        r.panels.push(Panel {
            n,
            o: s.skin.verts[s.skin.tris[of[p][0]][0]],
            u,
            v: cross(n, u),
            rings: rings(s, &of[p]),
            tris: of[p].clone(),
        });
    }
    if r.panels.is_empty() {
        return Err("it is curved all over, as if rolled, with no flat part to start from".into());
    }
    // Two flat parts that meet at a sharp edge.
    for &p in on_side.iter().filter(|p| !strip[**p]) {
        for m in meets[p].iter().filter(|m| !strip[m.to]) {
            let (a, b) = (name[p], name[m.to]);
            if a < b {
                r.bends.push(Bend {
                    a,
                    b,
                    from: m.line,
                    to: m.line,
                    turn: m.turn,
                    r: 0.0,
                    tris: Vec::new(),
                });
            }
        }
    }
    // Facets that hang together, and the flat parts they run into.
    let mut seen = vec![false; count];
    let mut loose: Vec<usize> = Vec::new();
    for &first in on_side.iter().filter(|p| strip[**p]) {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        // Each facet with how far it has turned since the first, about the
        // line of the bend.
        let axis = (meets[first].iter().find(soft))
            .map_or(Vec3::new(0.0, 0.0, 1.0), |m| unit(m.line.1 - m.line.0));
        let mut bulge = 0.0;
        let mut all = vec![(first, 0.0)];
        let mut ends: Vec<(usize, f64, (Vec3, Vec3))> = Vec::new();
        let mut i = 0;
        while i < all.len() {
            let (at, turned) = all[i];
            i += 1;
            for m in meets[at].iter().filter(soft) {
                bulge += m.turn;
                let now = turned + m.turn * dot(m.line.1 - m.line.0, axis).signum();
                if !strip[m.to] {
                    ends.push((name[m.to], now, m.line));
                } else if !seen[m.to] {
                    seen[m.to] = true;
                    all.push((m.to, now));
                }
            }
        }
        let mut to: Vec<usize> = ends.iter().map(|e| e.0).collect();
        to.sort_unstable();
        to.dedup();
        let (a, b) = match to[..] {
            [a, b] => (a, b),
            [] | [_] => {
                loose.extend(all.iter().map(|p| p.0));
                continue;
            }
            _ => return Err("one of its bends runs into more than two flat parts".into()),
        };
        let line = |of: usize| {
            let l: Vec<_> = ends.iter().filter(|e| e.0 == of).collect();
            let d = unit(l[0].2.1 - l[0].2.0);
            let at = span(l.iter().flat_map(|e| [e.2.0, e.2.1]), l[0].2.0, d);
            (l[0].1, at)
        };
        let ((x, near), (y, to)) = (line(a), line(b));
        // Both ends were seen from inside the bend; the first line is to run
        // with its own flat part on the left.
        let from = (near.1, near.0);
        let turn = (y - x).abs().copysign(bulge);
        if turn.abs() < 1e-3 {
            return Err("one of its bends turns back on itself".into());
        }
        let d = unit(from.1 - from.0);
        let e = to.0 - from.0;
        let chord = size(e - d * dot(e, d));
        let own = chord / (2.0 * (turn.abs() / 2.0).sin()).max(1e-6);
        // On the outside of the bend, the inside is a thickness further in.
        let inner = if turn > 0.0 { (own - t).max(0.0) } else { own };
        let tris: Vec<usize> = all.iter().flat_map(|p| of[p.0].iter().copied()).collect();
        // The same bend once more, beyond a hole that cuts it in two.
        let off = |p: Vec3| size(cross(p - from.0, d));
        if let Some(k) = (r.bends.iter_mut())
            .find(|k| (k.a, k.b) == (a, b) && off(k.from.0).max(off(k.from.1)) < 0.05)
        {
            k.from = span(
                [k.from.0, k.from.1, from.0, from.1].into_iter(),
                k.from.0,
                d,
            );
            k.to = span([k.to.0, k.to.1, to.0, to.1].into_iter(), k.to.0, d);
            k.tris.extend(tris);
            continue;
        }
        r.bends.push(Bend {
            a,
            b,
            from,
            to,
            turn,
            r: inner,
            tris,
        });
    }
    // Pieces of a bend that a hole cuts off from one of its flat parts or
    // both: they belong to the bend whose curve they lie on.
    for p in loose {
        let v: Vec<Vec3> = (of[p].iter())
            .flat_map(|i| s.skin.tris[*i])
            .map(|v| s.skin.verts[v])
            .collect();
        let home = r.bends.iter_mut().find(|b| {
            let n = r.panels[b.a].n;
            let own = if b.turn > 0.0 { b.r + t } else { -b.r };
            let d = unit(b.from.1 - b.from.0);
            let c = b.from.0 - n * own;
            !b.tris.is_empty()
                && v.iter()
                    .all(|v| (size(cross(*v - c, d)) - own.abs()).abs() < 0.03 + 0.01 * t)
        });
        let Some(b) = home else {
            return Err("one of its bends does not end in a flat part".into());
        };
        b.tris.extend(of[p].iter().copied());
        let d = unit(b.from.1 - b.from.0);
        b.from = span(v.iter().copied().chain([b.from.0, b.from.1]), b.from.0, d);
        b.to = span(v.iter().copied().chain([b.to.0, b.to.1]), b.to.0, d);
    }
    Ok(())
}
/// The stretch of a line through `o` along `d` that some points cover.
fn span(l: impl Iterator<Item = Vec3>, o: Vec3, d: Vec3) -> (Vec3, Vec3) {
    let (lo, hi) = l
        .map(|v| dot(v - o, d))
        .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
    (o + d * lo, o + d * hi)
}

/// The edges round a flat patch, the longest way round first.
fn rings(s: &Shape, l: &[usize]) -> Vec<Vec<Vec3>> {
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    let inside: std::collections::HashSet<usize> = l.iter().copied().collect();
    for &i in l {
        for k in 0..3 {
            if !inside.contains(&s.near[i][k]) {
                next.entry(s.skin.tris[i][k])
                    .or_default()
                    .push(s.skin.tris[i][(k + 1) % 3]);
            }
        }
    }
    let mut out = Vec::new();
    let mut starts: Vec<usize> = next.keys().copied().collect();
    starts.sort_unstable();
    for a in starts {
        while next.get(&a).is_some_and(|l| !l.is_empty()) {
            let (mut at, mut ring) = (a, Vec::new());
            while let Some(b) = next.get_mut(&at).and_then(Vec::pop) {
                ring.push(s.skin.verts[at]);
                at = b;
                if at == a {
                    break;
                }
            }
            if ring.len() > 2 {
                out.push(ring);
            }
        }
    }
    let long = |r: &Vec<Vec3>| -> f64 {
        (0..r.len())
            .map(|i| size(r[(i + 1) % r.len()] - r[i]))
            .sum()
    };
    out.sort_by(|a, b| long(b).total_cmp(&long(a)));
    out
}

fn to_seg(p: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let k = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1])
        / (d[0] * d[0] + d[1] * d[1]).max(1e-12))
    .clamp(0.0, 1.0);
    (p[0] - a[0] - d[0] * k).hypot(p[1] - a[1] - d[1] * k)
}
/// How near two outlines come.
fn gap(a: &[P2], b: &[P2]) -> f64 {
    let one = |a: &[P2], b: &[P2]| {
        (a.iter())
            .flat_map(|p| (0..b.len()).map(|i| to_seg(*p, b[i], b[(i + 1) % b.len()])))
            .fold(f64::MAX, f64::min)
    };
    one(a, b).min(one(b, a))
}

fn ring2(c: &[P2]) -> Vec<Vec2> {
    c.iter().map(|p| Vec2::new(p[0], p[1])).collect()
}

/// How the bends of a part that was only drawn are worked out.
pub fn plainly() -> Sheet {
    let mut s = Sheet::new(CrossSection::square(1.0), 1.0, f64::NAN).expect("a square");
    s.gap = f64::NAN;
    s
}

/// Lays a part out flat: the same sheet, as a flat outline and its bends.
/// `like` has the rule for the bends, and the radius for sharp ones if they
/// are to have another than one thickness. With `rip`, corners that close a
/// ring are cut open; without it they are an error.
fn unfold(s: &Shape, r: &Read, like: &Sheet, rip: bool) -> Result<(Sheet, Vec<usize>), String> {
    let (n, t) = (r.panels.len(), r.t);
    if !rip && r.bends.len() + 1 > n {
        return Err("Its bends go round in a closed ring, so one sheet can't be folded into it without a seam.".into());
    }
    let radius = if like.radius.is_nan() { t } else { like.radius };
    let gap = if like.gap.is_nan() {
        (0.1 * t).max(0.1)
    } else {
        like.gap
    };
    let big = |p: usize| -> f64 { r.panels[p].tris.iter().map(|i| s.area[*i]).sum() };
    let first = (0..n)
        .max_by(|a, b| big(*a).total_cmp(&big(*b)))
        .unwrap_or(0);
    let top = &r.panels[first];
    let mut out = like.clone();
    (out.t, out.radius, out.gap) = (t, radius, gap);
    let (x, y, z, o) = (arr(top.u), arr(top.v), arr(top.n), arr(top.o - top.n * t));
    out.lin = [0, 1, 2].map(|k| [x[k], y[k], z[k]]);
    out.at = o;
    out.panels.clear();
    out.bends.clear();
    out.notes.clear();

    // The rings of a panel, laid flat once it is known where it goes.
    let lay = |out: &Sheet, p: usize, at: usize| -> Result<Vec<Vec<P2>>, String> {
        let f = out.frames(1.0)[at];
        (r.panels[p].rings.iter())
            .map(|l| {
                l.iter()
                    .map(|v| {
                        let q = f.read(out.home(arr(*v)));
                        if (q[2] - t).abs() > 0.05 + 0.05 * t {
                            return Err(
                                "its bends are not the same all along, so they can't be laid flat"
                                    .to_string(),
                            );
                        }
                        Ok([q[0], q[1]])
                    })
                    .collect()
            })
            .collect()
    };
    let mut region: Vec<Vec<Vec<P2>>> = Vec::new();
    // Where each panel that was read ended up.
    let mut place = vec![usize::MAX; n];
    place[first] = 0;
    out.panels.push(sheet::Panel {
        region: CrossSection::default(),
        plain: None,
    });
    region.push(lay(&out, first, 0)?);
    let mut off: Vec<(usize, CrossSection)> = Vec::new();
    let mut used = vec![false; r.bends.len()];
    // Which bend each of the sheet's was read from.
    let mut order = Vec::new();
    loop {
        // From what is laid down already, along the longest bend.
        let next = (0..used.len())
            .filter(|i| {
                let b = &r.bends[*i];
                !used[*i] && (place[b.a] == usize::MAX) != (place[b.b] == usize::MAX)
            })
            .max_by(|i, j| {
                let l = |i: &usize| {
                    let b = &r.bends[*i];
                    // Nearest the middle first, so that a box opens as a cross.
                    let from = place[b.a].min(place[b.b]);
                    size(b.from.1 - b.from.0) - 1e6 * (from != 0) as u8 as f64
                };
                l(i).total_cmp(&l(j)).then(j.cmp(i))
            });
        let Some(i) = next else { break };
        used[i] = true;
        order.push(i);
        let e = &r.bends[i];
        let (p, q, line) = if place[e.a] != usize::MAX {
            (e.a, e.b, e.from)
        } else {
            (e.b, e.a, e.to)
        };
        let sharp = e.tris.is_empty();
        let ir = if sharp { radius } else { e.r };
        let turn = e.turn.abs();
        // The side that was read is the top of the sheet.
        let angle = -e.turn;
        let f = out.frames(1.0)[place[p]];
        let read = |v: Vec3| {
            let q = f.read(out.home(arr(v)));
            [q[0], q[1]]
        };
        let (a, b) = (read(line.0), read(line.1));
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        if long < 1e-6 {
            return Err("one of its bends has no length".into());
        }
        let u = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let into = arr(e.into(p, &r.panels[p]));
        let into = [0, 1, 2].map(|k| into[k] + out.at[k]);
        let d = out.home(into);
        let w = [-dot(d, f.x), -dot(d, f.y)];
        // A sharp corner gets a radius, and its flat parts end before it.
        let back = match (sharp, e.turn > 0.0) {
            (false, _) => 0.0,
            (true, true) => (ir + t) * (turn / 2.0).tan(),
            (true, false) => ir * (turn / 2.0).tan(),
        };
        let start = [a[0] - w[0] * back, a[1] - w[1] * back];
        let ba = like.rule.allowance(angle, ir, t)?;
        let mut bend = sheet::Bend {
            a: place[p],
            b: out.panels.len(),
            p: start,
            u,
            w,
            long,
            angle,
            r: ir,
            ba,
            region: CrossSection::default(),
            kind: "drawn",
        };
        let spot = |x: f64, y: f64| {
            [
                start[0] + u[0] * x + w[0] * y,
                start[1] + u[1] * x + w[1] * y,
            ]
        };
        let rect = |x: [f64; 2], y: [f64; 2]| {
            sheet::outline(&[
                spot(x[0], y[0]),
                spot(x[1], y[0]),
                spot(x[1], y[1]),
                spot(x[0], y[1]),
            ])
        };
        bend.region = rect([0.0, long], [0.0, ba]);
        if back > 0.0 {
            let ends = [-0.01, long + 0.01];
            off.push((bend.a, rect(ends, [0.0, back + 0.01])));
            off.push((bend.b, rect(ends, [ba - back - 0.01, ba])));
        }
        place[q] = bend.b;
        out.bends.push(bend);
        out.panels.push(sheet::Panel {
            region: CrossSection::default(),
            plain: None,
        });
        region.push(lay(&out, q, place[q])?);
    }
    if place.contains(&usize::MAX) {
        return Err("Its flat parts do not all hang together by bends.".into());
    }
    for (i, rings) in region.iter_mut().enumerate() {
        // Corners read off facets lie a hair off the line they bend at.
        for b in out.bends.iter().filter(|b| b.a == i || b.b == i) {
            let s = if b.a == i { 0.0 } else { b.ba };
            for p in rings.iter_mut().flatten() {
                let q = b.read(*p);
                if (q[1] - s).abs() < 0.03 && q[0] > -0.05 && q[0] < b.long + 0.05 {
                    *p = [0, 1].map(|k| b.p[k] + b.u[k] * q[0] + b.w[k] * s);
                }
            }
        }
        out.panels[i].region = CrossSection::new(rings.iter().map(|l| ring2(l)).collect());
    }
    for (i, c) in off {
        out.panels[i].region = out.panels[i].region.difference(&c);
    }
    // Corners that are cut open: whichever hangs further out gives way.
    let sharp = r.bends.iter().zip(&used).filter(|b| !b.1);
    for (e, _) in sharp {
        if !e.tris.is_empty() {
            return Err("Its bends go round in a closed ring. Cut a slot where the seam is to be, then try again.".into());
        }
        let (a, b) = (place[e.a], place[e.b]);
        let hangs = |i: usize| out.bends.iter().find(|b| b.b == i).map(|b| b.a);
        if hangs(a) == hangs(b) && hangs(a).is_some() {
            continue;
        }
        let (p, q, line) = if a > b {
            (a, e.a, e.from)
        } else {
            (b, e.b, e.to)
        };
        let f = out.frames(1.0)[p];
        let l = [line.0, line.1].map(|v| f.read(out.home(arr(v))));
        let d = arr(e.into(q, &r.panels[q]));
        let d = out.home([0, 1, 2].map(|k| d[k] + out.at[k]));
        let d = [dot(d, f.x), dot(d, f.y)];
        let deep = gap
            + if e.turn > 0.0 {
                t * (e.turn / 2.0).tan()
            } else {
                0.0
            };
        let at = |p: [f64; 3], k: f64| [p[0] + d[0] * k, p[1] + d[1] * k];
        let c = sheet::outline(&[
            at(l[0], -0.01),
            at(l[1], -0.01),
            at(l[1], deep),
            at(l[0], deep),
        ]);
        out.panels[p].region = out.panels[p].region.difference(&c);
    }
    if rip {
        out.meet_corners();
    }
    // Bends that were drawn have what was cut out of them read off the solid.
    let sharp: Vec<bool> = order.iter().map(|i| r.bends[*i].tris.is_empty()).collect();
    out.hollow(s.solid, &sharp);
    Ok((out, order))
}

/// A solid of one thickness as sheet metal, and what changed on the way.
pub fn convert(solid: &Manifold, like: &Sheet) -> Result<(Sheet, Vec<String>), String> {
    let s = Shape::new(solid);
    let r = read(&s);
    if let Some(why) = &r.lost {
        return Err(format!(
            "that solid can't be turned into sheet metal: {why}"
        ));
    }
    let (out, _) = unfold(&s, &r, like, true)
        .map_err(|e| format!("that solid can't be turned into sheet metal: {e}"))?;
    let mut notes = Vec::new();
    let sharp = r.bends.iter().filter(|b| b.tris.is_empty()).count();
    let ripped = r.bends.len() + 1 - r.panels.len();
    if sharp > ripped {
        notes.push(format!(
            "{} sharp corners were given an inside radius of {} mm",
            sharp - ripped,
            mm(out.radius)
        ));
    }
    if ripped > 0 {
        notes.push(format!(
            "{ripped} corners were cut open so that it can be folded from one sheet; weld or rivet them"
        ));
    }
    let now = out.solid(1.0)?;
    let off = now.difference(solid).volume() + solid.difference(&now).volume();
    if sharp == 0 && off > 0.01 * solid.volume() {
        notes.push(format!(
            "as sheet metal its shape differs by {:.1} % from the solid it was made from",
            100.0 * off / solid.volume()
        ));
    }
    Ok((out, notes))
}

/// How the bends were worked out, and what for want of better was assumed.
fn assumed(r: &Read, f: &Flat, own: Option<&Sheet>, w: &mut Way) {
    if r.bends.iter().any(|b| b.tris.is_empty()) && own.is_none() {
        w.unknown.push(format!("Sharp corners were laid flat as if bent with a {} mm inside radius, as no sheet bends sharp.", mm(r.t)));
    }
    w.fact("Bend figures", f.rule.clone());
    let set = own.is_some_and(|o| o.rule != bend::Rule::Usual);
    w.unknown.push(if set {
        "The flat pattern is only as right as its bend figures. Check them against the shop's own.".into()
    } else {
        "The flat pattern takes usual figures for how metal stretches in a bend, 0.33 to 0.5 of the way through. A shop uses its own, so ask before cutting to it.".into()
    });
}

impl Panel {
    fn middle(&self) -> Vec3 {
        let l = &self.rings[0];
        l.iter().fold(v3([0.0; 3]), |s, p| s + *p) * (1.0 / l.len() as f64)
    }
}

const OPEN: &str = "Bending angles, the direction of the grain and which tools a shop has are not in the shape, so they were not judged.";

/// Holes too small, too close together or too near an edge, on every panel.
fn cut_outs(s: &Shape, r: &Read, out: &mut Found) {
    let t = r.t;
    for p in &r.panels {
        let l: Vec<Vec<P2>> = p
            .rings
            .iter()
            .map(|k| k.iter().map(|v| p.flat(*v)).collect())
            .collect();
        for (i, h) in l.iter().enumerate().skip(1) {
            let at = p.rings[i][0];
            // As wide as a circle of the same area is close enough for a slot
            // too: it is never narrower than it looks.
            let c = CrossSection::new(vec![ring2(&h.iter().rev().copied().collect::<Vec<_>>())]);
            let narrow = {
                let (mut lo, mut hi) = (0.0, (c.area() / std::f64::consts::PI).sqrt() * 1.02);
                for _ in 0..12 {
                    let mid = (lo + hi) / 2.0;
                    if grow(&c, -mid).is_empty() {
                        hi = mid
                    } else {
                        lo = mid
                    }
                }
                2.0 * lo
            };
            let wall = || {
                let ring = &p.rings[i];
                let on: std::collections::HashSet<[i64; 3]> = ring
                    .iter()
                    .map(|v| [v.x, v.y, v.z].map(|x| (x * 1e4).round() as i64))
                    .collect();
                (0..s.skin.tris.len())
                    .filter(|k| {
                        dot(s.skin.normal[*k], p.n).abs() < 0.1
                            && s.skin.tris[*k]
                                .iter()
                                .filter(|v| {
                                    let v = s.skin.verts[**v];
                                    on.contains(&[v.x, v.y, v.z].map(|x| (x * 1e4).round() as i64))
                                })
                                .count()
                                > 0
                    })
                    .collect::<Vec<_>>()
            };
            if narrow < HOLE.v * t - 0.03 {
                out.add("small hole", "Hole smaller than the sheet is thick", "mm", PROTO_SHEET, Place {
                    level: "cost", bad: -narrow, measured: Some(narrow), limit: Some(HOLE.v * t), at, tris: wall(),
                    detail: format!("It is {} mm across in {} mm sheet. A laser or a punch can't cut that cleanly, so it is drilled after.", mm(narrow), mm(t)),
                    fix: format!("Make it {} mm or more.", mm(HOLE.v * t)),
                });
            }
            // The edge of the panel, but not where it runs on into a bend.
            let mut side = f64::MAX;
            let o = &l[0];
            for k in 0..o.len() {
                let (a, b) = (o[k], o[(k + 1) % o.len()]);
                let bent = r.bends.iter().any(|e| {
                    [e.from, e.to].iter().any(|q| {
                        let (x, y) = (p.rings[0][k], p.rings[0][(k + 1) % o.len()]);
                        let d = unit(q.1 - q.0);
                        [x, y]
                            .iter()
                            .all(|v| size((*v - q.0) - d * dot(*v - q.0, d)) < 0.02)
                    })
                });
                if !bent {
                    side = side.min(gap(h, &[a, b]));
                }
            }
            if side < TO_EDGE.v * t - 0.03 {
                out.add("hole edge", "Hole too near the edge", "mm", HUBS_SHEET, Place {
                    level: "look", bad: -side, measured: Some(side), limit: Some(TO_EDGE.v * t), at, tris: wall(),
                    detail: format!("Only {} mm is left between it and the edge. Less than the sheet's thickness, {} mm, bulges or burns.", mm(side), mm(t)),
                    fix: format!("Leave {} mm or more.", mm(TO_EDGE.v * t)),
                });
            }
            let next = l
                .iter()
                .skip(i + 1)
                .map(|g| gap(h, g))
                .fold(f64::MAX, f64::min);
            if next < APART.v * t - 0.03 {
                out.add(
                    "holes apart",
                    "Holes too close together",
                    "mm",
                    HUBS_SHEET,
                    Place {
                        level: "look",
                        bad: -next,
                        measured: Some(next),
                        limit: Some(APART.v * t),
                        at,
                        tris: wall(),
                        detail: format!(
                            "Only {} mm is left between two holes in {} mm sheet.",
                            mm(next),
                            mm(t)
                        ),
                        fix: format!("Leave {} mm, twice the thickness.", mm(APART.v * t)),
                    },
                );
            }
        }
    }
}

pub fn plate(s: &Shape, r: &Read) -> Way {
    if !r.bends.is_empty() || r.panels.len() != 1 || r.lost.is_some() {
        return Way::not(
            "plate",
            if r.fill > 0.85 && r.fill < 1.15 && r.lost.is_none() {
                "It is bent, and plate stays flat.".into()
            } else {
                "It is not one flat outline of one thickness.".into()
            },
        );
    }
    let mut w = Way::new("plate");
    let mut out = Found::default();
    uneven(s, r, &mut out);
    slanted(s, r, &mut out);
    cut_outs(s, r, &mut out);
    if r.t > PLATE.v + 0.01 {
        out.add("thick", "Thicker than a laser usually cuts", "mm", HUBS_SHEET, Place {
            level: "cost", bad: r.t, measured: Some(r.t), limit: Some(PLATE.v), at: s.samples[0].p, tris: Vec::new(),
            detail: format!("It is {} mm thick, and lasers usually stop at {} mm. A waterjet goes thicker, slower and with a slightly sloping edge.", mm(r.t), mm(PLATE.v)),
            fix: "Ask for a waterjet, or mill it.".into(),
        });
    }
    w.fact("Thickness", format!("{} mm", mm(r.t)));
    if let Ok((f, _)) = unfold(s, r, &plainly(), false) {
        let f = f.flat();
        w.fact(
            "To cut",
            format!("{} mm in {}", mm(f.cut_mm), cuts(f.starts)),
        );
        w.pattern = Some(f);
        w.flat = true;
    }
    w.findings = out.done(s);
    w.judge("It is one flat outline, so it can be cut from plate in one go.");
    w.unknown.push("Cut edges are rougher than milled ones, and holes that need a close fit or a thread are finished after. Those needs are not in the shape.".into());
    w
}

fn cuts(n: usize) -> String {
    format!("{n} cut{}", if n == 1 { "" } else { "s" })
}

/// Places that are not as thick as the rest.
fn uneven(s: &Shape, r: &Read, out: &mut Found) {
    let thick = s.thick();
    // Edges are thick too, seen from the side; they look along the sheet.
    let along = |n: Vec3| r.panels.iter().any(|p| dot(p.n, n).abs() > 0.98);
    // Straight through a tight bend is no measure of the sheet.
    let bent: std::collections::HashSet<usize> = r
        .bends
        .iter()
        .flat_map(|b| b.tris.iter().copied())
        .collect();
    let round = |i: usize| {
        let q = &s.samples[i];
        bent.contains(&q.tri)
            || r.bends.iter().any(|b| {
                // Its middle is as far behind the side that was read as that
                // side's own radius.
                let back = if b.turn > 0.0 { -b.r - r.t } else { b.r };
                let axis = unit(b.from.1 - b.from.0);
                let d = q.p - (b.from.0 + r.panels[b.a].n * back);
                let across = d - axis * dot(d, axis);
                let out = size(across);
                let e = 0.02 * (b.r + r.t);
                dot(across, q.n).abs() > 0.99 * out
                    && ((out - b.r).abs() < e || (out - b.r - r.t).abs() < e)
            })
    };
    let l: Vec<usize> = (0..s.samples.len())
        .filter(|i| {
            !r.skin[*i]
                && along(s.samples[*i].n)
                && !round(*i)
                && thick[*i].is_some_and(|t| t < 3.0 * r.t && (t - r.t).abs() > 0.05 + 0.06 * r.t)
        })
        .collect();
    for g in s.groups(&l) {
        let t = thick[g[0]].unwrap_or(0.0);
        if g.len() < 2 || s.area_of(&g) < r.t * r.t {
            continue;
        }
        out.add("thickness", "Not the same thickness here", "mm", PROTO_SHEET, Place {
            level: "stop", bad: (t - r.t).abs(), measured: Some(t), limit: Some(r.t), at: s.samples[g[0]].p, tris: s.faces(&g),
            detail: format!("It is {} mm thick here and {} mm elsewhere. A sheet is one thickness all over.", mm(t), mm(r.t)),
            fix: format!("Make it {} mm, or add the extra as a piece that is welded or riveted on.", mm(r.t)),
        });
    }
}

/// Edges that are not square to the sheet: countersinks and chamfers.
fn slanted(s: &Shape, r: &Read, out: &mut Found) {
    if r.bends.is_empty() && r.panels.len() == 1 {
        let n = r.panels[0].n;
        let l: Vec<usize> = (0..s.samples.len())
            .filter(|i| (0.1..0.98).contains(&dot(s.samples[*i].n, n).abs()))
            .collect();
        for g in s.groups(&l) {
            if g.len() < 2 {
                continue;
            }
            out.add("slanted", "Slanted edge", "", "", Place {
                level: "cost", bad: s.area_of(&g), measured: None, limit: None, at: s.samples[g[0]].p, tris: s.faces(&g),
                detail: "A laser or a waterjet cuts straight down. This slope, a chamfer or a countersink, is cut after.".into(),
                fix: "Leave the edge square if you can.".into(),
            });
        }
    }
}

pub fn check(s: &Shape, r: &Read, own: Option<&Sheet>) -> Way {
    let t = r.t;
    if !(0.55..1.45).contains(&r.fill) || t <= 0.0 {
        return Way::not(
            "sheet",
            "It is a solid shape, not a sheet of one thickness.".into(),
        );
    }
    if let (Some(why), Some(o)) = (&r.lost, own) {
        let mut w = Way::new("sheet");
        let mut out = Found::default();
        lay_out(r, o.flat(), &mut w, &mut out);
        collide(s, r, o, &mut out);
        w.findings = out.done(s);
        if w.findings.is_empty() {
            w.verdict = "unknown";
            w.why = format!(
                "Its flat pattern is known, but the folded shape could not be checked: {why}."
            );
        } else {
            w.judge("");
        }
        w.unknown
            .push("Its bends, flanges and holes were not checked.".into());
        return w;
    }
    if let Some(why) = &r.lost {
        // Close to a sheet, but not one: say so rather than call it either.
        return Way {
            verdict: if (0.85..1.15).contains(&r.fill) {
                "unknown"
            } else {
                "no"
            },
            why: if (0.85..1.15).contains(&r.fill) {
                format!(
                    "Most of it is {} mm thick, but it could not be unfolded: {why}.",
                    mm(t)
                )
            } else {
                format!(
                    "Some of it is {} mm thick, but not all, and a sheet is one thickness throughout.",
                    mm(t)
                )
            },
            unknown: vec!["Its bends, flanges and holes were not checked.".into()],
            ..Way::new("sheet")
        };
    }
    if r.bends.is_empty() {
        return Way::not("sheet", "It has no bends. See cut from plate.".into());
    }
    let mut w = Way::new("sheet");
    let mut out = Found::default();
    if t > SHEET[1] + 0.01 || t < SHEET[0] - 0.01 {
        let thin = t < SHEET[0];
        out.add(
            "thick",
            if thin {
                "Thinner than usual sheet"
            } else {
                "Too thick to bend"
            },
            "mm",
            HUBS_SHEET,
            Place {
                level: if thin { "cost" } else { "stop" },
                bad: t,
                measured: Some(t),
                limit: Some(SHEET[!thin as usize]),
                at: s.samples[0].p,
                tris: Vec::new(),
                detail: format!(
                    "The sheet is {} mm; shops usually bend {} to {} mm.",
                    mm(t),
                    SHEET[0],
                    SHEET[1]
                ),
                fix: if thin {
                    "Use a thicker sheet."
                } else {
                    "Use a thinner sheet, or weld it from flat plates."
                }
                .into(),
            },
        );
    }
    uneven(s, r, &mut out);
    cut_outs(s, r, &mut out);

    let (lo, hi) = r
        .bends
        .iter()
        .fold((f64::MAX, 0.0f64), |(l, h), b| (l.min(b.r), h.max(b.r)));
    for b in &r.bends {
        let at = (b.from.0 + b.from.1 + b.to.0 + b.to.1) * 0.25;
        let tris = || {
            let mut l = b.tris.clone();
            // A sharp bend has no faces of its own: show the two that meet.
            if l.is_empty() {
                l = s.beside(b.from.0, b.from.1, 0.05);
            }
            l
        };
        if b.r < RADIUS.v * t - 0.03 - 0.03 * t {
            let sharp = b.r < 0.05;
            out.add("bend radius", if sharp { "Bend with a sharp inside" } else { "Bend too tight" }, "mm", HUBS_SHEET, Place {
                level: if sharp { "stop" } else { "look" }, bad: -b.r, measured: Some(b.r), limit: Some(RADIUS.v * t), at, tris: tris(),
                detail: if sharp {
                    format!("The inside of the bend has no radius. {} mm sheet is bent round a tool and always gets one.", mm(t))
                } else {
                    format!("The inside radius is {} mm in {} mm sheet. Below one thickness the outside may crack, in hard metals most of all.", mm(b.r), mm(t))
                },
                fix: format!("Give the inside {} mm or more, and the outside {} mm more than that.", mm(RADIUS.v * t), mm(t)),
            });
        }
        for (p, line) in [(b.a, b.from), (b.b, b.to)] {
            let pan = &r.panels[p];
            let d = unit(line.1 - line.0);
            // How far the panel runs from this bend, and whether another bend
            // is at its far end.
            let into = b.into(p, pan);
            let deep = pan.rings[0]
                .iter()
                .map(|v| dot(*v - line.0, into))
                .fold(0.0, f64::max);
            let ends = r.bends.iter().filter(|e| e.a == p || e.b == p).count() == 1;
            // Measured as shops do, from the outside of the bend.
            let long =
                deep + (b.r + t) * (b.turn.abs().min(std::f64::consts::FRAC_PI_2) / 2.0).tan();
            let least = HEIGHT.v * t + b.r;
            if ends && long < (FLANGE.v * t).max(least) - 0.05 {
                let stop = long < least - 0.05;
                out.add(
                    "flange",
                    "Flange too short",
                    "mm",
                    if stop { GEOMIQ_SHEET } else { PROTO_SHEET },
                    Place {
                        level: if stop { "stop" } else { "cost" },
                        bad: -long,
                        measured: Some(long),
                        limit: Some(if stop { least } else { FLANGE.v * t }),
                        at: pan.middle(),
                        tris: pan.tris.clone(),
                        detail: format!(
                            "The flange is {} mm long from the outside of the bend. {}",
                            mm(long),
                            if stop {
                                format!("Below {} mm the die has nothing to hold it by.", mm(least))
                            } else {
                                format!(
                                    "Four thicknesses, {} mm, is the usual least.",
                                    mm(FLANGE.v * t)
                                )
                            }
                        ),
                        fix: format!(
                            "Make it {} mm or longer, or bend it long and cut it back.",
                            mm((FLANGE.v * t).max(least))
                        ),
                    },
                );
            }
            for h in pan.rings.iter().skip(1) {
                let near = h
                    .iter()
                    .map(|v| {
                        let q = *v - line.0;
                        let k = dot(q, d).clamp(0.0, size(line.1 - line.0));
                        size(q - d * k)
                    })
                    .fold(f64::MAX, f64::min);
                if near < TO_BEND.v * t - 0.03 {
                    let i = h[0];
                    out.add("hole bend", "Hole too near a bend", "mm", HUBS_SHEET, Place {
                        level: "cost", bad: -near, measured: Some(near), limit: Some(TO_BEND.v * t), at: i, tris: {
                            let l: Vec<Vec3> = h.clone();
                            (0..s.skin.tris.len()).filter(|k| dot(s.skin.normal[*k], pan.n).abs() < 0.1 && s.skin.tris[*k].iter().any(|v| l.iter().any(|p| size(*p - s.skin.verts[*v]) < 1e-3))).collect()
                        },
                        detail: format!("It starts {} mm from the bend in {} mm sheet, so bending pulls it out of shape. It would have to be cut after.", mm(near), mm(t)),
                        fix: format!("Move it so that {} mm is left, twice the thickness.", mm(TO_BEND.v * t)),
                    });
                }
            }
        }
    }
    if hi - lo > 0.1 + 0.05 * hi {
        w.fact(
            "Bend radii",
            format!(
                "{} to {} mm; one radius for all bends needs fewer tools",
                mm(lo),
                mm(hi)
            ),
        );
    } else {
        w.fact("Bend radius", format!("{} mm inside", mm(lo)));
    }
    let like = own.map_or_else(plainly, |o| {
        let mut l = plainly();
        l.rule = o.rule.clone();
        l
    });
    match unfold(s, r, &like, false) {
        Err(why) if own.is_none() => out.add(
            "unfold",
            "Can't be unfolded",
            "",
            "",
            Place {
                level: "stop",
                bad: 0.0,
                measured: None,
                limit: None,
                at: r.panels[0].middle(),
                tris: r
                    .bends
                    .iter()
                    .flat_map(|b| b.tris.iter().copied())
                    .collect(),
                detail: why,
                fix: "Leave a gap where two edges meet, and close it with a weld or rivets.".into(),
            },
        ),
        read => {
            let mut flat = None;
            if let Ok((sh, order)) = &read {
                let f = sh.flat();
                relief(s, r, sh, order, &f, &mut out);
                cut_bends(s, r, sh, order, &mut out);
                flat = Some(f);
            }
            // What the part was made as knows better than what is read off it.
            if let Some(f) = own.map(Sheet::flat).or(flat) {
                lay_out(r, f, &mut w, &mut out);
            }
        }
    }
    if let Some(o) = own {
        collide(s, r, o, &mut out);
    }
    w.fact("Thickness", format!("{} mm", mm(t)));
    w.fact(
        "Bends",
        own.map_or(r.bends.len(), |o| o.bends.len()).to_string(),
    );
    w.findings = out.done(s);
    w.judge("It is one sheet, bent.");
    w.unknown.push(OPEN.into());
    w.unknown.push("Whether the tool runs into a flange that is already bent was not checked. Deep boxes and narrow channels can be trouble.".into());
    if let Some(f) = w.pattern.clone() {
        assumed(r, &f, own, &mut w);
        w.unknown.extend(f.notes);
    }
    w
}

/// The flat pattern among the facts, or why there is none.
fn lay_out(r: &Read, f: Flat, w: &mut Way, out: &mut Found) {
    if f.overlap_mm2 > 0.5 + 0.02 * f.thickness.powi(2) {
        let (at, tris) = r.panels.first().map_or_else(
            || (Vec3::new(0.0, 0.0, 0.0), Vec::new()),
            |p| {
                let rest = r.panels.iter().skip(1);
                (
                    p.middle(),
                    rest.flat_map(|p| p.tris.iter().copied()).collect(),
                )
            },
        );
        out.add("unfold", "Overlaps itself when unfolded", "mm²", "", Place {
            level: "stop", bad: f.overlap_mm2, measured: Some(f.overlap_mm2), limit: Some(0.0), at, tris,
            detail: format!("Laid out flat, {} mm² of it would have to be cut from the same place twice.", mm(f.overlap_mm2)),
            fix: "Shorten the flanges that run into each other, or make the part from two pieces.".into(),
        });
        return;
    }
    w.fact(
        "Flat pattern",
        format!("{} × {} mm", mm(f.hi[0] - f.lo[0]), mm(f.hi[1] - f.lo[1])),
    );
    w.fact(
        "To cut",
        format!("{} mm in {}", mm(f.cut_mm), cuts(f.starts)),
    );
    w.pattern = Some(f);
    w.flat = true;
}

/// Flanges that run through each other once they are folded.
fn collide(s: &Shape, r: &Read, own: &Sheet, out: &mut Found) {
    let frames = own.frames(1.0);
    for (i, j, v) in own.clashes().unwrap_or_default() {
        let n = own.panels.len();
        let i = if i < n { i } else { own.bends[i - n].b };
        let c = own.panels[i].region.bounds();
        let c = [(c.min.x + c.max.x) / 2.0, (c.min.y + c.max.y) / 2.0];
        let at = own.away(frames[i].at(c, own.t / 2.0));
        let at = Vec3::new(at[0], at[1], at[2]);
        let _ = j;
        let tris = (r.panels.iter())
            .filter(|p| {
                dot(p.middle() - at, p.n).abs() < own.t && size(p.middle() - at) < 3.0 * own.t
            })
            .flat_map(|p| p.tris.iter().copied())
            .filter(|t| *t < s.skin.tris.len())
            .collect();
        out.add("collide", "Runs into itself when folded", "mm³", "", Place {
            level: "stop", bad: v, measured: Some(v), limit: Some(0.0), at, tris,
            detail: format!("Two of its flat parts or bends are in the same place once it is folded, over {} mm³.", mm(v)),
            fix: "Shorten one of them, leave it free at that end with inset, or fold it the other way.".into(),
        });
    }
}

/// Holes and slots that run through a bend.
fn cut_bends(s: &Shape, r: &Read, sh: &Sheet, order: &[usize], out: &mut Found) {
    let frames = sh.frames(1.0);
    for (b, i) in sh.bends.iter().zip(order) {
        let gone = b
            .whole()
            .difference(&b.region)
            .offset_with_params(-0.01, 2, 2.0, 24);
        for c in gone.decompose() {
            let l = c.to_polygons();
            let (lo, hi) = (l.iter().flatten())
                .map(|v| b.read([v.x, v.y])[0])
                .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
            // At its end it is a relief, or the shape of the flange.
            if lo < 0.1 || hi > b.long - 0.1 || c.area() < 0.01 {
                continue;
            }
            let on = b.on(&frames[b.a], sh.t, [(lo + hi) / 2.0, b.ba / 2.0]);
            let at = sh.away(on);
            out.add("cut bend", "Hole that runs through a bend", "mm", HUBS_SHEET, Place {
                level: "cost", bad: hi - lo, measured: Some(hi - lo), limit: None, at: Vec3::new(at[0], at[1], at[2]),
                tris: if r.bends[*i].tris.is_empty() { s.beside(r.bends[*i].from.0, r.bends[*i].from.1, 0.05) } else { r.bends[*i].tris.clone() },
                detail: format!("It takes {} mm out of the bend. The flat pattern is right, but the edge of the hole is pulled out of shape as it is bent.", mm(hi - lo)),
                fix: format!("Move it {} mm clear of the bend, or have it cut after bending if its shape matters.", mm(TO_BEND.v * sh.t)),
            });
        }
    }
}

/// Where a bend stops short of the edge beside it, the sheet tears unless it
/// is cut free there.
fn relief(s: &Shape, r: &Read, sh: &Sheet, order: &[usize], f: &Flat, out: &mut Found) {
    let t = sh.t;
    let full = |p: P2| {
        let l = sheet::crossings(&f.shape, p, [1.0, 0.0]);
        l.iter().any(|c| c.0 < 0.0 && c.1 > 0.0)
    };
    let frames = sh.frames(1.0);
    for (b, i) in sh.bends.iter().zip(order) {
        let from = &r.bends[*i];
        for across in [-0.1 * t, b.ba + 0.1 * t] {
            for (end, past) in [(0.0, -0.25 * t), (b.long, b.long + 0.25 * t)] {
                // Just past the end of the bend, just inside the flat part.
                if !full(b.spot(past, across)) || !full(b.spot(end + (end - past), across)) {
                    continue;
                }
                let at = sh.away(b.on(&frames[b.a], t, [end, across.clamp(0.0, b.ba)]));
                out.add("relief", "Bend with no relief at its end", "mm", GEOMIQ_SHEET, Place {
                    level: "cost", bad: t, measured: Some(0.0), limit: Some(t), at: Vec3::new(at[0], at[1], at[2]),
                    tris: if from.tris.is_empty() { s.beside(from.from.0, from.from.1, 0.05) } else { from.tris.clone() },
                    detail: "The bend ends in the middle of an edge, with flat sheet right beside it. The sheet tears or bulges there.".into(),
                    fix: format!("Cut a slot beside the bend, {} mm wide or more and a little deeper than the bend's {} mm radius.", mm(t), mm(b.r)),
                });
            }
        }
    }
}
