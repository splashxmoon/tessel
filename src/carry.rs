//! Sweeps that twist, grow or follow a second line, and lofts through outlines
//! that lie on any planes, with a say in how they leave the first and meet the
//! last.
use super::*;

/// What a map of settings holds; anything else in it is a mistake worth telling.
fn settings(m: &Map, known: &[&str], of: &str) -> Res<()> {
    match m.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => err(format!(
            "{of} has no setting \"{k}\". It takes {}",
            known.join(", ")
        )),
        None => Ok(()),
    }
}
fn number(m: &Map, name: &str) -> Res<Option<f64>> {
    m.get(name).map(num).transpose()
}

/// A smooth curve through points, as sweep() goes.
fn curve(p: &[Vec3], ring: bool) -> Vec<Vec3> {
    let n = p.len();
    if n == 2 {
        return p.to_vec();
    }
    let at = |i: isize| {
        if ring {
            p[i.rem_euclid(n as isize) as usize]
        } else if i < 0 {
            p[0] * 2.0 - p[1]
        } else {
            (p.get(i as usize).copied()).unwrap_or(p[n - 1] * 2.0 - p[n - 2])
        }
    };
    let mut out = vec![p[0]];
    for i in 0..(if ring { n } else { n - 1 }) as isize {
        let q = [i - 1, i, i + 1, i + 2].map(at);
        for k in 1..=16 {
            let w = weights(f64::from(k) / 16.0);
            out.push(q[0] * w[0] + q[1] * w[1] + q[2] * w[2] + q[3] * w[3]);
        }
    }
    if ring {
        out.pop();
    }
    out
}

