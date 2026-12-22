//! The modelling language: Rhai scripts with solid-geometry functions.
//! Scripts are sandboxed (no files, no network) and limited in run time.
use crate::live;
use crate::mesh::Mesh;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::polygon::triangulate;
use manifold_rust::types::{Box as Bounds, Error, MeshGL, OpType};
use rhai::{Array, Dynamic, Engine, EvalAltResult, Position, Scope};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the language offers. Shown in the app's help and given to agents.
pub const LANGUAGE: &str = include_str!("language.md");
pub const DEFAULT_COLOR: [u8; 3] = [122, 162, 214];
const TIME_LIMIT: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Solid(pub Arc<Manifold>);
#[derive(Clone)]
pub struct Sketch(Arc<CrossSection>);

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub whole: bool,
}

#[derive(Clone)]
pub struct Part {
    pub name: String,
    pub color: [u8; 3],
    pub mesh: Mesh,
}

/// A finished model: its parts for display and one merged solid for work.
#[derive(Clone)]
pub struct Model {
    pub parts: Vec<Part>,
    pub solid: Arc<Manifold>,
    pub mesh: Mesh,
    pub params: Vec<Param>,
    pub log: Vec<String>,
}

type Res<T> = Result<T, Box<EvalAltResult>>;
fn err<T>(msg: impl Into<String>) -> Res<T> {
    let msg: String = msg.into();
    Err(EvalAltResult::ErrorRuntime(msg.into(), Position::NONE).into())
}

fn num(d: &Dynamic) -> Res<f64> {
    let v = match (d.as_float(), d.as_int()) {
        (Ok(f), _) => f,
        (_, Ok(i)) => i as f64,
        _ => return err(format!("expected a number, got {}", d.type_name())),
    };
    if v.is_finite() {
        Ok(v)
    } else {
        err("a size came out as infinite or not a number")
    }
}
fn pos(d: &Dynamic, what: &str) -> Res<f64> {
    let v = num(d)?;
    if v > 0.0 {
        Ok(v)
    } else {
        err(format!("{what} must be above zero (got {v})"))
    }
}

/// Enough facets that a circle stays within 0.02 mm of round.
fn facets(r: f64) -> i32 {
    let n = PI / (1.0 - (0.02 / r.abs().max(0.05)).min(0.5)).acos();
    ((n / 4.0).ceil() as i32 * 4).clamp(24, 200)
}

fn solid(m: Manifold) -> Res<Solid> {
    if m.status() != Error::NoError {
        return err(format!(
            "that shape is not a valid solid ({:?})",
            m.status()
        ));
    }
    Ok(Solid(Arc::new(m)))
}
fn sketch(c: CrossSection) -> Sketch {
    Sketch(Arc::new(c))
}
fn boxed(x: f64, y: f64, z: f64) -> Manifold {
    Manifold::cube(Vec3::new(x, y, z), false).translate(Vec3::new(-x / 2.0, -y / 2.0, 0.0))
}
fn rounded(w: f64, h: f64, r: f64) -> CrossSection {
    let r = r.min(w / 2.0 - 1e-3).min(h / 2.0 - 1e-3);
    if r <= 0.0 {
        return CrossSection::square_vec2(Vec2::new(w, h), true);
    }
    let c = CrossSection::circle(r, facets(r));
    let (x, y) = (w / 2.0 - r, h / 2.0 - r);
    CrossSection::hull_cross_sections(
        &[(x, y), (-x, y), (x, -y), (-x, -y)].map(|(a, b)| c.translate(Vec2::new(a, b))),
    )
}
fn extrude(s: &Sketch, h: f64, twist: f64, top: f64) -> Res<Solid> {
    if s.0.is_empty() {
        return err("cannot extrude an empty sketch");
    }
    let steps = if twist == 0.0 {
        0
    } else {
        (twist.abs() / 6.0).ceil().min(2000.0) as i32
    };
    solid(Manifold::extrude(
        &s.0.to_polygons(),
        h,
        steps,
        twist,
        Vec2::new(top, top),
    ))
}
fn solids(list: Array) -> Res<Vec<Manifold>> {
    list.into_iter()
        .map(|d| match d.try_cast::<Solid>() {
            Some(s) => Ok((*s.0).clone()),
            None => err("the list must contain only solids"),
        })
        .collect()
}

/// Skin between rings of equally many points, closed by flat ends.
fn skin(rings: &[Vec<Vec3>], end: &[Vec2]) -> Res<Solid> {
    let n = end.len();
    let caps = triangulate(&vec![end.to_vec()], -1.0, true);
    if caps.is_empty() {
        return err("the end of that shape could not be closed");
    }
    let mut mesh = MeshGL {
        num_prop: 3,
        ..Default::default()
    };
    mesh.vert_properties = rings
        .iter()
        .flatten()
        .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let last = ((rings.len() - 1) * n) as u32;
    for t in &caps {
        mesh.tri_verts.extend([t.z as u32, t.y as u32, t.x as u32]);
        mesh.tri_verts
            .extend([last + t.x as u32, last + t.y as u32, last + t.z as u32]);
    }
    for r in 0..rings.len() - 1 {
        for i in 0..n {
            let (a, b) = ((r * n + i) as u32, (r * n + (i + 1) % n) as u32);
            let (c, d) = (a + n as u32, b + n as u32);
            mesh.tri_verts.extend([a, b, d, a, d, c]);
        }
    }
    solid(Manifold::from_mesh_gl(&mesh))
}
fn outline(s: &Sketch, what: &str) -> Res<Vec<Vec2>> {
    let mut p = s.0.to_polygons();
    if p.len() != 1 {
        return err(format!(
            "{what} needs sketches with one outline and no holes; cut the hole afterwards"
        ));
    }
    Ok(p.remove(0))
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}
fn size(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: Vec3) -> Vec3 {
    a * (1.0 / size(a).max(1e-12))
}

