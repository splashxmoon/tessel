//! What engineers reach for beyond plain shapes: standard hardware and the
//! holes for it, drawn paths, wings, propellers, threads, and checks a script
//! makes on itself. Sizes are the published nominal ones, in millimetres.
use super::*;
use rhai::Map;

/// One metric screw size with what goes with it.
struct Metric {
    d: f64,
    pitch: f64,
    /// ISO 273 clearance holes, fine and medium.
    close: f64,
    clear: f64,
    /// Drill for a cut thread.
    tap: f64,
    /// Socket head: diameter, height, key (ISO 4762).
    head: [f64; 3],
    /// Nut: across flats, height (ISO 4032).
    nut: [f64; 2],
    /// Washer: hole, outside, thickness (ISO 7089).
    washer: [f64; 3],
    /// Countersunk head, sharp edge to sharp edge (ISO 10642).
    sunk: f64,
    /// Heat-set insert: its hole, and its length where makers agree on one.
    insert: [f64; 2],
}
#[rustfmt::skip]
const METRIC: [Metric; 9] = [
    Metric { d: 2.0, pitch: 0.4, close: 2.2, clear: 2.4, tap: 1.6, head: [3.8, 2.0, 1.5], nut: [4.0, 1.6], washer: [2.2, 5.0, 0.3], sunk: 4.7, insert: [3.2, 3.0] },
    Metric { d: 2.5, pitch: 0.45, close: 2.7, clear: 2.9, tap: 2.05, head: [4.5, 2.5, 2.0], nut: [5.0, 2.0], washer: [2.7, 6.0, 0.5], sunk: 5.88, insert: [4.0, 0.0] },
    Metric { d: 3.0, pitch: 0.5, close: 3.2, clear: 3.4, tap: 2.5, head: [5.5, 3.0, 2.5], nut: [5.5, 2.4], washer: [3.2, 7.0, 0.5], sunk: 6.72, insert: [4.0, 5.7] },
    Metric { d: 4.0, pitch: 0.7, close: 4.3, clear: 4.5, tap: 3.3, head: [7.0, 4.0, 3.0], nut: [7.0, 3.2], washer: [4.3, 9.0, 0.8], sunk: 8.96, insert: [5.6, 8.1] },
    Metric { d: 5.0, pitch: 0.8, close: 5.3, clear: 5.5, tap: 4.2, head: [8.5, 5.0, 4.0], nut: [8.0, 4.7], washer: [5.3, 10.0, 1.0], sunk: 11.2, insert: [6.4, 9.5] },
    Metric { d: 6.0, pitch: 1.0, close: 6.4, clear: 6.6, tap: 5.0, head: [10.0, 6.0, 5.0], nut: [10.0, 5.2], washer: [6.4, 12.0, 1.6], sunk: 13.44, insert: [8.0, 0.0] },
    Metric { d: 8.0, pitch: 1.25, close: 8.4, clear: 9.0, tap: 6.8, head: [13.0, 8.0, 6.0], nut: [13.0, 6.8], washer: [8.4, 16.0, 1.6], sunk: 17.92, insert: [10.2, 0.0] },
    Metric { d: 10.0, pitch: 1.5, close: 10.5, clear: 11.0, tap: 8.5, head: [16.0, 10.0, 8.0], nut: [16.0, 8.4], washer: [10.5, 20.0, 2.0], sunk: 22.4, insert: [0.0, 0.0] },
    Metric { d: 12.0, pitch: 1.75, close: 13.0, clear: 13.5, tap: 10.2, head: [18.0, 12.0, 10.0], nut: [18.0, 10.8], washer: [13.0, 24.0, 2.5], sunk: 26.88, insert: [0.0, 0.0] },
];
/// Ball bearings: bore, outside, width.
#[rustfmt::skip]
const BEARINGS: [(&str, [f64; 3]); 13] = [
    ("623", [3.0, 10.0, 4.0]), ("624", [4.0, 13.0, 5.0]), ("625", [5.0, 16.0, 5.0]), ("608", [8.0, 22.0, 7.0]),
    ("6000", [10.0, 26.0, 8.0]), ("6001", [12.0, 28.0, 8.0]), ("6002", [15.0, 32.0, 9.0]), ("6003", [17.0, 35.0, 10.0]),
    ("6004", [20.0, 42.0, 12.0]), ("6200", [10.0, 30.0, 9.0]), ("6201", [12.0, 32.0, 10.0]), ("6202", [15.0, 35.0, 11.0]),
    ("6203", [17.0, 40.0, 12.0]),
];

