//! Turning: is the part round about one axis, what is left to mill, and will
//! it hold still while it is cut?
use super::shape::{OFF, Shape, v3};
use super::*;
use crate::faces::{cross, dot, size, unit};

/// "a workpiece length-to-diameter ratio of up to 2:1 is normally acceptable
/// for workpieces that are only supported on one end".
const ONE_END: Limit = limit(2.0, SANDVIK);
/// 5:1, "Absolute maximum unsupported length". No guide we could read gives a
/// figure for a part held at both ends.
const SLENDER: Limit = limit(5.0, LATHE);
/// "CNC turning: 500 mm x 1000 mm (typically)".
const ACROSS: Limit = limit(500.0, HUBS_GUIDE);
const LONG: Limit = limit(1000.0, HUBS_GUIDE);
/// "the diameter in any region should not be less than 0.030 in. (0.76 mm)".
const LEAST: Limit = limit(0.76, PROTO_TURN);
/// "Minimum OD groove width: 0.047 in. (1.2 mm)", and 0.5 mm in aluminium and
/// brass.
const GROOVE: [Limit; 2] = [limit(1.2, PROTO_TURN), limit(0.5, PROTO_TURN)];
/// Facets of a round face look up to this far off its true direction: 24 of
/// them to a circle is the coarsest Tessel makes.
const FACET: f64 = 0.135;

struct Axis {
    c: Vec3,
    a: Vec3,
    /// How much of the outside is round about it.
    round: f64,
}

/// Is this point on a face that turns about the axis? None for a flat end.
fn round(s: &Shape, i: usize, c: Vec3, a: Vec3) -> Option<bool> {
    let q = &s.samples[i];
    let side = q.n - a * dot(q.n, a);
    if size(side) < 0.02 {
        return None;
    }
    let d = q.p - c;
    let out = d - a * dot(d, a);
    let r = size(out);
    if r < 1e-3 {
        return Some(true);
    }
    // How much of a turn its triangle spans tells how far it may look off.
    let t = s.skin.tris[q.tri].map(|v| {
        let e = s.skin.verts[v] - c;
        let e = e - a * dot(e, a);
        dot(e, cross(a, out)).atan2(dot(e, out))
    });
    let span =
        t.iter().copied().fold(f64::MIN, f64::max) - t.iter().copied().fold(f64::MAX, f64::min);
    let slack = (span / 2.0).min(FACET) + 0.02;
    Some((dot(side, cross(a, out)) / (size(side) * r)).abs() < slack)
}

fn axis(s: &Shape) -> Option<Axis> {
    let mid = (s.lo + s.hi) * 0.5;
    let mut l: Vec<(Vec3, Vec3)> = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
        .map(|a| (mid, v3(a)))
        .to_vec();
    let mut big: Vec<_> = s.rounds.iter().collect();
    big.sort_by(|a, b| b.diameter.total_cmp(&a.diameter));
    l.extend(
        big.iter()
            .take(12)
            .map(|r| (v3(r.from), unit(v3(r.to) - v3(r.from)))),
    );
    l.into_iter()
        .map(|(c, a)| {
            let (mut yes, mut all) = (0.0, 0.0);
            for (i, q) in s.samples.iter().enumerate() {
                let d = q.p - c;
                // Only the outside: a bore does not make a round part.
                if dot(q.n, d - a * dot(d, a)) <= 0.0 {
                    continue;
                }
                if let Some(r) = round(s, i, c, a) {
                    all += q.area;
                    yes += if r { q.area } else { 0.0 };
                }
            }
            Axis {
                c,
                a,
                round: if all > 0.0 { yes / all } else { 0.0 },
            }
        })
        .fold(None, |b: Option<Axis>, x| {
            if b.as_ref().is_none_or(|b| x.round > b.round + 1e-6) {
                Some(x)
            } else {
                b
            }
        })
}

