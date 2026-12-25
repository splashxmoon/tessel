//! Sketches in the modelling language: `sketch([line(...), horizontal(...)])`,
//! and what the app asks about them.
use super::*;
use crate::sketch::text::{self, Kept};
use crate::sketch::{self as draw, Ask, Drawing, Geo, Kind, Pull, Rule, Size, regions};
use rhai::Map;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Where a sketch lies: a point, and the way it faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    p: Vec3,
    n: Vec3,
}
/// What a drawn sketch knows beyond its outline.
#[derive(Clone, Debug)]
pub struct Drawn {
    plane: Option<Plane>,
    /// Ways left to move.
    free: i64,
}

#[derive(Clone)]
enum Item {
    Geo(Geo),
    Rule(Rule),
}
/// The last sketch a script drew, as it was written, for the app to open.
#[derive(Clone)]
struct Last {
    plane: Option<Plane>,
    items: Vec<Item>,
}
thread_local! {
    static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
    /// Only take the sketch down, without solving it.
    static LOOKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A solid made from a sketch, stood where the sketch lies.
pub(super) fn stood(s: &Sketch, m: Solid) -> Res<Solid> {
    let Some(at) = s.1.as_ref().and_then(|d| d.plane) else {
        return Ok(m);
    };
    let t = frame(at.n);
    m.place(cols(t), at.p, |m| m.transform(&matrix(cols(t), at.p)))
}
/// The same for one spun around the y of its sketch.
pub(super) fn spun(s: &Sketch, m: Solid) -> Res<Solid> {
    let Some(at) = s.1.as_ref().and_then(|d| d.plane) else {
        return Ok(m);
    };
    let [x, y, z] = frame(at.n);
    let t = cols([x, z * -1.0, y]);
    m.place(t, at.p, |m| m.transform(&matrix(t, at.p)))
}
/// An outline that lies on the plane through `p` facing `n`.
pub(super) fn lying(c: CrossSection, p: Vec3, n: Vec3) -> Sketch {
    let plane = Some(Plane { p, n: unit(n) });
    let mut s = sketch(c);
    s.1 = Some(Arc::new(Drawn { plane, free: 0 }));
    s
}
/// The place and direction of the plane a sketch lies on, if it has one.
pub(super) fn lies(s: &Sketch) -> Option<(Vec3, Vec3)> {
    let at = s.1.as_ref()?.plane?;
    Some((at.p, at.n))
}
/// The x, y and outward direction of a sketch that faces `n`.
fn frame(n: Vec3) -> [Vec3; 3] {
    [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
        .map(|(a, b, c)| faces::stand_way(n, Vec3::new(a, b, c)))
}
fn cols([x, y, z]: [Vec3; 3]) -> Turn {
    [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]]
}
fn named_plane(name: &str) -> Res<Plane> {
    let n = match name {
        "top" => (0.0, 0.0, 1.0),
        "bottom" => (0.0, 0.0, -1.0),
        "front" => (0.0, -1.0, 0.0),
        "back" => (0.0, 1.0, 0.0),
        "right" => (1.0, 0.0, 0.0),
        "left" => (-1.0, 0.0, 0.0),
        _ => {
            return err(format!(
                "sketch() knows the planes \"top\", \"bottom\", \"front\", \"back\", \"right\" and \"left\", not \"{name}\"; any other is sketch([x, y, z], [nx, ny, nz], [...])"
            ));
        }
    };
    Ok(Plane {
        p: HERE,
        n: Vec3::new(n.0, n.1, n.2),
    })
}

fn spot(d: &Array) -> Res<[f64; 2]> {
    match &d[..] {
        [x, y] => Ok([num(x)?, num(y)?]),
        _ => err("a point of a sketch is written [x, y]"),
    }
}
fn geo(id: &str, kind: Kind, pts: Vec<[f64; 2]>, r: f64) -> Item {
    Item::Geo(Geo {
        id: id.into(),
        kind,
        pts,
        r,
        guide: false,
        closed: false,
    })
}

fn make(plane: Option<Plane>, list: Array) -> Res<Sketch> {
    let mut items = Vec::new();
    for d in list {
        let name = d.type_name();
        match d.try_cast::<Item>() {
            Some(i) => items.push(i),
            None => {
                return err(format!(
                    "a sketch is a list of line(\"name\", ...), circle(\"name\", ...) and rules such as horizontal(\"name\"), not {name}"
                ));
            }
        }
    }
    let mut d = Drawing::default();
    for i in &items {
        match i {
            Item::Geo(g) => d.geos.push(g.clone()),
            Item::Rule(r) => d.rules.push(r.clone()),
        }
    }
    LAST.set(Some(Last { plane, items }));
    if LOOKING.get() {
        return Ok(sketch(CrossSection::square_vec2(Vec2::new(1.0, 1.0), true)));
    }
    let s = draw::solve(&d).or_else(|e| err(format!("in the sketch, {e}")))?;
    let say = |l: &[usize]| {
        let all: Vec<String> = l.iter().map(|i| d.rules[*i].show()).collect();
        all.join(", ")
    };
    if !s.ok {
        return err(match s.clashes.first() {
            Some(c) if c.len() > 1 => format!(
                "the sketch cannot meet all its rules. These cannot hold together: {}. Change or take out one of them",
                say(c)
            ),
            Some(c) => format!("the sketch cannot meet {}", say(c)),
            None => "the sketch cannot meet all its rules".into(),
        });
    }
    for r in &s.repeats {
        note(if r.with.is_empty() {
            format!("in a sketch, {} asks for nothing new", say(&[r.rule]))
        } else {
            format!(
                "in a sketch, {} repeats what {} already say",
                say(&[r.rule]),
                say(&r.with)
            )
        });
    }
    let a = regions::areas(&s.geos);
    if !a.closed {
        return err(if a.open.is_empty() {
            "the sketch has no outline yet: draw something that closes".into()
        } else {
            format!("the outline of the sketch is open: {}", a.gaps())
        });
    }
    if !a.open.is_empty() {
        note(format!(
            "part of a sketch is left out because it is open: {}",
            a.gaps()
        ));
    }
    let at = Drawn {
        plane,
        free: s.free as i64,
    };
    let flat = crate::exact::drawn(&s.geos);
    Ok(Sketch(Arc::new(a.shape), Some(Arc::new(at)), flat.clone()).known(flat))
}

pub(super) fn add(e: &mut Engine) {
    e.register_type_with_name::<Item>("SketchItem");
    e.register_fn("sketch", |l: Array| make(None, l));
    e.register_fn("sketch", |on: &str, l: Array| {
        make(Some(named_plane(on)?), l)
    });
    e.register_fn("sketch", |p: Array, n: Array, l: Array| -> Res<Sketch> {
        let n = point(&n)?;
        if size(n) < 1e-9 {
            return err("a sketch needs a direction to face, such as [0, 0, 1]");
        }
        make(
            Some(Plane {
                p: point(&p)?,
                n: unit(n),
            }),
            l,
        )
    });
    e.register_get("free", |s: &mut Sketch| s.1.as_ref().map_or(0, |d| d.free));

    e.register_fn("point", |id: &str, p: Array| -> Res<Item> {
        Ok(geo(id, Kind::Point, vec![spot(&p)?], 0.0))
    });
    e.register_fn("line", |id: &str, a: Array, b: Array| -> Res<Item> {
        Ok(geo(id, Kind::Line, vec![spot(&a)?, spot(&b)?], 0.0))
    });
    e.register_fn("circle", |id: &str, c: Array, r: Dynamic| -> Res<Item> {
        Ok(geo(
            id,
            Kind::Circle,
            vec![spot(&c)?],
            pos(&r, "circle radius")?,
        ))
    });
    e.register_fn(
        "arc",
        |id: &str, c: Array, a: Array, b: Array| -> Res<Item> {
            Ok(geo(
                id,
                Kind::Arc,
                vec![spot(&c)?, spot(&a)?, spot(&b)?],
                0.0,
            ))
        },
    );
    e.register_fn(
        "ellipse",
        |id: &str, c: Array, tip: Array, r: Dynamic| -> Res<Item> {
            let r = pos(&r, "the other half width of an ellipse")?;
            Ok(geo(id, Kind::Ellipse, vec![spot(&c)?, spot(&tip)?], r))
        },
    );
    e.register_fn("spline", |id: &str, l: Array| -> Res<Item> {
        let mut p = Vec::new();
        for d in l {
            match d.into_array() {
                Ok(a) => p.push(spot(&a)?),
                Err(_) => return err("spline() takes a name and a list of [x, y] points"),
            }
        }
        // Back where it began: a ring.
        let closed = p.len() > 3 && p[0] == p[p.len() - 1];
        if closed {
            p.pop();
        }
        if p.len() < 2 {
            return err("spline() needs at least two points");
        }
        let mut g = geo(id, Kind::Spline, p, 0.0);
        if let Item::Geo(g) = &mut g {
            g.closed = closed;
        }
        Ok(g)
    });
    e.register_fn("guide", |i: Item| match i {
        Item::Geo(g) => Ok(Item::Geo(Geo { guide: true, ..g })),
        Item::Rule(_) => err("guide() is for geometry"),
    });
    e.register_fn("at", |i: Item, p: Array| -> Res<Item> {
        match i {
            Item::Rule(r) => Ok(Item::Rule(Rule {
                at: Some(spot(&p)?),
                ..r
            })),
            Item::Geo(_) => err(".at() places the number of a dimension"),
        }
    });

    fn rule(ask: Ask, on: &[&str], sizes: &[&Dynamic]) -> Res<Item> {
        let sizes = sizes
            .iter()
            .map(|d| {
                Ok(Size {
                    v: num(d)?,
                    text: String::new(),
                })
            })
            .collect::<Res<_>>()?;
        Ok(Item::Rule(Rule {
            ask,
            on: on.iter().map(|n| (*n).into()).collect(),
            sizes,
            at: None,
        }))
    }
    for (ask, name) in Ask::ALL {
        e.register_fn(name, move |a: &str| rule(ask, &[a], &[]));
        e.register_fn(name, move |a: &str, b: &str| rule(ask, &[a, b], &[]));
        if ask.sized() || matches!(ask, Ask::Offset | Ask::Shifted | Ask::Turned) {
            e.register_fn(name, move |a: &str, v: Dynamic| rule(ask, &[a], &[&v]));
            e.register_fn(name, move |a: &str, b: &str, v: Dynamic| {
                rule(ask, &[a, b], &[&v])
            });
            e.register_fn(name, move |a: &str, b: &str, x: Dynamic, y: Dynamic| {
                rule(ask, &[a, b], &[&x, &y])
            });
            e.register_fn(name, move |a: &str, b: &str, c: &str, v: Dynamic| {
                rule(ask, &[a, b, c], &[&v])
            });
        } else {
            e.register_fn(name, move |a: &str, b: &str, c: &str| {
                rule(ask, &[a, b, c], &[])
            });
            e.register_fn(name, move |a: &str, b: &str, c: &str, d: &str| {
                rule(ask, &[a, b, c, d], &[])
            });
        }
    }
}

// ---- What the app asks ----

/// A drawn thing on its way to the window and back, with the words it had.
#[derive(Clone, Serialize, Deserialize)]
struct Held<T> {
    #[serde(flatten)]
    it: T,
    #[serde(default)]
    kept: Option<Kept>,
}
use serde::Serialize;

/// The names a script has set so far, kept until another script is asked about.
static SEEN: Mutex<Option<(String, Scope<'static>)>> = Mutex::new(None);

fn asking() -> Engine {
    engine(
        Arc::new(Mutex::new(State::default())),
        HashMap::new(),
        Arc::new(AtomicBool::new(false)),
    )
}
/// What `before`, the script up to a sketch, leaves to work with.
fn scope_after(before: &str) -> Result<Scope<'static>, String> {
    if let Some((s, scope)) = &*SEEN.lock().unwrap_or_else(|e| e.into_inner())
        && s == before
    {
        return Ok(scope.clone());
    }
    let mut scope = Scope::new();
    scope.push_constant("PI", PI);
    let e = asking();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.run_with_scope(&mut scope, before)
    }))
    .map_err(|_| "the script before the sketch does not build".to_string())?
    .map_err(|e| {
        format!(
            "the script before the sketch does not build: {}",
            explained(&e)
        )
    })?;
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((before.into(), scope.clone()));
    Ok(scope)
}
fn worked_out(scope: &mut Scope<'static>, text: &str) -> Result<f64, String> {
    let v = asking()
        .eval_expression_with_scope::<Dynamic>(scope, text)
        .map_err(|e| {
            let said = explained(&e);
            match &*e {
                EvalAltResult::ErrorVariableNotFound(n, _) => format!(
                    "nothing is called {n} here. Write {n} = 10 to make it a size of the part"
                ),
                _ => said,
            }
        })?;
    num(&v).map_err(|_| format!("\"{text}\" is not a number"))
}