fn metric(name: &str) -> Res<&'static Metric> {
    let d = name.trim().trim_start_matches(['M', 'm']).parse::<f64>();
    match METRIC.iter().find(|m| d.as_ref() == Ok(&m.d)) {
        Some(m) => Ok(m),
        None => err(format!(
            "\"{name}\" is not a size kept here: M2, M2.5, M3, M4, M5, M6, M8, M10 or M12"
        )),
    }
}
/// Diameter, pitch and tap drill of a size.
pub(super) fn threaded(name: &str) -> Res<[f64; 3]> {
    metric(name).map(|m| [m.d, m.pitch, m.tap])
}
fn bearing(name: &str) -> Res<[f64; 3]> {
    // Shields and seals (ZZ, 2RS) do not change the size.
    let known = |k: &&(&str, [f64; 3])| {
        name.strip_prefix(k.0)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    match BEARINGS.iter().find(known) {
        Some(b) => Ok(b.1),
        None => err(format!(
            "bearing \"{name}\" is not kept here; known are {}",
            BEARINGS.map(|b| b.0).join(", ")
        )),
    }
}

pub(super) fn rod(r: f64, from: f64, to: f64) -> Solid {
    let m = Manifold::cylinder(to - from, r, r, facets(r));
    Solid::made(m, Body::of(Step::Cylinder(r, to - from))).up(from)
}
/// Standing on z = 0, `a` its radius there and `b` at height `h`.
pub(super) fn cone(h: f64, a: f64, b: f64) -> Solid {
    let m = Manifold::cylinder(h, a, b, facets(a.max(b)));
    Solid::made(m, Body::of(Step::Cone(a, b, h)))
}
pub(super) fn join(l: &[Solid]) -> Solid {
    let all: Vec<Manifold> = l.iter().map(|s| (*s.0).clone()).collect();
    let body = Body::join(l.iter().map(|s| s.3.clone()));
    Solid::made(Manifold::batch_boolean(&all, OpType::Add), body)
}
impl Solid {
    pub(super) fn up(&self, z: f64) -> Solid {
        let m = self.0.translate(Vec3::new(0.0, 0.0, z));
        Solid::made(m, self.3.moved(0.0, 0.0, z))
    }
    fn less(&self, o: &Solid) -> Solid {
        Solid::made(self.0.difference(&o.0), self.3.cut(&o.3))
    }
}
/// A hexagon by its width across the flats, flats to the front and back.
fn hexagon(flats: f64) -> Sketch {
    let r = flats / 3f64.sqrt();
    let corner = |i: i32| {
        let (s, c) = (f64::from(i) * PI / 3.0).sin_cos();
        [r * c, r * s]
    };
    let flat = Flat::polygon(&[0, 1, 2, 3, 4, 5].map(corner));
    sketch(CrossSection::circle(r, 6)).known(flat)
}
fn prism(c: &Sketch, from: f64, to: f64) -> Res<Solid> {
    Ok(extrude(c, to - from, 0.0, 1.0)?.up(from))
}

/// What a screw needs taken out, mouth at z = 0, going down. `room` is how far
/// it sticks out above, to cut cleanly.
fn screw_cut(name: &str, kind: &str, depth: f64, room: f64) -> Res<Solid> {
    if let Some(made) = features::holes::screw_cut(name, kind, depth, room) {
        return made;
    }
    let m = metric(name)?;
    let plain = |d: f64| rod(d / 2.0, -depth, room);
    Ok(match kind {
        "clear" => plain(m.clear),
        "close" => plain(m.close),
        "thread" => plain(m.tap),
        "tap" if m.d <= 5.0 => plain((m.d * 0.86 * 10.0).round() / 10.0),
        "tap" => {
            return err(format!(
                "{name} is too big to cut its own thread in plastic: use \"insert\", a nut_trap() or thread_cut()"
            ));
        }
        "insert" if m.insert[0] > 0.0 => plain(m.insert[0]),
        "insert" => return err(format!("there is no usual insert size for {name}")),
        "cap" => join(&[
            plain(m.clear),
            rod(m.head[0] / 2.0 + 0.3, -m.head[1] - 0.4, room),
        ]),
        "countersunk" => {
            let (r, w) = (m.clear / 2.0, m.sunk / 2.0 + 0.1);
            join(&[
                plain(m.clear),
                cone(w - r, r, w).up(r - w),
                rod(w, 0.0, room),
            ])
        }
        _ => {
            return err(format!(
                "\"{kind}\" is not a kind of screw hole: clear, close, cap, countersunk, tap, insert or thread"
            ));
        }
    })
}
/// How deep an insert's hole goes when nobody says.
fn insert_depth(name: &str) -> Res<f64> {
    match metric(name)?.insert[1] {
        l if l > 0.0 => Ok(l + 1.0),
        _ => err(format!(
            "{name} inserts come in several lengths: give the depth, the insert's length + 1"
        )),
    }
}

/// A screw standing on its tip's end: threads as a plain rod, head on top,
/// the underside of the head (the top of a countersunk one) at z = 0.
fn screw(name: &str, length: f64, kind: &str) -> Res<Solid> {
    let m = metric(name)?;
    let r = m.d / 2.0;
    let key = |top: f64, deep: f64| prism(&hexagon(m.head[2]), top - deep, top + 1.0);
    let made = match kind {
        "cap" => join(&[rod(r, -length, 0.01), rod(m.head[0] / 2.0, 0.0, m.head[1])])
            .less(&key(m.head[1], m.d * 0.5)?),
        "countersunk" => {
            let w = m.sunk / 2.0;
            join(&[rod(r, -length, r - w + 0.01), cone(w - r, r, w).up(r - w)])
                .less(&key(0.0, (w - r) * 0.7)?)
        }
        "hex" => join(&[
            rod(r, -length, 0.01),
            prism(&hexagon(m.nut[0]), 0.0, m.d * 0.7)?,
        ]),
        _ => return err("a screw's head is \"cap\", \"countersunk\" or \"hex\""),
    };
    Ok(made)
}

/// A 60 degree thread to size. `more` is added to its diameter.
pub(super) fn thread(d: f64, p: f64, length: f64, more: f64, cutter: bool) -> Res<Solid> {
    if length / p > 150.0 {
        return err("that is more than 150 turns of thread; make it shorter");
    }
    let depth = 0.6134 * p;
    let (top, low) = ((d + more) / 2.0, (d + more) / 2.0 - depth);
    if low <= 0.2 {
        return err("that pitch is too coarse for the diameter");
    }
    // Once around the section is once along the pitch: flat root, flank,
    // flat crest, flank.
    let (crest, flank) = (1.0 / 16.0, 1.0 / 16.0 + 0.6134 * 30f64.to_radians().tan());
    let r = |u: f64| {
        let off = (u - 0.5).abs();
        top - depth * ((off - crest) / (flank - crest)).clamp(0.0, 1.0)
    };
    let mut at: Vec<f64> = (0..48).map(|i| f64::from(i) / 48.0).collect();
    at.extend([0.5 - flank, 0.5 - crest, 0.5 + crest, 0.5 + flank]);
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let ring: Vec<Vec2> = at
        .iter()
        .map(|u| {
            let a = u * 2.0 * PI;
            Vec2::new(r(*u) * a.cos(), r(*u) * a.sin())
        })
        .collect();
    let turns = length / p;
    let m = Manifold::extrude(
        &vec![ring],
        length,
        (turns * 36.0).ceil() as i32,
        360.0 * turns,
        Vec2::new(1.0, 1.0),
    );
    // A lead-in at both ends, so it starts easily.
    let c = depth.min(length / 3.0);
    let made = if cutter {
        let m = solid(m)?;
        join(&[m, cone(c, low, top).up(length - c), cone(c, top, low)])
    } else {
        let env = join(&[
            cone(c, top - c, top + 0.01),
            rod(top + 0.01, c, length - c),
            cone(c, top + 0.01, top - c).up(length - c),
        ]);
        solid(m.intersection(&env.0))?
    };
    Ok(made.lost("a metric thread"))
}

/// A line being drawn, point by point.
#[derive(Clone)]
pub struct Path(
    Vec<Vec2>,
    /// The same line in true sides.
    Pen,
);

fn flat(d: &Dynamic) -> Res<Vec2> {
    match d.clone().into_array() {
        Ok(a) if a.len() == 2 => Ok(Vec2::new(num(&a[0])?, num(&a[1])?)),
        _ => err("a point of a path is written [x, y]"),
    }
}
/// Points along the circle around `c` from `a`, by `turn` radians, the last exactly at `b`.
fn arc(a: Vec2, b: Vec2, c: Vec2, turn: f64, out: &mut Vec<Vec2>) {
    let v = a - c;
    let r = v.x.hypot(v.y);
    let n = (f64::from(facets(r)) * turn.abs() / (2.0 * PI))
        .ceil()
        .max(2.0) as i32;
    for i in 1..n {
        let (s, k) = (turn * f64::from(i) / f64::from(n)).sin_cos();
        out.push(c + Vec2::new(v.x * k - v.y * s, v.x * s + v.y * k));
    }
    out.push(b);
}
impl Path {
    fn end(&self) -> Vec2 {
        self.0[self.0.len() - 1]
    }
    fn arc_to(mut self, b: Vec2, r: f64) -> Res<Path> {
        let a = self.end();
        let d = b - a;
        let l = d.x.hypot(d.y);
        if l < 1e-9 {
            return err("an arc needs to end somewhere else than it starts");
        }
        if r.abs() < l / 2.0 - 1e-6 {
            return err(format!(
                "a radius of {} cannot span {} mm; it takes at least {}",
                short(r.abs()),
                short(l),
                short(l / 2.0)
            ));
        }
        let h = (r * r - l * l / 4.0).max(0.0).sqrt();
        // Anticlockwise for r > 0: the middle lies to the left of the way.
        let left = Vec2::new(-d.y / l, d.x / l) * r.signum();
        let c = (a + b) * 0.5 + left * h;
        let turn = 2.0 * (l / (2.0 * r.abs())).min(1.0).asin() * r.signum();
        arc(a, b, c, turn, &mut self.0);
        self.1.arc([b.x, b.y], [c.x, c.y], turn);
        Ok(self)
    }
    fn arc_through(mut self, m: Vec2, b: Vec2) -> Res<Path> {
        let a = self.end();
        let (p, q) = (m - a, b - a);
        let k = 2.0 * (p.x * q.y - p.y * q.x);
        if k.abs() < 1e-9 {
            return err("those three points lie on a straight line");
        }
        let (pp, qq) = (p.x * p.x + p.y * p.y, q.x * q.x + q.y * q.y);
        let c = a + Vec2::new(q.y * pp - p.y * qq, p.x * qq - q.x * pp) * (1.0 / k);
        let way = |v: Vec2| (v.y - c.y).atan2(v.x - c.x);
        let mut turn = way(b) - way(a);
        // a, m, b anticlockwise means k > 0.
        if k > 0.0 && turn <= 0.0 {
            turn += 2.0 * PI;
        }
        if k < 0.0 && turn >= 0.0 {
            turn -= 2.0 * PI;
        }
        arc(a, b, c, turn, &mut self.0);
        self.1.arc([b.x, b.y], [c.x, c.y], turn);
        Ok(self)
    }
    fn spline(mut self, list: Array) -> Res<Path> {
        let mut p = vec![self.end()];
        for d in &list {
            p.push(flat(d)?);
        }
        for i in 0..p.len() - 1 {
            let (b, c) = (p[i], p[i + 1]);
            let a = if i > 0 { p[i - 1] } else { b * 2.0 - c };
            let d = p.get(i + 2).copied().unwrap_or(c * 2.0 - b);
            for k in 1..=16 {
                let w = weights(f64::from(k) / 16.0);
                self.0.push(a * w[0] + b * w[1] + c * w[2] + d * w[3]);
            }
        }
        // One smooth curve through all of them.
        let from = self.0.len() - 1 - 16 * (p.len() - 1);
        self.1
            .curve(self.0[from..].iter().map(|p| [p.x, p.y]).collect());
        Ok(self)
    }
    fn closed(self) -> Res<Sketch> {
        let mut p = self.0;
        p.dedup_by(|a, b| (a.x - b.x).hypot(a.y - b.y) < 1e-7);
        Ok(filled(p)?.known(self.1.close()))
    }
    fn thick(&self, t: f64) -> Sketch {
        let dot = CrossSection::circle(t / 2.0, facets(t / 2.0).max(16));
        let legs = self.0.windows(2).flat_map(|w| {
            CrossSection::hull_cross_sections(&[dot.translate(w[0]), dot.translate(w[1])])
                .to_polygons()
        });
        sketch(CrossSection::from_polygons_fill(legs.collect())).known(self.1.thick(t))
    }
}

/// One wing section at full chord 1: from the upper trailing edge around the
/// nose to the lower one, always the same number of points at the same places,
/// so that sections can be joined point to point.
fn section(d: &Dynamic) -> Res<Vec<Vec2>> {
    if let Ok(code) = d.clone().into_string() {
        return aerofoil(&code);
    }
    let Ok(list) = d.clone().into_array() else {
        return err("a wing section is a NACA code or a list of [x, y] points");
    };
    let mut p = list.iter().map(flat).collect::<Res<Vec<_>>>()?;
    if p.len() < 10 {
        return err("a wing section needs at least 10 points");
    }
    let (lo, hi) = p
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
    if p.iter().map(|q| q.y).fold(f64::MIN, f64::max) == p[0].y {
        return err(
            "a wing section's points run from the trailing edge over the top to the nose and back underneath",
        );
    }
    let nose = p[0].y;
    for q in &mut p {
        *q = Vec2::new((q.x - lo) / (hi - lo), (q.y - nose) / (hi - lo));
    }
    let tip = (0..p.len())
        .min_by(|a, b| p[*a].x.total_cmp(&p[*b].x))
        .unwrap_or(0);
    let (mut top, mut low) = (p[..=tip].to_vec(), p[tip..].to_vec());
    top.reverse();
    let mean = |l: &[Vec2]| l.iter().map(|q| q.y).sum::<f64>() / l.len() as f64;
    if mean(&top) < mean(&low) {
        std::mem::swap(&mut top, &mut low);
    }
    let at = |l: &[Vec2], x: f64| {
        let i = l.partition_point(|q| q.x < x).clamp(1, l.len() - 1);
        let (a, b) = (l[i - 1], l[i]);
        a.y + (b.y - a.y) * ((x - a.x) / (b.x - a.x).max(1e-9)).clamp(0.0, 1.0)
    };
    // A knife edge cannot be a solid.
    let least = 0.001;
    let xs: Vec<f64> = (0..=FOIL).map(spaced).collect();
    let mut out: Vec<Vec2> = xs
        .iter()
        .rev()
        .map(|x| Vec2::new(*x, at(&top, *x) + least * x))
        .collect();
    out.extend(
        xs.iter()
            .skip(1)
            .map(|x| Vec2::new(*x, at(&low, *x) - least * x)),
    );
    Ok(out)
}

struct Station {
    along: f64,
    chord: f64,
    back: f64,
    up: f64,
    twist: f64,
}
fn row(d: &Dynamic, what: &str, least: usize) -> Res<Vec<Dynamic>> {
    match d.clone().into_array() {
        Ok(a) if a.len() >= least => Ok(a),
        _ => err(format!("each station of {what}")),
    }
}
const WING: &str = "wing() is [y, chord, back, up, twist, \"2412\"]";
fn stations(list: &Array) -> Res<Vec<(Station, Dynamic)>> {
    if list.len() < 2 {
        return err("wing() needs at least two stations");
    }
    let mut out: Vec<(Station, Dynamic)> = Vec::new();
    for d in list {
        let a = row(d, WING, 6)?;
        let s = Station {
            along: num(&a[0])?,
            chord: pos(&a[1], "chord")?,
            back: num(&a[2])?,
            up: num(&a[3])?,
            twist: num(&a[4])?.to_radians(),
        };
        if out.last().is_some_and(|l| l.0.along >= s.along) {
            return err("wing() stations go outwards: each y above the one before");
        }
        out.push((s, a[5].clone()));
    }
    Ok(out)
}
/// Sections joined point to point; each ring comes with its own flat view.
fn blades(rings: Vec<(Vec<Vec3>, Vec<Vec2>)>) -> Res<Solid> {
    let last = rings.len() - 1;
    let (a, b) = (rings[0].1.clone(), rings[last].1.clone());
    let rings: Vec<Vec<Vec3>> = rings.into_iter().map(|r| r.0).collect();
    skin(&rings, &a, &b)
}
fn wing(list: &Array) -> Res<Solid> {
    let mut rings = Vec::new();
    for (s, code) in stations(list)? {
        let (sin, cos) = s.twist.sin_cos();
        let mut ring = Vec::new();
        // Seen from the tip back to the root it runs the other way round.
        for q in section(&code)?.iter().rev() {
            let (x, y) = ((q.x - 0.25) * s.chord, q.y * s.chord);
            ring.push(Vec3::new(
                s.back + 0.25 * s.chord + x * cos + y * sin,
                s.along,
                s.up + y * cos - x * sin,
            ));
        }
        let view = ring.iter().map(|p| Vec2::new(p.z, p.x)).collect();
        rings.push((ring, view));
    }
    Ok(blades(rings)?.lost("wing()"))
}
/// Area, mean chord and the like of the stations as given, one side.
fn wing_size(list: &Array) -> Res<Map> {
    let s = stations(list)?;
    let (mut area, mut mac, mut out, mut back) = (0.0, 0.0, 0.0, 0.0);
    for w in s.windows(2) {
        let (a, b) = (&w[0].0, &w[1].0);
        let (h, c, d) = (b.along - a.along, a.chord, b.chord);
        let (x, y) = (a.back, b.back);
        area += h * (c + d) / 2.0;
        mac += h * (c * c + c * d + d * d) / 3.0;
        out += h * (a.along * (2.0 * c + d) + b.along * (c + 2.0 * d)) / 6.0;
        back += h * (x * (2.0 * c + d) + y * (c + 2.0 * d)) / 6.0;
    }
    let mac_len = mac / area;
    let mut m = Map::new();
    let span = s[s.len() - 1].0.along - s[0].0.along;
    for (k, v) in [
        ("area", area),
        ("span", span),
        ("aspect", span * span / area),
        ("mac", mac_len),
        ("mac_y", out / area),
        ("mac_x", back / area),
        ("quarter_x", back / area + mac_len / 4.0),
    ] {
        m.insert(k.into(), Dynamic::from(v));
    }
    Ok(m)
}
fn propeller(list: &Array, n: i64, hub: f64, tall: f64, code: &Dynamic) -> Res<Solid> {
    if list.len() < 2 || !(1..=60).contains(&n) {
        return err("propeller() needs at least two stations and 1 to 60 blades");
    }
    let foil = section(code)?;
    let mut rings: Vec<(Vec<Vec3>, Vec<Vec2>)> = Vec::new();
    for d in list {
        let a = row(d, "propeller() is [radius, chord, angle]", 3)?;
        let (r, c, t) = (
            pos(&a[0], "radius")?,
            pos(&a[1], "chord")?,
            num(&a[2])?.to_radians(),
        );
        if rings.last().is_some_and(|l| l.0[0].x >= r) {
            return err("propeller() stations go outwards: each radius above the one before");
        }
        let ring: Vec<Vec3> = foil
            .iter()
            .rev()
            .map(|q| {
                let (x, y) = ((q.x - 0.25) * c, q.y * c);
                Vec3::new(
                    r,
                    -x * t.cos() - y * t.sin(),
                    tall / 2.0 - x * t.sin() + y * t.cos(),
                )
            })
            .collect();
        let view = ring.iter().map(|p| Vec2::new(p.y, p.z)).collect();
        rings.push((ring, view));
    }
    if rings[0].0[0].x >= hub {
        return err("the first station must lie inside the hub, or the blades float free of it");
    }
    // A blade is one smooth surface: every line along it curves through the
    // stations (cubic, sloped by the stations on either side).
    let far = |i: usize| rings[i].0[0].x;
    let end = rings.len() - 1;
    let slope = |i: usize, k: usize| {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(end));
        (rings[b].0[k] - rings[a].0[k]) * (1.0 / (far(b) - far(a)))
    };
    let mut smooth = vec![rings[0].clone()];
    for i in 0..end {
        let h = far(i + 1) - far(i);
        for j in 1..=8 {
            let t = f64::from(j) / 8.0;
            let (t2, t3) = (t * t, t * t * t);
            let ring: Vec<Vec3> = (0..rings[i].0.len())
                .map(|k| {
                    rings[i].0[k] * (2.0 * t3 - 3.0 * t2 + 1.0)
                        + slope(i, k) * (h * (t3 - 2.0 * t2 + t))
                        + rings[i + 1].0[k] * (3.0 * t2 - 2.0 * t3)
                        + slope(i + 1, k) * (h * (t3 - t2))
                })
                .collect();
            let view = ring.iter().map(|p| Vec2::new(p.y, p.z)).collect();
            smooth.push((ring, view));
        }
    }
    let blade = blades(smooth)?;
    let all = copies(&blade, n, |i| {
        (turning(0.0, 0.0, 360.0 * i / n as f64), HERE)
    })?;
    Ok(solid(all.0.boolean(&rod(hub, 0.0, tall).0, OpType::Add))?.lost("propeller()"))
}