/// Carry a sketch along a smooth curve through the points.
fn sweep(s: &Sketch, path: &[Vec3]) -> Res<Solid> {
    let path: Vec<Vec3> = path
        .iter()
        .enumerate()
        .filter(|(i, p)| *i == 0 || size(**p - path[i - 1]) > 1e-6)
        .map(|(_, p)| *p)
        .collect();
    if path.len() < 2 {
        return err("sweep() needs a path of at least two different points");
    }
    let shape = s.0.to_polygons();
    let reach = shape
        .iter()
        .flatten()
        .map(|p| p.x.hypot(p.y))
        .fold(0.0, f64::max);
    // Catmull-Rom through the points, straight when there are only two.
    let mut line = vec![path[0]];
    for i in 0..path.len() - 1 {
        let (b, c) = (path[i], path[i + 1]);
        let a = if i > 0 { path[i - 1] } else { b * 2.0 - c };
        let d = path.get(i + 2).copied().unwrap_or(c * 2.0 - b);
        let steps = if path.len() == 2 { 1 } else { 16 };
        for k in 1..=steps {
            let t = f64::from(k) / f64::from(steps);
            let (t2, t3) = (t * t, t * t * t);
            line.push(
                a * (-0.5 * t3 + t2 - 0.5 * t)
                    + b * (1.5 * t3 - 2.5 * t2 + 1.0)
                    + c * (-1.5 * t3 + 2.0 * t2 + 0.5 * t)
                    + d * (0.5 * t3 - 0.5 * t2),
            );
        }
    }
    let along = |i: usize| unit(line[(i + 1).min(line.len() - 1)] - line[i.saturating_sub(1)]);
    let mut up = if along(0).z.abs() > 0.99 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let mut frames = Vec::new();
    for i in 0..line.len() {
        let t = along(i);
        let right = unit(cross(up, t));
        up = cross(t, right);
        frames.push((line[i], right, up));
        if i > 0 {
            let (turn, step) = (
                dot(along(i - 1), t).clamp(-1.0, 1.0).acos(),
                size(line[i] - line[i - 1]),
            );
            if turn * reach > step * 1.02 {
                return err(
                    "that path bends too sharply for the size of the sketch: use a smaller sketch or a gentler path",
                );
            }
        }
    }
    let mut parts = Vec::new();
    for hole in [false, true] {
        for ring in &shape {
            let area: f64 = (0..ring.len())
                .map(|i| {
                    ring[i].x * ring[(i + 1) % ring.len()].y
                        - ring[(i + 1) % ring.len()].x * ring[i].y
                })
                .sum();
            if (area < 0.0) != hole {
                continue;
            }
            let mut end = ring.clone();
            if hole {
                end.reverse();
            }
            let rings: Vec<Vec<Vec3>> = frames
                .iter()
                .map(|(p, r, u)| end.iter().map(|q| *p + *r * q.x + *u * q.y).collect())
                .collect();
            parts.push((hole, skin(&rings, &end)?));
        }
    }
    let mut out = Manifold::empty();
    for (hole, p) in parts {
        out = out.boolean(&p.0, if hole { OpType::Subtract } else { OpType::Add });
    }
    solid(out)
}