fn sweep(s: &Sketch, path: Array, how: &Map) -> Res<Solid> {
    settings(how, &["twist", "scale", "guide", "bend"], "sweep()")?;
    let mut path = points(path)?;
    path.dedup_by(|a, b| size(*a - *b) < 1e-6);
    if path.len() < 2 {
        return err("sweep() needs a path of at least two different points");
    }
    let twist = number(how, "twist")?.unwrap_or(0.0);
    let grow = number(how, "scale")?.unwrap_or(1.0);
    if grow <= 0.0 {
        return err("the scale of a sweep is above zero: 0.5 ends at half the size, 2 at twice");
    }
    let bend = number(how, "bend")?;
    let guide = match how.get("guide") {
        Some(g) => match g.clone().into_array() {
            Ok(a) => Some(points(a)?),
            Err(_) => return err("the guide of a sweep is a list of [x, y, z] points"),
        },
        None => None,
    };
    if guide.is_some() && (grow != 1.0 || twist != 0.0) {
        return err(
            "a guide already says how the sweep turns and grows; leave out twist and scale",
        );
    }
    let ring = path.len() > 3 && size(path[0] - path[path.len() - 1]) < 1e-6;
    if ring && (twist != 0.0 || grow != 1.0 || guide.is_some() || bend.is_some()) {
        return err("a closed path takes no twist, scale, guide or bend: end it somewhere else");
    }
    if ring {
        return super::super::sweep(s, &path, None);
    }
    let shape = s.0.to_polygons();
    if shape.is_empty() {
        return err("cannot sweep an empty sketch");
    }
    let mut line: Vec<Vec3> = match bend {
        Some(r) if r <= 0.0 => return err("the bend of a sweep is a radius above zero"),
        Some(r) => bent(&path, r)?.into_iter().map(|l| l.0).collect(),
        None => curve(&path, false),
    };
    // Short enough steps to follow a twist or a guide.
    let long: f64 = line.windows(2).map(|w| size(w[1] - w[0])).sum();
    let parts = if guide.is_some() {
        96.0
    } else {
        (twist.abs() / 5.0).ceil().clamp(1.0, 3000.0)
    };
    let most = long / parts;
    let mut fine = vec![line[0]];
    for w in line.windows(2) {
        let k = (size(w[1] - w[0]) / most - 1e-6).ceil().max(1.0) as usize;
        fine.extend((1..=k).map(|i| w[0] + (w[1] - w[0]) * (i as f64 / k as f64)));
    }
    line = fine;
    let last = line.len() - 1;
    let way: Vec<Vec3> = (0..=last)
        .map(|i| unit(line[(i + 1).min(last)] - line[i.saturating_sub(1)]))
        .collect();
    let mut up = if way[0].z.abs() > 0.99 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let reach = (shape.iter().flatten())
        .map(|p| p.x.hypot(p.y))
        .fold(0.0, f64::max);
    let lead = guide.map(|g| if g.len() > 1 { curve(&g, false) } else { g });
    let (mut done, mut first) = (0.0, None);
    // How far from the path the outline may reach, and where that is so.
    let mut tight = (f64::INFINITY, 0.0);
    let mut frames = Vec::new();
    let mut before = 0.0;
    for i in 0..=last {
        let (p, t) = (line[i], way[i]);
        let right = unit(cross(up, t));
        up = cross(t, right);
        if i > 0 {
            done += size(p - line[i - 1]);
        }
        let k = done / long;
        let (turned, big) = match &lead {
            None => ((twist * k).to_radians(), 1.0 + (grow - 1.0) * k),
            Some(g) => {
                let Some(q) = level(g, p, t, long / last as f64) else {
                    return err(format!(
                        "the guide does not run beside the whole path: it is missing {} mm along it. It has to start and end level with the path",
                        short(done)
                    ));
                };
                let (x, y) = (dot(q - p, right), dot(q - p, up));
                let (far, a) = (x.hypot(y), y.atan2(x));
                let (far0, a0) = *first.get_or_insert((far, a));
                if far0 < 1e-3 || far < 1e-3 {
                    return err(
                        "the guide has to stay clear of the path; it sets how far the outline reaches",
                    );
                }
                (a - a0, far / far0)
            }
        };
        if i > 0 {
            let turn = dot(way[i - 1], t).clamp(-1.0, 1.0).acos();
            let most = size(p - line[i - 1]) * 1.02 / (turn * big.max(before)).max(1e-9);
            if most < tight.0 {
                tight = (most, done);
            }
        }
        before = big;
        let (sin, cos) = turned.sin_cos();
        frames.push((
            p,
            (right * cos + up * sin) * big,
            (up * cos - right * sin) * big,
        ));
    }
    if reach > tight.0 {
        return err(format!(
            "that path bends too sharply {} mm along it: there the sketch may reach {} mm from the path, not {}. Use a smaller sketch, a smaller scale or a gentler path",
            short(tight.1),
            short((tight.0 * 100.0).floor() / 100.0),
            short(reach)
        ));
    }
    let mut out = Manifold::empty();
    for hole in [false, true] {
        for l in &shape {
            let n = l.len();
            let area: f64 = (0..n)
                .map(|i| l[i].x * l[(i + 1) % n].y - l[(i + 1) % n].x * l[i].y)
                .sum();
            if (area < 0.0) != hole {
                continue;
            }
            let mut end = l.clone();
            // The sides of a turning section curve, so they need points between the corners.
            if twist != 0.0 || lead.is_some() {
                end = (0..n)
                    .flat_map(|i| {
                        let (a, b) = (l[i], l[(i + 1) % n]);
                        let k = ((b.x - a.x).hypot(b.y - a.y) / (reach / 12.0))
                            .ceil()
                            .max(1.0);
                        (0..k as usize).map(move |j| a + (b - a) * (j as f64 / k))
                    })
                    .collect();
            }
            if hole {
                end.reverse();
            }
            let rings: Vec<Vec<Vec3>> = frames
                .iter()
                .map(|(p, r, u)| end.iter().map(|q| *p + *r * q.x + *u * q.y).collect())
                .collect();
            let op = if hole { OpType::Subtract } else { OpType::Add };
            out = out.boolean(&skin(&rings, &end, &end)?.0, op);
        }
    }
    solid(out)
}
/// Where a line passes the plane through `p` square to `t`, nearest to `p`.
fn level(g: &[Vec3], p: Vec3, t: Vec3, slack: f64) -> Option<Vec3> {
    let h = |q: Vec3| dot(q - p, t);
    let mut best: Option<Vec3> = None;
    let mut take = |q: Vec3| {
        if best.is_none_or(|b| size(q - p) < size(b - p)) {
            best = Some(q);
        }
    };
    for w in g.windows(2) {
        let (a, b) = (h(w[0]), h(w[1]));
        if (a <= 0.0) != (b <= 0.0) {
            take(w[0] + (w[1] - w[0]) * (a / (a - b)));
        }
    }
    if best.is_none() {
        // Ends that stop a hair short still count.
        for (a, b) in [(g.first()?, g.get(1)?), (g.last()?, g.get(g.len() - 2)?)] {
            let (d, run) = (h(*a), dot(*a - *b, t));
            if d.abs() < slack.min(0.5) && run.abs() > 1e-9 {
                return Some(*a - (*a - *b) * (d / run));
            }
        }
    }
    best
}

/// One outline of a loft where it stands: its middle, the way through it, and its points.
struct Stage {
    mid: Vec3,
    n: Vec3,
    pts: Vec<Vec3>,
}

