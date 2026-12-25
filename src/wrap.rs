//! Sketches, letters and pictures laid on a face, flat or round, and lists of
//! places that fill a face.
use super::*;
use crate::faces::{Skin, heal, reshape::Form};

/// A face to lay things on. `x` runs to the right and `y` up as one looks at
/// it, `out` is away from the material, and all are taken at the place `p`.
enum Bed {
    Flat {
        p: Vec3,
        n: Vec3,
    },
    Round {
        p: Vec3,
        axis: Vec3,
        x: Vec3,
        /// From the axis to the place.
        ray: Vec3,
        r: f64,
        /// 1 on the outside of a rod, -1 on the wall of a hole.
        side: f64,
    },
    Cone {
        tip: Vec3,
        axis: Vec3,
        x: Vec3,
        ray: Vec3,
        /// From the tip to the place, along the wall.
        along: f64,
        sin: f64,
        cos: f64,
        /// 1 when the tip is above the place.
        up: f64,
        side: f64,
    },
}

fn bed(m: &Manifold, p: Vec3, n: Vec3) -> Result<(Bed, f64, f64), String> {
    let (form, lo, hi) = heal::run_of(m, p, n)?;
    let (on, axis, r, hole, cone) = match form {
        Form::Flat { p, n } => return Ok((Bed::Flat { p, n }, 0.0, 0.0)),
        Form::Round {
            p,
            axis,
            r,
            hole,
            cone,
        } => (p, axis, r, hole, cone),
    };
    let side = if hole { -1.0 } else { 1.0 };
    let off = p - on;
    let ray = unit(if size(off) > 1e-6 {
        off - axis * dot(off, axis)
    } else {
        (n - axis * dot(n, axis)) * side
    });
    let x = cross(axis, ray) * side;
    if !cone {
        let bed = Bed::Round {
            p: on,
            axis,
            x,
            ray,
            r,
            side,
        };
        return Ok((bed, lo, hi));
    }
    let s = Skin::of(m);
    let face = s.face_at(p, unit(n))?;
    let (mut lean, mut tip, mut count) = (0.0, 0.0, 0.0);
    let own: Vec<usize> = (0..s.tris.len()).filter(|i| s.face[*i] == face).collect();
    for i in &own {
        lean += dot(s.normal[*i], axis) / own.len() as f64;
    }
    let (sin, up) = (lean.abs(), (lean * side).signum());
    let cos = (1.0 - sin * sin).sqrt();
    for i in &own {
        for v in s.tris[*i] {
            let q = s.verts[v] - on;
            let h = dot(q, axis);
            tip += h + up * size(q - axis * h) * cos / sin;
            count += 1.0;
        }
    }
    let tip: f64 = tip / count;
    Ok((
        Bed::Cone {
            tip: on + axis * tip,
            axis,
            x,
            ray,
            along: tip.abs() / cos,
            sin,
            cos,
            up,
            side,
        },
        lo,
        hi,
    ))
}

impl Bed {
    /// How far round a point of the sketch comes to lie, in radians.
    fn turn(&self, u: f64, v: f64) -> f64 {
        match self {
            Bed::Flat { .. } => 0.0,
            Bed::Round { r, .. } => u / r,
            Bed::Cone { along, sin, up, .. } => u.atan2(along - up * v) / sin,
        }
    }
    /// A point `u` to the right, `v` up and `h` off the face. Lengths on the face stay true.
    fn at(&self, u: f64, v: f64, h: f64) -> Vec3 {
        let (s, c) = self.turn(u, v).sin_cos();
        match self {
            Bed::Flat { p, n } => {
                let [x, y, z] = heal::frame(*n);
                *p + x * u + y * v + z * h
            }
            Bed::Round {
                p,
                axis,
                x,
                ray,
                r,
                side,
            } => *p + *axis * v + (*ray * c + *x * s) * (r + h * side),
            Bed::Cone {
                tip,
                axis,
                x,
                ray,
                along,
                sin,
                cos,
                up,
                side,
            } => {
                let far = u.hypot(along - up * v);
                let ray = *ray * c + *x * s;
                *tip - *axis * (up * far * cos)
                    + ray * (far * sin)
                    + (ray * *cos + *axis * (up * sin)) * (h * side)
            }
        }
    }
}