/// A solid that changes from one sketch to the next on its way up.
fn loft(list: Vec<(f64, Sketch)>) -> Res<Solid> {
    const N: usize = 180;
    if list.len() < 2 {
        return err("loft() needs at least two sketches");
    }
    if list.windows(2).any(|w| w[1].0 <= w[0].0) {
        return err("loft() needs heights that go up");
    }
    let mut rings: Vec<(f64, Vec<Vec2>)> = Vec::new();
    for (z, s) in &list {
        let p = outline(s, "loft()")?;
        let n = p.len();
        let c = p.iter().fold(Vec2::new(0.0, 0.0), |a, b| a + *b) * (1.0 / n as f64);
        // Start every outline on its +x side so the skin does not twist.
        let mut start = (0, p[0], f64::MIN);
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            if (a.y <= c.y) != (b.y <= c.y) {
                let q = a + (b - a) * ((c.y - a.y) / (b.y - a.y));
                if q.x > start.2 {
                    start = (i + 1, q, q.x);
                }
            }
        }
        let mut walk = vec![start.1];
        walk.extend((0..n).map(|k| p[(start.0 + k) % n]));
        walk.push(start.1);
        let mut at = vec![0.0];
        for w in walk.windows(2) {
            at.push(at[at.len() - 1] + (w[1].x - w[0].x).hypot(w[1].y - w[0].y));
        }
        let all = at[at.len() - 1];
        let mut ring: Vec<Vec2> = (0..N)
            .map(|k| {
                let d = all * k as f64 / N as f64;
                let i = at.partition_point(|v| *v <= d).clamp(1, at.len() - 1);
                let span = (at[i] - at[i - 1]).max(1e-12);
                walk[i - 1] + (walk[i] - walk[i - 1]) * ((d - at[i - 1]) / span)
            })
            .collect();
        // Keep sharp corners sharp: the nearest sample moves onto each.
        for i in 1..walk.len() - 1 {
            let (a, b, c) = (walk[i - 1], walk[i], walk[i + 1]);
            let turn = ((b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x))
                .atan2((b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y));
            if turn.abs() > 0.3 {
                ring[(at[i] / all * N as f64).round() as usize % N] = b;
            }
        }
        rings.push((*z, ring));
    }
    // Both ends are closed with the first outline's order, so each is cut to its own outline.
    let up: Vec<Vec<Vec3>> = rings
        .iter()
        .map(|(z, r)| r.iter().map(|p| Vec3::new(p.x, p.y, *z)).collect())
        .collect();
    let mut out = Manifold::empty();
    for k in 0..up.len() - 1 {
        out = out.boolean(
            &slab(&up[k], &rings[k].1, &up[k + 1], &rings[k + 1].1)?.0,
            OpType::Add,
        );
    }
    solid(out)
}
/// One storey of a loft.
fn slab(low: &[Vec3], a: &[Vec2], high: &[Vec3], b: &[Vec2]) -> Res<Solid> {
    let (n, mut mesh) = (
        low.len() as u32,
        MeshGL {
            num_prop: 3,
            ..Default::default()
        },
    );
    mesh.vert_properties = low
        .iter()
        .chain(high)
        .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    for t in triangulate(&vec![a.to_vec()], -1.0, true) {
        mesh.tri_verts.extend([t.z as u32, t.y as u32, t.x as u32]);
    }
    for t in triangulate(&vec![b.to_vec()], -1.0, true) {
        mesh.tri_verts
            .extend([n + t.x as u32, n + t.y as u32, n + t.z as u32]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.tri_verts.extend([i, j, n + j, i, n + j, n + i]);
    }
    solid(Manifold::from_mesh_gl(&mesh))
}

/// Hollow a solid out, leaving walls of the given thickness.
fn shell(s: &Solid, wall: f64) -> Res<Solid> {
    if s.0.num_tri() > 3000 {
        return err(
            "that solid has too much detail for shell(): hollow it before adding fine features, or cut a smaller copy out",
        );
    }
    let ball = Manifold::sphere(wall, 12);
    let inside = s.0.minkowski_difference(&ball);
    if inside.is_empty() {
        return err("those walls fill the whole solid: use a thinner wall");
    }
    solid(s.0.boolean(&inside, OpType::Subtract))
}

/// NACA 4-digit aerofoil, leading edge at x = 0, chord along +x.
/// SVG path data as a sketch `width` wide, upright, centred on the origin.
fn svg(d: Dynamic, width: &Dynamic, view: Option<Array>) -> Res<Sketch> {
    let width = pos(width, "width")?;
    let paths: Vec<Dynamic> = match d.is_array() {
        true => d.into_array().unwrap_or_default(),
        false => vec![d],
    };
    let mut lines = Vec::new();
    for p in paths {
        let Ok(p) = p.into_string() else {
            return err("svg() takes path data as text, or a list of them");
        };
        match crate::svg::outlines(&p) {
            Ok(l) => lines.extend(l),
            Err(e) => return err(format!("svg(): {e}")),
        }
    }
    let [x, y, w, h] = match view {
        Some(v) if v.len() == 4 => [num(&v[0])?, num(&v[1])?, pos(&v[2], "w")?, pos(&v[3], "h")?],
        Some(_) => return err("svg() takes the viewBox as [x, y, w, h]"),
        None => {
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in lines.iter().flatten() {
                for i in 0..2 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]]
        }
    };
    if w <= 0.0 || lines.len() > 5000 {
        return err("svg(): that path is not an outline");
    }
    let k = width / w;
    let place = |p: &[f64; 2]| Vec2::new((p[0] - x - w / 2.0) * k, (y + h / 2.0 - p[1]) * k);
    let mut there = Vec::new();
    let mut back = Vec::new();
    for l in &lines {
        let l: Vec<Vec2> = l.iter().map(place).collect();
        back.push(l.iter().rev().copied().collect());
        there.push(l);
    }
    // Filled wherever the outlines wind around at all, either way: SVG's own rule.
    Ok(sketch(
        CrossSection::from_polygons_fill(there).union(&CrossSection::from_polygons_fill(back)),
    ))
}

fn naca(code: &str, chord: f64) -> Res<Sketch> {
    let d: Vec<f64> = code
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(f64::from)
        .collect();
    if d.len() != 4 || code.len() != 4 || d[2] + d[3] == 0.0 {
        return err("naca() needs a 4-digit code such as \"2412\"");
    }
    let (m, p, t) = (d[0] / 100.0, d[1] / 10.0, (d[2] * 10.0 + d[3]) / 100.0);
    let n = 60;
    let (mut up, mut low) = (Vec::new(), Vec::new());
    for i in 0..=n {
        let x = 0.5 * (1.0 - (PI * i as f64 / n as f64).cos());
        let yt = 5.0
            * t
            * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                - 0.1015 * x.powi(4));
        let (yc, slope) = if m == 0.0 || p == 0.0 {
            (0.0, 0.0)
        } else if x < p {
            (
                m / (p * p) * (2.0 * p * x - x * x),
                2.0 * m / (p * p) * (p - x),
            )
        } else {
            let q = (1.0 - p) * (1.0 - p);
            (
                m / q * (1.0 - 2.0 * p + 2.0 * p * x - x * x),
                2.0 * m / q * (p - x),
            )
        };
        let a = slope.atan();
        up.push(Vec2::new(
            (x - yt * a.sin()) * chord,
            (yc + yt * a.cos()) * chord,
        ));
        low.push(Vec2::new(
            (x + yt * a.sin()) * chord,
            (yc - yt * a.cos()) * chord,
        ));
    }
    up.reverse();
    up.extend(low.into_iter().skip(1));
    Ok(sketch(CrossSection::from_polygons_fill(vec![up])))
}

