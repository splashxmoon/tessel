//! How the board sits in the case around it: what runs into what, the room
//! above each part, whether plugs get in, and what screws touch.
//!
//! The case is brought to the board, so everything here is in board places
//! with the underside on z = 0.
use super::Pose;
use super::shape::{self, Built, Comp, Opening};
use crate::assembly;
use crate::board::check::{self, Copper, Owner, Shape, inside};
use crate::board::{Design, Finding, P};
use crate::script::Model;
use manifold_rust::linalg::{Mat3x4, Vec3};
use manifold_rust::manifold::Manifold;
use serde::Serialize;

/// Less room than this between a part and the case is worth a look.
const CLOSE: f64 = 0.3;
const LOW: f64 = 0.5;
/// How far away a wall may be and still be the one a plug goes through.
const REACH: f64 = 15.0;

#[derive(Clone, Debug, Serialize)]
pub struct Room {
    pub part: u32,
    pub name: String,
    /// Free height above the part, mm, or none when nothing is over it.
    pub room: Option<f64>,
    /// What is over it.
    pub under: String,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    /// Whether the model has the board in it at all.
    pub placed: bool,
    pub findings: Vec<Finding>,
    pub rooms: Vec<Room>,
    /// What was checked and what was not.
    pub notes: Vec<String>,
}

struct Other {
    index: usize,
    name: String,
    solid: Manifold,
    metal: bool,
    lo: [f64; 3],
    hi: [f64; 3],
}

fn bounds(m: &Manifold) -> ([f64; 3], [f64; 3]) {
    let b = m.bounding_box();
    ([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z])
}
/// A box about a middle, turned about z.
fn slab(at: P, half: P, turn: f64, lo: f64, hi: f64) -> Manifold {
    Manifold::cube(Vec3::new(2.0 * half[0], 2.0 * half[1], hi - lo), true)
        .rotate(0.0, 0.0, turn)
        .translate(Vec3::new(at[0], at[1], (lo + hi) / 2.0))
}
fn mm(v: f64) -> String {
    let v = (v * 10.0).round() / 10.0;
    format!("{} mm", crate::script::short(v))
}

/// The other way round from where a pose puts things.
fn back(p: &Pose) -> Mat3x4 {
    let r = [
        p.way([1.0, 0.0, 0.0]),
        p.way([0.0, 1.0, 0.0]),
        p.way([0.0, 0.0, 1.0]),
    ];
    // The columns of the turn are the rows of its inverse.
    let col = |k: usize| Vec3::new(r[0][k], r[1][k], r[2][k]);
    let d = r.map(|v| -(v[0] * p.at[0] + v[1] * p.at[1] + v[2] * p.at[2]));
    Mat3x4::from_cols(col(0), col(1), col(2), Vec3::new(d[0], d[1], d[2]))
}

