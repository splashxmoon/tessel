//! `board()` and `place_board()` in a script: the design's board as solids,
//! with the places a case has to know.
use super::*;
use crate::board::physical::shape::{self, Built, Form};
use crate::board::physical::{Pose, handed};
use crate::board::{self, Design};

/// The solids of one design, kept while it stays the same: a slider of the
/// case does not make the board again.
struct Made {
    built: Built,
    board: Solid,
    outline: Sketch,
    comps: Vec<Solid>,
}
static MADE: Mutex<Option<(Arc<Design>, Arc<Made>)>> = Mutex::new(None);

fn made() -> Res<Arc<Made>> {
    let d =
        handed().ok_or("This project has no board yet. Draw one on the Electronics tab first")?;
    let kept = MADE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((was, m)) = kept
        && (Arc::ptr_eq(&was, &d) || was == d)
    {
        return Ok(m);
    }
    let built = told(shape::built(&d))?;
    let m = Arc::new(Made {
        board: plate(&built)?,
        outline: edge(&built),
        comps: (built.comps.iter())
            .map(|c| {
                let all: Vec<Solid> = c.pieces.iter().map(|p| piece(&p.form)).collect();
                let meshes: Vec<Manifold> = all.iter().map(|s| (*s.0).clone()).collect();
                let one = solid(Manifold::batch_boolean(&meshes, OpType::Add))?
                    .known(Body::join(all.iter().map(|s| s.3.clone())));
                seat(&one, &c.place, built.thickness)
            })
            .collect::<Res<_>>()?,
        built,
    });
    *MADE.lock().unwrap_or_else(|e| e.into_inner()) = Some((d, m.clone()));
    Ok(m)
}