/// A sketch laid on a face and cut `depth` into it, or raised when below zero.
fn wrap(s: &Solid, art: &Sketch, p: Vec3, n: Vec3, depth: f64, deg: f64) -> Res<Solid> {
    if depth == 0.0 {
        return err("wrap() needs a depth; below zero raises the sketch");
    }
    if art.0.is_empty() {
        return err("there is nothing in that sketch to lay on the face");
    }
    let art = art.0.rotate(deg);
    let (bed, lo, hi) = told(bed(&s.0, p, n))?;
    let b = art.bounds();
    let (wide, tall) = (b.max.x - b.min.x, b.max.y - b.min.y);
    // How far the flats of a round face lie inside the true circle.
    let (mut sag, mut step, mut room) = (0.0, 0.0, 1.0);
    let radius = match &bed {
        Bed::Flat { .. } => None,
        Bed::Round { r, .. } => Some(*r),
        Bed::Cone { along, sin, .. } => {
            if b.min.y.abs().max(b.max.y.abs()) >= *along {
                return err(format!(
                    "the sketch is {} mm high and reaches past the tip of that cone; make it smaller",
                    short(tall)
                ));
            }
            Some(along * sin)
        }
    };
    if let Some(r) = radius {
        sag = r * (1.0 - (PI / f64::from(facets(r))).cos()) + 0.01;
        step = (r * 0.09).max(0.3);
        let round = |q: &Vec2| bed.turn(q.x, q.y);
        let (l, h) = art
            .to_polygons()
            .iter()
            .flatten()
            .map(round)
            .fold((f64::MAX, f64::MIN), |(l, h), a| (l.min(a), h.max(a)));
        if h - l >= 2.0 * PI - 1e-3 || h >= PI * 1.99 || l <= -PI * 1.99 {
            return err(format!(
                "the sketch is {} mm wide and would run right round into itself; up to {} mm goes round that face",
                short(wide),
                short(wide * (2.0 * PI - 0.05) / (h - l))
            ));
        }
        let hole = matches!(&bed, Bed::Round { side, .. } | Bed::Cone { side, .. } if *side < 0.0);
        // Into a rod or towards the axis of a hole there is only so much room.
        let toward = if hole { -depth } else { depth };
        if toward >= r * 0.95 {
            return err(format!(
                "{} mm reaches the axis of that face; up to {} mm works",
                short(depth.abs()),
                short((r * 0.9 * 10.0).floor() / 10.0)
            ));
        }
        if hole {
            room = (r * 0.5).min(1.0);
        }
    }
    let (from, to, op) = if depth > 0.0 {
        (-depth, room + sag, OpType::Subtract)
    } else {
        (-0.2 - 2.0 * sag, -depth, OpType::Add)
    };
    let up = Manifold::extrude(&art.to_polygons(), to - from, 0, 0.0, Vec2::new(1.0, 1.0))
        .translate(Vec3::new(0.0, 0.0, from));
    let up = if step > 0.0 {
        // Fine enough to bend, but no finer than the view can carry.
        let least = (art.area() / 20000.0).sqrt();
        up.refine_to_length(step.max(least))
    } else {
        up
    };
    let bent = up.warp(|q| *q = bed.at(q.x, q.y, q.z));
    let bent = solid(bent)?;
    if radius.is_some() {
        let ends = if let Bed::Cone { cos, .. } = &bed {
            [lo / cos, hi / cos]
        } else {
            [lo, hi]
        };
        if b.min.y < ends[0] - 0.01 || b.max.y > ends[1] + 0.01 {
            let say = format!(
                "the sketch is {} mm high and runs past the end of that face, which has {} mm below the place and {} mm above it",
                short(tall),
                short(-ends[0]),
                short(ends[1])
            );
            if depth < 0.0 {
                return err(say);
            }
            note(say);
        }
    }
    let out = s.0.boolean(&bent.0, op);
    if out.is_empty() {
        return err("nothing would be left of the shape");
    }
    s.keeps(out)
}