/// Involute spur gear outline, 20° pressure angle.
fn gear(module: f64, teeth: i64) -> Res<Sketch> {
    if !(6..=300).contains(&teeth) {
        return err("gear() takes 6 to 300 teeth");
    }
    let z = teeth as f64;
    let alpha = 20f64.to_radians();
    let rp = module * z / 2.0;
    let (rb, ra, rf) = (rp * alpha.cos(), rp + module, rp - 1.25 * module);
    let inv = |r: f64| {
        let a = (rb / r).min(1.0).acos();
        a.tan() - a
    };
    // Half the tooth angle at radius r, with a little backlash for printing.
    let half = |r: f64| PI / (2.0 * z) - 0.02 / z + (alpha.tan() - alpha) - inv(r.max(rb));
    let mut pts = Vec::new();
    for i in 0..teeth {
        let c = 2.0 * PI * i as f64 / z;
        let mut flank = vec![(rf, half(rb))];
        for k in 0..=10 {
            let r = rb.max(rf) + (ra - rb.max(rf)) * k as f64 / 10.0;
            flank.push((r, half(r).max(0.0)));
        }
        pts.extend(
            flank
                .iter()
                .map(|(r, a)| Vec2::new(r * (c - a).cos(), r * (c - a).sin())),
        );
        pts.extend(
            flank
                .iter()
                .rev()
                .map(|(r, a)| Vec2::new(r * (c + a).cos(), r * (c + a).sin())),
        );
    }
    Ok(sketch(CrossSection::from_polygons_fill(vec![pts])))
}

fn parse_color(s: &str) -> Res<[u8; 3]> {
    let h = s.trim_start_matches('#');
    match u32::from_str_radix(h, 16) {
        Ok(v) if h.len() == 6 => Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8]),
        _ => err(format!("\"{s}\" is not a colour like \"#4a90d9\"")),
    }
}

#[derive(Default)]
struct State {
    params: Vec<Param>,
    parts: Vec<(String, [u8; 3], Solid)>,
    log: Vec<String>,
}