pub fn check(d: &Design, m: Option<&Model>) -> Result<Report, String> {
    let b = shape::built(d)?;
    let mut r = Report {
        notes: b.notes.clone(),
        ..Report::default()
    };
    r.findings.extend(alone(d, &b));
    let placed = m.and_then(|m| Some((m, m.extra.placed.as_ref()?)));
    let Some((m, pose)) = placed else {
        r.notes.push("The model does not have this board in it yet. Start a case, or write place_board([0, 0, 6]) in the script, and the fit is checked against everything else in the model.".into());
        return Ok(r);
    };
    r.placed = true;
    let to = back(pose);
    let find = |name: &str| m.parts.iter().position(|p| p.name == name);
    // Moved by a mate or built from an older design: the places are off.
    let now = find(&pose.board).map(|i| bounds(&m.solids[i].transform(&to)));
    let should = bounds(&b.board());
    let same = now.is_some_and(|n| {
        (0..3).all(|k| (n.0[k] - should.0[k]).abs() < 0.02 && (n.1[k] - should.1[k]).abs() < 0.02)
    });
    let as_now = pose.from.as_ref().is_some_and(|f| alike(f, d));
    if !same || !as_now {
        return Err("The board in the model is not where place_board() put it, or is from before the last change. Build the model again, and move the board with place_board() rather than with a mate.".into());
    }
    let own: Vec<(usize, Option<u32>)> = std::iter::once((find(&pose.board), None))
        .chain(pose.parts.iter().map(|(id, n)| (find(n), Some(*id))))
        .filter_map(|(i, id)| Some((i?, id)))
        .collect();
    let others: Vec<Other> = (0..m.parts.len())
        .filter(|i| !own.iter().any(|o| o.0 == *i))
        .map(|i| {
            let solid = m.solids[i].transform(&to);
            let (lo, hi) = bounds(&solid);
            let stuff = crate::engineering::material(&m.parts[i].material);
            Other {
                index: i,
                name: m.parts[i].name.clone(),
                metal: stuff.map_or(m.extra.kept.of(i).is_some(), |s| s.kind == "metal"),
                solid,
                lo,
                hi,
            }
        })
        .collect();
    if others.is_empty() {
        r.notes.push(
            "There is nothing in the model but the board, so there is nothing to fit.".into(),
        );
        return Ok(r);
    }
    for o in &b.openings {
        r.findings.extend(plug(o, &others));
    }
    let shut: Vec<u32> = r.findings.iter().flat_map(|f| f.parts.clone()).collect();
    r.findings.extend(clashes(m, &own, &others, &b, &to, &shut));
    for c in &b.comps {
        let room = above(c, &b, &others);
        if let Some(v) = room.room.filter(|v| (0.0..LOW).contains(v))
            && !shut.contains(&c.part)
        {
            r.findings.push(Finding {
                rule: "room".into(),
                says: format!("{} has only {} of room under \"{}\". Leave {} or more: heights of parts and prints both vary.", c.name, mm(v), room.under, mm(LOW)),
                parts: vec![c.part],
                at: Some(c.place.at),
                ..Finding::default()
            });
        }
        r.rooms.push(room);
    }
    r.rooms
        .sort_by(|a, b| (a.room.unwrap_or(f64::MAX)).total_cmp(&b.room.unwrap_or(f64::MAX)));
    r.findings.extend(held(&b, &others));
    let touched = metal(d, &b, &others);
    // Said once: by the screw that is there, not again by the one that could be.
    r.findings.retain(|f| {
        f.rule != "screw"
            || !touched
                .iter()
                .any(|t| t.at.is_some() && near(t.at, f.at, 6.0))
    });
    r.findings.extend(touched);
    r.findings.sort_by_key(|f| !f.bad);
    r.notes.push("Parts are simple shapes from their sizes, with openings facing the way the footprint has them. Cables, plugs and their bend are not looked at, nor how the lid goes on past the parts.".into());
    Ok(r)
}
/// Whether two designs make the same solid board with the same parts on it.
fn alike(a: &Design, b: &Design) -> bool {
    let of = |d: &Design| -> Vec<_> {
        (d.parts.iter())
            .filter(|p| p.place.is_some())
            .map(|p| {
                let at = p.place.clone().map(|q| (q.at, q.turn, q.back));
                let open = p.fields.get("opening").cloned();
                (p.id, p.kind.clone(), p.footprint.clone(), p.skip, at, open)
            })
            .collect()
    };
    a.board.outline == b.board.outline
        && a.board.thickness == b.board.thickness
        && a.footprints == b.footprints
        && of(a) == of(b)
}
fn near(a: Option<P>, b: Option<P>, by: f64) -> bool {
    a.zip(b).is_some_and(|(a, b)| check::dist(a, b) < by)
}