fn piece(f: &Form) -> Solid {
    let body =
        match *f {
            Form::Box(a, b) => Body::of(Step::Block([b[0] - a[0], b[1] - a[1], b[2] - a[2]]))
                .moved((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, a[2]),
            Form::Rod(p, r, a, b) => Body::of(Step::Cylinder(r, b - a)).moved(p[0], p[1], a),
            _ => Body::lost("a rounded part on the board"),
        };
    Solid::made(f.solid(), body)
}
/// As `shape::seat`, with the exact shape brought along.
fn seat(s: &Solid, at: &board::Place, thickness: f64) -> Res<Solid> {
    let tip = if at.back { 180.0 } else { 0.0 };
    let z = if at.back { 0.0 } else { thickness };
    let d = Vec3::new(at.at[0], at.at[1], z);
    let lin = turning(0.0, tip, at.turn);
    s.place(lin, d, |m| m.rotate(0.0, tip, at.turn).translate(d))
}
fn edge(b: &Built) -> Sketch {
    let line = b.edge.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    sketch(CrossSection::from_polygons_fill(vec![line])).known(Flat::polygon(&b.edge))
}
fn plate(b: &Built) -> Res<Solid> {
    let mut flat = edge(b).2;
    for c in &b.cuts {
        let hole = match shape::round(c) {
            Some((at, d)) => Flat::circle(d / 2.0).moved(at[0], at[1]),
            None => Flat::polygon(c),
        };
        flat = flat.with(&hole, Op::Cut);
    }
    extrude(&sketch(b.flat()).known(flat), b.thickness, 0.0, 1.0)
}

/// Where the board goes: turned about its own origin, then moved.
fn moved(s: &Solid, p: &Pose) -> Res<Solid> {
    let ([x, y, z], d) = (p.turn, Vec3::new(p.at[0], p.at[1], p.at[2]));
    s.place(turning(x, y, z), d, |m| m.rotate(x, y, z).translate(d))
}
fn list(p: [f64; 3]) -> Dynamic {
    p.map(Dynamic::from_float).to_vec().into()
}

/// What a script gets: sizes, solids, and the places in the model.
fn map(m: &Made, p: &Pose) -> Res<Map> {
    let b = &m.built;
    let (lo, hi) = b.bounds();
    let mut out = Map::new();
    let mut put = |k: &str, v: Dynamic| out.insert(k.into(), v);
    put("solid", Dynamic::from(moved(&m.board, p)?));
    put("outline", Dynamic::from(m.outline.clone()));
    let mut parts = Array::new();
    for (c, s) in b.comps.iter().zip(&m.comps) {
        let mut one = Map::new();
        one.insert("name".into(), c.name.clone().into());
        one.insert("solid".into(), Dynamic::from(moved(s, p)?));
        one.insert("height".into(), c.height.into());
        let (x, y) = (c.place.at[0], c.place.at[1]);
        let z = if c.place.back { 0.0 } else { b.thickness };
        one.insert("at".into(), list(p.point([x, y, z])));
        parts.push(one.into());
    }
    put("parts", parts.into());
    put("width", (hi[0] - lo[0]).into());
    put("depth", (hi[1] - lo[1]).into());
    put("thickness", b.thickness.into());
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    put("middle", list(p.point([mid[0], mid[1], 0.0])));
    // Only for a board that lies flat are these a height in the model.
    put("bottom", p.at[2].into());
    put("top", (p.at[2] + b.thickness).into());
    put("tallest", b.above.into());
    put("below", b.below.into());
    let holes = b.holes.iter().map(|h| {
        let mut one = Map::new();
        one.insert("at".into(), list(p.point([h.at[0], h.at[1], 0.0])));
        one.insert("d".into(), h.d.into());
        one.insert("screw".into(), h.screw.into());
        one.insert("way".into(), list(p.way([0.0, 0.0, 1.0])));
        Dynamic::from(one)
    });
    put("holes", holes.collect::<Array>().into());
    let mut openings = Array::new();
    for o in &b.openings {
        let mut one = Map::new();
        one.insert("name".into(), o.name.clone().into());
        one.insert("at".into(), list(p.point(o.at)));
        one.insert("way".into(), list(p.way(o.way)));
        one.insert("width".into(), o.width.into());
        one.insert("height".into(), o.height.into());
        // Through any wall: a little inside the mouth, then far out.
        let cut = Solid::made(
            o.path(CLEAR, -1.0, 40.0),
            Body::lost("the opening for a connector"),
        );
        one.insert("cut".into(), Dynamic::from(moved(&cut, p)?));
        openings.push(one.into());
    }
    put("openings", openings.into());
    Ok(out)
}
/// Room on each side of a connector in its opening.
const CLEAR: f64 = 0.4;

fn pose(p: Array, r: Option<Array>) -> Res<Pose> {
    let p = point(&p)?;
    let r = match r {
        Some(r) => point(&r)?,
        None => HERE,
    };
    Ok(Pose {
        from: handed(),
        at: [p.x, p.y, p.z],
        turn: [r.x, r.y, r.z],
        ..Pose::default()
    })
}

pub(super) fn add(e: &mut Engine, state: &Arc<Mutex<State>>) {
    e.register_fn("board", || map(&*made()?, &Pose::default()));
    e.register_fn("board", |p: Array| map(&*made()?, &pose(p, None)?));
    e.register_fn("board", |p: Array, r: Array| {
        map(&*made()?, &pose(p, Some(r))?)
    });
    let st = state.clone();
    let stand = move |mut p: Pose| -> Res<Map> {
        let m = made()?;
        for n in &m.built.notes {
            note(n.clone());
        }
        let out = map(&m, &p)?;
        let mut st = st.lock().unwrap();
        if st.extra.placed.is_some() {
            return err(
                "place_board() can stand in a script once; board() gives the solids as often as you like",
            );
        }
        // A name of its own, so the checks never take a part of the case for one of the board.
        let own = |st: &mut State, name: &str, color: &str, s: Solid| -> Res<String> {
            let mut free = name.to_string();
            let mut n = 2;
            while st.parts.iter().any(|q| q.0 == free) {
                free = format!("{name} ({n})");
                n += 1;
            }
            st.parts.push((free.clone(), parse_color(color)?, s));
            st.aids.push(free.clone());
            Ok(free)
        };
        p.board = own(&mut st, "Circuit board", "#2c6e49", moved(&m.board, &p)?)?;
        st.made
            .push((p.board.clone(), "G10 / FR-4 glass epoxy".into()));
        for (c, s) in m.built.comps.iter().zip(&m.comps) {
            let color = c.pieces.first().map_or("#2b2c30", |q| q.color);
            let name = own(&mut st, &c.name, color, moved(s, &p)?)?;
            p.parts.push((c.part, name));
        }
        if !p.parts.is_empty() {
            let mut parts = vec![p.board.clone()];
            parts.extend(p.parts.iter().map(|q| q.1.clone()));
            st.extra.kept.groups.push(words::Group {
                name: "Board with its parts".into(),
                parts,
            });
        }
        st.extra.placed = Some(p);
        Ok(out)
    };
    let one = stand.clone();
    e.register_fn("place_board", move || {
        one(Pose {
            from: handed(),
            ..Pose::default()
        })
    });
    let one = stand.clone();
    e.register_fn("place_board", move |p: Array| one(pose(p, None)?));
    e.register_fn("place_board", move |p: Array, r: Array| {
        stand(pose(p, Some(r))?)
    });
}
