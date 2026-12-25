//! Sheet metal in the script language.
use super::*;
use crate::sheet::bend::{Gives, Rule};
use crate::sheet::{Corner, Edge, Hem, Kept, Place, Relief, Sheet, kept};
use rhai::Map;

pub(super) fn made(s: Sheet) -> Res<Solid> {
    let out = solid(told(s.solid(1.0))?)?;
    kept::keep(&out.0, Kept::Sheet(Arc::new(s)));
    Ok(out)
}
fn sheet_of(s: &Solid, what: &str) -> Res<Sheet> {
    match kept::find(&s.0) {
        Some(Kept::Sheet(s)) => Ok((*s).clone()),
        _ => err(format!(
            "{what} works on sheet metal made with sheet_metal() or as_sheet(). Joining something on, or changing its thickness, makes it an ordinary solid: do that last"
        )),
    }
}
fn arr3(l: &Array) -> Res<[f64; 3]> {
    let p = point(l)?;
    Ok([p.x, p.y, p.z])
}
/// Settings by name. A name nobody knows is a mistake, not a setting.
pub(super) struct Ask(Map, &'static str);
impl Ask {
    pub(super) fn new(m: Map, names: &'static str) -> Res<Ask> {
        for k in m.keys() {
            if !names.split(' ').any(|n| n == k.as_str()) {
                return err(format!(
                    "there is no setting \"{k}\" here; there are {}",
                    names.replace(' ', ", ")
                ));
            }
        }
        Ok(Ask(m, names))
    }
    pub(super) fn get(&self, k: &str) -> Option<&Dynamic> {
        debug_assert!(self.1.split(' ').any(|n| n == k));
        self.0.get(k)
    }
    pub(super) fn num(&self, k: &str) -> Res<Option<f64>> {
        self.get(k).map(num).transpose()
    }
    pub(super) fn word<T: Copy>(&self, k: &str, of: &[(&str, T)]) -> Res<Option<T>> {
        let Some(d) = self.get(k) else {
            return Ok(None);
        };
        pick(d, k, of).map(Some)
    }
}
pub(super) fn pick<T: Copy>(d: &Dynamic, k: &str, of: &[(&str, T)]) -> Res<T> {
    let w = d.clone().into_string().unwrap_or_default();
    match of.iter().find(|o| o.0 == w) {
        Some(o) => Ok(o.1),
        None => err(format!(
            "{k} is {}",
            of.iter()
                .map(|o| format!("\"{}\"", o.0))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn rows(d: &Dynamic) -> Res<Vec<[f64; 3]>> {
    let l = d.clone().try_cast::<Array>().unwrap_or_default();
    let l: Vec<[f64; 3]> = (l.into_iter())
        .map(|r| {
            let r = r.try_cast::<Array>().unwrap_or_default();
            match &r[..] {
                [r, a, v] => Ok([pos(r, "a radius").or_else(|_| num(r))?, num(a)?, num(v)?]),
                _ => err("a row of a bend table is [inside radius, angle, value]"),
            }
        })
        .collect::<Res<_>>()?;
    if l.is_empty() {
        return err("a bend table is a list of rows, [[inside radius, angle, value], ...]");
    }
    Ok(l)
}

/// What a part of sheet metal is set to, over what it is by itself.
fn set(s: &mut Sheet, m: Map) -> Res<()> {
    let a = Ask::new(m, "radius k rule deductions allowances relief corner gap")?;
    if let Some(r) = a.num("radius")? {
        if r < 0.0 {
            return err("an inside radius can't be below zero");
        }
        s.radius = r;
    }
    let ways = ["k", "rule", "deductions", "allowances"];
    if ways.iter().filter(|w| a.get(w).is_some()).count() > 1 {
        return err(
            "give one of k, rule, deductions or allowances: a part has one way to work out its bends",
        );
    }
    if let Some(k) = a.num("k")? {
        if !(0.0..=0.5).contains(&k) {
            return err("a K factor lies between 0, the inside of the sheet, and 0.5, its middle");
        }
        s.rule = Rule::K(k);
    }
    if a.word("rule", &[("DIN 6935", ())])?.is_some() {
        s.rule = Rule::Din;
    }
    if let Some(d) = a.get("deductions") {
        s.rule = Rule::Table(Gives::Deduction, rows(d)?);
    }
    if let Some(d) = a.get("allowances") {
        s.rule = Rule::Table(Gives::Allowance, rows(d)?);
    }
    let l = [
        ("square", Relief::Square),
        ("round", Relief::Round),
        ("tear", Relief::Tear),
    ];
    s.relief = a.word("relief", &l)?.unwrap_or(s.relief);
    let l = [
        ("closed", Corner::Closed),
        ("overlap", Corner::Overlap),
        ("open", Corner::Open),
    ];
    s.corner = a.word("corner", &l)?.unwrap_or(s.corner);
    if let Some(g) = a.num("gap")? {
        if g < 0.0 {
            return err("a gap can't be below zero");
        }
        s.gap = g;
    }
    Ok(())
}

fn base(outline: &Sketch, t: &Dynamic, m: Map) -> Res<Solid> {
    let t = pos(t, "the thickness")?;
    let mut s = told(Sheet::new((*outline.0).clone(), t, t))?;
    set(&mut s, m)?;
    let flat = made(s)?;
    drawn::stood(outline, flat)
}

fn flange(s: Solid, p: Array, high: Dynamic, m: Map) -> Res<Solid> {
    let mut sh = sheet_of(&s, "flange()")?;
    let a = Ask::new(m, "angle radius at inset width outline")?;
    let mut how = Edge {
        angle: a.num("angle")?.unwrap_or(90.0),
        radius: a.num("radius")?,
        width: a.num("width")?,
        ..Edge::default()
    };
    let l = [
        ("inside", Place::Inside),
        ("outside", Place::Outside),
        ("bend", Place::Bend),
    ];
    how.place = a.word("at", &l)?.unwrap_or(how.place);
    if let Some(i) = a.get("inset") {
        how.inset = match i.clone().try_cast::<Array>() {
            Some(l) if l.len() == 2 => [num(&l[0])?, num(&l[1])?],
            Some(_) => return err("inset is one number, or [at one end, at the other]"),
            None => [num(i)?; 2],
        };
    }
    if let Some(o) = a.get("outline") {
        match o.clone().try_cast::<Sketch>() {
            Some(o) => how.outline = Some((*o.0).clone()),
            None => return err("the outline of a flange is a sketch"),
        }
    }
    told(sh.flange(arr3(&p)?, pos(&high, "the height of a flange")?, &how))?;
    made(sh)
}

type Fold = (f64, Option<f64>, Option<[f64; 3]>);
fn folding(m: Map, angle: f64) -> Res<Fold> {
    let a = Ask::new(m, "angle radius moves")?;
    let moves = a.get("moves").map(|d| {
        let l = d.clone().try_cast::<Array>().unwrap_or_default();
        arr3(&l)
    });
    Ok((
        a.num("angle")?.unwrap_or(angle),
        a.num("radius")?,
        moves.transpose()?,
    ))
}

pub(super) fn add(e: &mut Engine) {
    e.register_fn("sheet_metal", |o: Sketch, t: Dynamic| {
        base(&o, &t, Map::new())
    });
    e.register_fn("sheet_metal", |o: Sketch, t: Dynamic, m: Map| {
        base(&o, &t, m)
    });
    for with in [false, true] {
        let f = |s: Solid, m: Map| -> Res<Solid> {
            // How its bends are worked out has to be known before it is laid flat.
            let like = told(Sheet::new(CrossSection::square(1.0), 1.0, f64::NAN))?;
            let mut like = Sheet {
                gap: f64::NAN,
                ..like
            };
            set(&mut like, m)?;
            let (sh, notes) = told(crate::making::as_sheet(&s.0, &like))?;
            notes.into_iter().for_each(note);
            made(sh)
        };
        if with {
            e.register_fn("as_sheet", f);
        } else {
            e.register_fn("as_sheet", move |s: Solid| f(s, Map::new()));
        }
    }
    e.register_fn("flange", |s: Solid, p: Array, h: Dynamic| {
        flange(s, p, h, Map::new())
    });
    e.register_fn("flange", |s: Solid, p: Array, h: Dynamic, a: f64| {
        flange(s, p, h, Map::from([("angle".into(), a.into())]))
    });
    e.register_fn("flange", |s: Solid, p: Array, h: Dynamic, a: i64| {
        flange(s, p, h, Map::from([("angle".into(), a.into())]))
    });
    e.register_fn("flange", flange);

    let hem = |s: Solid, p: Array, long: Dynamic, kind: &str, open: Option<Dynamic>| {
        let mut sh = sheet_of(&s, "hem()")?;
        let l = [
            ("closed", Hem::Closed),
            ("open", Hem::Open),
            ("teardrop", Hem::Teardrop),
            ("rolled", Hem::Rolled),
        ];
        let kind = pick(&kind.into(), "a hem", &l)?;
        let open = match open {
            Some(o) => pos(&o, "the opening of a hem")?,
            None if kind == Hem::Open => sh.t,
            None => 2.0 * sh.t,
        };
        told(sh.hem(arr3(&p)?, pos(&long, "the length of a hem")?, kind, open))?;
        made(sh)
    };
    e.register_fn("hem", move |s: Solid, p: Array, l: Dynamic| {
        hem(s, p, l, "closed", None)
    });
    e.register_fn("hem", move |s: Solid, p: Array, l: Dynamic, k: &str| {
        hem(s, p, l, k, None)
    });
    e.register_fn(
        "hem",
        move |s: Solid, p: Array, l: Dynamic, k: &str, o: Dynamic| hem(s, p, l, k, Some(o)),
    );

    let fold = |s: Solid, p: Array, q: Array, m: Map| {
        let mut sh = sheet_of(&s, "fold()")?;
        let (a, r, w) = folding(m, 90.0)?;
        told(sh.fold(arr3(&p)?, arr3(&q)?, a, r, w))?;
        made(sh)
    };
    e.register_fn("fold", move |s: Solid, p: Array, q: Array, a: Dynamic| {
        let m = match a.clone().try_cast::<Map>() {
            Some(m) => m,
            None => Map::from([("angle".into(), num(&a)?.into())]),
        };
        fold(s, p, q, m)
    });
    let jog = |s: Solid, p: Array, q: Array, h: Dynamic, m: Map| {
        let mut sh = sheet_of(&s, "jog()")?;
        let given = m.contains_key("angle");
        let (a, r, w) = folding(m, 90.0)?;
        let a = given.then_some(a);
        told(sh.jog(arr3(&p)?, arr3(&q)?, num(&h)?, a, r, w))?;
        made(sh)
    };
    e.register_fn("jog", move |s: Solid, p: Array, q: Array, h: Dynamic| {
        jog(s, p, q, h, Map::new())
    });
    e.register_fn("jog", jog);

    e.register_fn("tab", |s: Solid, p: Array, w: Dynamic, out: Dynamic| {
        let mut sh = sheet_of(&s, "tab()")?;
        let (w, out) = (
            pos(&w, "the width of a tab")?,
            pos(&out, "how far a tab sticks out")?,
        );
        told(sh.tabs(arr3(&p)?, 1, w, out))?;
        made(sh)
    });
    e.register_fn(
        "tabs",
        |s: Solid, p: Array, n: Dynamic, w: Dynamic, out: Dynamic| {
            let mut sh = sheet_of(&s, "tabs()")?;
            let n = whole(&n)?;
            if !(1..=200).contains(&n) {
                return err("that takes 1 to 200 tabs");
            }
            let (w, out) = (
                pos(&w, "the width of a tab")?,
                pos(&out, "how far a tab sticks out")?,
            );
            told(sh.tabs(arr3(&p)?, n as usize, w, out))?;
            made(sh)
        },
    );
    let room = |s: Solid, other: Solid, gap: f64| {
        let mut sh = sheet_of(&s, "slots_for()")?;
        if gap < 0.0 {
            return err("the gap round a tab can't be below zero");
        }
        if sh.cut(&other.0, gap) < 1e-6 {
            return err(
                "nothing of that part passes through this sheet, so there is no slot to cut",
            );
        }
        made(sh)
    };
    e.register_fn("slots_for", move |s: Solid, o: Solid| room(s, o, 0.1));
    e.register_fn("slots_for", move |s: Solid, o: Solid, g: Dynamic| {
        room(s, o, num(&g)?)
    });

    // Laid flat, or folded part of the way: a plain solid to look at.
    e.register_fn("unfolded", |s: Solid| {
        solid(told(sheet_of(&s, "unfolded()")?.solid(0.0))?)
    });
    e.register_fn("folded", |s: Solid, k: Dynamic| {
        let k = num(&k)?;
        if !(0.0..=1.0).contains(&k) {
            return err("folded() takes 0, flat, to 1, finished");
        }
        solid(told(sheet_of(&s, "folded()")?.solid(k))?)
    });
    e.register_get("flat_width", |s: &mut Solid| -> Res<f64> {
        let f = sheet_of(s, "flat_width")?.flat();
        Ok(f.hi[0] - f.lo[0])
    });
    e.register_get("flat_depth", |s: &mut Solid| -> Res<f64> {
        let f = sheet_of(s, "flat_depth")?.flat();
        Ok(f.hi[1] - f.lo[1])
    });
}