fn nose(kind: &str, length: f64, r: f64) -> Res<Solid> {
    let n = 80;
    let y = |x: f64| -> Res<f64> {
        let t = (1.0 - 2.0 * x / length).clamp(-1.0, 1.0).acos();
        let haack = |c: f64| {
            r * ((t - (2.0 * t).sin() / 2.0 + c * t.sin().powi(3)) / PI)
                .max(0.0)
                .sqrt()
        };
        Ok(match kind {
            "cone" => r * x / length,
            "ogive" => {
                let p = (r * r + length * length) / (2.0 * r);
                (p * p - (length - x).powi(2)).max(0.0).sqrt() + r - p
            }
            "elliptic" => r * (1.0 - (1.0 - x / length).powi(2)).max(0.0).sqrt(),
            "von karman" => haack(0.0),
            "haack" => haack(1.0 / 3.0),
            _ => {
                return err(
                    "a nose is \"ogive\", \"von karman\", \"haack\", \"elliptic\" or \"cone\"",
                );
            }
        })
    };
    if kind == "ogive" && length < r {
        return err("an ogive nose is at least as long as its radius");
    }
    let mut p = vec![Vec2::new(0.0, 0.0)];
    for i in 0..=n {
        // Closer together at the tip, where it curves most.
        let x = length * (1.0 - (f64::from(i) / f64::from(n) * PI / 2.0).sin());
        p.push(Vec2::new(y(x)?.max(0.0), length - x));
    }
    p.dedup_by(|a, b| (a.x - b.x).hypot(a.y - b.y) < 1e-6);
    let mut pen = Pen::at([0.0, 0.0]);
    pen.line([r, 0.0]);
    match kind {
        "cone" => pen.line([0.0, length]),
        "ogive" => {
            let q = (r * r + length * length) / (2.0 * r);
            let turn = (length / q).min(1.0).asin();
            pen.arc([0.0, length], [r - q, 0.0], turn);
        }
        _ => pen.curve(p[1..].iter().map(|p| [p.x, p.y]).collect()),
    }
    let body = Body::revolve(&pen.close(), 360.0);
    Ok(solid(Manifold::revolve(&vec![p], facets(r), 360.0))?.known(body))
}

