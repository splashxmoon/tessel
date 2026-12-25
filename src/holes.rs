//! Holes and threads from a list of real sizes: the metric ones beyond what
//! the kit keeps, the inch ones, tapped holes and threads on a round face.
//! A thread is either cut for real, or only marked: the hole is the tap drill
//! and the drawing of the part shows where the thread goes.
use super::*;
use crate::faces::{heal, reshape::Form};

/// What one size of screw needs, in millimetres.
#[derive(Clone, Copy, Debug)]
struct Size {
    name: &'static str,
    d: f64,
    pitch: f64,
    close: f64,
    clear: f64,
    tap: f64,
    /// Socket head: diameter and height.
    head: [f64; 2],
    /// Countersunk head, sharp edge to sharp edge; 0 where none is made.
    sunk: f64,
    /// The angle across that head.
    lean: f64,
}
const IN: f64 = 25.4;
/// Sizes in thousandths of an inch as the tables print them, but the pitch in threads per inch.
#[allow(clippy::too_many_arguments)]
const fn inch(
    name: &'static str,
    d: f64,
    tpi: f64,
    close: f64,
    clear: f64,
    tap: f64,
    head: f64,
    sunk: f64,
) -> Size {
    Size {
        name,
        d: d * IN,
        pitch: IN / tpi,
        close: close * IN,
        clear: clear * IN,
        tap: tap * IN,
        head: [head * IN, d * IN],
        sunk: sunk * IN,
        lean: 82.0,
    }
}
#[allow(clippy::too_many_arguments)]
const fn mm(
    name: &'static str,
    d: f64,
    pitch: f64,
    close: f64,
    clear: f64,
    tap: f64,
    head: [f64; 2],
    sunk: f64,
) -> Size {
    Size {
        name,
        d,
        pitch,
        close,
        clear,
        tap,
        head,
        sunk,
        lean: 90.0,
    }
}
/// Metric: clearance ISO 273 (fine, medium), socket heads ISO 4762,
/// countersunk heads ISO 10642, tap drill = size less pitch (ISO 2306).
/// Inch: clearance ASME B18.2.8 (close, normal), socket heads and 82 degree
/// flat heads ASME B18.3, tap drills for about 75 % thread (Machinery's Handbook).
#[rustfmt::skip]
const MORE: [Size; 18] = [
    mm("M1.6", 1.6, 0.35, 1.7, 1.8, 1.25, [3.0, 1.6], 0.0),
    mm("M14", 14.0, 2.0, 15.0, 15.5, 12.0, [21.0, 14.0], 30.8),
    mm("M16", 16.0, 2.0, 17.0, 17.5, 14.0, [24.0, 16.0], 33.6),
    mm("M20", 20.0, 2.5, 21.0, 22.0, 17.5, [30.0, 20.0], 40.32),
    mm("M24", 24.0, 3.0, 25.0, 26.0, 21.0, [36.0, 24.0], 0.0),
    inch("#4-40", 0.112, 40.0, 0.120, 0.128, 0.0890, 0.183, 0.255),
    inch("#6-32", 0.138, 32.0, 0.154, 0.170, 0.1065, 0.226, 0.307),
    inch("#8-32", 0.164, 32.0, 0.180, 0.196, 0.1360, 0.270, 0.359),
    inch("#10-24", 0.190, 24.0, 0.206, 0.221, 0.1495, 0.312, 0.411),
    inch("#10-32", 0.190, 32.0, 0.206, 0.221, 0.1590, 0.312, 0.411),
    inch("1/4-20", 0.25, 20.0, 0.266, 0.281, 0.2010, 0.375, 0.531),
    inch("1/4-28", 0.25, 28.0, 0.266, 0.281, 0.2130, 0.375, 0.531),
    inch("5/16-18", 0.3125, 18.0, 0.328, 0.344, 0.2570, 0.469, 0.656),
    inch("5/16-24", 0.3125, 24.0, 0.328, 0.344, 0.2720, 0.469, 0.656),
    inch("3/8-16", 0.375, 16.0, 0.391, 0.406, 0.3125, 0.562, 0.781),
    inch("3/8-24", 0.375, 24.0, 0.391, 0.406, 0.3320, 0.562, 0.781),
    inch("1/2-13", 0.5, 13.0, 0.531, 0.562, 0.4219, 0.750, 0.938),
    inch("1/2-20", 0.5, 20.0, 0.531, 0.562, 0.4531, 0.750, 0.938),
];
/// The sizes the kit keeps itself.
const KIT: [&str; 9] = ["M2", "M2.5", "M3", "M4", "M5", "M6", "M8", "M10", "M12"];

