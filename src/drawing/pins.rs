//! Names for corners and round rims that still find them after the model has
//! been rebuilt with other sizes. A name says what the place is like (which
//! part, which faces meet there), which one it is counted along each axis,
//! and where it was.
use super::P3;
use super::hide::{Body, Eye};
use super::vec::{add, cross, dot, led, len, mul, sub, unit};
use std::collections::{HashMap, HashSet};

/// A place on the model a dimension can hold on to.
#[derive(Clone, Debug)]
pub struct Spot {
    /// 'c' a corner, 'm' the middle of a round rim.
    pub kind: char,
    pub part: usize,
    pub at: P3,
    pub r: f64,
    pub axis: P3,
    pub name: String,
}

/// Corners and rims of the whole model, each with its name.
pub struct Spots {
    pub all: Vec<Spot>,
    size: f64,
    lo: P3,
    span: P3,
}

fn say(x: f64) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

struct Name<'a> {
    kind: char,
    /// Part, kind and the directions of what meets there.
    like: &'a str,
    index: Vec<usize>,
    count: Vec<usize>,
    many: usize,
    /// Along the box of the whole model, and how long that was.
    share: Vec<f64>,
    span: Vec<f64>,
    was: Vec<f64>,
    way: &'a str,
}

fn read(s: &str) -> Option<Name<'_>> {
    let f: Vec<&str> = s.split(';').collect();
    let [like, index, count, many, share, span, was, way] = f[..] else {
        return None;
    };
    let ints = |t: &str| {
        t.split(',')
            .map(|x| x.parse().ok())
            .collect::<Option<Vec<usize>>>()
    };
    let reals = |t: &str| {
        t.split(',')
            .map(|x| x.parse().ok())
            .collect::<Option<Vec<f64>>>()
    };
    let n = Name {
        kind: like.chars().next()?,
        like,
        index: ints(index)?,
        count: ints(count)?,
        many: many.parse().ok()?,
        share: reals(share)?,
        span: reals(span)?,
        was: reals(was)?,
        way,
    };
    let full = n.index.len() == 4 && n.count.len() == 4 && n.was.len() == 4;
    (full && n.share.len() == 3 && n.span.len() == 3).then_some(n)
}

