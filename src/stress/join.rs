//! Parts that meet: where their faces touch, how they press, part and rub,
//! and the screws that pull them together.
//!
//! Every bit of one part's surface looks straight out for the other part's.
//! Where it finds it, very stiff springs join the two: always for glue, and
//! for a touch only as long as they press, along the face with no more than
//! the friction allows. Which bits press and which slide is not known before
//! the answer is, so it is solved again and again until nothing changes.
//! Movements are small: the faces stay beside the bits they began beside.
use super::cells::{P, Patch};
use super::setup::{Fit, JointSays, Screw, ScrewSays, Setup};
use super::solid::{Answer, Guess, Link, Push, Solid, Tie};
use super::{cross, dot, figures, length};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// Faces this close, mm, are taken as touching.
const CLOSE: f64 = 0.05;
/// Faces further off than this do not meet, however the parts bend.
const REACH: f64 = 0.3;
/// How much stiffer than the parts the springs between them are.
const TIED: f64 = 50.0;
const ROUNDS: usize = 40;

pub(crate) struct Meet {
    pub pair: [usize; 2],
    pub fit: Fit,
    pub friction: f64,
    pub ties: std::ops::Range<usize>,
    /// The springs when they press and stick.
    hard: f64,
}

pub(crate) struct Joined {
    pub meets: Vec<Meet>,
    screws: Vec<Driven>,
}

struct Driven {
    says: ScrewSays,
    links: std::ops::Range<usize>,
    area: f64,
}

fn wide(v: [f32; 3]) -> P {
    v.map(|v| v as f64)
}

/// Triangles by the cubes they pass through.
struct Near<'a> {
    side: f64,
    tris: &'a [[P; 3]],
    by: HashMap<[i32; 3], Vec<u32>>,
}