fn more(name: &str) -> Option<&'static Size> {
    let bare: String = name
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '"')
        .collect::<String>()
        .to_uppercase();
    let bare = bare
        .trim_end_matches("UNC")
        .trim_end_matches("UNF")
        .to_string();
    MORE.iter().find(|s| s.name == bare)
}
fn unknown<T>(name: &str) -> Res<T> {
    let all: Vec<&str> = MORE.iter().map(|s| s.name).collect();
    err(format!(
        "\"{name}\" is not a size kept here: {}, {}. A fine thread is written \"M8x1\"",
        KIT.join(", "),
        all.join(", ")
    ))
}

/// Diameter, pitch and tap drill of a thread. "M8x1" is M8 with that pitch.
fn thread_of(name: &str) -> Res<[f64; 3]> {
    if let Some(s) = more(name) {
        return Ok([s.d, s.pitch, s.tap]);
    }
    if let Some((size, pitch)) = name.split_once(['x', 'X']) {
        let (Ok([d, usual, _]), Ok(p)) = (thread_of(size), pitch.trim().parse::<f64>()) else {
            return unknown(name);
        };
        if !(p > 0.0 && p <= usual) {
            return err(format!(
                "a pitch of {pitch} mm does not go with {size}; its usual pitch is {} mm and a fine one is smaller",
                short(usual)
            ));
        }
        return Ok([d, p, d - p]);
    }
    kit::threaded(name).or_else(|_| unknown(name))
}

/// The cutter for a size the kit does not keep; nothing for one it does.
pub(in crate::script) fn screw_cut(
    name: &str,
    kind: &str,
    depth: f64,
    room: f64,
) -> Option<Res<Manifold>> {
    let s = more(name)?;
    let rod = |d: f64, from: f64| {
        Manifold::cylinder(room - from, d / 2.0, d / 2.0, facets(d / 2.0))
            .translate(Vec3::new(0.0, 0.0, from))
    };
    let two = |a: Manifold, b: Manifold| a.boolean(&b, OpType::Add);
    Some(match kind {
        "clear" => Ok(rod(s.clear, -depth)),
        "close" => Ok(rod(s.close, -depth)),
        "thread" => Ok(rod(s.tap, -depth)),
        // A little less than the screw, so that it cuts its own way in plastic.
        "tap" if s.d <= 5.0 => Ok(rod((s.d * 8.6).round() / 10.0, -depth)),
        "tap" => err(format!(
            "{name} is too big to cut its own thread in plastic: use .tapped() or a nut"
        )),
        "insert" => err(format!("there is no usual insert size for {name}")),
        "cap" => Ok(two(
            rod(s.clear, -depth),
            rod(s.head[0] + 0.6, -s.head[1] - 0.4),
        )),
        "countersunk" if s.sunk == 0.0 => err(format!(
            "no countersunk screw is made in {name}; use \"cap\" or \"clear\""
        )),
        "countersunk" => {
            let (r, w) = (s.clear / 2.0, s.sunk / 2.0 + 0.1);
            let h = (w - r) / (s.lean / 2.0).to_radians().tan();
            let cone = Manifold::cylinder(h, r, w, facets(w)).translate(Vec3::new(0.0, 0.0, -h));
            Ok(two(two(rod(s.clear, -depth), cone), rod(2.0 * w, 0.0)))
        }
        _ => err(format!(
            "\"{kind}\" is not a kind of screw hole: clear, close, cap, countersunk, tap or thread"
        )),
    })
}