/// A submerged inlet to cut from a flat top at z = 0: air comes along +x.
fn naca_duct(length: f64, width: f64, depth: f64) -> Res<Solid> {
    const IN: [f64; 11] = [
        0.0, 0.004, 0.084, 0.234, 0.386, 0.534, 0.612, 0.688, 0.764, 0.842, 0.917,
    ];
    let at = |i: usize| {
        let f = i as f64 / 10.0;
        (
            length * (1.0 - f),
            width / 2.0 * (1.0 - IN[i]),
            depth * (1.0 - f),
        )
    };
    let mut parts = Vec::new();
    for i in 0..10 {
        let mut p = Vec::new();
        for (x, y, z) in [at(i), at(i + 1)] {
            for s in [-1.0, 1.0] {
                p.push(Vec3::new(x, s * y, -z.max(1e-3)));
                p.push(Vec3::new(x, s * y, 1.0));
            }
        }
        parts.push(Manifold::hull(&p));
    }
    let m = Manifold::batch_boolean(&parts, OpType::Add);
    Ok(solid(m)?.lost("naca_duct()"))
}

fn snap_hook(length: f64, width: f64, thick: f64, catch: f64) -> Res<Solid> {
    let (t, c) = (thick, catch);
    // A flat landing under the catch, a 30 degree lead-in over it, and a
    // filleted root, where these break.
    let lead = c / 30f64.to_radians().tan();
    let f = 0.6 * t;
    let mut p = vec![Vec2::new(-f, 0.0), Vec2::new(t + f, 0.0)];
    let mut pen = Pen::at([-f, 0.0]);
    pen.line([t + f, 0.0]);
    pen.arc([t, f], [t + f, f], -PI / 2.0);
    arc(
        p[1],
        Vec2::new(t, f),
        Vec2::new(t + f, f),
        -PI / 2.0,
        &mut p,
    );
    let sides = [
        (t, length),
        (t + c, length),
        (t + c, length + 0.4),
        (t, length + 0.4 + lead),
        (0.0, length + 0.4 + lead),
        (0.0, f),
    ];
    sides.iter().for_each(|(x, y)| pen.line([*x, *y]));
    pen.arc([-f, 0.0], [-f, f], -PI / 2.0);
    p.extend(sides.map(|(x, y)| Vec2::new(x, y)));
    let from = p[p.len() - 1];
    arc(
        from,
        Vec2::new(-f, 0.0),
        Vec2::new(-f, f),
        -PI / 2.0,
        &mut p,
    );
    p.pop();
    let s = extrude(&filled(p)?.known(pen.close()), width, 0.0, 1.0)?;
    s.place(
        turning(90.0, 0.0, 0.0),
        Vec3::new(-t / 2.0, width / 2.0, 0.0),
        |m| {
            m.rotate(90.0, 0.0, 0.0)
                .translate(Vec3::new(-t / 2.0, width / 2.0, 0.0))
        },
    )
}

