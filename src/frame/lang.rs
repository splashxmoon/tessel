//! Frames in the script language.
use super::sheeted::{Ask, pick};
use super::*;
use crate::frame::{Frame, Joint, Profile, find};
use crate::sheet::Kept;
use rhai::Map;

const JOINTS: [(&str, Joint); 4] = [
    ("mitre", Joint::Mitre),
    ("butt", Joint::Butt),
    ("cope", Joint::Cope),
    ("none", Joint::Open),
];

fn made(f: Frame) -> Res<Solid> {
    let out = solid(told(f.solid())?)?;
    kept::keep(&out.0, Kept::Frame(Arc::new(f)));
    Ok(out)
}
fn frame_of(s: &Solid, what: &str) -> Res<Frame> {
    match kept::find(&s.0) {
        Some(Kept::Frame(f)) if f.drilled => err(format!(
            "{what} comes before holes and other cuts: the frame is made anew, and they would be lost"
        )),
        Some(Kept::Frame(f)) => Ok((*f).clone()),
        _ => err(format!(
            "{what} works on a frame made with frame(). Joining another solid on makes it an ordinary one: do that last, or give it a part() of its own"
        )),
    }
}
fn at(l: &Array) -> Res<[f64; 3]> {
    let p = point(l)?;
    Ok([p.x, p.y, p.z])
}
/// One line, a list of points; or several.
fn lines(l: Array) -> Res<Vec<Vec<[f64; 3]>>> {
    let is_point = |d: &Dynamic| {
        d.clone()
            .try_cast::<Array>()
            .is_some_and(|p| p.first().is_some_and(|v| num(v).is_ok()))
    };
    let one = |l: Array| -> Res<Vec<[f64; 3]>> {
        l.into_iter()
            .map(|p| match p.try_cast::<Array>() {
                Some(p) => at(&p),
                None => err("a line of a frame is a list of points, [[x, y, z], ...]"),
            })
            .collect()
    };
    if l.is_empty() {
        return err("a frame needs at least one line, [[x, y, z], [x, y, z]]");
    }
    if l.iter().all(is_point) {
        return Ok(vec![one(l)?]);
    }
    l.into_iter()
        .map(|d| match d.try_cast::<Array>() {
            Some(l) => one(l),
            None => err("the lines of a frame are lists of points, [[x, y, z], ...]"),
        })
        .collect()
}

fn add_lines(mut f: Frame, name: &str, l: Array, m: Map) -> Res<Solid> {
    let first = f.members.is_empty();
    let a = Ask::new(
        m,
        if first {
            "joint gap turn"
        } else {
            "turn between"
        },
    )?;
    let p: Arc<Profile> = Arc::new(told(find(name))?);
    if first {
        f.joint = a.word("joint", &JOINTS)?;
        f.gap = a.num("gap")?.unwrap_or(0.0);
        if !(0.0..=20.0).contains(&f.gap) {
            return err("the gap for a weld is 0 to 20 mm");
        }
    }
    let turn = a.num("turn")?.unwrap_or(0.0);
    let between = if first {
        None
    } else {
        a.word("between", &[("square", true), ("points", false)])?
    };
    for mut l in lines(l)? {
        if let (Some(square), [p, q]) = (between, &l[..]) {
            l = told(f.between(*p, *q, square))?.to_vec();
        }
        told(f.line(&p, &l, turn))?;
    }
    made(f)
}

pub(super) fn add(e: &mut Engine) {
    e.register_fn("frame", |p: &str, l: Array| {
        add_lines(Frame::new(), p, l, Map::new())
    });
    e.register_fn("frame", |p: &str, l: Array, m: Map| {
        add_lines(Frame::new(), p, l, m)
    });
    e.register_fn("bars", |s: Solid, p: &str, l: Array| {
        add_lines(frame_of(&s, "bars()")?, p, l, Map::new())
    });
    e.register_fn("bars", |s: Solid, p: &str, l: Array, m: Map| {
        add_lines(frame_of(&s, "bars()")?, p, l, m)
    });
    let joint = |s: Solid, p: Array, k: &str, first: Option<Array>| -> Res<Solid> {
        let mut f = frame_of(&s, "joint()")?;
        let k = pick(&k.into(), "a joint", &JOINTS)?;
        let n = told(f.node_at(at(&p)?))?;
        let first = first.map(|q| at(&q)).transpose()?;
        if let Some(q) = first {
            told(f.bar_at(q))?;
        }
        f.joints.push((n, k, first));
        made(f)
    };
    e.register_fn("joint", move |s: Solid, p: Array, k: &str| {
        joint(s, p, k, None)
    });
    e.register_fn("joint", move |s: Solid, p: Array, k: &str, q: Array| {
        joint(s, p, k, Some(q))
    });
    e.register_fn("turned", |s: Solid, p: Array, by: Dynamic| {
        let mut f = frame_of(&s, "turned()")?;
        told(f.turn(at(&p)?, num(&by)?))?;
        made(f)
    });
    e.register_fn("gusset", |s: Solid, p: Array, leg: Dynamic, t: Dynamic| {
        let mut f = frame_of(&s, "gusset()")?;
        let n = told(f.node_at(at(&p)?))?;
        f.gussets.push((
            n,
            pos(&leg, "the side of a gusset")?,
            pos(&t, "the thickness of a gusset")?,
        ));
        made(f)
    });
    e.register_fn("caps", |s: Solid, t: Dynamic| {
        let mut f = frame_of(&s, "caps()")?;
        f.caps = Some(pos(&t, "the thickness of a cap")?);
        made(f)
    });
}