/// What the board says by itself: connectors that look inwards, and copper
/// under the heads of its screws.
pub fn alone(d: &Design, b: &Built) -> Vec<Finding> {
    let mut out = Vec::new();
    for o in b.openings.iter().filter(|o| o.way[2].abs() < 0.5) {
        // A wire bends down to its terminal; the grip of a plug does not.
        let part = d.parts.iter().find(|p| p.id == o.part);
        let wire = part.is_some_and(|p| {
            let f = d.footprint(&p.footprint);
            f.is_some_and(|f| shape::look(p, &f) == shape::Look::Terminal)
        });
        let most = if wire { 3.0 } else { 1.0 };
        let Some(inset) = o.inset.filter(|v| *v > most) else {
            continue;
        };
        out.push(Finding {
            rule: "facing".into(),
            says: format!("{} opens {} inside the board's edge, so a plug runs onto the board. Move it to the edge, or turn it to face the nearest one.", o.name, mm(inset)),
            parts: vec![o.part],
            at: Some([o.at[0], o.at[1]]),
            ..Finding::default()
        });
    }
    let last = d.board.layers.max(1) - 1;
    let pads = check::pads_on_board(d);
    let all = check::copper(d, &pads);
    for h in b.holes.iter().filter(|h| !h.screw.is_empty()) {
        let head = Shape::disc(h.at, head(h.screw) / 2.0);
        // A pad round the hole is there to be touched, with all on its net.
        let own =
            |c: &Copper| matches!(c.owner, Owner::Pad(i) if check::dist(pads[i].at, h.at) < 0.01);
        let net = all.iter().find(|c| own(c)).map_or("", |c| c.net.as_str());
        let hit = all.iter().find(|c| {
            !own(c)
                && (c.on(0) || c.on(last))
                && (net.is_empty() || c.net != net)
                && c.gap(&Copper {
                    owner: c.owner.clone(),
                    net: String::new(),
                    shape: head.clone(),
                    layers: (0, last),
                })
                .is_some_and(|g| g.0 < 0.0)
        });
        let Some(c) = hit else { continue };
        out.push(Finding {
            rule: "screw".into(),
            says: format!("The head of an {} screw is {} wide and would lie on {} by its hole. The coating wears through: keep copper out from under it, or use a plastic washer.", h.screw, mm(head.r * 2.0), what(c, d, &pads)),
            parts: h.part.into_iter().collect(),
            nets: net_of(c),
            at: Some(h.at),
            layer: Some(if c.on(0) { 0 } else { last }),
            ..Finding::default()
        });
    }
    out
}
fn net_of(c: &Copper) -> Vec<String> {
    Some(c.net.clone())
        .filter(|n| !n.is_empty())
        .into_iter()
        .collect()
}
fn what(c: &Copper, d: &Design, pads: &[check::PadOnBoard]) -> String {
    let net = if c.net.is_empty() {
        String::new()
    } else {
        format!(" of {}", c.net)
    };
    match &c.owner {
        Owner::Track(_) => format!("a track{net}"),
        Owner::Via(_) => format!("a via{net}"),
        Owner::Pad(i) => {
            let p = d.parts.iter().find(|p| p.id == pads[*i].part);
            format!("a pad of {}", p.map_or("a part".into(), shape::named))
        }
    }
}
/// Socket heads, ISO 4762.
fn head(screw: &str) -> f64 {
    match screw {
        "M2" => 3.8,
        "M2.5" => 4.5,
        "M3" => 5.5,
        "M4" => 7.0,
        _ => 8.5,
    }
}