/// Edges picked by where they are rather than by a point on each.
fn edges(s: &Solid, which: &str) -> Res<Vec<Vec3>> {
    let k = faces::Skin::of(&s.0);
    let b = s.0.bounding_box();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for e in &k.edges {
        let (p, q) = (k.verts[e.a], k.verts[e.b]);
        let level = |z: f64| near(p.z, z) && near(q.z, z);
        let upright = near(p.x, q.x) && near(p.y, q.y);
        let take = match which {
            "top" => level(b.max.z),
            "bottom" => level(b.min.z),
            "vertical" => upright,
            "all" => true,
            _ => {
                return err(
                    "edges are \"top\", \"bottom\", \"vertical\", \"all\" or a list of points",
                );
            }
        };
        if take && k.convex(e) && !seen.contains(&e.chain) {
            seen.push(e.chain);
            out.push((p + q) * 0.5);
        }
    }
    if out.is_empty() {
        return err(format!("there are no {which} edges on this shape"));
    }
    Ok(out)
}

/// Makes all of this known to the language.
pub fn add(e: &mut Engine) {
    // ISO 286 fits and engineering materials.
    e.register_fn("iso_fit", |spec: &str, size: Dynamic| -> Res<Map> {
        let f = crate::engineering::fit(spec, pos(&size, "size")?).or_else(err)?;
        let mut out = Map::new();
        for (k, v) in [
            ("hole_min", f.hole.0),
            ("hole_max", f.hole.1),
            ("shaft_min", f.shaft.0),
            ("shaft_max", f.shaft.1),
            ("clearance_min", f.clearance.0),
            ("clearance_max", f.clearance.1),
            ("hole", (f.hole.0 + f.hole.1) / 2.0),
            ("shaft", (f.shaft.0 + f.shaft.1) / 2.0),
        ] {
            out.insert(k.into(), Dynamic::from(v));
        }
        out.insert("kind".into(), f.kind().into());
        Ok(out)
    });
    e.register_fn("material_data", |name: &str| -> Res<Map> {
        let m = crate::engineering::material(name)
            .ok_or_else(|| {
                format!(
                    "Tessel does not know the material \"{name}\". {}",
                    crate::engineering::meant(name)
                )
            })
            .or_else(err)?;
        let mut out = Map::new();
        out.insert("name".into(), m.name.into());
        out.insert("density".into(), Dynamic::from(m.density));
        out.insert("e_gpa".into(), Dynamic::from(m.e_gpa));
        out.insert("yield_mpa".into(), Dynamic::from(m.yield_mpa));
        out.insert("made".into(), m.made.into());
        Ok(out)
    });
    // Standard sizes and hardware.
    e.register_fn("metric", |name: &str| -> Res<Map> {
        let m = metric(name)?;
        let mut out = Map::new();
        for (k, v) in [
            ("d", m.d),
            ("pitch", m.pitch),
            ("close", m.close),
            ("clear", m.clear),
            ("tap", m.tap),
            ("head_d", m.head[0]),
            ("head_h", m.head[1]),
            ("key", m.head[2]),
            ("nut", m.nut[0]),
            ("nut_h", m.nut[1]),
            ("washer_d", m.washer[1]),
            ("washer_h", m.washer[2]),
            ("sunk_d", m.sunk),
            ("insert_d", m.insert[0]),
        ] {
            out.insert(k.into(), Dynamic::from(v));
        }
        Ok(out)
    });
    e.register_fn("bearing_size", |name: &str| -> Res<Map> {
        let b = bearing(name)?;
        Ok(["bore", "od", "width"]
            .into_iter()
            .zip(b)
            .map(|(k, v)| (k.into(), Dynamic::from(v)))
            .collect())
    });
    e.register_fn("bearing", |name: &str| -> Res<Solid> {
        let [d, o, w] = bearing(name)?;
        let race = (o - d) / 2.0 * 0.28;
        let ring = |a: f64, b: f64, h: f64| {
            rod(b, (w - h) / 2.0, (w + h) / 2.0).less(&rod(a, -1.0, w + 1.0))
        };
        Ok(join(&[
            ring(d / 2.0, d / 2.0 + race, w),
            ring(o / 2.0 - race, o / 2.0, w),
            ring(d / 2.0 + race - 0.01, o / 2.0 - race + 0.01, w * 0.8),
        ]))
    });
    e.register_fn("bearing_seat", |name: &str| -> Res<Solid> {
        let [_, o, w] = bearing(name)?;
        let r = o / 2.0 + 0.05;
        Ok(join(&[
            rod(r, -w, 1.0),
            cone(0.5, r, r + 0.5).up(-0.5),
            rod(r + 0.5, 0.0, 1.0),
            // Room for the inner ring behind the shoulder.
            rod(r - (0.12 * o).max(1.0), -w - 1.0, 0.0),
        ]))
    });
    e.register_fn("screw", |n: &str, l: Dynamic| {
        screw(n, pos(&l, "screw length")?, "cap")
    });
    e.register_fn("screw", |n: &str, l: Dynamic, kind: &str| {
        screw(n, pos(&l, "screw length")?, kind)
    });
    e.register_fn("nut", |n: &str| -> Res<Solid> {
        let m = metric(n)?;
        let hole = rod(m.d / 2.0, -1.0, m.nut[1] + 1.0);
        Ok(prism(&hexagon(m.nut[0]), 0.0, m.nut[1])?.less(&hole))
    });
    e.register_fn("washer", |n: &str| -> Res<Solid> {
        let [i, o, t] = metric(n)?.washer;
        Ok(rod(o / 2.0, 0.0, t).less(&rod(i / 2.0, -1.0, t + 1.0)))
    });
    e.register_fn("nut_trap", |n: &str| -> Res<Solid> {
        let m = metric(n)?;
        prism(&hexagon(m.nut[0] + 0.2), -m.nut[1] - 0.3, 1.0)
    });
    e.register_fn("nut_trap", |n: &str, deep: Dynamic| -> Res<Solid> {
        let m = metric(n)?;
        prism(&hexagon(m.nut[0] + 0.2), -pos(&deep, "depth")?, 1.0)
    });
    e.register_fn("screw_cut", |n: &str, kind: &str, depth: Dynamic| {
        screw_cut(n, kind, pos(&depth, "depth")?, 1.0)
    });
    let place = |s: Solid, p: Array, n: Array, name: &str, kind: &str, depth: f64| -> Res<Solid> {
        let (all, n) = (points(p)?, point(&n)?);
        let b = s.0.bounding_box();
        let mut cuts = Vec::new();
        for p in all {
            told(faces::on_face(&s.0, p, n))?;
            let through = size(b.max - b.min) + size(p - (b.min + b.max) * 0.5) + 1.0;
            let depth = match depth {
                d if d > 0.0 => d,
                _ if kind == "insert" => insert_depth(name)?,
                _ => through,
            };
            let cut = screw_cut(name, kind, depth, 1.0)?;
            let body = cut.3.placed(standing(n), three(p));
            cuts.push(Solid::made(faces::stand(&cut.0, p, n), body));
        }
        let all = join(&cuts);
        let body = s.3.cut(&all.3);
        Ok(s.keeps(s.0.boolean(&all.0, OpType::Subtract))?.known(body))
    };
    e.register_fn(
        "screw_hole",
        move |s: Solid, p: Array, n: Array, name: &str, kind: &str| place(s, p, n, name, kind, 0.0),
    );
    e.register_fn(
        "screw_hole",
        move |s: Solid, p: Array, n: Array, name: &str, kind: &str, depth: Dynamic| {
            place(s, p, n, name, kind, pos(&depth, "depth")?)
        },
    );
    e.register_fn("boss", |name: &str, h: Dynamic, kind: &str| -> Res<Solid> {
        let h = pos(&h, "boss height")?;
        let (m, deep) = (metric(name)?, h - 0.8);
        let (r, deep) = match kind {
            "insert" => (m.insert[0] / 2.0 + 2.0, insert_depth(name)?.min(deep)),
            "tap" => (m.d * 0.43 + (m.d * 0.65).max(1.6), deep),
            "clear" => (m.clear / 2.0 + 2.0, h + 1.0),
            _ => return err("a boss is made for \"insert\", \"tap\" or \"clear\""),
        };
        if deep <= 0.0 {
            return err("that boss is too short for its hole");
        }
        let cut = screw_cut(name, kind, deep, 1.0)?.up(h);
        Ok(rod(r, 0.0, h).less(&cut))
    });
    e.register_fn("metric_thread", |n: &str, l: Dynamic| -> Res<Solid> {
        let m = metric(n)?;
        thread(m.d, m.pitch, pos(&l, "length")?, 0.0, false)
    });
    e.register_fn("thread_cut", |n: &str, l: Dynamic| -> Res<Solid> {
        let m = metric(n)?;
        thread(m.d, m.pitch, pos(&l, "length")?, 0.4, true)
    });
    e.register_fn(
        "metric_thread",
        |d: Dynamic, p: Dynamic, l: Dynamic| -> Res<Solid> {
            thread(
                pos(&d, "diameter")?,
                pos(&p, "pitch")?,
                pos(&l, "length")?,
                0.0,
                false,
            )
        },
    );
    e.register_fn(
        "thread_cut",
        |d: Dynamic, p: Dynamic, l: Dynamic, more: Dynamic| -> Res<Solid> {
            let more = num(&more)?;
            thread(
                pos(&d, "diameter")?,
                pos(&p, "pitch")?,
                pos(&l, "length")?,
                more,
                true,
            )
        },
    );
    e.register_fn("fit", |kind: &str| -> Res<f64> {
        Ok(match kind {
            "press" => 0.05,
            "snug" => 0.2,
            "slide" => 0.3,
            "loose" => 0.5,
            _ => return err("a fit is \"press\", \"snug\", \"slide\" or \"loose\""),
        })
    });
    e.register_fn(
        "snap_hook",
        |l: Dynamic, w: Dynamic, t: Dynamic, c: Dynamic| {
            snap_hook(
                pos(&l, "length")?,
                pos(&w, "width")?,
                pos(&t, "thickness")?,
                pos(&c, "catch")?,
            )
        },
    );
    e.register_fn(
        "snap_strain",
        |l: Dynamic, t: Dynamic, c: Dynamic| -> Res<f64> {
            let l = pos(&l, "length")?;
            Ok(150.0 * pos(&t, "thickness")? * num(&c)? / (l * l))
        },
    );
    e.register_fn("oring_groove", |r: Dynamic, cord: Dynamic| -> Res<Solid> {
        let (r, cord) = (pos(&r, "radius")?, pos(&cord, "cord")?);
        // Parker's face seal grooves for liquids, middle of the range.
        let known = [(1.78, 1.32, 2.65), (2.62, 1.96, 3.53), (3.53, 2.65, 4.63)];
        let Some((_, deep, wide)) = known.iter().find(|k| (k.0 - cord).abs() < 0.06) else {
            return err("O-ring cords kept here are 1.78, 2.62 and 3.53 mm");
        };
        if r <= *wide {
            return err("that ring is too small for its cord");
        }
        let ring = |a: f64| rod(a, -deep, 1.0);
        Ok(ring(r + wide / 2.0).less(&rod(r - wide / 2.0, -10.0, 10.0)))
    });

    // Drawn outlines.
    e.register_type_with_name::<Path>("Path");
    e.register_fn("path", |p: Array| -> Res<Path> {
        let p = flat(&Dynamic::from(p))?;
        Ok(Path(vec![p], Pen::at([p.x, p.y])))
    });
    e.register_fn("line", |mut s: Path, p: Array| -> Res<Path> {
        let p = flat(&Dynamic::from(p))?;
        s.0.push(p);
        s.1.line([p.x, p.y]);
        Ok(s)
    });
    e.register_fn("arc", |s: Path, p: Array, r: Dynamic| -> Res<Path> {
        s.arc_to(flat(&Dynamic::from(p))?, num(&r)?)
    });
    e.register_fn("arc", |s: Path, m: Array, p: Array| -> Res<Path> {
        s.arc_through(flat(&Dynamic::from(m))?, flat(&Dynamic::from(p))?)
    });
    e.register_fn("spline", |s: Path, l: Array| s.spline(l));
    e.register_fn("close", |s: Path| s.closed());
    e.register_fn("thicken", |s: Path, t: Dynamic| -> Res<Sketch> {
        if s.0.len() < 2 {
            return err("a path needs a line or an arc before it can be thickened");
        }
        Ok(s.thick(pos(&t, "thickness")?))
    });
    e.register_fn("slot", |l: Dynamic, w: Dynamic| -> Res<Sketch> {
        let (l, w) = (pos(&l, "slot length")?, pos(&w, "slot width")?);
        if l < w {
            return err("a slot's length counts from end to end, so it is at least its width");
        }
        let h = (l - w) / 2.0;
        let mut pen = Pen::at([-h, 0.0]);
        pen.line([h, 0.0]);
        Ok(Path(vec![Vec2::new(-h, 0.0), Vec2::new(h, 0.0)], pen).thick(w))
    });
    e.register_fn("ellipse", |a: Dynamic, b: Dynamic| -> Res<Sketch> {
        let (a, b) = (pos(&a, "half width")?, pos(&b, "half height")?);
        let c = CrossSection::circle(1.0, facets(a.max(b)));
        let flat = Flat::circle(1.0).scaled(a, b);
        Ok(sketch(c.scale(Vec2::new(a, b))).known(flat))
    });
    e.register_fn("hexagon", |w: Dynamic| -> Res<Sketch> {
        Ok(hexagon(pos(&w, "width across flats")?))
    });
    e.register_fn("teardrop", |r: Dynamic| -> Res<Sketch> {
        let r = pos(&r, "radius")?;
        let k = r * 0.5f64.sqrt();
        let tip = vec![
            Vec2::new(k, k),
            Vec2::new(0.0, r * 2f64.sqrt()),
            Vec2::new(-k, k),
            HERE2,
        ];
        let c = CrossSection::circle(r, facets(r));
        // Round from one side of the point the long way to the other.
        let mut pen = Pen::at([-k, k]);
        pen.arc([k, k], [0.0, 0.0], 1.5 * PI);
        pen.line([0.0, r * 2f64.sqrt()]);
        let c = c.union(&CrossSection::from_polygons_fill(vec![tip]));
        Ok(sketch(c).known(pen.close()))
    });
    e.register_fn(
        "honeycomb",
        |w: Dynamic, h: Dynamic, cell: Dynamic, wall: Dynamic| -> Res<Sketch> {
            let (w, h) = (pos(&w, "width")?, pos(&h, "height")?);
            let (cell, wall) = (pos(&cell, "cell")?, pos(&wall, "wall")?);
            let (dx, dy) = ((cell + wall) * 3f64.sqrt() / 2.0, cell + wall);
            if w * h / (dx * dy) > 5000.0 {
                return err("that honeycomb has too many cells: use larger ones");
            }
            // Only whole cells, so no slivers are left at the rim.
            let one = hexagon(cell);
            let b = one.0.bounds();
            let (mut all, mut flat) = (Vec::new(), Flat::plain(Vec::new()));
            let (nx, ny) = ((w / dx) as i32 + 1, (h / dy) as i32 + 1);
            for i in -nx..=nx {
                for j in -ny..=ny {
                    let (x, y) = (
                        f64::from(i) * dx,
                        (f64::from(j) + if i % 2 == 0 { 0.0 } else { 0.5 }) * dy,
                    );
                    if x.abs() + b.max.x <= w / 2.0 && y.abs() + b.max.y <= h / 2.0 {
                        all.extend(one.0.translate(Vec2::new(x, y)).to_polygons());
                        flat = flat.beside_it(&one.2.moved(x, y));
                    }
                }
            }
            if all.is_empty() {
                return err("not one cell of that honeycomb fits");
            }
            Ok(sketch(CrossSection::from_polygons_fill(all)).known(flat))
        },
    );
    e.register_fn(
        "ring_gear",
        |m: Dynamic, teeth: Dynamic, rim: Dynamic| -> Res<Sketch> {
            let (m, z, rim) = (pos(&m, "gear module")?, whole(&teeth)?, pos(&rim, "rim")?);
            let r = m * z as f64 / 2.0 + 1.25 * m + rim;
            let hollow = toothed(m, z, 1.25, 1.0, -0.02)?;
            let flat = Flat::circle(r).with(&hollow.2, Op::Cut);
            let c = CrossSection::circle(r, facets(r)).difference(&hollow.0);
            Ok(sketch(c).known(flat))
        },
    );
    e.register_fn(
        "rack",
        |m: Dynamic, teeth: Dynamic, base: Dynamic| -> Res<Sketch> {
            let (m, n, base) = (pos(&m, "module")?, whole(&teeth)?, pos(&base, "base")?);
            if !(1..=500).contains(&n) {
                return err("a rack takes 1 to 500 teeth");
            }
            let (p, t) = (PI * m, 20f64.to_radians().tan());
            let half = p * n as f64 / 2.0;
            let mut l = vec![
                Vec2::new(-half, -1.25 * m - base),
                Vec2::new(half, -1.25 * m - base),
            ];
            for i in (0..n).rev() {
                let c = -half + p * (i as f64 + 0.5);
                let w = p / 4.0 - 0.01 * m;
                l.extend([
                    Vec2::new(c + w + 1.25 * m * t, -1.25 * m),
                    Vec2::new(c + w - m * t, m),
                    Vec2::new(c - w + m * t, m),
                    Vec2::new(c - w - 1.25 * m * t, -1.25 * m),
                ]);
            }
            filled(l)
        },
    );
    e.register_fn("mirror_x", |s: Sketch| {
        alike(&s, s.0.mirror(Vec2::new(1.0, 0.0))).known(s.2.scaled(-1.0, 1.0))
    });
    e.register_fn("mirror_y", |s: Sketch| {
        alike(&s, s.0.mirror(Vec2::new(0.0, 1.0))).known(s.2.scaled(1.0, -1.0))
    });
    e.register_fn("scale", |s: Sketch, k: Dynamic| -> Res<Sketch> {
        let k = pos(&k, "scale")?;
        Ok(alike(&s, s.0.scale(Vec2::new(k, k))).known(s.2.scaled(k, k)))
    });
    e.register_fn(
        "scale",
        |s: Sketch, x: Dynamic, y: Dynamic| -> Res<Sketch> {
            let (x, y) = (pos(&x, "scale")?, pos(&y, "scale")?);
            Ok(alike(&s, s.0.scale(Vec2::new(x, y))).known(s.2.scaled(x, y)))
        },
    );
    type Copy<'a> = &'a dyn Fn(&CrossSection, f64) -> CrossSection;
    let many = |s: &Sketch, n: i64, f: Copy, g: &dyn Fn(&Flat, f64) -> Flat| -> Res<Sketch> {
        if !(1..=2000).contains(&n) {
            return err("that takes 1 to 2000 copies");
        }
        let flat = (1..n).fold(g(&s.2, 0.0), |a, i| a.with(&g(&s.2, i as f64), Op::Join));
        let all = (0..n).flat_map(|i| f(&s.0, i as f64).to_polygons());
        // Holes run the other way round, so overlapping copies are joined one by one.
        if s.0.to_polygons().len() == 1 {
            return Ok(alike(s, CrossSection::from_polygons_fill(all.collect())).known(flat));
        }
        Ok(alike(
            s,
            (1..n).fold(f(&s.0, 0.0), |a, i| a.union(&f(&s.0, i as f64))),
        )
        .known(flat))
    };
    e.register_fn(
        "repeat",
        move |s: Sketch, n: Dynamic, x: Dynamic, y: Dynamic| {
            let d = Vec2::new(num(&x)?, num(&y)?);
            many(&s, whole(&n)?, &|c, i| c.translate(d * i), &|f, i| {
                f.moved(d.x * i, d.y * i)
            })
        },
    );
    e.register_fn("around", move |s: Sketch, n: Dynamic| {
        let n = whole(&n)?;
        let a = |i: f64| 360.0 * i / n as f64;
        many(&s, n, &|c, i| c.rotate(a(i)), &|f, i| f.turned(a(i)))
    });
    e.register_get("width", |s: &mut Sketch| {
        s.0.bounds().max.x - s.0.bounds().min.x
    });
    e.register_get("height", |s: &mut Sketch| {
        s.0.bounds().max.y - s.0.bounds().min.y
    });
    e.register_get("area", |s: &mut Sketch| s.0.area());

    // Aerodynamic shapes.
    e.register_fn("wing", |l: Array| wing(&l));
    e.register_fn("wing_size", |l: Array| wing_size(&l));
    e.register_fn("naca", |p: Array, c: Dynamic| -> Res<Sketch> {
        let c = pos(&c, "chord")?;
        let line: Vec<Vec2> = (section(&Dynamic::from(p))?.iter())
            .map(|q| *q * c)
            .collect();
        let flat = foil(&line);
        Ok(filled(line)?.known(flat))
    });
    e.register_fn(
        "propeller",
        |l: Array, n: Dynamic, hub: Dynamic, tall: Dynamic, code: Dynamic| {
            propeller(
                &l,
                whole(&n)?,
                pos(&hub, "hub radius")?,
                pos(&tall, "hub height")?,
                &code,
            )
        },
    );
    e.register_fn("nose", |kind: &str, l: Dynamic, r: Dynamic| {
        nose(kind, pos(&l, "length")?, pos(&r, "radius")?)
    });
    e.register_fn("naca_duct", |l: Dynamic, w: Dynamic, d: Dynamic| {
        naca_duct(pos(&l, "length")?, pos(&w, "width")?, pos(&d, "depth")?)
    });

    // Placing and finishing.
    e.register_fn("at", |s: Solid, p: Array, n: Array| -> Res<Solid> {
        let (p, z) = (point(&p)?, point(&n)?);
        if size(z) < 1e-9 {
            return err("at() needs a direction to face, such as [0, 0, 1]");
        }
        s.place(standing(z), p, |m| faces::stand(m, p, z))
    });
    e.register_fn(
        "grid",
        |s: Solid, nx: Dynamic, ny: Dynamic, dx: Dynamic, dy: Dynamic| -> Res<Solid> {
            let (nx, ny) = (whole(&nx)?, whole(&ny)?);
            let (dx, dy) = (num(&dx)?, num(&dy)?);
            if nx < 1 || ny < 1 {
                return err("grid() needs at least one of each");
            }
            copies(&s, nx.saturating_mul(ny), |i| {
                let (a, b) = (i % nx as f64, (i / nx as f64).floor());
                let mid = |n: i64| (n - 1) as f64 / 2.0;
                (
                    STILL,
                    Vec3::new((a - mid(nx)) * dx, (b - mid(ny)) * dy, 0.0),
                )
            })
        },
    );
    e.register_fn("strut", |a: Array, b: Array, r: Dynamic| -> Res<Solid> {
        let (a, b, r) = (point(&a)?, point(&b)?, pos(&r, "radius")?);
        let ball = Manifold::sphere(r, facets(r).min(48));
        let l = size(b - a);
        let mut pen = Pen::at([0.0, -r]);
        pen.arc([r, 0.0], [0.0, 0.0], PI / 2.0);
        pen.line([r, l]);
        pen.arc([0.0, l + r], [0.0, l], PI / 2.0);
        let way = if l > 1e-9 {
            b - a
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let body = Body::revolve(&pen.close(), 360.0).placed(standing(way), three(a));
        let m = Manifold::hull_manifolds(&[ball.translate(a), ball.translate(b)]);
        Ok(solid(m)?.known(body))
    });
    for (name, round) in [("round_edges", true), ("bevel_edges", false)] {
        e.register_fn(
            name,
            move |s: Solid, which: &str, r: Dynamic| -> Res<Solid> {
                let at = edges(&s, which)?;
                soft(&s, &at, pos(&r, "the size of the edge")?, round)
            },
        );
    }
    e.register_fn(
        "engrave",
        |s: Solid, words: &str, p: Array, n: Array, tall: Dynamic, deep: Dynamic| -> Res<Solid> {
            let (p, n, deep) = (point(&p)?, point(&n)?, num(&deep)?);
            told(faces::on_face(&s.0, p, n))?;
            if deep == 0.0 {
                return err("engrave() needs a depth; below zero raises the letters");
            }
            let t = text(words, pos(&tall, "text size")?)?;
            let (from, to, op) = if deep > 0.0 {
                (-deep, 1.0, OpType::Subtract)
            } else {
                (-0.2, -deep, OpType::Add)
            };
            let t = extrude(&t, to - from, 0.0, 1.0)?.up(from);
            let stood = t.3.placed(standing(n), three(p));
            let body = if deep > 0.0 {
                s.3.cut(&stood)
            } else {
                Body::join([s.3.clone(), stood])
            };
            let t = faces::stand(&t.0, p, n);
            Ok(s.keeps(s.0.boolean(&t, op))?.known(body))
        },
    );

    // Checks a script makes on itself.
    e.register_fn("check", |ok: bool, what: &str| -> Res<()> {
        if ok {
            Ok(())
        } else {
            err(format!("check failed: {what}"))
        }
    });
    e.register_fn("clash", |a: Solid, b: Solid| {
        a.0.intersection(&b.0).volume()
    });
    e.register_fn("gap", |a: Solid, b: Solid| a.0.min_gap(&b.0, 1000.0));
    e.register_get("bodies", |s: &mut Solid| s.0.decompose().len() as i64);
}
const HERE2: Vec2 = Vec2 { x: 0.0, y: 0.0 };