/// A thread as the view marks it.
#[derive(Clone, Debug, Serialize)]
pub struct Thread {
    pub name: String,
    /// The part it is in, counted from 0.
    pub part: usize,
    /// The middle of its mouth, and the way out of it.
    pub p: [f64; 3],
    pub n: [f64; 3],
    pub d: f64,
    pub pitch: f64,
    pub depth: f64,
    /// Inside a hole, rather than on a rod.
    pub hole: bool,
    /// Cut for real, rather than only marked.
    pub real: bool,
    /// The radius of the wall it is on.
    #[serde(skip)]
    wall: f64,
}
/// Marks from here down are threads, not pieces of the script.
const FIRST: i64 = -1000;

/// Remembers a thread on a solid. It rides along as an empty piece, so that it
/// goes wherever the solid is moved and turned.
fn marked(mut s: Solid, state: &Mutex<State>, t: Thread) -> Solid {
    let mut st = state.lock().unwrap();
    let (n, p) = (t.n, t.p);
    let [x, y, z] = heal::frame(Vec3::new(n[0], n[1], n[2]));
    Arc::make_mut(&mut s.1).push(Piece {
        id: FIRST - st.extra.marks.len() as i64,
        within: None,
        cut: false,
        shape: Arc::new(Manifold::empty()),
        lin: [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]],
        at: p,
    });
    st.extra.marks.push(t);
    s
}

/// The threads that are still there when the script is done, where they ended up.
pub(super) fn standing(st: &State) -> Vec<Thread> {
    let mut out = Vec::new();
    for (part, (_, _, s)) in st.parts.iter().enumerate() {
        for q in s.1.iter().filter(|q| q.id <= FIRST) {
            let Some(t) = usize::try_from(FIRST - q.id)
                .ok()
                .and_then(|i| st.extra.marks.get(i))
            else {
                continue;
            };
            let col = |c: usize| Vec3::new(q.lin[0][c], q.lin[1][c], q.lin[2][c]);
            // Made larger or smaller it is no longer that size of thread.
            if (0..3).any(|c| (size(col(c)) - 1.0).abs() > 1e-6) {
                continue;
            }
            let (p, n) = (Vec3::new(q.at[0], q.at[1], q.at[2]), col(2));
            // Is there still a wall round it, somewhere along its way?
            let held = [0.5, 0.2, 0.8].iter().any(|k| {
                let mid = p - n * (t.depth * k);
                [col(0), col(1), col(0) * -1.0].iter().any(|way| {
                    let far = mid + *way * (t.d * 2.0);
                    (s.0.ray_cast(mid, far).first())
                        .is_some_and(|h| (h.distance * t.d * 2.0 - t.wall).abs() < t.pitch)
                })
            });
            if held {
                out.push(Thread {
                    part,
                    p: [p.x, p.y, p.z],
                    n: [n.x, n.y, n.z],
                    ..t.clone()
                });
            }
        }
    }
    out
}

/// How far down solid material goes from a face, where a hole of radius `r` is to be.
fn through(m: &Manifold, p: Vec3, n: Vec3, r: f64) -> f64 {
    let seen = heal::laid(m, p, n);
    let b = seen.bounding_box();
    let deep = -b.min.z + 1.0;
    let rod = Manifold::cylinder(deep + r, r, r, 24).translate(Vec3::new(0.0, 0.0, -deep));
    seen.boolean(&rod, OpType::Intersect)
        .decompose()
        .iter()
        .map(Manifold::bounding_box)
        .max_by(|a, b| a.max.z.total_cmp(&b.max.z))
        .map_or(deep, |b| -b.min.z)
}
fn real(how: &str) -> Res<bool> {
    match how {
        "real" => Ok(true),
        "shown" => Ok(false),
        _ => err(format!(
            "a thread is \"shown\" (marked, and cut with a tap later) or \"real\" (modelled, for printing), not \"{how}\""
        )),
    }
}
/// What a real thread takes out of a hole, mouth at z = 0, going down.
fn cutter(d: f64, pitch: f64, deep: f64, past: f64) -> Res<Manifold> {
    let t = kit::thread(d, pitch, deep + past, 0.4, true)?;
    let r = d / 2.0 + 0.2;
    let mouth = Manifold::cylinder(1.0, r, r, facets(r));
    Ok(t.0
        .translate(Vec3::new(0.0, 0.0, -deep - past))
        .boolean(&mouth, OpType::Add))
}