/// Whether what goes in at an opening gets through the case.
fn plug(o: &Opening, others: &[Other]) -> Vec<Finding> {
    let mut out = Vec::new();
    let path = o.path(-0.05, 0.05, REACH);
    let wide = o.path(3.0, 0.05, REACH);
    // Along the way, and across it: sideways and up.
    let up = o.way[2].abs() > 0.5;
    let across = [o.across[0], o.across[1], 0.0];
    let tall = if up {
        [-o.across[1], o.across[0], 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    for x in others {
        let all = x.solid.intersection(&wide);
        if all.volume() < 0.01 {
            continue;
        }
        let far = span(&all, o.at, o.way).1;
        let hit = x.solid.intersection(&path);
        let find = |bad: bool, says: String| Finding {
            bad,
            rule: "opening".into(),
            says,
            parts: vec![o.part],
            at: Some([o.at[0], o.at[1]]),
            ..Finding::default()
        };
        if hit.volume() < 0.01 {
            if far > 3.0 {
                out.push(find(false, format!("The mouth of {} is {} behind the outside of \"{}\". A plug with a thick grip may not reach: bring it closer or make the opening wider than the grip.", o.name, mm(far), x.name)));
            }
            continue;
        }
        let deep = span(&hit, o.at, o.way);
        let share = hit.volume() / ((deep.1 - deep.0).max(1e-6) * o.width * o.height);
        if share > 0.9 {
            out.push(find(
                true,
                format!(
                    "{} is shut in by \"{}\". Cut an opening of {} by {} there.",
                    o.name,
                    x.name,
                    mm(o.width + 0.8),
                    mm(o.height + 0.8)
                ),
            ));
            continue;
        }
        // Which side of the mouth is covered, and by how much.
        let (a, b) = (span(&hit, o.at, across), span(&hit, o.at, tall));
        let (w, h) = (o.width / 2.0 - 0.05, o.height / 2.0 - 0.05);
        let e = 0.02;
        let side = match () {
            () if b.0 > -h + e => Some(("top", h - b.0)),
            () if b.1 < h - e => Some(("bottom", b.1 + h)),
            () if a.0 > -w + e || a.1 < w - e => {
                Some(("side", if a.0 > -w + e { w - a.0 } else { a.1 + w }))
            }
            () => None,
        };
        out.push(find(true, match side {
            Some((s, by)) => format!("{} does not line up with its opening in \"{}\": {} of it is covered at the {s}. Move one of them, or make the opening larger.", o.name, x.name, mm(by.max(0.1))),
            None => format!("The opening in \"{}\" is too small for {}. It needs {} by {}.", x.name, o.name, mm(o.width + 0.8), mm(o.height + 0.8)),
        }));
    }
    out
}
/// How far a solid goes along a direction, from a point.
fn span(m: &Manifold, from: [f64; 3], way: [f64; 3]) -> (f64, f64) {
    let (verts, _) = crate::mesh::welded(m);
    verts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| {
        let t = (v.x - from[0]) * way[0] + (v.y - from[1]) * way[1] + (v.z - from[2]) * way[2];
        (lo.min(t), hi.max(t))
    })
}

fn clashes(
    m: &Model,
    own: &[(usize, Option<u32>)],
    others: &[Other],
    b: &Built,
    to: &Mat3x4,
    shut: &[u32],
) -> Vec<Finding> {
    let mut out = Vec::new();
    for t in assembly::touches(m, CLOSE) {
        let of = |i: usize| own.iter().find(|o| o.0 == i);
        let (mine, other) = match (of(t.a), of(t.b)) {
            (Some(o), None) => (o, t.b),
            (None, Some(o)) => (o, t.a),
            _ => continue,
        };
        let Some(x) = others.iter().find(|x| x.index == other) else {
            continue;
        };
        let mid = [0, 1, 2].map(|k| (t.lo[k] + t.hi[k]) / 2.0);
        let p = *to * manifold_rust::linalg::Vec4::new(mid[0], mid[1], mid[2], 1.0);
        let find = |bad: bool, rule: &str, says: String| Finding {
            bad,
            rule: rule.into(),
            says,
            parts: mine.1.into_iter().collect(),
            at: Some([p.x, p.y]),
            ..Finding::default()
        };
        let name = mine.1.map_or("The board".to_string(), |id| {
            let c = b.comps.iter().find(|c| c.part == id);
            c.map_or("A part".into(), |c| c.name.clone())
        });
        if mine.1.is_some_and(|id| shut.contains(&id)) || !t.meant.is_empty() {
            continue;
        }
        if t.clash_mm3 > 0.0 {
            let size = [0, 1, 2].map(|k| mm(t.hi[k] - t.lo[k]));
            out.push(find(true, "clash", format!("{name} runs into \"{}\", in a space of {} by {} by {}. Move one of them or cut the other back.", x.name, size[0], size[1], size[2])));
        } else if mine
            .1
            .is_some_and(|id| !b.openings.iter().any(|o| o.part == id))
        {
            out.push(find(false, "close", format!("{name} is {} from \"{}\". Leave {} or more, so that they do not touch when sizes vary.", mm(t.gap), x.name, mm(CLOSE))));
        }
    }
    out
}

fn above(c: &Comp, b: &Built, others: &[Other]) -> Room {
    const FAR: f64 = 500.0;
    let turn = c.place.turn;
    let half = c.half.map(|v| (v - 0.02).max(0.01));
    let top = b.thickness + c.height;
    let column = if c.place.back {
        slab(c.place.at, half, turn, -c.height - FAR, -c.height)
    } else {
        slab(c.place.at, half, turn, top, top + FAR)
    };
    let (lo, hi) = bounds(&column);
    let mut best: Option<(f64, &str)> = None;
    for x in others {
        if (0..3).any(|k| x.lo[k] > hi[k] || x.hi[k] < lo[k]) {
            continue;
        }
        let hit = column.intersection(&x.solid);
        if hit.volume() < 1e-3 {
            continue;
        }
        let (l, h) = bounds(&hit);
        let room = if c.place.back {
            -c.height - h[2]
        } else {
            l[2] - top
        };
        if best.is_none_or(|b| room < b.0) {
            best = Some((room.max(0.0), &x.name));
        }
    }
    Room {
        part: c.part,
        name: c.name.clone(),
        room: best.map(|b| b.0),
        under: best.map_or(String::new(), |b| b.1.into()),
    }
}

/// Holes with nothing behind them to screw into.
fn held(b: &Built, others: &[Other]) -> Vec<Finding> {
    let mut out = Vec::new();
    for h in &b.holes {
        let ring = |lo: f64, hi: f64| {
            let r = h.d / 2.0 + 1.2;
            Manifold::cylinder(hi - lo, r, r, 24).translate(Vec3::new(h.at[0], h.at[1], lo))
        };
        let near = [
            ring(-0.3, -0.02),
            ring(b.thickness + 0.02, b.thickness + 0.3),
        ];
        let any = others
            .iter()
            .any(|x| near.iter().any(|n| x.solid.intersection(n).volume() > 0.01));
        if !any {
            out.push(Finding {
                rule: "held".into(),
                says: format!(
                    "Nothing holds the board at its {} hole at {}, {}. Put a post under it.",
                    mm(h.d),
                    crate::script::short(h.at[0]),
                    crate::script::short(h.at[1])
                ),
                parts: h.part.into_iter().collect(),
                at: Some(h.at),
                ..Finding::default()
            });
        }
    }
    out
}

/// Metal in the model that lies on copper.
fn metal(d: &Design, b: &Built, others: &[Other]) -> Vec<Finding> {
    let last = d.board.layers.max(1) - 1;
    let pads = check::pads_on_board(d);
    let all = check::copper(d, &pads);
    let mut out = Vec::new();
    for x in others.iter().filter(|x| x.metal) {
        for (layer, z) in [(0, b.thickness + 0.03), (last, -0.03)] {
            if z < x.lo[2] || z > x.hi[2] {
                continue;
            }
            let lines: Vec<Vec<P>> = (x.solid.slice(z).to_polygons().iter())
                .map(|l| l.iter().map(|p| [p.x, p.y]).collect())
                .collect();
            let hit = |s: &Shape| {
                let sides = lines.iter().flat_map(|l| {
                    (0..l.len()).map(|i| Shape::line(l[i], l[(i + 1) % l.len()], 0.0))
                });
                s.core.iter().any(|p| inside(&lines, *p))
                    || sides.into_iter().any(|e| s.gap(&e).0 < 0.0)
            };
            let touched: Vec<&Copper> = (all.iter())
                .filter(|c| c.on(layer) && hit(&c.shape))
                .collect();
            // A screw in a plated hole may touch that hole's pad and its net.
            let mid = [(x.lo[0] + x.hi[0]) / 2.0, (x.lo[1] + x.hi[1]) / 2.0];
            let net = b
                .holes
                .iter()
                .find(|h| check::dist(h.at, mid) < 1.0)
                .and_then(|h| {
                    let own = pads.iter().find(|p| check::dist(p.at, h.at) < 0.01)?;
                    Some((h.at, own.net.clone()))
                });
            let fine = |c: &&&Copper| {
                net.as_ref().is_some_and(|(at, net)| {
                    let own =
                        matches!(c.owner, Owner::Pad(i) if check::dist(pads[i].at, *at) < 0.01);
                    own || (!net.is_empty() && c.net == *net)
                })
            };
            let Some(c) = touched.iter().find(|c| !fine(c)) else {
                continue;
            };
            out.push(Finding {
                bad: true,
                rule: "metal".into(),
                says: format!("\"{}\" is metal and lies on {}. The coating is no insulation: move the copper away, or put a plastic washer between them.", x.name, what(c, d, &pads)),
                nets: net_of(c),
                at: Some(mid),
                layer: Some(layer),
                ..Finding::default()
            });
        }
    }
    out
}