impl Spots {
    pub fn new(bodies: &[Body], parts: &[String], lo: P3, hi: P3) -> Spots {
        let span = [0, 1, 2].map(|k| (hi[k] - lo[k]).max(1e-9));
        let size = len(span);
        let mut all = Vec::new();
        for b in bodies {
            let mut sides: HashMap<u32, Vec<P3>> = HashMap::new();
            // Corners, and where a curve running into a flat marks the edge.
            let corner: HashSet<u32> = (b.sharp.iter().chain(&b.smooth))
                .filter(|c| !c.closed)
                .flat_map(|c| [c.verts[0], c.verts[c.verts.len() - 1]])
                .collect();
            for c in b.sharp.iter().chain(&b.smooth) {
                for (i, s) in c.sides.iter().enumerate() {
                    for v in [c.verts[i], c.verts[i + 1]] {
                        if corner.contains(&v) {
                            let l = sides.entry(v).or_default();
                            for t in s {
                                let n = b.normal[*t as usize];
                                if !l.iter().any(|m| dot(*m, n) > 0.995) {
                                    l.push(n);
                                }
                            }
                        }
                    }
                }
            }
            for (v, l) in sides {
                let mut n: Vec<[i32; 3]> = l
                    .iter()
                    .map(|n| n.map(|x| (x * 10.0).round() as i32))
                    .collect();
                n.sort_unstable();
                all.push(Spot {
                    kind: 'c',
                    part: b.part,
                    at: b.verts[v as usize],
                    r: 0.0,
                    axis: [0.0; 3],
                    name: n
                        .iter()
                        .map(|n| format!("{} {} {}", n[0], n[1], n[2]))
                        .collect::<Vec<_>>()
                        .join("/"),
                });
            }
            for (r, _) in b.rounds() {
                let axis = led(r.n);
                all.push(Spot {
                    kind: 'm',
                    part: b.part,
                    at: r.c,
                    r: r.r,
                    axis,
                    name: axis.map(|x| format!("{:.2}", x + 0.0)).join(" "),
                });
            }
        }
        // One rim can come in several arcs.
        let key = |s: &Spot| {
            let q = |x: f64| (x * 500.0).round() as i64;
            (s.kind, s.part, q(s.at[0]), q(s.at[1]), q(s.at[2]), q(s.r))
        };
        all.sort_by(|a, b| key(a).cmp(&key(b)).then(a.name.cmp(&b.name)));
        all.dedup_by(|a, b| key(a) == key(b) && a.name == b.name);
        let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, s) in all.iter_mut().enumerate() {
            s.name = format!(
                "{}{}:{}",
                s.kind,
                parts[s.part].replace([';', ':', '|'], " "),
                s.name
            );
            groups.entry(s.name.clone()).or_default().push(i);
        }
        for (like, l) in groups {
            let of = |s: &Spot, k: usize| if k < 3 { s.at[k] } else { s.r };
            let steps: Vec<Vec<f64>> = (0..4)
                .map(|k| {
                    let mut v: Vec<f64> = l.iter().map(|i| of(&all[*i], k)).collect();
                    v.sort_by(f64::total_cmp);
                    v.dedup_by(|a, b| (*a - *b).abs() < 2e-3);
                    v
                })
                .collect();
            for i in &l {
                let s = &all[*i];
                let list = |f: &dyn Fn(usize) -> String, n: usize| {
                    (0..n).map(f).collect::<Vec<_>>().join(",")
                };
                let name = format!(
                    "{like};{};{};{};{};{};{};",
                    list(
                        &|k| steps[k]
                            .partition_point(|x| *x < of(s, k) - 2.5e-3)
                            .to_string(),
                        4
                    ),
                    list(&|k| steps[k].len().to_string(), 4),
                    l.len(),
                    list(&|k| say((s.at[k] - lo[k]) / span[k]), 3),
                    list(&|k| say(span[k]), 3),
                    list(&|k| say(of(s, k)), 4),
                );
                all[*i].name = name;
            }
        }
        Spots {
            all,
            size,
            lo,
            span,
        }
    }

    /// Every place a view can hold on to: name, place and part.
    pub fn seen(&self, eye: &Eye) -> Vec<(String, P3, usize)> {
        let mut out = Vec::new();
        for s in &self.all {
            out.push((s.name.clone(), s.at, s.part));
            if s.kind == 'm' {
                for (way, p) in rim(s, eye) {
                    out.push((format!("{}{way}", s.name), p, s.part));
                }
            }
        }
        out
    }

    /// Where an old name is now, and what it is called now.
    pub fn find(&self, old: &str, eye: &Eye) -> Option<(String, P3, usize)> {
        let n = read(old)?;
        let named = |s: &Spot| {
            if n.way.is_empty() {
                return Some((s.name.clone(), s.at, s.part));
            }
            rim(s, eye)
                .into_iter()
                .find(|(w, _)| *w == n.way)
                .map(|(w, p)| (format!("{}{w}", s.name), p, s.part))
        };
        let same = |s: &&Spot| s.name.split(';').next() == Some(n.like);
        // The same number of places of this kind: count along to the same one.
        let l: Vec<(&Spot, Name)> = self
            .all
            .iter()
            .filter(same)
            .filter_map(|s| read(&s.name).map(|m| (s, m)))
            .collect();
        if l.len() == n.many {
            let there = |m: &Name| m.count[..3] == n.count[..3] && m.index[..3] == n.index[..3];
            let l: Vec<_> = l.iter().filter(|(_, m)| there(m)).collect();
            match l[..] {
                [(s, _)] => return named(s),
                // Several round one middle: the one of that size in order.
                _ => {
                    let same = |m: &Name| m.count[3] == n.count[3] && m.index[3] == n.index[3];
                    if let Some((s, _)) = l.iter().find(|(_, m)| same(m)) {
                        return named(s);
                    }
                }
            }
        }
        // Otherwise the one that stayed put, or kept its share of the size or
        // its distance from either side.
        let far = |s: &Spot| {
            let still = len(sub(s.at, [n.was[0], n.was[1], n.was[2]])) + (s.r - n.was[3]).abs();
            let moved = [0, 1, 2].map(|k| {
                let (at, was) = (s.at[k] - self.lo[k], n.share[k] * n.span[k]);
                let share = (at / self.span[k] - n.share[k]) * self.size;
                let end = (self.span[k] - at) - (n.span[k] - was);
                share.abs().min((at - was).abs()).min(end.abs())
            });
            let moved = len(moved) + 0.25 * (s.r - n.was[3]).abs();
            still.min(moved + self.size * 1e-4)
        };
        let of: Vec<&Spot> = l.iter().map(|x| x.0).collect();
        if let Some(s) = pick(&of, 0.03 * self.size, &far) {
            return named(s);
        }
        let part = n.like.split(':').next();
        let any: Vec<&Spot> = self
            .all
            .iter()
            .filter(|s| s.kind == n.kind && s.name.split(':').next() == part)
            .collect();
        named(pick(&any, 0.004 * self.size, &far)?)
    }
}

/// The nearest within reach, provided no other comes near.
fn pick<'a>(l: &[&'a Spot], most: f64, far: &dyn Fn(&Spot) -> f64) -> Option<&'a Spot> {
    let mut d: Vec<(f64, &'a Spot)> = l.iter().map(|s| (far(s), *s)).collect();
    d.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (f, s) = *d.first()?;
    let clear = d
        .iter()
        .skip(1)
        .find(|x| len(sub(x.1.at, s.at)) > 1e-3 || (x.1.r - s.r).abs() > 1e-3)
        .is_none_or(|x| x.0 > 3.0 * f + 1e-3);
    (f <= most && clear).then_some(s)
}

/// The points of a rim a dimension line runs to: its four sides seen from the
/// end, its two sides seen from beside it.
fn rim(s: &Spot, eye: &Eye) -> Vec<(&'static str, P3)> {
    let along = dot(s.axis, eye.to).abs();
    if along > 0.9999 {
        return vec![
            ("e", add(s.at, mul(eye.right, s.r))),
            ("n", add(s.at, mul(eye.up, s.r))),
            ("w", add(s.at, mul(eye.right, -s.r))),
            ("s", add(s.at, mul(eye.up, -s.r))),
        ];
    }
    if along < 1e-3 {
        let d = led(unit(cross(eye.to, s.axis)));
        return vec![
            ("+", add(s.at, mul(d, s.r))),
            ("-", add(s.at, mul(d, -s.r))),
        ];
    }
    vec![]
}