impl<'a> Near<'a> {
    fn new(tris: &'a [[P; 3]], side: f64, lo: P, hi: P) -> Near<'a> {
        let mut by: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            let low: P = std::array::from_fn(|k| t.iter().map(|p| p[k]).fold(f64::MAX, f64::min));
            let high: P = std::array::from_fn(|k| t.iter().map(|p| p[k]).fold(f64::MIN, f64::max));
            if (0..3).any(|k| low[k] > hi[k] + REACH || high[k] < lo[k] - REACH) {
                continue;
            }
            let at = |p: f64, k: usize, end: f64| {
                let v = if end < 0.0 {
                    p.max(lo[k] - REACH)
                } else {
                    p.min(hi[k] + REACH)
                };
                ((v + end * REACH) / side).floor() as i32
            };
            for x in at(low[0], 0, -1.0)..=at(high[0], 0, 1.0) {
                for y in at(low[1], 1, -1.0)..=at(high[1], 1, 1.0) {
                    for z in at(low[2], 2, -1.0)..=at(high[2], 2, 1.0) {
                        by.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        Near { side, tris, by }
    }

    /// The nearest face straight ahead or just behind that looks back: how
    /// far, and its normal.
    fn ahead(&self, p: P, n: P) -> Option<(f64, P)> {
        let key = p.map(|v| (v / self.side).floor() as i32);
        let mut best: Option<(f64, P)> = None;
        for t in self.by.get(&key)? {
            let t = &self.tris[*t as usize];
            let e = [1, 2].map(|i| [0, 1, 2].map(|k| t[i][k] - t[0][k]));
            let m = cross(e[0], e[1]);
            let size = length(m);
            if size == 0.0 {
                continue;
            }
            let m = m.map(|v| v / size);
            let facing = dot(&m, &n);
            if facing > -0.7 {
                continue;
            }
            let from = [0, 1, 2].map(|k| t[0][k] - p[k]);
            let far = dot(&from, &m) / facing;
            if far.abs() > REACH || best.is_some_and(|b| far.abs() >= b.0.abs()) {
                continue;
            }
            let on = [0, 1, 2].map(|k| p[k] + far * n[k]);
            let inside = (0..3).all(|i| {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let side = cross(
                    [0, 1, 2].map(|k| b[k] - a[k]),
                    [0, 1, 2].map(|k| on[k] - a[k]),
                );
                dot(&side, &m) > -1e-6 * size
            });
            if inside {
                best = Some((far, m));
            }
        }
        best
    }
}

/// Every pair of faces that meet.
pub(crate) fn meet(solid: &mut Solid, setup: &Setup) -> Result<Joined, String> {
    let names: Vec<String> = solid.pieces.iter().map(|p| p.name.to_lowercase()).collect();
    let find = |name: &str| {
        let at = names.iter().position(|n| *n == name.trim().to_lowercase());
        at.ok_or_else(|| {
            format!(
                "A joint names \"{name}\", and there is no such part here. The parts are: {}.",
                names.join(", ")
            )
        })
    };
    let mut named: HashMap<[usize; 2], (Fit, f64)> = HashMap::new();
    for j in &setup.joints {
        let (a, b) = (find(&j.a)?, find(&j.b)?);
        if a == b {
            return Err("A joint needs two different parts.".into());
        }
        rubs(j.friction)?;
        named.insert([a.min(b), a.max(b)], (j.fit, j.friction));
    }
    rubs(setup.friction)?;
    let bounds: Vec<[P; 2]> = solid
        .pieces
        .iter()
        .map(|p| {
            let all = || p.cells.tris.iter().flatten();
            [
                std::array::from_fn(|k| all().map(|v| v[k]).fold(f64::MAX, f64::min)),
                std::array::from_fn(|k| all().map(|v| v[k]).fold(f64::MIN, f64::max)),
            ]
        })
        .collect();
    let mut ties: Vec<Tie> = Vec::new();
    let mut meets = Vec::new();
    let mut deep = Vec::new();
    for a in 0..solid.pieces.len() {
        for b in a + 1..solid.pieces.len() {
            let (fit, friction) = *named.get(&[a, b]).unwrap_or(&(setup.usual, setup.friction));
            let lo = std::array::from_fn(|k| bounds[a][0][k].max(bounds[b][0][k]) - REACH);
            let hi = std::array::from_fn(|k| bounds[a][1][k].min(bounds[b][1][k]) + REACH);
            if fit == Fit::Apart || (0..3).any(|k| lo[k] > hi[k]) {
                continue;
            }
            // The finer one does the looking.
            let h = [a, b].map(|p| solid.pieces[p].cells.grid.h);
            let (one, two) = if h[0] <= h[1] { (a, b) } else { (b, a) };
            let hard = {
                let give = |p: usize| {
                    let p = &solid.pieces[p];
                    p.cells.grid.h / p.stuff.stiffness_mpa
                };
                TIED / give(one).max(give(two))
            };
            let far = &solid.pieces[two].cells;
            let near = Near::new(&far.tris, far.grid.h, lo, hi);
            let first = ties.len();
            let found: Vec<(Tie, f64)> = solid.pieces[one]
                .cells
                .inside(lo, hi)
                .par_iter()
                .filter_map(|patch| {
                    let (p, n) = (wide(patch.at), wide(patch.normal));
                    let (gap, back) = near.ahead(p, n)?;
                    let (ca, wa) = solid.on(one, patch)?;
                    // The cell behind the other face.
                    let on: P = std::array::from_fn(|k| p[k] + gap * n[k]);
                    let other = far.behind(on, back)?;
                    let (cb, wb) = solid.on(
                        two,
                        &Patch {
                            cell: other,
                            at: on.map(|v| v as f32),
                            normal: back.map(|v| v as f32),
                            area: patch.area,
                        },
                    )?;
                    Some((
                        Tie {
                            cell: [ca as u32, cb as u32],
                            w: [wa, wb],
                            n,
                            area: patch.area as f64,
                            gap: if fit == Fit::Bonded || gap < CLOSE {
                                0.0
                            } else {
                                gap
                            },
                            hard: [
                                hard,
                                if fit == Fit::Bonded || friction > 0.0 {
                                    hard
                                } else {
                                    0.0
                                },
                            ],
                        },
                        gap,
                    ))
                })
                .collect();
            let least = found.iter().map(|f| f.1).fold(0.0, f64::min);
            if least < -CLOSE {
                deep.push(format!(
                    "{} and {} overlap by {} mm where they meet. They are taken as just touching.",
                    solid.pieces[a].name,
                    solid.pieces[b].name,
                    figures(-least)
                ));
            }
            ties.extend(found.into_iter().map(|f| f.0));
            if ties.len() > first {
                meets.push(Meet {
                    pair: [one, two],
                    fit,
                    friction,
                    ties: first..ties.len(),
                    hard,
                });
            }
        }
    }
    for j in &setup.joints {
        let (a, b) = (find(&j.a)?, find(&j.b)?);
        let is = |m: &Meet| m.pair == [a, b] || m.pair == [b, a];
        if j.fit != Fit::Apart && !meets.iter().any(is) {
            return Err(format!(
                "{} and {} do not meet anywhere: their faces must be within {REACH} mm of each other.",
                j.a, j.b
            ));
        }
    }
    solid.notes.extend(deep);
    let mut screws = Vec::new();
    for (i, s) in setup.screws.iter().enumerate() {
        screws.push(drive(solid, i, s)?);
    }
    solid.tie(ties);
    // Parts that only others hold get a trace of a spring to the ground, so
    // that one that comes loose shows up as such.
    let firm = solid.firm();
    let soft = (solid.pieces.iter().map(|p| p.stuff.stiffness_mpa)).fold(f64::MAX, f64::min);
    let trace = if setup.usual == Fit::Touch || setup.joints.iter().any(|j| j.fit == Fit::Touch) {
        1e-5
    } else {
        1e-7
    };
    for (p, firm) in firm.iter().enumerate() {
        if !firm {
            let piece = &solid.pieces[p];
            let count = solid.own(piece).len() as f64;
            solid.ground[p] = trace * soft * solid.longest / count;
        }
    }
    Ok(Joined { meets, screws })
}

fn rubs(friction: f64) -> Result<(), String> {
    (friction.is_finite() && (0.0..=2.0).contains(&friction))
        .then_some(())
        .ok_or_else(|| "Friction is a number from 0, smooth, to 2.".into())
}

/// Stress area, mm2 (ISO 898-1), by size.
const SIZES: [(f64, f64); 12] = [
    (2.0, 2.07),
    (2.5, 3.39),
    (3.0, 5.03),
    (4.0, 8.78),
    (5.0, 14.2),
    (6.0, 20.1),
    (8.0, 36.6),
    (10.0, 58.0),
    (12.0, 84.3),
    (16.0, 157.0),
    (20.0, 245.0),
    (24.0, 353.0),
];

/// Class, the stress it is tested to without staying longer, MPa. For the
/// stainless ones the 0.2% yield. ISO 898-1 and ISO 3506-1.
const CLASSES: [(&str, f64); 5] = [
    ("8.8", 580.0),
    ("10.9", 830.0),
    ("12.9", 970.0),
    ("A2-70", 450.0),
    ("A4-80", 600.0),
];

fn drive(solid: &mut Solid, i: usize, s: &Screw) -> Result<Driven, String> {
    let odd = |what: String| Err(format!("Screw {}: {what}", i + 1));
    let across: f64 = s
        .size
        .trim()
        .trim_start_matches(['M', 'm'])
        .parse()
        .unwrap_or(0.0);
    let Some((_, area)) = SIZES.iter().find(|z| (z.0 - across).abs() < 1e-6) else {
        let all: Vec<String> = SIZES.iter().map(|z| format!("M{}", z.0)).collect();
        return odd(format!(
            "there is no size \"{}\" here. Use one of {}.",
            s.size,
            all.join(", ")
        ));
    };
    let class = if s.class.trim().is_empty() {
        "8.8"
    } else {
        s.class.trim()
    };
    let Some((class, proof)) = CLASSES.iter().find(|c| c.0.eq_ignore_ascii_case(class)) else {
        return odd(format!(
            "there is no class \"{class}\" here. Use one of {}.",
            CLASSES.map(|c| c.0).join(", ")
        ));
    };
    let (from, to) = (wide(s.from), wide(s.to));
    let along: P = std::array::from_fn(|k| to[k] - from[k]);
    let long = length(along);
    if !(long.is_finite() && long > across) {
        return odd("its head and its tip must be further apart than it is thick.".into());
    }
    let way = along.map(|v| v / long);
    // Torque over nut factor and size: 0.2 for a plain dry screw (Shigley).
    let preload = match (s.preload_n, s.torque_nm) {
        (Some(n), _) => n,
        (None, Some(t)) => t * 1000.0 / (0.2 * across),
        _ => 0.0,
    };
    if !(preload.is_finite() && preload >= 0.0) {
        return odd("how hard it is tightened must be zero or more.".into());
    }
    let where_ = |p: P| {
        let r: P = std::array::from_fn(|k| p[k] - from[k]);
        let down = dot(&r, &way);
        let out: P = std::array::from_fn(|k| r[k] - down * way[k]);
        (down, length(out))
    };
    // Under the head: a ring as wide as a pan head or a washer.
    let reach = 1.1 * across;
    let box_ = |a: f64, b: f64, r: f64| -> [P; 2] {
        let ends = [a, b].map(|t| -> P { std::array::from_fn(|k| from[k] + t * way[k]) });
        [
            std::array::from_fn(|k| ends[0][k].min(ends[1][k]) - r),
            std::array::from_fn(|k| ends[0][k].max(ends[1][k]) + r),
        ]
    };
    type Spots = Vec<(Patch, f64)>;
    let look = |p: usize, a: f64, b: f64, r: f64| -> Spots {
        let [lo, hi] = box_(a, b, r);
        let found = solid.pieces[p].cells.inside(lo, hi).into_iter();
        let found = found.map(|s| (s, where_(wide(s.at))));
        found
            .filter(|(_, (d, o))| *d >= a && *d <= b && *o <= r)
            .map(|(s, (d, _))| (s, d))
            .collect()
    };
    let faces = |s: &Patch| dot(&wide(s.normal), &way);
    let mut head: Option<(usize, Spots)> = None;
    for p in 0..solid.pieces.len() {
        let slack = 0.5f64.max(0.1 * across);
        let mut own = look(p, -slack, slack, reach);
        own.retain(|(s, _)| faces(s) < -0.7);
        if !own.is_empty() && head.as_ref().is_none_or(|h| own.len() > h.1.len()) {
            head = Some((p, own));
        }
    }
    let Some((first, head)) = head else {
        return odd(
            "no part has a face under its head. Put the start on the face the head sits on.".into(),
        );
    };
    // The thread: the wall of the hole in the last part it reaches, over the
    // last one and a half times its size.
    let grip = (1.5 * across).min(0.5 * long);
    let mut thread: Option<(usize, Spots)> = None;
    let mut walls: Vec<Spots> = Vec::new();
    for p in 0..solid.pieces.len() {
        let mut own = look(p, 0.0, long, 0.75 * across);
        own.retain(|(s, _)| faces(s).abs() < 0.5);
        let end: Spots = own.iter().filter(|s| s.1 >= long - grip).copied().collect();
        if p != first && !end.is_empty() && thread.as_ref().is_none_or(|t| end.len() > t.1.len()) {
            thread = Some((p, end));
        }
        walls.push(own);
    }
    let spread = |solid: &Solid, p: usize, spots: &Spots, sign: P, on: &mut HashMap<u32, P>| {
        let all: f64 = spots.iter().map(|s| s.0.area as f64).sum();
        for (s, _) in spots {
            if let Some((c, w)) = solid.on(p, s) {
                for (n, w) in solid.nodes[c].iter().zip(w) {
                    let to = on.entry(*n).or_insert([0.0; 3]);
                    (0..3).for_each(|k| to[k] += sign[k] * w * s.area as f64 / all);
                }
            }
        }
    };
    let mut pull: HashMap<u32, P> = HashMap::new();
    spread(solid, first, &head, way.map(|v| -v), &mut pull);
    let last = if let Some((p, end)) = &thread {
        spread(solid, *p, end, way, &mut pull);
        *p
    } else {
        // No hole is drawn: it bites into what is there.
        let bite: Vec<(usize, u32)> = (0..solid.pieces.len())
            .filter(|p| *p != first)
            .flat_map(|p| solid.own(&solid.pieces[p]).map(move |n| (p, n as u32)))
            .filter(|(p, n)| {
                let (d, o) = where_(solid.place[*n as usize]);
                let h = solid.pieces[*p].cells.grid.h;
                d >= long - grip.max(h) && d <= long + 0.5 * h && o <= (0.5 * across).max(0.9 * h)
            })
            .collect();
        let Some((p, _)) = bite.first().copied() else {
            return odd(
                "its tip is in no other part. It must reach into the part it is screwed into."
                    .into(),
            );
        };
        let own: Vec<u32> = bite.iter().filter(|b| b.0 == p).map(|b| b.1).collect();
        for n in &own {
            let to = pull.entry(*n).or_insert([0.0; 3]);
            (0..3).for_each(|k| to[k] += way[k] / own.len() as f64);
        }
        p
    };
    const STEEL: f64 = 205_000.0;
    let start = solid.links.len();
    let list = |on: HashMap<u32, P>| {
        let mut on: Vec<(u32, P)> = on.into_iter().collect();
        on.sort_by_key(|v| v.0);
        on
    };
    solid.links.push(Link {
        on: list(pull),
        k: STEEL * area / (long - 0.5 * grip),
        pull: preload,
    });
    // Sideways it leans on both holes beside where the parts meet.
    let low = |p: usize| walls[p].iter().map(|s| s.1).fold(f64::MAX, f64::min);
    if thread.is_some() && !walls[first].is_empty() && low(last) < long {
        let at = low(last);
        let near = |p: usize| -> Spots {
            let all = walls[p].iter();
            all.filter(|s| (s.1 - at).abs() < across).copied().collect()
        };
        let sides = [near(first), near(last)];
        if sides.iter().all(|s| !s.is_empty()) {
            let one = cross(
                way,
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]][(way[0].abs() > 0.7) as usize],
            );
            let size = length(one);
            let one = one.map(|v| v / size);
            for b in [one, cross(way, one)] {
                let mut on = HashMap::new();
                spread(solid, first, &sides[0], b.map(|v| -v), &mut on);
                spread(solid, last, &sides[1], b, &mut on);
                solid.links.push(Link {
                    on: list(on),
                    k: STEEL / 2.6 * area / (2.0 * across),
                    pull: 0.0,
                });
            }
        }
    } else {
        solid.notes.push(format!(
            "Screw {} has no hole of its own size in both parts, so it only pulls them together and stops nothing from sliding.",
            i + 1
        ));
    }
    Ok(Driven {
        says: ScrewSays {
            size: format!("M{across}"),
            class: (*class).into(),
            preload_n: preload,
            pull_n: 0.0,
            shear_n: 0.0,
            stress_mpa: 0.0,
            proof_mpa: *proof,
            safety: 0.0,
        },
        links: start..solid.links.len(),
        area: *area,
    })
}

impl Solid {
    fn stretch(&self, l: &Link, x: &[f64]) -> f64 {
        let own = l.on.iter().map(|(n, w)| {
            let n = 3 * *n as usize;
            dot(w, &x[n..n + 3])
        });
        own.sum()
    }
}

/// Everything in balance, with each touch pressing or open, sticking or
/// sliding as it should.
pub(crate) fn balance(
    solid: &mut Solid,
    joined: &Joined,
    push: &Push,
    tolerance: f64,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Answer, String> {
    let mut x: Option<Vec<f64>> = None;
    let mut steps = 0;
    let touch = joined.meets.iter().any(|m| m.fit == Fit::Touch);
    let rounds = ROUNDS;
    // What the traces of spring push with is taken back out each time, so
    // that in the end they bear nothing. For a part that is loose that never
    // ends.
    let mut back = vec![0.0; push.f.len()];
    let mut borne = f64::MAX;
    let mut flips = vec![0u8; solid.ties.len()];
    // Screws are tightened first, until what is left of the pull in each once
    // the parts have given way is what was asked for. Then the loads come on.
    let tight = solid.links.iter().any(|l| l.pull > 0.0);
    let wanted: Vec<f64> = solid.links.iter().map(|l| l.pull).collect();
    let stages: &[bool] = if tight {
        &[false, false, true]
    } else {
        &[true]
    };
    let mut guess: Option<Guess> = None;
    for (stage, loads) in stages.iter().enumerate() {
        let mut f = Vec::new();
        let (mut fine, mut grew) = (!touch, 0);
        for round in 0..rounds {
            f.clear();
            f.extend(solid.settle());
            f.iter_mut().zip(&back).for_each(|(f, b)| *f += b);
            if *loads {
                f.iter_mut().zip(&push.f).for_each(|(f, p)| *f += p);
            }
            let now = guess.get_or_insert_with(|| Guess::new(solid));
            let near = if touch { 1e-7 } else { tolerance };
            let near = if fine { near } else { 1e-5 };
            let share = (stage as f32 + (round as f32 / 8.0).min(0.9)) / stages.len() as f32;
            let part = |p: f32| progress(share + 0.1 * p / stages.len() as f32);
            let found = solid.solve(now, &f, x.as_deref(), near, cancel, &part)?;
            steps += found.steps;
            let settled = found.settled;
            let now = found.x;
            // How much it changed, and whether it went further.
            let (moved, further) = x.as_ref().map_or((f64::MAX, false), |was| {
                let (mut off, mut all, mut before) = (0.0, 0.0, 0.0);
                for (a, b) in was.iter().zip(&now) {
                    off += (a - b).powi(2);
                    all += b * b;
                    before += a * a;
                }
                ((off / f64::max(all, 1e-300)).sqrt(), all > before)
            });
            // What each touch would rather be, how much of the face that
            // changes, and by how much the rubbing does.
            let (mut changed, mut pressed) = (0.0, 0.0);
            let (mut rubs, mut most_rub) = (0.0, 0.0);
            let mut next: Vec<(usize, [f64; 2])> = Vec::new();
            for m in joined.meets.iter().filter(|m| m.fit == Fit::Touch) {
                for t in m.ties.clone() {
                    let tie = &solid.ties[t];
                    let d = solid.apart(tie, &now);
                    let along = dot(&d, &tie.n);
                    let press = -(tie.gap + along);
                    let slid = length([0, 1, 2].map(|k| d[k] - along * tie.n[k]));
                    let mut hard = [0.0; 2];
                    if press > 0.0 {
                        // One that cannot make up its mind gives a little.
                        hard[0] = m.hard * if flips[t] > 5 { 0.2 } else { 1.0 };
                        pressed += tie.area;
                        if m.friction > 0.0 {
                            let most = m.friction * hard[0] * press;
                            hard[1] = hard[0].min(most / slid.max(1e-300));
                            rubs += tie.area * (hard[1] - tie.hard[1]).abs() * slid;
                            most_rub += tie.area * most;
                        }
                    }
                    if (hard[0] > 0.0) != (tie.hard[0] > 0.0) {
                        flips[t] = flips[t].saturating_add(1);
                        changed += tie.area;
                    }
                    next.push((t, hard));
                }
            }
            x = Some(now);
            let same = changed <= 2e-3 * pressed && rubs <= 0.02 * most_rub;
            let still = same && fine;
            fine = same || round > 12;
            // Pushed harder than it rubs, a part goes further every time.
            grew = if further && moved > 0.15 && !same && round > 2 {
                grew + 1
            } else {
                0
            };
            if grew > 3 {
                return Err(slides(solid, x.as_deref().unwrap_or(&[])));
            }
            if still || round + 1 == rounds {
                if *loads {
                    if touch && !still && (moved > 0.02 || rubs > 0.1 * most_rub) {
                        solid.withheld.push("all: which faces press and which part kept changing. Glue the parts, use more friction, or tighten the screws, and see whether it then settles.".into());
                    }
                    let now = x.as_deref().unwrap_or(&[]);
                    let (share, which) = grounded(solid, now, &back, push);
                    if share > 0.05 && (share > 0.8 * borne || round + 1 == rounds) {
                        return Err(away(&solid.pieces[which].name));
                    }
                    if share > 2e-3 && round + 1 < rounds {
                        borne = share;
                        back = springs(solid, now);
                        continue;
                    }
                    let x = x.unwrap_or_default();
                    return Ok(Answer { x, steps, settled });
                }
                let now = x.as_deref().unwrap_or(&[]);
                for (i, want) in wanted.iter().enumerate().filter(|w| *w.1 > 0.0) {
                    let l = &solid.links[i];
                    let left = (l.pull + l.k * solid.stretch(l, now)) / want;
                    if left > 0.05 {
                        solid.links[i].pull /= left;
                    }
                }
                break;
            }
            // The help for the solver may lag behind a little.
            if changed > 0.03 * pressed || rubs > 0.2 * most_rub {
                guess = None;
            }
            for (t, hard) in next {
                solid.ties[t].hard = hard;
            }
        }
    }
    Err("There is nothing to solve.".into())
}

fn slides(solid: &Solid, x: &[f64]) -> String {
    let firm = solid.firm();
    let far = |p: usize| solid.furthest(x, Some(p)).0;
    let which = (0..solid.pieces.len())
        .filter(|p| !firm[*p])
        .max_by(|a, b| far(*a).total_cmp(&far(*b)))
        .unwrap_or(0);
    away(&solid.pieces[which].name)
}

fn away(name: &str) -> String {
    format!(
        "Nothing keeps {name} in place: it slides, turns or falls away under these loads. Hold it, glue or screw it to its neighbour, or give the joint friction."
    )
}

/// What the traces of spring to the ground push back with.
fn springs(solid: &Solid, x: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; x.len()];
    for (p, k) in solid.pieces.iter().zip(&solid.ground) {
        for i in solid.own(p).into_iter().flat_map(|n| 3 * n..3 * n + 3) {
            out[i] = k * x[i];
        }
    }
    out
}

/// The most any part leans on its trace of spring, as a share of the loads,
/// and which part that is.
fn grounded(solid: &Solid, x: &[f64], back: &[f64], push: &Push) -> (f64, usize) {
    let size: f64 = push.f.chunks_exact(3).map(length_of).sum();
    let size = size + solid.links.iter().map(|l| l.pull).sum::<f64>();
    let now = springs(solid, x);
    let lean = |p: usize| {
        let own = solid.own(&solid.pieces[p]);
        let sum: f64 = own
            .into_iter()
            .map(|n| length_of(&[0, 1, 2].map(|k| now[3 * n + k] - back[3 * n + k])))
            .sum();
        (sum / size.max(1e-300), p)
    };
    (0..solid.pieces.len())
        .map(lean)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((0.0, 0))
}

fn length_of(v: &[f64]) -> f64 {
    dot(v, v).sqrt()
}

/// What passes through the joints and the screws.
pub(crate) fn says(solid: &Solid, joined: &Joined, x: &[f64]) -> (Vec<JointSays>, Vec<ScrewSays>) {
    let joints = joined.meets.iter().map(|m| {
        let mut out = JointSays {
            a: solid.pieces[m.pair[0]].name.clone(),
            b: solid.pieces[m.pair[1]].name.clone(),
            fit: m.fit,
            friction: m.friction,
            area_mm2: 0.0,
            closed: 0.0,
            press_n: 0.0,
            along_n: 0.0,
            slip_mm: 0.0,
            sliding: 0.0,
        };
        let mut along = [0.0; 3];
        for t in &solid.ties[m.ties.clone()] {
            let d = solid.apart(t, x);
            let in_ = dot(&d, &t.n);
            let side: P = std::array::from_fn(|k| d[k] - in_ * t.n[k]);
            out.area_mm2 += t.area;
            let press = -t.hard[0] * (in_ + t.gap) * t.area;
            out.press_n += press;
            (0..3).for_each(|k| along[k] -= t.hard[1] * t.area * side[k]);
            if t.hard[0] > 0.0 {
                out.closed += t.area;
                if m.fit == Fit::Touch && t.hard[1] < 0.999 * t.hard[0] {
                    out.sliding += t.area;
                    out.slip_mm = out.slip_mm.max(length(side));
                }
            }
        }
        out.sliding /= out.closed.max(1e-300);
        out.closed /= out.area_mm2.max(1e-300);
        out.along_n = length(along);
        out
    });
    let screws = joined.screws.iter().map(|s| {
        let mut out = s.says.clone();
        let links = &solid.links[s.links.clone()];
        let force = |l: &Link| l.pull + l.k * solid.stretch(l, x);
        out.pull_n = force(&links[0]);
        out.shear_n = links[1..]
            .iter()
            .map(|l| force(l).powi(2))
            .sum::<f64>()
            .sqrt();
        let (pull, shear) = (out.pull_n.max(0.0) / s.area, out.shear_n / s.area);
        out.stress_mpa = (pull * pull + 3.0 * shear * shear).sqrt();
        out.safety = out.proof_mpa / out.stress_mpa.max(1e-6 * out.proof_mpa);
        out
    });
    (joints.collect(), screws.collect())
}