pub fn check(s: &Shape, stuff: Stuff) -> Way {
    let Some(x) = axis(s).filter(|x| x.round >= 0.5) else {
        return Way::not("turn", "It is not round about one axis.".into());
    };
    let mut w = Way::new("turn");
    let mut out = Found::default();
    let (c, a) = (x.c, x.a);
    let n = s.samples.len();
    let about: Vec<Option<bool>> = (0..n).map(|i| round(s, i, c, a)).collect();
    let far = |p: Vec3| {
        let d = p - c;
        size(d - a * dot(d, a))
    };
    // Outlines across the axis: how wide it is all the way along.
    let (m, _) = s.stood(a);
    let x0 = super::shape::square_to(a);
    let (cx, cy) = (dot(c, x0), dot(c, cross(a, x0)));
    let b = m.bounding_box();
    let (lo, long) = (b.min.z, b.max.z - b.min.z);
    const N: usize = 160;
    let wide: Vec<f64> = (0..N)
        .into_par_iter()
        .map(|i| {
            let z = lo + long * (i as f64 + 0.5) / N as f64;
            (m.slice(z).to_polygons().iter().flatten())
                .map(|p| (p.x - cx).hypot(p.y - cy))
                .fold(0.0, f64::max)
        })
        .collect();
    let most = 2.0 * wide.iter().copied().fold(0.0, f64::max);
    let place = |z: f64, r: f64| {
        let along = c + a * (z - dot(c, a));
        along + x0 * r
    };

    // What is not round is left for a mill, or for driven tools on the lathe.
    let left: Vec<usize> = (0..n).filter(|i| about[*i] == Some(false)).collect();
    for g in s.groups(&left) {
        if g.len() < 2 {
            continue;
        }
        let q = s.samples[g[g.len() / 2]];
        out.add("milled", "Not round, so it is milled after turning", "", "", Place {
            level: "cost",
            bad: s.area_of(&g),
            measured: None,
            limit: None,
            at: q.p,
            tris: s.faces(&g),
            detail: "A lathe only cuts what is round about its axis. This takes a second machine, or a lathe with driven tools.".into(),
            fix: "Leave it out if the part works without it, or keep all such cuts on one side.".into(),
        });
    }

    // The longest run that is no wider than each width along the part.
    let run = |i: usize| {
        let ok = |j: &usize| wide[*j] <= wide[i] * 1.02;
        let up = (i..N).take_while(ok).count();
        let down = (0..i).rev().take_while(ok).count();
        (up + down) as f64 * long / N as f64
    };
    let thin = (0..N)
        .filter(|i| wide[*i] > 1e-3)
        .map(|i| (i, run(i) / (2.0 * wide[i])))
        // A cone or a chamfer has no run of its own.
        .filter(|(i, _)| run(*i) > 2.5 * long / N as f64 || long < 1.0)
        .max_by(|p, q| p.1.total_cmp(&q.1));
    if let Some((i, ratio)) = thin {
        let (d, l) = (2.0 * wide[i], run(i));
        if ratio > SLENDER.v {
            out.add("slender", "Slender, so it bends while it is cut", "times its width", LATHE, Place {
                level: "cost",
                bad: ratio,
                measured: Some(ratio),
                limit: Some(SLENDER.v),
                at: place(lo + long * (i as f64 + 0.5) / N as f64, wide[i]),
                tris: (0..s.skin.tris.len()).filter(|t| {
                    let p = s.skin.verts[s.skin.tris[*t][0]];
                    (far(p) - wide[i]).abs() < 0.03 * wide[i] + 0.02 && dot(s.skin.normal[*t], a).abs() < 0.1
                }).collect(),
                detail: format!("A stretch {} mm across is {} mm long, {} times. Past 5 times it can't be cut unsupported: it needs a centre at the far end, and maybe a rest in the middle.", mm(d), mm(l), times(ratio)),
                fix: format!("Make it {} mm across or more, or shorter. Allow a centre hole in the end.", mm((l / SLENDER.v * 10.0).ceil() / 10.0)),
            });
        } else if ratio > ONE_END.v {
            w.fact("Held", format!("its thinnest stretch is {} times as long as it is wide; past {} times it is held at both ends", times(ratio), ONE_END.v));
        }
        let least = 2.0
            * (0..N)
                .filter(|i| run(*i) > 2.5 * long / N as f64)
                .map(|i| wide[i])
                .filter(|r| *r > 1e-3)
                .fold(f64::MAX, f64::min);
        if least < LEAST.v {
            out.add(
                "thin pin",
                "Too thin to turn",
                "mm",
                PROTO_TURN,
                Place {
                    level: "stop",
                    bad: 0.0,
                    measured: Some(least),
                    limit: Some(LEAST.v),
                    at: place(lo + long / 2.0, 0.0),
                    tris: Vec::new(),
                    detail: format!("It is only {} mm across at its thinnest.", mm(least)),
                    fix: format!("Make it {} mm or more.", mm(LEAST.v)),
                },
            );
        }
    }
    for (v, lim, what) in [(most, ACROSS, "across"), (long, LONG, "long")] {
        if v > lim.v {
            out.add(
                "size",
                "Larger than usual lathes take",
                "mm",
                HUBS_GUIDE,
                Place {
                    level: "cost",
                    bad: v / lim.v,
                    measured: Some(v),
                    limit: Some(lim.v),
                    at: (s.lo + s.hi) * 0.5,
                    tris: Vec::new(),
                    detail: format!(
                        "It is {} mm {what}; usual lathes take about {} mm.",
                        mm(v),
                        mm(lim.v)
                    ),
                    fix: "Ask for a shop with a large lathe, or make it from pieces.".into(),
                },
            );
        }
    }

    let spun = |i: usize| about[i] == Some(true);
    super::mill::thin(
        s,
        &s.thick(),
        stuff,
        a,
        |i| about[i] != Some(false),
        &mut out,
    );
    super::mill::holes(s, Some((c, a)), &mut out);

    // Grooves: two shoulders that face each other round the outside.
    let g = GROOVE[stuff.soft as usize];
    let narrow: Vec<(usize, f64)> = (0..n)
        .filter(|i| about[*i].is_none())
        .filter_map(|i| {
            let q = &s.samples[i];
            let p = q.p + q.n * OFF;
            let (w, m) = s.hit(p, q.n)?;
            let d = q.p - c;
            let away = d - a * dot(d, a);
            (dot(m, q.n) < -0.99
                && w < g.v - 0.01
                && size(away) > 1e-3
                && s.open(p + q.n * (w / 2.0), unit(away)))
            .then_some((i, w))
        })
        .collect();
    let l: Vec<usize> = narrow.iter().map(|x| x.0).collect();
    let mut told: Vec<f64> = Vec::new();
    for h in s.groups(&l) {
        let i = h[0];
        let v = narrow.iter().find(|x| x.0 == i).map_or(0.0, |x| x.1);
        let mid = dot(s.samples[i].p + s.samples[i].n * (v / 2.0), a);
        if told.iter().any(|t| (t - mid).abs() < 0.05) {
            continue;
        }
        told.push(mid);
        out.add(
            "groove",
            "Groove narrower than usual tools",
            "mm",
            PROTO_TURN,
            Place {
                level: "cost",
                bad: -v,
                measured: Some(v),
                limit: Some(g.v),
                at: s.samples[i].p,
                tris: s.faces(&h),
                detail: format!(
                    "The groove is {} mm wide. {} mm is the least a common shop cuts in {}.",
                    mm(v),
                    mm(g.v),
                    if stuff.soft {
                        "aluminium or brass"
                    } else {
                        "most metals"
                    }
                ),
                fix: format!("Make it {} mm or wider.", mm(g.v)),
            },
        );
    }

    // Inside a bore, whatever neither end looks onto.
    let under: Vec<usize> = (0..n)
        .filter(|i| {
            let q = &s.samples[*i];
            let d = q.p - c;
            let away = d - a * dot(d, a);
            // A bore looks at the axis; shoulders in it look along it.
            if about[*i] == Some(false) || about[*i].is_some() && dot(q.n, away) > 0.0 {
                return false;
            }
            let p = q.p + q.n * OFF;
            let seen = |e: Vec3| dot(q.n, e) > -0.03 && s.open(p, e);
            !seen(a) && !seen(a * -1.0) && (size(away) < 1e-3 || !s.open(p, unit(away)))
        })
        .collect();
    for h in s.groups(&under) {
        if h.len() < 2 || !h.iter().any(|i| spun(*i)) {
            continue;
        }
        let shell = s.shell[s.samples[h[0]].tri];
        let void = shell_closed(s, shell);
        out.add("undercut", if void { "Closed space inside" } else { "Undercut inside the bore" }, "", "", Place {
            level: if void { "stop" } else { "cost" },
            bad: s.area_of(&h),
            measured: None,
            limit: None,
            at: s.samples[h[0]].p,
            tris: s.faces(&h),
            detail: if void {
                "There is a hollow with no way in, so no tool can cut it.".into()
            } else {
                "The bore is wider inside than at its mouth, so a hooked tool has to go in and cut outwards.".into()
            },
            fix: if void { "Open it to the outside, or make the part from two pieces." } else { "Make the bore as wide at one end as it is inside, unless it is a ring groove or a thread." }.into(),
        });
    }

    let milled = s.area_of(&left) / s.total;
    w.fact(
        "Bar it is cut from",
        format!(
            "{} mm across, {} mm long, {:.0}% of it becomes chips",
            mm(most),
            mm(long),
            (1.0 - s.volume / (std::f64::consts::PI * most * most / 4.0 * long).max(1e-9)).max(0.0)
                * 100.0
        ),
    );
    w.basis = Some(cost::Basis {
        process: "turn".into(),
        setups: 2,
        chips_cm3: (std::f64::consts::PI * most * most / 4.0 * long - s.volume).max(0.0) / 1000.0,
        skin_cm2: s.total / 100.0,
        ..cost::Basis::default()
    });
    if milled > 0.0 && out.0.iter().any(|f| f.0 == "milled") {
        w.fact(
            "Left to mill",
            format!("{:.0}% of the surface", (milled * 100.0).max(1.0)),
        );
    }
    w.findings = out.done(s);
    w.judge("It is round about one axis, so a lathe can cut it.");
    w.unknown.push("Tolerances, threads, surface finish and how the part is clamped are not in the shape, so they were not judged.".into());
    w.unknown.push("A sharp inside shoulder comes out with the small radius of the tool's tip. No common figure for it was found, so it was not checked.".into());
    if thin.is_some_and(|t| t.1 > ONE_END.v) {
        w.unknown.push("How slender a part may be when it is held at both ends depends on the shop; the guides give no one figure.".into());
    }
    w
}

/// A skin turned inside out holds a hollow.
fn shell_closed(s: &Shape, shell: u32) -> bool {
    let v: f64 = (0..s.skin.tris.len())
        .filter(|t| s.shell[*t] == shell)
        .map(|t| {
            let [a, b, c] = s.skin.tris[t].map(|i| s.skin.verts[i] - s.lo);
            dot(a, cross(b, c)) / 6.0
        })
        .sum();
    v < 0.0
}