/// Is a point inside these outlines, holes counted?
fn inside(all: &[Vec<Vec2>], p: [f64; 2]) -> bool {
    let mut odd = false;
    for l in all {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            if (a.y > p[1]) != (b.y > p[1]) && p[0] < a.x + (b.x - a.x) * (p[1] - a.y) / (b.y - a.y)
            {
                odd = !odd;
            }
        }
    }
    odd
}
/// Places in rows that fill a flat face, none nearer its rim than `edge`.
fn fill(m: &Manifold, p: Vec3, n: Vec3, step: f64, edge: f64, kind: &str) -> Res<Array> {
    let hex = match kind {
        "hex" => true,
        "square" => false,
        _ => {
            return err(format!(
                "a face is filled in a \"hex\" or a \"square\" pattern, not \"{kind}\""
            ));
        }
    };
    let (rims, on, n) = told(heal::outline(m, p, n))?;
    let area = CrossSection::new(
        rims.iter()
            .map(|l| l.iter().map(|q| Vec2::new(q[0], q[1])).collect())
            .collect(),
    );
    let within = |edge: f64| area.offset_with_params(-edge, 1, 2.0, 64);
    // A place exactly on the limit counts.
    let kept = within(edge - 1e-4);
    if kept.is_empty() {
        let most = heal::most(edge, |e| !within(e).is_empty());
        return err(format!(
            "no place on that face is {} mm from its rim{}",
            short(edge),
            most.map_or(String::new(), |m| format!("; up to {} mm works", short(m)))
        ));
    }
    let b = kept.bounds();
    let down = if hex { step * 3f64.sqrt() / 2.0 } else { step };
    let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
    if (w / step + 1.0) * (h / down + 1.0) > 6000.0 {
        return err(format!(
            "that makes more than 6000 places; use a step of {} mm or more",
            short(((w + step) * (h + down) / 5000.0).sqrt().ceil())
        ));
    }
    let shape = kept.to_polygons();
    let [x, y, _] = heal::frame(n);
    // Rows centred on the face, whichever of on and between fits more.
    let spread = |half: [f64; 2]| {
        let mut out = Vec::new();
        let mid = (b.min + b.max) * 0.5;
        let (nx, ny) = ((w / step).ceil() as i64 + 1, (h / down).ceil() as i64 + 1);
        for j in -ny..=ny {
            for i in -nx..=nx {
                let shift = if hex && j.rem_euclid(2) == 1 {
                    0.5
                } else {
                    0.0
                };
                let q = [
                    mid.x + (i as f64 + shift + half[0]) * step,
                    mid.y + (j as f64 + half[1]) * down,
                ];
                if inside(&shape, q) {
                    out.push(q);
                }
            }
        }
        out
    };
    let best = [[0.0, 0.0], [0.5, 0.0], [0.0, 0.5], [0.5, 0.5]]
        .map(spread)
        .into_iter()
        .reduce(|a, b| if b.len() > a.len() { b } else { a })
        .unwrap_or_default();
    if best.is_empty() {
        return err("no place fits on that face; use a smaller step");
    }
    let round = |v: f64| (v * 1e6).round() / 1e6;
    Ok(best
        .into_iter()
        .map(|q| on + x * q[0] + y * q[1])
        .map(|p| listed(Vec3::new(round(p.x), round(p.y), round(p.z))))
        .collect())
}

/// A list of faces, each [[x, y, z], [nx, ny, nz]].
fn faces_of(l: Array, what: &str) -> Res<Vec<(Vec3, Vec3)>> {
    let all = l
        .into_iter()
        .map(|f| match f.into_array() {
            Ok(f) if f.len() == 2 => {
                let l = points(f)?;
                Ok((l[0], l[1]))
            }
            _ => err(format!(
                "{what} takes a list of faces, each [[x, y, z], [nx, ny, nz]]"
            )),
        })
        .collect::<Res<Vec<_>>>()?;
    if all.is_empty() {
        return err(format!("{what} needs a face or more"));
    }
    Ok(all)
}

