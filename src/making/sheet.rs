//! Sheet metal: is it one thickness throughout, are the bends and flanges ones
//! a press brake can make, and does it lie flat when it is unfolded? Parts
//! with no bends at all are cut from plate.
use super::shape::{OFF, Shape, flood, v3};
use super::*;
use crate::faces::{cross, dot, size, unit};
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
/// How far through the sheet the line lies that neither stretches nor
/// shrinks: 0.33 for a radius up to the thickness, 0.40 to three times it, 0.50
/// above, for bending in air in soft metal (HUBS_SHEET).
fn neutral(r: f64, t: f64) -> f64 {
    match r / t {
        x if x <= 1.0 => 0.33,
        x if x <= 3.0 => 0.40,
        _ => 0.50,
    }
}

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
    /// Radians, and the radius on the inside.
    turn: f64,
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

const BROKEN: &str =
    "A hole or cut that runs into a bend does this: keep it clear of the bend, then check again";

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
    // Is a patch on a broad side? Asked at a few places over it.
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
            yes > 0.45 * all
        })
        .collect();
    let on = |i: usize| broad[patch[i] as usize];
    let (side, sides) = flood(tris, |i| s.near[i].to_vec(), |a, b| on(a) && on(b));
    let mut area = vec![0.0; sides];
    for i in (0..tris).filter(|i| on(*i)) {
        area[side[i] as usize] += s.area[i];
    }
    let mut l: Vec<usize> = (0..sides).filter(|k| area[*k] > 0.02 * s.total).collect();
    l.sort_by(|a, b| area[*b].total_cmp(&area[*a]));
    if l.len() != 2 {
        return Err(format!(
            "its two broad sides could not be told apart. {BROKEN}"
        ));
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
        let at = |v: Vec3| dot(v - l[0].0, d);
        let ends = l.iter().flat_map(|e| [e.0, e.1]);
        let lo = ends
            .clone()
            .min_by(|a, b| at(*a).total_cmp(&at(*b)))
            .unwrap_or(l[0].0);
        let hi = ends
            .max_by(|a, b| at(*a).total_cmp(&at(*b)))
            .unwrap_or(l[0].1);
        meets[p].push(Meet {
            to: q,
            line: (lo, hi),
            turn: turns[&(p, q)],
        });
    }
    for m in &mut meets {
        m.sort_by_key(|m| m.to);
    }
    // A strip of a bend is as wide as the strip next to it, and turns alike.
    let width = |p: usize| {
        let a: f64 = of[p].iter().map(|i| s.area[*i]).sum();
        a / meets[p]
            .iter()
            .map(|m| size(m.line.1 - m.line.0))
            .fold(1e-9, f64::max)
    };
    let strip: Vec<bool> = (0..count)
        .map(|p| {
            let w = width(p);
            let soft = |m: &&Meet| m.turn.abs() < 0.9;
            meets[p].iter().filter(soft).count() == 2
                && (meets[p]
                    .iter()
                    .filter(soft)
                    .any(|m| (width(m.to) - w).abs() < 0.12 * w)
                    || w < 0.6 * t)
        })
        .collect();
    let mut name = vec![usize::MAX; count];
    let mut on_side: Vec<usize> = (0..tris)
        .filter(|i| on(*i) && side[*i] == it)
        .map(|i| patch[i] as usize)
        .collect();
    on_side.sort_unstable();
    on_side.dedup();
    // What is left of a strip that a hole cuts through is no flat part.
    let torn = |p: usize| {
        !strip[p] && width(p) < t && meets[p].iter().filter(|m| m.turn.abs() < 0.9).count() >= 2
    };
    if on_side.iter().any(|p| torn(*p)) {
        return Err(format!("one of its bends is cut into. {BROKEN}"));
    }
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
    for &p in on_side.iter().filter(|p| !strip[**p]) {
        for m in &meets[p] {
            // Follow the strips to the panel at the far side of the bend.
            let (mut was, mut at, mut turn, mut to) = (p, m.to, m.turn, m.line);
            let (mut l, mut radii) = (Vec::new(), Vec::new());
            while strip[at] {
                let Some(next) = meets[at].iter().find(|k| k.to != was && k.turn.abs() < 0.9)
                else {
                    break;
                };
                let w = width(at);
                let both = (next.turn.abs() + to_turn(&meets[at], was)) / 2.0;
                radii.push(w / (2.0 * (both / 2.0).sin()).max(1e-6));
                l.extend(of[at].iter().copied());
                turn += next.turn;
                to = next.line;
                (was, at) = (at, next.to);
                if l.len() > tris {
                    return Err("one of its bends goes round in a circle".into());
                }
            }
            if name[at] == usize::MAX {
                return Err("one of its bends does not end in a flat part".into());
            }
            let (a, b) = (name[p], name[at]);
            if a >= b {
                if a == b {
                    return Err("one of its bends comes back to where it began".into());
                }
                continue;
            }
            // The same bend twice over, with a hole between the halves.
            let (o, d) = (m.line.0, unit(m.line.1 - m.line.0));
            let off = |p: Vec3| size(cross(p - o, d));
            if (r.bends.iter())
                .any(|k| (k.a, k.b) == (a, b) && off(k.from.0).max(off(k.from.1)) < 0.05)
            {
                return Err(format!("one of its bends is cut into. {BROKEN}"));
            }
            radii.sort_by(f64::total_cmp);
            let own = radii.get(radii.len() / 2).copied().unwrap_or(0.0);
            // On the outside of the bend, the inside is a thickness further in.
            let inner = if turn > 0.0 { (own - t).max(0.0) } else { own };
            r.bends.push(Bend {
                a,
                b,
                from: m.line,
                to,
                turn: turn.abs(),
                r: inner,
                tris: l,
            });
        }
    }
    Ok(())
}
/// How sharply a strip turns from the one before it.
fn to_turn(l: &[Meet], was: usize) -> f64 {
    l.iter().find(|m| m.to == was).map_or(0.0, |m| m.turn.abs())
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
fn area(r: &[P2]) -> f64 {
    (0..r.len())
        .map(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// How a panel lies in the flat pattern: turned, then moved.
#[derive(Clone, Copy)]
struct Lie {
    c: f64,
    s: f64,
    at: P2,
}
impl Lie {
    fn put(&self, p: P2) -> P2 {
        [
            self.at[0] + self.c * p[0] - self.s * p[1],
            self.at[1] + self.s * p[0] + self.c * p[1],
        ]
    }
}

struct Flat {
    /// The whole outline, and the lines to bend at with their angles.
    shape: CrossSection,
    lines: Vec<(P2, P2, f64)>,
    /// Bent metal would have to be in two places at once here.
    clash: f64,
    lies: Vec<Lie>,
}

fn ring2(c: &[P2]) -> Vec<Vec2> {
    c.iter().map(|p| Vec2::new(p[0], p[1])).collect()
}

/// Lays the panels out flat, one bend after the other. An error when they go
/// round in a ring.
fn unfold(r: &Read) -> Result<Flat, String> {
    let n = r.panels.len();
    if r.bends.len() + 1 > n {
        return Err("Its bends go round in a closed ring, so one sheet can't be folded into it without a seam.".into());
    }
    let mut lies: Vec<Option<Lie>> = vec![None; n];
    let big = (0..n).max_by(|a, b| {
        let of = |p: usize| {
            r.panels[p].rings.first().map_or(0.0, |l| {
                area(&l.iter().map(|v| r.panels[p].flat(*v)).collect::<Vec<_>>()).abs()
            })
        };
        of(*a).total_cmp(&of(*b))
    });
    lies[big.unwrap_or(0)] = Some(Lie {
        c: 1.0,
        s: 0.0,
        at: [0.0, 0.0],
    });
    let mut pieces: Vec<Vec<P2>> = Vec::new();
    let mut lines = Vec::new();
    let mut done = vec![false; r.bends.len()];
    loop {
        let next = (0..done.len()).find(|i| {
            !done[*i] && (lies[r.bends[*i].a].is_some() != lies[r.bends[*i].b].is_some())
        });
        let Some(i) = next else { break };
        done[i] = true;
        let e = &r.bends[i];
        let (p, q, from, to) = if lies[e.a].is_some() {
            (e.a, e.b, e.from, e.to)
        } else {
            (e.b, e.a, e.to, e.from)
        };
        let Some(lie) = lies[p] else { break };
        let (pp, qq) = (&r.panels[p], &r.panels[q]);
        // Both lines the same way round.
        let to = if dot(from.1 - from.0, to.1 - to.0) < 0.0 {
            (to.1, to.0)
        } else {
            to
        };
        let dir = unit(from.1 - from.0);
        let (a, b) = (lie.put(pp.flat(from.0)), lie.put(pp.flat(from.1)));
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let along = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        // Away from the panel.
        let to_right = if p == e.a { 1.0 } else { -1.0 };
        let out = [along[1] * to_right, -along[0] * to_right];
        let long = e.turn * (e.r + neutral(e.r, r.t) * r.t);
        // Where the far line starts, measured along the bend.
        let slip = dot(to.0 - from.0, dir);
        let c = [
            a[0] + along[0] * slip + out[0] * long,
            a[1] + along[1] * slip + out[1] * long,
        ];
        let (f0, f1) = (qq.flat(to.0), qq.flat(to.1));
        let turn = along[1].atan2(along[0]) - (f1[1] - f0[1]).atan2(f1[0] - f0[0]);
        let (sin, cos) = turn.sin_cos();
        let at = [
            c[0] - cos * f0[0] + sin * f0[1],
            c[1] - sin * f0[0] - cos * f0[1],
        ];
        lies[q] = Some(Lie { c: cos, s: sin, at });
        let d = {
            let l = size(to.1 - to.0);
            [c[0] + along[0] * l, c[1] + along[1] * l]
        };
        let mut strip = vec![a, b, d, c];
        if area(&strip) < 0.0 {
            strip.reverse();
        }
        let half = |p: P2, q: P2| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        lines.push((half(a, c), half(b, d), e.turn));
        if long > 1e-6 {
            pieces.push(strip);
        }
    }
    if lies.iter().any(Option::is_none) {
        return Err("Its flat parts do not all hang together by bends.".into());
    }
    let lies: Vec<Lie> = lies.into_iter().flatten().collect();
    let mut sum = 0.0;
    let mut all = CrossSection::default();
    let mut join = |c: CrossSection| {
        sum += c.area();
        // A hair over the seam, so that neighbours become one.
        all = all.union(&grow(&c, 0.004));
    };
    for (p, l) in r.panels.iter().zip(&lies) {
        join(CrossSection::new(
            p.rings
                .iter()
                .map(|k| ring2(&k.iter().map(|v| l.put(p.flat(*v))).collect::<Vec<_>>()))
                .collect(),
        ));
    }
    for p in &pieces {
        join(CrossSection::new(vec![ring2(p)]));
    }
    let shape = grow(&all, -0.004);
    Ok(Flat {
        clash: (sum - shape.area()).max(0.0),
        shape,
        lines,
        lies,
    })
}

impl Panel {
    fn middle(&self) -> Vec3 {
        let l = &self.rings[0];
        l.iter().fold(v3([0.0; 3]), |s, p| s + *p) * (1.0 / l.len() as f64)
    }
}

/// Outlines and bend lines as a DXF drawing, in millimetres.
fn dxf(shape: &CrossSection, lines: &[(P2, P2, f64)]) -> String {
    let mut s = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n2\n0\nLAYER\n2\nCUT\n70\n0\n62\n7\n6\nCONTINUOUS\n0\nLAYER\n2\nBEND\n70\n0\n62\n5\n6\nCONTINUOUS\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    for r in shape.to_polygons() {
        s += "0\nPOLYLINE\n8\nCUT\n66\n1\n70\n1\n10\n0\n20\n0\n30\n0\n";
        for p in r {
            s += &format!("0\nVERTEX\n8\nCUT\n10\n{:.4}\n20\n{:.4}\n30\n0\n", p.x, p.y);
        }
        s += "0\nSEQEND\n8\nCUT\n";
    }
    for (a, b, _) in lines {
        s += &format!(
            "0\nLINE\n8\nBEND\n10\n{:.4}\n20\n{:.4}\n30\n0\n11\n{:.4}\n21\n{:.4}\n31\n0\n",
            a[0], a[1], b[0], b[1]
        );
    }
    s + "0\nENDSEC\n0\nEOF\n"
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
    if let Ok(f) = unfold(r) {
        w.dxf = Some(dxf(&f.shape, &[]));
        w.flat = true;
    }
    w.findings = out.done(s);
    w.judge("It is one flat outline, so it can be cut from plate in one go.");
    w.unknown.push("Cut edges are rougher than milled ones, and holes that need a close fit or a thread are finished after. Those needs are not in the shape.".into());
    w
}

/// Places that are not as thick as the rest.
fn uneven(s: &Shape, r: &Read, out: &mut Found) {
    let thick = s.thick();
    // Edges are thick too, seen from the side; they look along the sheet.
    let along = |n: Vec3| r.panels.iter().any(|p| dot(p.n, n).abs() > 0.98);
    let l: Vec<usize> = (0..s.samples.len())
        .filter(|i| {
            !r.skin[*i]
                && along(s.samples[*i].n)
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

pub fn check(s: &Shape, r: &Read) -> Way {
    let t = r.t;
    if !(0.55..1.45).contains(&r.fill) || t <= 0.0 {
        return Way::not(
            "sheet",
            "It is a solid shape, not a sheet of one thickness.".into(),
        );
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
            let long = deep + (b.r + t) * (b.turn / 2.0).tan().min(1.0);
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
    match unfold(r) {
        Err(why) => out.add(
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
        Ok(f) => {
            relief(s, r, &f, &mut out);
            if f.clash > 0.5 + 0.02 * t * t {
                out.add("unfold", "Overlaps itself when unfolded", "mm²", "", Place {
                    level: "stop", bad: f.clash, measured: Some(f.clash), limit: Some(0.0), at: r.panels[0].middle(), tris: r.panels.iter().skip(1).flat_map(|p| p.tris.iter().copied()).collect(),
                    detail: format!("Laid out flat, {} mm² of it would have to be cut from the same place twice.", mm(f.clash)),
                    fix: "Shorten the flanges that run into each other, or make the part from two pieces.".into(),
                });
            } else {
                let b = f.shape.bounds();
                w.fact(
                    "Flat pattern",
                    format!("{} × {} mm", mm(b.max.x - b.min.x), mm(b.max.y - b.min.y)),
                );
                w.dxf = Some(dxf(&f.shape, &f.lines));
                w.flat = true;
            }
        }
    }
    w.fact("Thickness", format!("{} mm", mm(t)));
    w.fact("Bends", r.bends.len().to_string());
    w.findings = out.done(s);
    w.judge("It is one sheet, bent.");
    w.unknown.push(OPEN.into());
    w.unknown.push("Whether the tool runs into a flange that is already bent was not checked. Deep boxes and narrow channels can be trouble.".into());
    if w.flat {
        w.unknown.push("The flat pattern takes usual figures for how metal stretches in a bend, 0.33 to 0.5 of the way through. A shop uses its own, so ask before cutting to it.".into());
    }
    w
}

/// Where a bend stops short of the edge beside it, the sheet tears unless it
/// is cut free there.
fn relief(s: &Shape, r: &Read, f: &Flat, out: &mut Found) {
    let shape = grow(&f.shape, 0.0);
    let full = |p: P2| {
        let mut n = false;
        for l in shape.to_polygons() {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if (a.y > p[1]) != (b.y > p[1])
                    && p[0] < (b.x - a.x) * (p[1] - a.y) / (b.y - a.y) + a.x
                {
                    n = !n;
                }
            }
        }
        n
    };
    for b in &r.bends {
        for (p, line) in [(b.a, b.from), (b.b, b.to)] {
            let (pan, lie) = (&r.panels[p], f.lies[p]);
            let d = unit(line.1 - line.0);
            let into = b.into(p, pan);
            for (e, away) in [(line.0, d * -1.0), (line.1, d)] {
                // Just past the end of the bend, just inside the panel.
                let q = e + away * (0.25 * r.t) + into * (0.1 * r.t);
                if full(lie.put(pan.flat(q))) {
                    out.add("relief", "Bend with no relief at its end", "mm", GEOMIQ_SHEET, Place {
                        level: "cost", bad: r.t, measured: Some(0.0), limit: Some(r.t), at: e, tris: if b.tris.is_empty() { s.beside(line.0, line.1, 0.05) } else { b.tris.clone() },
                        detail: "The bend ends in the middle of an edge, with flat sheet right beside it. The sheet tears or bulges there.".into(),
                        fix: format!("Cut a slot beside the bend, {} mm wide or more and a little deeper than the bend's {} mm radius.", mm(r.t), mm(b.r)),
                    });
                }
            }
        }
    }
}