fn arg<T: DeserializeOwned>(a: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(a[name].clone()).map_err(|e| format!("{name}: {e}"))
}
fn plane_json(p: Option<Plane>) -> Value {
    let p = p.unwrap_or(Plane {
        p: HERE,
        n: Vec3::new(0.0, 0.0, 1.0),
    });
    let l = |v: Vec3| [v.x, v.y, v.z];
    let [x, y, z] = frame(p.n);
    json!({"at": l(p.p), "x": l(x), "y": l(y), "n": l(z)})
}
fn areas_json(geos: &[Geo]) -> Value {
    let a = regions::areas(geos);
    let shape: Vec<Vec<[f64; 2]>> = a
        .shape
        .to_polygons()
        .iter()
        .map(|l| l.iter().map(|p| [p.x, p.y]).collect())
        .collect();
    json!({"shape": shape, "area": a.shape.area(), "open": a.open})
}

/// One question about a sketch, asked by the window it is drawn in.
pub fn call(a: &Value) -> Result<Value, String> {
    let what: String = arg(a, "do")?;
    match what.as_str() {
        // The sketches of a script, in order.
        "list" => {
            let src: String = arg(a, "script")?;
            let wide = |i: usize| src[..i].encode_utf16().count();
            Ok(json!(text::calls(&src).iter().map(|c| json!({
                "name": c.name, "line": c.line, "stmt": wide(c.stmt), "start": wide(c.start), "end": wide(c.end),
                "why": if c.inner { Some("It is made inside a loop or a function, so change it in the script.") }
                    else if text::parts(&src[c.start..c.end]).is_none() { Some("Its list is put together by the script, so change it there.") } else { None },
            })).collect::<Vec<_>>()))
        }
        // A plane by its name, or by a point and a direction.
        "plane" => match a["name"].as_str() {
            Some(n) => Ok(plane_json(Some(named_plane(n).map_err(|e| e.to_string())?))),
            None => {
                let [p, n] = [arg::<[f64; 3]>(a, "at")?, arg::<[f64; 3]>(a, "n")?]
                    .map(|v| Vec3::new(v[0], v[1], v[2]));
                if size(n) < 1e-9 {
                    return Err("a plane needs a direction to face".into());
                }
                Ok(plane_json(Some(Plane { p, n: unit(n) })))
            }
        },
        "open" => open(&arg::<String>(a, "before")?, &arg::<String>(a, "call")?),
        // The sizes a script has names for, and what a formula comes to.
        "names" => {
            let scope = scope_after(&arg::<String>(a, "before")?)?;
            let all: Map = scope
                .iter()
                .filter(|v| !v.1)
                .filter_map(|(n, _, v)| Some((n.into(), Dynamic::from(num(&v).ok()?))))
                .collect();
            Ok(json!(
                all.iter()
                    .map(|(k, v)| (k.to_string(), v.as_float().unwrap_or(0.0)))
                    .collect::<std::collections::BTreeMap<_, _>>()
            ))
        }
        "value" => {
            let mut scope = scope_after(&arg::<String>(a, "before")?)?;
            Ok(json!(worked_out(
                &mut scope,
                arg::<String>(a, "text")?.trim()
            )?))
        }
        "solve" => {
            let d = Drawing {
                geos: arg(a, "geos")?,
                rules: arg(a, "rules")?,
            };
            let s = draw::solve(&d)?;
            let mut out = json!(s);
            out["areas"] = areas_json(&s.geos);
            Ok(out)
        }
        // Only the new places, or null when the rules hold things back.
        "drag" => {
            let d = Drawing {
                geos: arg(a, "geos")?,
                rules: arg(a, "rules")?,
            };
            let g = draw::drag(&d, &arg::<Vec<Pull>>(a, "pulls")?)?;
            Ok(json!(
                g.map(|g| json!({"areas": areas_json(&g), "geos": g}))
            ))
        }
        "write" => {
            let geos: Vec<Held<Geo>> = arg(a, "geos")?;
            let rules: Vec<Held<Rule>> = arg(a, "rules")?;
            let geos: Vec<_> = geos
                .into_iter()
                .map(|g| (text::geo(&g.it), g.kept))
                .collect();
            let rules: Vec<_> = rules
                .into_iter()
                .map(|r| (text::rule(&r.it), r.kept))
                .collect();
            Ok(json!(text::write(
                a["old"].as_str(),
                a["plane"].as_str().unwrap_or(""),
                &geos,
                &rules
            )))
        }
        _ => Err(format!("a sketch cannot \"{what}\"")),
    }
}