fn engine(state: Arc<Mutex<State>>, set: HashMap<String, f64>, cancel: Arc<AtomicBool>) -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(20_000_000);
    e.set_max_expr_depths(128, 64);
    e.set_max_array_size(100_000);
    e.set_max_string_size(100_000);
    // 10 / 4 is 2.5 here: whole-number division is a trap when modelling.
    e.set_fast_operators(false);
    e.register_fn("/", |a: i64, b: i64| a as f64 / b as f64);
    let start = Instant::now();
    e.on_progress(move |_| {
        (cancel.load(Ordering::Relaxed) || start.elapsed() > TIME_LIMIT)
            .then(|| "stopped: the script ran too long or was cancelled".into())
    });
    e.register_type_with_name::<Solid>("Solid")
        .register_type_with_name::<Sketch>("Sketch");

    // Parameters, parts and messages.
    let set = Arc::new(set);
    for whole in [false, true] {
        let (st, set) = (state.clone(), set.clone());
        e.register_fn(
            if whole { "count" } else { "param" },
            move |name: &str, d: Dynamic, lo: Dynamic, hi: Dynamic| -> Res<Dynamic> {
                let (d, lo, hi) = (num(&d)?, num(&lo)?, num(&hi)?);
                if lo > hi {
                    return err(format!(
                        "parameter \"{name}\": the minimum is above the maximum"
                    ));
                }
                let mut v = set.get(name).copied().unwrap_or(d).clamp(lo, hi);
                if whole {
                    v = v.round();
                }
                let mut st = st.lock().unwrap();
                if !st.params.iter().any(|p| p.name == name) {
                    st.params.push(Param {
                        name: name.into(),
                        value: v,
                        min: lo,
                        max: hi,
                        whole,
                    });
                }
                Ok(if whole {
                    Dynamic::from(v as i64)
                } else {
                    Dynamic::from(v)
                })
            },
        );
    }
    let st = state.clone();
    e.register_fn("part", move |name: &str, s: Solid| {
        st.lock()
            .unwrap()
            .parts
            .push((name.into(), DEFAULT_COLOR, s));
    });
    let st = state.clone();
    e.register_fn(
        "part",
        move |name: &str, s: Solid, color: &str| -> Res<()> {
            let c = parse_color(color)?;
            st.lock().unwrap().parts.push((name.into(), c, s));
            Ok(())
        },
    );
    e.on_print(move |s| {
        let mut st = state.lock().unwrap();
        if st.log.len() < 200 {
            st.log.push(s.into());
        }
    });

    // Maths in degrees, next to Rhai's own radians.
    e.register_fn("sind", |a: Dynamic| -> Res<f64> {
        Ok(num(&a)?.to_radians().sin())
    });
    e.register_fn("cosd", |a: Dynamic| -> Res<f64> {
        Ok(num(&a)?.to_radians().cos())
    });
    e.register_fn("tand", |a: Dynamic| -> Res<f64> {
        Ok(num(&a)?.to_radians().tan())
    });

    // Solids. Everything sits on z = 0 and is centred in x and y.
    e.register_fn("box", |x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
        solid(boxed(
            pos(&x, "box width")?,
            pos(&y, "box depth")?,
            pos(&z, "box height")?,
        ))
    });
    e.register_fn(
        "rounded_box",
        |x: Dynamic, y: Dynamic, z: Dynamic, r: Dynamic| -> Res<Solid> {
            let s = rounded(pos(&x, "width")?, pos(&y, "depth")?, num(&r)?);
            extrude(&sketch(s), pos(&z, "height")?, 0.0, 1.0)
        },
    );
    e.register_fn(
        "soft_box",
        |x: Dynamic, y: Dynamic, z: Dynamic, r: Dynamic| -> Res<Solid> {
            let (x, y, z) = (pos(&x, "width")?, pos(&y, "depth")?, pos(&z, "height")?);
            let r = pos(&r, "radius")?.min(x.min(y).min(z) / 2.0 - 1e-3);
            let ball = Manifold::sphere(r, facets(r).min(64));
            let mut at = Vec::new();
            for i in 0..8 {
                let s = |bit: i32, d: f64| {
                    if i & bit == 0 {
                        d / 2.0 - r
                    } else {
                        r - d / 2.0
                    }
                };
                at.push(ball.translate(Vec3::new(s(1, x), s(2, y), s(4, z) + z / 2.0)));
            }
            solid(Manifold::hull_manifolds(&at))
        },
    );
    e.register_fn("cylinder", |r: Dynamic, h: Dynamic| -> Res<Solid> {
        let r = pos(&r, "cylinder radius")?;
        solid(Manifold::cylinder(
            pos(&h, "cylinder height")?,
            r,
            r,
            facets(r),
        ))
    });
    e.register_fn("cone", |a: Dynamic, b: Dynamic, h: Dynamic| -> Res<Solid> {
        let (a, b, h) = (
            num(&a)?.max(0.0),
            num(&b)?.max(0.0),
            pos(&h, "cone height")?,
        );
        if a == 0.0 && b == 0.0 {
            return err("a cone needs at least one radius above zero");
        }
        let n = facets(a.max(b));
        // The kernel needs the wide end first when the other is a point.
        if a == 0.0 {
            let up = Manifold::cylinder(h, b, 0.0, n);
            return solid(up.rotate(180.0, 0.0, 0.0).translate(Vec3::new(0.0, 0.0, h)));
        }
        solid(Manifold::cylinder(h, a, b, n))
    });
    e.register_fn("tube", |o: Dynamic, i: Dynamic, h: Dynamic| -> Res<Solid> {
        let (o, i, h) = (
            pos(&o, "outer radius")?,
            pos(&i, "inner radius")?,
            pos(&h, "height")?,
        );
        if i >= o {
            return err("a tube's inner radius must be smaller than its outer radius");
        }
        let s = CrossSection::circle(o, facets(o)).difference(&CrossSection::circle(i, facets(i)));
        extrude(&sketch(s), h, 0.0, 1.0)
    });
    e.register_fn("sphere", |r: Dynamic| -> Res<Solid> {
        let r = pos(&r, "sphere radius")?;
        solid(Manifold::sphere(r, facets(r).min(128)))
    });
    e.register_fn("torus", |big: Dynamic, small: Dynamic| -> Res<Solid> {
        let (big, small) = (pos(&big, "torus radius")?, pos(&small, "torus thickness")?);
        if small >= big {
            return err("a torus needs its ring radius larger than its tube radius");
        }
        let c = CrossSection::circle(small, facets(small)).translate(Vec2::new(big, 0.0));
        solid(Manifold::revolve(&c.to_polygons(), facets(big), 360.0))
    });
    e.register_fn(
        "screw_thread",
        |d: Dynamic, pitch: Dynamic, l: Dynamic| -> Res<Solid> {
            let (d, p, l) = (
                pos(&d, "diameter")?,
                pos(&pitch, "pitch")?,
                pos(&l, "length")?,
            );
            let depth = 0.6 * p;
            if depth * 2.0 >= d || l / p > 200.0 {
                return err("that thread's pitch does not suit its diameter or length");
            }
            let c = CrossSection::circle(d / 2.0 - depth / 2.0, 48)
                .translate(Vec2::new(depth / 2.0, 0.0));
            extrude(&sketch(c), l, 360.0 * l / p, 1.0)
        },
    );
    e.register_fn(
        "gyroid",
        |x: Dynamic, y: Dynamic, z: Dynamic, cell: Dynamic, wall: Dynamic| -> Res<Solid> {
            let (x, y, z) = (pos(&x, "width")?, pos(&y, "depth")?, pos(&z, "height")?);
            let (cell, wall) = (pos(&cell, "cell")?, pos(&wall, "wall")?);
            let edge = (cell / 14.0).min(wall);
            if x * y * z / edge.powi(3) > 4.0e6 {
                return err("that gyroid is too fine: use a larger cell or a smaller block");
            }
            let k = 2.0 * PI / cell;
            let f = move |p: Vec3| {
                let (a, b, c) = (p.x * k, p.y * k, p.z * k);
                let g = a.sin() * b.cos() + b.sin() * c.cos() + c.sin() * a.cos();
                wall / 2.0 - g.abs() / (k * 1.5)
            };
            let b = Bounds {
                min: Vec3::new(-x / 2.0 - edge, -y / 2.0 - edge, -edge),
                max: Vec3::new(x / 2.0 + edge, y / 2.0 + edge, z + edge),
            };
            // Sampled a little large, then trimmed, for clean flat sides.
            solid(Manifold::level_set(f, b, edge).boolean(&boxed(x, y, z), OpType::Intersect))
        },
    );
    e.register_fn("shell", |s: Solid, wall: Dynamic| {
        shell(&s, pos(&wall, "wall")?)
    });
    e.register_fn("loft", |sketches: Array, heights: Array| -> Res<Solid> {
        if sketches.len() != heights.len() {
            return err("loft() needs one height for each sketch");
        }
        let list = sketches
            .into_iter()
            .zip(&heights)
            .map(|(s, z)| match s.try_cast::<Sketch>() {
                Some(s) => Ok((num(z)?, s)),
                None => err("loft() takes a list of sketches and a list of heights"),
            });
        loft(list.collect::<Res<_>>()?)
    });
    e.register_fn("sweep", |s: Sketch, path: Array| -> Res<Solid> {
        let path = path.into_iter().map(|p| match p.into_array() {
            Ok(a) if a.len() == 3 => Ok(Vec3::new(num(&a[0])?, num(&a[1])?, num(&a[2])?)),
            _ => err("sweep() takes a list of [x, y, z] points"),
        });
        sweep(&s, &path.collect::<Res<Vec<_>>>()?)
    });
    e.register_fn("hull", |l: Array| -> Res<Solid> {
        solid(Manifold::hull_manifolds(&solids(l)?))
    });
    e.register_fn("union", |l: Array| -> Res<Solid> {
        solid(Manifold::batch_boolean(&solids(l)?, OpType::Add))
    });

    // Combining and placing solids.
    for (names, op) in [
        (["+", "add"], OpType::Add),
        (["-", "cut"], OpType::Subtract),
        (["&", "intersect"], OpType::Intersect),
    ] {
        for n in names {
            e.register_fn(n, move |a: Solid, b: Solid| solid(a.0.boolean(&b.0, op)));
        }
    }
    e.register_fn(
        "move",
        |s: Solid, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            solid(s.0.translate(Vec3::new(num(&x)?, num(&y)?, num(&z)?)))
        },
    );
    e.register_fn(
        "rotate",
        |s: Solid, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            solid(s.0.rotate(num(&x)?, num(&y)?, num(&z)?))
        },
    );
    e.register_fn("scale", |s: Solid, k: Dynamic| -> Res<Solid> {
        let k = pos(&k, "scale")?;
        solid(s.0.scale(Vec3::new(k, k, k)))
    });
    e.register_fn(
        "scale",
        |s: Solid, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            solid(s.0.scale(Vec3::new(
                pos(&x, "scale")?,
                pos(&y, "scale")?,
                pos(&z, "scale")?,
            )))
        },
    );
    e.register_fn("mirror_x", |s: Solid| {
        solid(s.0.mirror(Vec3::new(1.0, 0.0, 0.0)))
    });
    e.register_fn("mirror_y", |s: Solid| {
        solid(s.0.mirror(Vec3::new(0.0, 1.0, 0.0)))
    });
    e.register_fn("mirror_z", |s: Solid| {
        solid(s.0.mirror(Vec3::new(0.0, 0.0, 1.0)))
    });
    e.register_fn("on_bed", |s: Solid| {
        let b = s.0.bounding_box();
        solid(s.0.translate(Vec3::new(
            -(b.min.x + b.max.x) / 2.0,
            -(b.min.y + b.max.y) / 2.0,
            -b.min.z,
        )))
    });
    e.register_fn(
        "repeat",
        |s: Solid, n: i64, x: Dynamic, y: Dynamic, z: Dynamic| -> Res<Solid> {
            if !(1..=2000).contains(&n) {
                return err("repeat() takes 1 to 2000 copies");
            }
            let d = Vec3::new(num(&x)?, num(&y)?, num(&z)?);
            let all: Vec<_> = (0..n)
                .map(|i| {
                    let k = i as f64;
                    s.0.translate(Vec3::new(d.x * k, d.y * k, d.z * k))
                })
                .collect();
            solid(Manifold::batch_boolean(&all, OpType::Add))
        },
    );
    e.register_fn("around", |s: Solid, n: i64| -> Res<Solid> {
        if !(1..=2000).contains(&n) {
            return err("around() takes 1 to 2000 copies");
        }
        let all: Vec<_> = (0..n)
            .map(|i| s.0.rotate(0.0, 0.0, 360.0 * i as f64 / n as f64))
            .collect();
        solid(Manifold::batch_boolean(&all, OpType::Add))
    });
    for (k, (size, lo, hi)) in [
        ("width", "min_x", "max_x"),
        ("depth", "min_y", "max_y"),
        ("height", "min_z", "max_z"),
    ]
    .into_iter()
    .enumerate()
    {
        let ends = move |s: &Solid| {
            let b = s.0.bounding_box();
            [(b.min.x, b.max.x), (b.min.y, b.max.y), (b.min.z, b.max.z)][k]
        };
        e.register_get(size, move |s: &mut Solid| ends(s).1 - ends(s).0);
        e.register_get(lo, move |s: &mut Solid| ends(s).0);
        e.register_get(hi, move |s: &mut Solid| ends(s).1);
    }
    e.register_get("volume", |s: &mut Solid| s.0.volume());

    // Sketches: flat outlines to extrude or spin.
    e.register_fn("circle", |r: Dynamic| -> Res<Sketch> {
        let r = pos(&r, "circle radius")?;
        Ok(sketch(CrossSection::circle(r, facets(r))))
    });
    e.register_fn("rect", |w: Dynamic, h: Dynamic| -> Res<Sketch> {
        let v = Vec2::new(pos(&w, "width")?, pos(&h, "height")?);
        Ok(sketch(CrossSection::square_vec2(v, true)))
    });
    e.register_fn(
        "rounded_rect",
        |w: Dynamic, h: Dynamic, r: Dynamic| -> Res<Sketch> {
            Ok(sketch(rounded(
                pos(&w, "width")?,
                pos(&h, "height")?,
                num(&r)?,
            )))
        },
    );
    e.register_fn("polygon", |pts: Array| -> Res<Sketch> {
        let mut out = Vec::new();
        for p in pts {
            match p.into_array() {
                Ok(a) if a.len() == 2 => out.push(Vec2::new(num(&a[0])?, num(&a[1])?)),
                _ => return err("polygon() takes a list of [x, y] points"),
            }
        }
        if out.len() < 3 {
            return err("a polygon needs at least three points");
        }
        let area: f64 = (0..out.len())
            .map(|i| {
                let (a, b) = (out[i], out[(i + 1) % out.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum();
        if area < 0.0 {
            out.reverse();
        }
        Ok(sketch(CrossSection::from_polygons_fill(vec![out])))
    });
    e.register_fn("svg", |d: Dynamic, w: Dynamic| svg(d, &w, None));
    e.register_fn("svg", |d: Dynamic, w: Dynamic, view: Array| {
        svg(d, &w, Some(view))
    });
    e.register_fn("naca", |code: &str, c: Dynamic| {
        naca(code, pos(&c, "chord")?)
    });
    e.register_fn("gear", |m: Dynamic, teeth: i64| {
        gear(pos(&m, "gear module")?, teeth)
    });
    e.register_fn("+", |a: Sketch, b: Sketch| sketch(a.0.union(&b.0)));
    e.register_fn("-", |a: Sketch, b: Sketch| sketch(a.0.difference(&b.0)));
    e.register_fn("&", |a: Sketch, b: Sketch| sketch(a.0.intersection(&b.0)));
    e.register_fn("move", |s: Sketch, x: Dynamic, y: Dynamic| -> Res<Sketch> {
        Ok(sketch(s.0.translate(Vec2::new(num(&x)?, num(&y)?))))
    });
    e.register_fn("rotate", |s: Sketch, a: Dynamic| -> Res<Sketch> {
        Ok(sketch(s.0.rotate(num(&a)?)))
    });
    e.register_fn("offset", |s: Sketch, d: Dynamic| -> Res<Sketch> {
        Ok(sketch(s.0.offset_with_params(num(&d)?, 1, 2.0, 64)))
    });
    e.register_fn("fillet", |s: Sketch, r: Dynamic| -> Res<Sketch> {
        let r = pos(&r, "fillet radius")?;
        let o = |c: &CrossSection, d| c.offset_with_params(d, 1, 2.0, 64);
        Ok(sketch(o(&o(&o(&s.0, -r), 2.0 * r), -r)))
    });
    e.register_fn("extrude", |s: Sketch, h: Dynamic| {
        extrude(&s, pos(&h, "extrude height")?, 0.0, 1.0)
    });
    e.register_fn(
        "extrude",
        |s: Sketch, h: Dynamic, twist: Dynamic, top: Dynamic| {
            extrude(
                &s,
                pos(&h, "extrude height")?,
                num(&twist)?,
                num(&top)?.max(0.0),
            )
        },
    );
    e.register_fn("revolve", |s: Sketch| spin(&s, 360.0));
    e.register_fn("revolve", |s: Sketch, a: Dynamic| {
        spin(&s, num(&a)?.clamp(1.0, 360.0))
    });
    e
}

fn spin(s: &Sketch, angle: f64) -> Res<Solid> {
    if s.0.is_empty() || s.0.bounds().max.x <= 0.0 {
        return err("revolve() spins the part of a sketch at x > 0; this one has none");
    }
    let r = s.0.bounds().max.x;
    solid(Manifold::revolve(&s.0.to_polygons(), facets(r), angle))
}

/// Run a script and build its model. `set` overrides parameter values.
pub fn build(
    src: &str,
    set: &HashMap<String, f64>,
    cancel: Arc<AtomicBool>,
) -> Result<Model, String> {
    let state = Arc::new(Mutex::new(State::default()));
    let e = engine(state.clone(), set.clone(), cancel);
    let mut scope = Scope::new();
    scope.push_constant("PI", PI);
    // A kernel panic on odd geometry must not take the app (or a job) down.
    let last = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.eval_with_scope::<Dynamic>(&mut scope, src)
    }))
    .map_err(|_| {
        "the geometry kernel failed on this shape; try slightly different sizes".to_string()
    })?
    .map_err(|e| e.to_string())?;
    drop(e);
    let mut st = std::mem::take(&mut *state.lock().unwrap());
    if let Some(s) = last.try_cast::<Solid>() {
        st.parts.push((
            if st.parts.is_empty() {
                "Model"
            } else {
                "Result"
            }
            .into(),
            DEFAULT_COLOR,
            s,
        ));
    }
    st.parts.retain(|p| !p.2.0.is_empty());
    if st.parts.is_empty() {
        return Err(
            "The script made no solid. End it with a shape, or call part(\"name\", shape).".into(),
        );
    }
    let whole = if st.parts.len() == 1 {
        st.parts[0].2.0.clone()
    } else {
        let all: Vec<_> = st.parts.iter().map(|p| (*p.2.0).clone()).collect();
        Arc::new(Manifold::batch_boolean(&all, OpType::Add))
    };
    let parts = st
        .parts
        .into_iter()
        .map(|(name, color, s)| Part {
            name,
            color,
            mesh: Mesh::from_solid(&s.0),
        })
        .collect();
    Ok(Model {
        parts,
        mesh: Mesh::from_solid(&whole),
        solid: whole,
        params: st.params,
        log: st.log,
    })
}