fn tapped(
    s: Solid,
    state: &Mutex<State>,
    at: Array,
    n: &Array,
    name: &str,
    depth: f64,
    how: &str,
) -> Res<Solid> {
    let (all, n, cut) = (
        points(at)?,
        direction(n, "the way a face looks")?,
        real(how)?,
    );
    let [d, pitch, tap] = thread_of(name)?;
    if depth < 0.0 {
        return err("the depth of a thread cannot be below zero; 0 goes right through");
    }
    let mut out = s.clone();
    let mut marks = Vec::new();
    let mut bits = Vec::new();
    for p in all {
        told(faces::on_face(&s.0, p, n))?;
        let whole = through(&s.0, p, n, tap / 2.0);
        let deep = if depth > 0.0 { depth.min(whole) } else { whole };
        let open = depth == 0.0 || depth >= whole;
        let past = if open { 1.0 } else { 0.0 };
        let r = tap / 2.0;
        let mut bit = Manifold::cylinder(deep + past + 1.0, r, r, facets(r)).translate(Vec3::new(
            0.0,
            0.0,
            -deep - past,
        ));
        if cut {
            bit = bit.boolean(&cutter(d, pitch, deep, past)?, OpType::Add);
        }
        bits.push(faces::stand(&bit, p, n));
        marks.push(Thread {
            name: name.trim().into(),
            part: 0,
            p: [p.x, p.y, p.z],
            n: [n.x, n.y, n.z],
            d,
            pitch,
            depth: deep,
            hole: true,
            real: cut,
            wall: r,
        });
    }
    if bits.is_empty() {
        return err("a tapped hole needs a place");
    }
    out = out.keeps(s.0.boolean(
        &Manifold::batch_boolean(&bits, OpType::Add),
        OpType::Subtract,
    ))?;
    if out.0.is_empty() {
        return err("that hole takes the whole shape away");
    }
    Ok(marks.into_iter().fold(out, |s, t| marked(s, state, t)))
}