pub(super) fn add(e: &mut Engine) {
    let lay = |s: &Solid, art: &Sketch, p: &Array, n: &Array, d: &Dynamic, deg: f64| {
        let n = direction(n, "the way a face looks")?;
        wrap(s, art, point(p)?, n, num(d)?, deg)
    };
    e.register_fn(
        "wrap",
        move |s: Solid, art: Sketch, p: Array, n: Array, d: Dynamic| lay(&s, &art, &p, &n, &d, 0.0),
    );
    e.register_fn(
        "wrap",
        move |s: Solid, art: Sketch, p: Array, n: Array, d: Dynamic, deg: Dynamic| {
            lay(&s, &art, &p, &n, &d, num(&deg)?)
        },
    );
    e.register_fn(
        "fill_face",
        |s: Solid, p: Array, n: Array, step: Dynamic, edge: Dynamic, kind: &str| -> Res<Array> {
            let n = direction(&n, "the way a face looks")?;
            let (step, edge) = (pos(&step, "the step")?, num(&edge)?.max(0.0));
            fill(&s.0, point(&p)?, n, step, edge, kind)
        },
    );
    let perforate = |s: Solid,
                     [p, n]: [Array; 2],
                     [d, step, edge]: [Dynamic; 3],
                     kind: &str,
                     depth: f64|
     -> Res<Solid> {
        let (p, n) = (point(&p)?, direction(&n, "the way a face looks")?);
        let (d, step) = (pos(&d, "hole diameter")?, pos(&step, "the step")?);
        let edge = num(&edge)?.max(0.0);
        if step <= d {
            return err(format!(
                "holes of {} mm every {} mm run into each other; use a step above {}",
                short(d),
                short(step),
                short(d)
            ));
        }
        let at = points(fill(&s.0, p, n, step, edge + d / 2.0, kind)?)?;
        let b = s.0.bounding_box();
        let deep = if depth > 0.0 {
            depth
        } else {
            size(b.max - b.min) + 1.0
        };
        let bit = Manifold::cylinder(deep + 1.0, d / 2.0, d / 2.0, facets(d / 2.0))
            .translate(Vec3::new(0.0, 0.0, -deep));
        let bits: Vec<Manifold> = at.iter().map(|p| faces::stand(&bit, *p, n)).collect();
        s.keeps(s.0.boolean(
            &Manifold::batch_boolean(&bits, OpType::Add),
            OpType::Subtract,
        ))
    };
    e.register_fn(
        "fill_holes",
        move |s: Solid,
              p: Array,
              n: Array,
              d: Dynamic,
              step: Dynamic,
              edge: Dynamic,
              kind: &str| { perforate(s, [p, n], [d, step, edge], kind, 0.0) },
    );
    #[rustfmt::skip]
    e.register_fn(
        "fill_holes",
        move |s: Solid, p: Array, n: Array, d: Dynamic, step: Dynamic, edge: Dynamic, kind: &str, depth: Dynamic| {
            perforate(s, [p, n], [d, step, edge], kind, pos(&depth, "hole depth")?)
        },
    );

    // ---- Copies at places ----
    e.register_fn("at_each", |s: Solid, at: Array| -> Res<Solid> {
        let at = points(at)?;
        some(&s, at.len() as i64, &[], |i| (STILL, at[i as usize]))
    });
    e.register_fn("at_each", |s: Solid, at: Array, n: Array| -> Res<Solid> {
        let (at, n) = (points(at)?, direction(&n, "the way a face looks")?);
        let [x, y, z] = heal::frame(n);
        let t = [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]];
        some(&s, at.len() as i64, &[], |i| (t, at[i as usize]))
    });
    e.register_fn(
        "along",
        |s: Solid, path: Array, n: Dynamic, how: &str| -> Res<Solid> {
            if how != "turn" {
                return err(format!(
                    "a pattern along a path keeps its direction, or turns with it: \"turn\", not \"{how}\""
                ));
            }
            let (path, n) = (points(path)?, whole(&n)?);
            let at = along(&path, n)?;
            // The way the path runs at each place, and the least turn to get there.
            let way = |p: Vec3| {
                let near = path.windows(2).filter(|w| size(w[1] - w[0]) > 1e-9);
                near.min_by(|a, b| off(p, a[0], a[1]).total_cmp(&off(p, b[0], b[1])))
                    .map_or(Vec3::new(1.0, 0.0, 0.0), |w| unit(w[1] - w[0]))
            };
            let mut turns = vec![STILL];
            for i in 1..at.len() {
                let (a, b) = (way(at[i - 1]), way(at[i]));
                let k = cross(a, b);
                let deg = size(k).atan2(dot(a, b)).to_degrees();
                let axis = if size(k) > 1e-9 {
                    k
                } else {
                    heal::frame(a)[0]
                };
                turns.push(turn(about(axis, deg), turns[i - 1]));
            }
            some(&s, n, &[], |i| {
                let i = i as usize;
                (turns[i], at[i] - applied(turns[i], at[0]))
            })
        },
    );

    // ---- Whole faces ----
    e.register_fn(
        "delete_face",
        |s: Solid, p: Array, n: Array| -> Res<Solid> {
            s.keeps(told(heal::delete_faces(&s.0, &[(point(&p)?, point(&n)?)]))?)
        },
    );
    e.register_fn("delete_face", |s: Solid, l: Array| -> Res<Solid> {
        let l = faces_of(l, "delete_face()")?;
        s.keeps(told(heal::delete_faces(&s.0, &l))?)
    });
    e.register_fn(
        "thicken_face",
        |s: Solid, p: Array, n: Array, d: Dynamic| -> Res<Solid> {
            solid(told(heal::thicken(
                &s.0,
                &[(point(&p)?, point(&n)?)],
                num(&d)?,
            ))?)
        },
    );
    e.register_fn(
        "thicken_face",
        |s: Solid, l: Array, d: Dynamic| -> Res<Solid> {
            let l = faces_of(l, "thicken_face()")?;
            solid(told(heal::thicken(&s.0, &l, num(&d)?))?)
        },
    );
    let hollow = |s: &Solid, wall: &Dynamic, open: Array, own: Array| -> Res<Solid> {
        let wall = pos(wall, "wall")?;
        let open = if open.is_empty() {
            Vec::new()
        } else {
            faces_of(open, "shell()")?
        };
        let own = own
            .into_iter()
            .map(|f| match f.into_array() {
                Ok(mut f) if f.len() == 3 => {
                    let w = pos(&f[2], "the wall of a face")?;
                    f.pop();
                    let l = points(f)?;
                    Ok((l[0], l[1], w))
                }
                _ => err("a face with its own wall is written [[x, y, z], [nx, ny, nz], wall]"),
            })
            .collect::<Res<Vec<_>>>()?;
        let made = s.keeps(told(heal::shell(&s.0, wall, &open, &own))?)?;
        if !own.is_empty() {
            return Ok(made.lost("a shell with walls of different thickness"));
        }
        let open = open.iter().map(|(p, _)| [p.x, p.y, p.z]).collect();
        Ok(made.known(Body::of(Step::Shell(s.3.clone(), wall, open))))
    };
    e.register_fn("shell", move |s: Solid, wall: Dynamic, open: Array| {
        hollow(&s, &wall, open, Array::new())
    });
    e.register_fn(
        "shell",
        move |s: Solid, wall: Dynamic, open: Array, own: Array| {
            // Two points are one open face, as it has always been written.
            if open.first().is_some_and(|d| !d.is_array()) {
                let one = Dynamic::from_array(vec![open.into(), own.into()]);
                return hollow(&s, &wall, vec![one], Array::new());
            }
            hollow(&s, &wall, open, own)
        },
    );
    e.register_fn("split", |s: Solid, p: Array, n: Array| -> Res<Array> {
        let (p, n) = (point(&p)?, direction(&n, "the way a cut faces")?);
        let (a, b) = s.0.split_by_plane(n, dot(p, n));
        if a.is_empty() || b.is_empty() {
            return err("that plane does not pass through the shape");
        }
        Ok(vec![Dynamic::from(s.keeps(a)?), Dynamic::from(s.keeps(b)?)])
    });

    // ---- Sketches taken from a shape ----
    e.register_fn("at", |s: Sketch, p: Array, n: Array| -> Res<Sketch> {
        let n = direction(&n, "the way a sketch looks")?;
        Ok(drawn::lying((*s.0).clone(), point(&p)?, n))
    });
    e.register_fn(
        "face_outline",
        |s: Solid, p: Array, n: Array| -> Res<Sketch> {
            let n = direction(&n, "the way a face looks")?;
            let (rims, p, n) = told(heal::outline(&s.0, point(&p)?, n))?;
            let l = rims
                .iter()
                .map(|l| l.iter().map(|q| Vec2::new(q[0], q[1])).collect());
            Ok(drawn::lying(CrossSection::new(l.collect()), p, n))
        },
    );
    for (name, shadow) in [("section", false), ("shadow", true)] {
        e.register_fn(name, move |s: Solid, p: Array, n: Array| -> Res<Sketch> {
            let (p, n) = (point(&p)?, direction(&n, "the way a sketch looks")?);
            let seen = heal::laid(&s.0, p, n);
            let c = if shadow {
                seen.project()
            } else {
                seen.slice(0.0)
            };
            if c.is_empty() {
                return err("that plane does not pass through the shape");
            }
            Ok(drawn::lying(c, p, n))
        });
    }
}
fn off(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let d = b - a;
    let t = (dot(p - a, d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
    size(p - (a + d * t))
}