/// Told apart while they are being made; the finished model has its own colours.
const TONES: [[u8; 3]; 6] = [
    DEFAULT_COLOR,
    [232, 163, 98],
    [120, 184, 150],
    [201, 134, 176],
    [214, 194, 110],
    [150, 140, 214],
];

/// The solids standing after an unfinished script, and which one its last
/// statement worked on. Sketches show as thin plates.
pub fn preview(src: &str, cancel: Arc<AtomicBool>) -> Result<(Vec<Part>, Option<usize>), String> {
    let state = Arc::new(Mutex::new(State::default()));
    let e = engine(state.clone(), HashMap::new(), cancel);
    let mut scope = Scope::new();
    scope.push_constant("PI", PI);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.run_with_scope(&mut scope, src)
    }))
    .map_err(|_| "the geometry kernel failed".to_string())?
    .map_err(|e| e.to_string())?;
    drop(e);
    let ends = live::statements(src);
    let mut list: Vec<&str> = ends
        .iter()
        .enumerate()
        .map(|(i, e)| &src[if i == 0 { 0 } else { ends[i - 1] }..*e])
        .collect();
    // A closing brace at the very end may look unfinished; here it is not.
    list.push(&src[ends.last().copied().unwrap_or(0)..]);
    list.retain(|s| !s.trim().is_empty());
    let now = list.last().map_or(Vec::new(), |s| live::changed(s));
    let mut found = std::mem::take(&mut *state.lock().unwrap()).parts;
    let mut active = (!found.is_empty() && now.is_empty()).then(|| found.len() - 1);
    let mut made = 0;
    for (name, _, value) in scope.iter() {
        // By order of making, so a piece keeps its tone from step to step.
        let shape = value.is::<Solid>() || value.is::<Sketch>();
        let tone = TONES[made % TONES.len()];
        made += usize::from(shape);
        let current = now.contains(&name);
        // What went into something else has stepped aside.
        if !live::standing(&list, name) {
            continue;
        }
        let solids: Vec<Solid> = if let Some(s) = value.clone().try_cast::<Solid>() {
            vec![s]
        } else if let Some(s) = value.clone().try_cast::<Sketch>() {
            extrude(&s, 0.4, 0.0, 1.0).into_iter().collect()
        } else if let Some(l) = value.try_cast::<Array>() {
            l.into_iter()
                .filter_map(|d| d.try_cast::<Solid>())
                .collect()
        } else {
            continue;
        };
        for s in solids {
            if s.0.is_empty() || found.iter().any(|f| Arc::ptr_eq(&f.2.0, &s.0)) {
                continue;
            }
            if current {
                active = Some(found.len());
            }
            found.push((name.into(), tone, s));
        }
    }
    let parts = found
        .into_iter()
        .map(|(name, color, s)| Part {
            name,
            color,
            mesh: Mesh::from_solid(&s.0),
        })
        .collect();
    Ok((parts, active))
}