/// The sizes that would go on a face of that radius.
fn fitting(r: f64, hole: bool) -> Vec<&'static str> {
    KIT.into_iter()
        .chain(MORE.iter().map(|s| s.name))
        .filter(|n| thread_of(n).is_ok_and(|t| goes(r, hole, t)))
        .collect()
}
fn goes(r: f64, hole: bool, [d, pitch, tap]: [f64; 3]) -> bool {
    if hole {
        // From a hair under the tap drill to where hardly any thread is left.
        2.0 * r >= tap - 0.15 * pitch - 0.02 && 2.0 * r <= tap + 0.35 * pitch
    } else {
        (2.0 * r - d).abs() <= 0.25 * pitch
    }
}
fn thread_face(
    s: Solid,
    state: &Mutex<State>,
    p: &Array,
    n: &Array,
    name: &str,
    length: f64,
    how: &str,
) -> Res<Solid> {
    let (p, n, cut) = (point(p)?, direction(n, "the way a face looks")?, real(how)?);
    let t = thread_of(name)?;
    let [d, pitch, tap] = t;
    let (form, lo, hi) = told(heal::run_of(&s.0, p, n))?;
    let Form::Round {
        p: on,
        axis,
        r,
        hole,
        cone: false,
    } = form
    else {
        return err(
            "a thread goes on a round face: the wall of a hole or the side of a rod. For a new hole in a flat face use .tapped()",
        );
    };
    if !goes(r, hole, t) {
        let fit = fitting(r, hole);
        let what = if hole { "hole" } else { "rod" };
        return err(format!(
            "{name} does not go on a {what} {} mm across: it takes {} mm. {}",
            short(2.0 * r),
            short(if hole { tap } else { d }),
            if fit.is_empty() {
                format!("No kept size fits this {what}; change its radius with .push_face()")
            } else {
                format!("What fits is {}", fit.join(", "))
            }
        ));
    }
    let long = hi - lo;
    if length < 0.0 {
        return err("the length of a thread cannot be below zero; 0 is the whole face");
    }
    if length > long + 0.01 {
        return err(format!(
            "that face is {} mm long, so a thread of {} mm does not fit; 0 is the whole face",
            short(long),
            short(length)
        ));
    }
    let deep = if length > 0.0 { length.min(long) } else { long };
    let (mouth, out) = if lo.abs() < hi.abs() {
        (on + axis * lo, axis * -1.0)
    } else {
        (on + axis * hi, axis)
    };
    let made = if !cut {
        s.clone()
    } else {
        let bit = if hole {
            // Only what is beside the hole: its floor and what lies past its mouth stay.
            let keep = Manifold::cylinder(deep, d, d, 32).translate(Vec3::new(0.0, 0.0, -deep));
            cutter(d, pitch, deep, 0.0)?.boolean(&keep, OpType::Intersect)
        } else {
            let rod = kit::thread(d, pitch, deep, 0.0, false)?
                .0
                .translate(Vec3::new(0.0, 0.0, -deep));
            let far = r.max(d / 2.0) + 0.05;
            Manifold::cylinder(deep, far, far, facets(far))
                .translate(Vec3::new(0.0, 0.0, -deep))
                .boolean(&rod, OpType::Subtract)
        };
        s.keeps(s.0.boolean(&faces::stand(&bit, mouth, out), OpType::Subtract))?
    };
    Ok(marked(
        made,
        state,
        Thread {
            name: name.trim().into(),
            part: 0,
            p: [mouth.x, mouth.y, mouth.z],
            n: [out.x, out.y, out.z],
            d,
            pitch,
            depth: deep,
            hole,
            real: cut,
            wall: r,
        },
    ))
}

pub(super) fn add(e: &mut Engine, state: &Arc<Mutex<State>>) {
    let st = state.clone();
    e.register_fn("tapped", move |s: Solid, p: Array, n: Array, name: &str| {
        tapped(s, &st, p, &n, name, 0.0, "shown")
    });
    let st = state.clone();
    e.register_fn(
        "tapped",
        move |s: Solid, p: Array, n: Array, name: &str, depth: Dynamic| {
            tapped(s, &st, p, &n, name, num(&depth)?, "shown")
        },
    );
    let st = state.clone();
    e.register_fn(
        "tapped",
        move |s: Solid, p: Array, n: Array, name: &str, depth: Dynamic, how: &str| {
            tapped(s, &st, p, &n, name, num(&depth)?, how)
        },
    );
    let st = state.clone();
    e.register_fn(
        "thread_face",
        move |s: Solid, p: Array, n: Array, name: &str| {
            thread_face(s, &st, &p, &n, name, 0.0, "shown")
        },
    );
    let st = state.clone();
    e.register_fn(
        "thread_face",
        move |s: Solid, p: Array, n: Array, name: &str, long: Dynamic| {
            thread_face(s, &st, &p, &n, name, num(&long)?, "shown")
        },
    );
    let st = state.clone();
    e.register_fn(
        "thread_face",
        move |s: Solid, p: Array, n: Array, name: &str, long: Dynamic, how: &str| {
            thread_face(s, &st, &p, &n, name, num(&long)?, how)
        },
    );
}