/// A sketch as its script has it: every piece with its words.
fn open(before: &str, src: &str) -> Result<Value, String> {
    let mut scope = scope_after(before)?;
    LAST.set(None);
    LOOKING.set(true);
    let ran = asking().eval_expression_with_scope::<Dynamic>(&mut scope, src);
    LOOKING.set(false);
    if let Err(e) = ran {
        return Err(explained(&e));
    }
    let last = LAST.take().ok_or("that is not a sketch")?;
    let by_hand = "its list is put together by the script, so change it there";
    let parts = text::parts(src).ok_or(by_hand)?;
    if parts.items.len() != last.items.len() {
        return Err(by_hand.into());
    }
    let (mut geos, mut rules) = (Vec::new(), Vec::new());
    for (nth, (item, raw)) in last.items.into_iter().zip(parts.items).enumerate() {
        let kept = |was: String| {
            Some(Kept {
                nth,
                raw: raw.into(),
                was,
            })
        };
        match item {
            Item::Geo(g) => geos.push(Held {
                kept: kept(text::geo(&g)),
                it: g,
            }),
            Item::Rule(mut r) => {
                let words = text::sizes(raw);
                if words.len() == r.sizes.len() {
                    r.sizes.iter_mut().zip(words).for_each(|(s, w)| s.text = w);
                }
                rules.push(Held {
                    kept: kept(text::rule(&r)),
                    it: r,
                });
            }
        }
    }
    Ok(json!({"plane": plane_json(last.plane), "geos": geos, "rules": rules}))
}