pub fn build_simple(src: &str) -> Result<Model, String> {
    build(src, &HashMap::new(), Arc::new(AtomicBool::new(false)))
}

/// Write a slider's value back into the script, so the script stays the one
/// source of truth. Returns None if the default there is not a plain number.
pub fn bake_param(src: &str, p: &Param) -> Option<String> {
    let func = if p.whole { "count" } else { "param" };
    let quoted = format!("\"{}\"", p.name);
    let mut from = 0;
    while let Some(i) = src[from..].find(&quoted) {
        let at = from + i;
        from = at + quoted.len();
        let line = &src[src[..at].rfind('\n').map_or(0, |n| n + 1)..at];
        let called = src[..at]
            .trim_end()
            .strip_suffix('(')
            .is_some_and(|s| s.trim_end().ends_with(func));
        if line.contains("//") || !called {
            continue;
        }
        let comma = from + src[from..].find(',')?;
        let end = comma + 1 + src[comma + 1..].find(',')?;
        let old = &src[comma + 1..end];
        old.trim().parse::<f64>().ok()?;
        let new = if p.whole {
            format!("{}", p.value as i64)
        } else {
            let s = format!("{:.3}", p.value);
            let s = s.trim_end_matches('0');
            if s.ends_with('.') {
                format!("{s}0")
            } else {
                s.to_string()
            }
        };
        return Some(format!("{} {}{}", &src[..comma + 1], new, &src[end..]));
    }
    None
}