fn loft(list: Vec<(Sketch, Vec3, Vec3)>, how: &Map) -> Res<Solid> {
    settings(how, &["smooth", "start", "end"], "loft()")?;
    if list.len() < 2 {
        return err("loft() needs at least two sketches");
    }
    let (start, end) = (number(how, "start")?, number(how, "end")?);
    if start.into_iter().chain(end).any(|v| v < 0.0) {
        return err(
            "start and end of a loft are 0 or more: how strongly it leaves an outline straight on",
        );
    }
    let smooth = match how.get("smooth") {
        Some(d) => match d.as_bool() {
            Ok(b) => b,
            Err(_) => return err("smooth is true or false"),
        },
        None => true,
    };
    let mut all = Vec::new();
    for (s, p, n) in &list {
        let line = outline(s, "loft()")?;
        let [x, y, z] = heal::frame(*n);
        let pts: Vec<Vec3> = line.iter().map(|q| *p + x * q.x + y * q.y).collect();
        let mid = pts.iter().fold(HERE, |a, q| a + *q) * (1.0 / pts.len() as f64);
        all.push(Stage { mid, n: z, pts });
    }
    // Every outline looks the way the loft goes.
    for i in 0..all.len() {
        let go = all[(i + 1).min(all.len() - 1)].mid - all[i.saturating_sub(1)].mid;
        if size(go) < 1e-6 {
            return err("two outlines of that loft lie on top of each other; move them apart");
        }
        let lean = dot(unit(go), all[i].n);
        if lean.abs() < 0.05 {
            return err(format!(
                "outline {} of the loft is seen edge-on from the others; turn its plane to face them",
                i + 1
            ));
        }
        if lean < 0.0 {
            all[i].n *= -1.0;
            all[i].pts.reverse();
        }
    }
    // Seen flat, each turned with the way so that like lies over like.
    let mut x = heal::frame(all[0].n)[0];
    let mut views = Vec::new();
    let mut before = all[0].n;
    for s in &all {
        let k = cross(before, s.n);
        if size(k) > 1e-9 {
            x = applied(about(k, size(k).atan2(dot(before, s.n)).to_degrees()), x);
        }
        before = s.n;
        x = unit(x - s.n * dot(x, s.n));
        views.push((x, cross(s.n, x)));
    }
    let flat: Vec<Vec<Vec2>> = all
        .iter()
        .zip(&views)
        .map(|(s, (x, y))| {
            let at = |q: &Vec3| Vec2::new(dot(*q - s.mid, *x), dot(*q - s.mid, *y));
            s.pts.iter().map(at).collect()
        })
        .collect();
    let flat = matched(&flat);
    let rings: Vec<Vec<Vec3>> = flat
        .iter()
        .zip(all.iter().zip(&views))
        .map(|(l, (s, (x, y)))| l.iter().map(|q| s.mid + *x * q.x + *y * q.y).collect())
        .collect();
    let ways: Vec<Vec3> = all.iter().map(|s| s.n).collect();
    let try_it = |k: f64| {
        between(
            &rings,
            &all,
            &ways,
            smooth,
            start.map(|v| v * k),
            end.map(|v| v * k),
        )
    };
    let Some(skins) = try_it(1.0) else {
        let less = [0.8, 0.6, 0.4, 0.2, 0.1]
            .into_iter()
            .find(|k| try_it(*k).is_some());
        let set = start.unwrap_or(0.0).max(end.unwrap_or(0.0)) > 0.0;
        return err(match less {
            Some(k) if set => format!(
                "the loft folds over itself. It works with {}",
                [("start", start), ("end", end)]
                    .iter()
                    .filter_map(|(w, v)| v.map(|v| format!("{w} {}", short(v * k))))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
            _ if smooth && all.len() > 2 && between(&rings, &all, &ways, false, None, None).is_some() => {
                "the smooth loft folds over itself. It works with smooth: false, or with the outlines further apart".into()
            }
            _ => "the loft folds over itself: put the outlines further apart or turn them less against each other".into(),
        });
    };
    let last = flat.len() - 1;
    solid(skin(&skins, &flat[0], &flat[last])?.0.as_ref().clone())
}

/// All the rings of a loft; nothing where it would fold over.
fn between(
    rings: &[Vec<Vec3>],
    at: &[Stage],
    ways: &[Vec3],
    smooth: bool,
    start: Option<f64>,
    end: Option<f64>,
) -> Option<Vec<Vec<Vec3>>> {
    let (n, m) = (rings.len(), rings[0].len());
    let gap: Vec<f64> = at.windows(2).map(|w| size(w[1].mid - w[0].mid)).collect();
    let slope = |i: usize, j: usize| (rings[i + 1][j] - rings[i][j]) * (1.0 / gap[i]);
    // How each point travels through each outline, per mm of the way.
    // Straight on at an end, faster where the way is longer, so that a bend keeps its width.
    let on = |i: usize, seg: usize, j: usize, k: f64| {
        ways[i] * (k * size(rings[seg + 1][j] - rings[seg][j]) / gap[seg])
    };
    let speed = |i: usize, j: usize| -> Vec3 {
        if i == 0 {
            return match start {
                Some(k) => on(0, 0, j, k),
                None if smooth && n > 2 => slope(0, j) * 1.5 - inner(&gap, &slope, 1, j) * 0.5,
                None => slope(0, j),
            };
        }
        if i == n - 1 {
            return match end {
                Some(k) => on(i, i - 1, j, k),
                None if smooth && n > 2 => {
                    slope(i - 1, j) * 1.5 - inner(&gap, &slope, i - 1, j) * 0.5
                }
                None => slope(i - 1, j),
            };
        }
        inner(&gap, &slope, i, j)
    };
    let mut out = vec![rings[0].clone()];
    for i in 0..n - 1 {
        let curved =
            (smooth && n > 2) || (i == 0 && start.is_some()) || (i == n - 2 && end.is_some());
        let steps = if curved { 24 } else { 1 };
        let ends: Vec<(Vec3, Vec3)> = (0..m)
            .map(|j| {
                if smooth {
                    return (speed(i, j), speed(i + 1, j));
                }
                (
                    if i == 0 { speed(0, j) } else { slope(i, j) },
                    if i == n - 2 {
                        speed(n - 1, j)
                    } else {
                        slope(i, j)
                    },
                )
            })
            .collect();
        for k in 1..=steps {
            let t = f64::from(k) / f64::from(steps);
            let (t2, t3) = (t * t, t * t * t);
            let (a, b) = (2.0 * t3 - 3.0 * t2 + 1.0, 3.0 * t2 - 2.0 * t3);
            let (c, d) = ((t3 - 2.0 * t2 + t) * gap[i], (t3 - t2) * gap[i]);
            out.push(if k == steps {
                rings[i + 1].clone()
            } else {
                (0..m)
                    .map(|j| rings[i][j] * a + rings[i + 1][j] * b + ends[j].0 * c + ends[j].1 * d)
                    .collect()
            });
        }
    }
    // Every point has to go forward, through a ring that has not turned over.
    let facing = |r: &[Vec3]| {
        let k = (0..m).fold(HERE, |a, j| a + cross(r[j] - r[0], r[(j + 1) % m] - r[0]));
        (unit(k), size(k))
    };
    for w in out.windows(2) {
        let (f, area) = facing(&w[0]);
        if area < 1e-9 || dot(facing(&w[1]).0, f) < 0.3 {
            return None;
        }
        if (0..m).any(|j| dot(w[1][j] - w[0][j], f) <= 0.0) {
            return None;
        }
    }
    Some(out)
}
fn inner(gap: &[f64], slope: &dyn Fn(usize, usize) -> Vec3, i: usize, j: usize) -> Vec3 {
    let (a, b) = (gap[i - 1], gap[i]);
    (slope(i - 1, j) * b + slope(i, j) * a) * (1.0 / (a + b))
}

pub(super) fn add(e: &mut Engine) {
    e.register_fn("sweep", |s: Sketch, path: Array, how: Map| {
        sweep(&s, path, &how)
    });
    // Lying where their planes are.
    let placed = |l: Array, how: &Map| -> Res<Solid> {
        let mut list = Vec::new();
        for (i, d) in l.into_iter().enumerate() {
            let Some(s) = d.try_cast::<Sketch>() else {
                return err("loft() takes a list of sketches");
            };
            let Some((p, n)) = drawn::lies(&s) else {
                return err(format!(
                    "sketch {} of the loft lies nowhere yet: give it a place with .at([x, y, z], [nx, ny, nz]), or give loft() a list of heights",
                    i + 1
                ));
            };
            list.push((s, p, n));
        }
        loft(list, how)
    };
    e.register_fn("loft", move |l: Array| placed(l, &Map::new()));
    e.register_fn("loft", move |l: Array, how: Map| placed(l, &how));
    e.register_fn("loft", |l: Array, z: Array, how: Map| -> Res<Solid> {
        if l.len() != z.len() {
            return err("loft() needs one height for each sketch");
        }
        let up = Vec3::new(0.0, 0.0, 1.0);
        let mut list = Vec::new();
        let mut lies = None;
        for (d, z) in l.into_iter().zip(&z) {
            let Some(s) = d.try_cast::<Sketch>() else {
                return err("loft() takes a list of sketches and a list of heights");
            };
            lies = lies.or(Some(s.clone()));
            list.push((s, up * num(z)?, up));
        }
        if list.windows(2).any(|w| w[1].1.z <= w[0].1.z) {
            return err("loft() needs heights that go up");
        }
        let made = loft(list, &how)?;
        match lies {
            Some(s) => drawn::stood(&s, made),
            None => Ok(made),
        }
    });
}
