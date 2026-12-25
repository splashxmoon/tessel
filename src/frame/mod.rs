//! Frames: a skeleton of lines, each a bar of a standard profile, cut to meet
//! the others where the lines meet.
//!
//! The lines run through the middle of the bars. Everything here is worked out
//! from them again whenever it is asked for: the cuts, the solid and the list
//! of what to saw, so the three can't disagree.
use crate::faces::{cross, dot, size, unit};
use crate::sheet::{Turn, v3};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Mat3x4, Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use std::sync::Arc;

pub mod list;
pub mod profiles;
pub use profiles::{Family, Profile, find};

type P3 = [f64; 3];

/// Lines whose ends are nearer than this meet.
const MEET: f64 = 0.1;
/// More would take minutes.
pub const MOST: usize = 1000;

/// What happens where two bars end at one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joint {
    /// Both sawn along the line that halves the corner.
    Mitre,
    /// One runs on, the other stops square against it.
    Butt,
    /// One runs on, the other is cut to its shape.
    Cope,
    /// Both stop where the lines meet. They run into each other there.
    Open,
}

#[derive(Clone)]
pub struct Member {
    pub profile: Arc<Profile>,
    pub a: P3,
    pub b: P3,
    /// The sideways and the upright of the profile, in the model.
    pub x: Vec3,
    pub y: Vec3,
}
impl Member {
    fn way(&self) -> Vec3 {
        unit(v3(self.b) - v3(self.a))
    }
    fn long(&self) -> f64 {
        size(v3(self.b) - v3(self.a))
    }
    fn end(&self, e: usize) -> Vec3 {
        v3(if e == 0 { self.a } else { self.b })
    }
    /// Away from one of its ends, along it.
    fn from(&self, e: usize) -> Vec3 {
        self.way() * if e == 0 { 1.0 } else { -1.0 }
    }
    /// How far the bar reaches sideways in a direction square to it.
    fn reach(&self, d: Vec3) -> f64 {
        if self.profile.is_round() {
            return self.profile.w / 2.0;
        }
        dot(d, self.x).abs() * self.profile.w / 2.0 + dot(d, self.y).abs() * self.profile.h / 2.0
    }
    /// The four corners of its box, seen from the end.
    fn corners(&self) -> [Vec3; 4] {
        let (x, y) = (
            self.x * (self.profile.w / 2.0),
            self.y * (self.profile.h / 2.0),
        );
        [x + y, x - y, y - x, x * -1.0 - y]
    }
    /// An outline run along it, from `lo` to `hi` past its first point.
    fn run(&self, c: &CrossSection, lo: f64, hi: f64) -> Manifold {
        let m = Manifold::extrude(&c.to_polygons(), hi - lo, 0, 0.0, Vec2::new(1.0, 1.0));
        let d = self.way();
        m.transform(&Mat3x4::from_cols(self.x, self.y, d, v3(self.a) + d * lo))
    }
}

/// A flat plate: a gusset in a corner, or a cap on an end.
#[derive(Clone)]
pub struct Plate {
    pub kind: &'static str,
    pub t: f64,
    /// Its outline from a corner of it, in its own two directions.
    pub outline: CrossSection,
    pub o: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

/// A place where bars end or meet.
#[derive(Clone, Debug)]
pub struct Node {
    pub at: P3,
    /// Bars that end here, and with which end.
    pub ends: Vec<(usize, usize)>,
    /// Bars that run past.
    pub past: Vec<usize>,
}

#[derive(Clone)]
pub struct Frame {
    pub members: Vec<Member>,
    pub joint: Option<Joint>,
    /// Left open between two bars, for the weld.
    pub gap: f64,
    /// Joints of their own at some places, and a point on the bar that runs on.
    pub joints: Vec<(P3, Joint, Option<P3>)>,
    /// Places with a gusset: legs and thickness.
    pub gussets: Vec<(P3, f64, f64)>,
    /// How thick the plates on open ends are.
    pub caps: Option<f64>,
    /// Something was cut out of it afterwards.
    pub drilled: bool,
}

/// How one end of a bar is cut.
#[derive(Clone, Default, Debug)]
pub struct End {
    /// Flat cuts: a point, the way out of the bar, and whether something
    /// stands against it.
    pub planes: Vec<(Vec3, Vec3, bool)>,
    /// Bars it is cut to the shape of.
    pub copes: Vec<usize>,
}

/// A frame worked out.
pub struct Made {
    pub nodes: Vec<Node>,
    pub ends: Vec<[End; 2]>,
    pub bars: Vec<Manifold>,
    pub plates: Vec<(Plate, Manifold)>,
    /// What could not be done as asked.
    pub notes: Vec<String>,
}

impl Frame {
    pub fn new() -> Frame {
        Frame {
            members: Vec::new(),
            joint: None,
            gap: 0.0,
            joints: Vec::new(),
            gussets: Vec::new(),
            caps: None,
            drilled: false,
        }
    }

    /// A bar along each stretch of a run of points. `turn` in degrees, about
    /// the bar.
    pub fn line(&mut self, p: &Arc<Profile>, l: &[P3], turn: f64) -> Result<(), String> {
        if l.len() < 2 {
            return Err("a line of a frame needs two points or more".into());
        }
        for w in l.windows(2) {
            let (a, b) = (v3(w[0]), v3(w[1]));
            if size(b - a) < 1.0 {
                return Err(format!(
                    "two points of a frame are the same, or less than 1 mm apart, at {:?}",
                    w[0]
                ));
            }
            let same = |m: &Member| {
                let near = |x: P3, y: P3| size(v3(x) - v3(y)) < MEET;
                (near(m.a, w[0]) && near(m.b, w[1])) || (near(m.a, w[1]) && near(m.b, w[0]))
            };
            if self.members.iter().any(same) {
                return Err(format!(
                    "there are two bars on the same line, from {:?} to {:?}",
                    w[0], w[1]
                ));
            }
            if self.members.len() >= MOST {
                return Err(format!("a frame has at most {MOST} bars here"));
            }
            let d = unit(b - a);
            // Upright bars stand with their y along the model's.
            let up = if d.z.abs() > 0.999 {
                Vec3::new(0.0, 1.0, 0.0)
            } else {
                Vec3::new(0.0, 0.0, 1.0)
            };
            let y = unit(up - d * dot(up, d));
            let m = Member {
                profile: p.clone(),
                a: w[0],
                b: w[1],
                x: cross(y, d),
                y,
            };
            self.members.push(turned(m, turn));
        }
        Ok(())
    }

    /// The bar nearest a point, and how far off its line that is.
    fn nearest(&self, p: P3) -> Option<(usize, f64)> {
        let p = v3(p);
        (self.members.iter().enumerate())
            .map(|(i, m)| {
                let s = dot(p - v3(m.a), m.way()).clamp(0.0, m.long());
                (i, size(p - v3(m.a) - m.way() * s))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    /// The bar a point lies on or in.
    pub fn bar_at(&self, p: P3) -> Result<usize, String> {
        match self.nearest(p) {
            Some((i, d)) if d <= self.members[i].profile.w.max(self.members[i].profile.h) => Ok(i),
            Some((_, d)) => Err(format!(
                "there is no bar at {p:?}; the nearest is {d:.0} mm away"
            )),
            None => Err("this frame has no bars".into()),
        }
    }
    /// The place where bars meet nearest a point.
    pub fn node_at(&self, p: P3) -> Result<P3, String> {
        let nodes = self.nodes();
        let off = |n: &Node| size(v3(n.at) - v3(p));
        let n = (nodes.iter())
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .ok_or("this frame has no bars")?;
        let wide = (n.ends.iter().map(|e| e.0).chain(n.past.iter().copied()))
            .map(|i| self.members[i].profile.w.max(self.members[i].profile.h))
            .fold(1.0, f64::max);
        // Near is enough: a person points at a bar, not at its middle.
        if off(n) > 3.0 * wide {
            return Err(format!(
                "no bars meet at {p:?}; the nearest joint is at {:?}",
                n.at.map(|v| (v * 100.0).round() / 100.0)
            ));
        }
        Ok(n.at)
    }
    /// The place on the middle of a bar that somebody pointed at.
    fn on_bar(&self, p: P3) -> Result<(usize, P3), String> {
        let (i, _) = self.nearest(p).ok_or("this frame has no bars")?;
        let m = &self.members[i];
        let to = v3(m.a) + m.way() * dot(v3(p) - v3(m.a), m.way()).clamp(0.0, m.long());
        let wide = m.profile.w.max(m.profile.h);
        let end = (self.nodes().into_iter().map(|n| n.at))
            .filter(|n| size(v3(*n) - to) < wide)
            .min_by(|a, b| size(v3(*a) - to).total_cmp(&size(v3(*b) - to)));
        Ok((i, end.unwrap_or([to.x, to.y, to.z])))
    }
    /// A line between two bars that somebody pointed at, square to the second
    /// when that can be.
    pub fn between(&self, p: P3, q: P3, square: bool) -> Result<[P3; 2], String> {
        let ((i, a), (j, b)) = (self.on_bar(p)?, self.on_bar(q)?);
        if i == j {
            return Err("both ends are on the same bar: point at two".into());
        }
        let m = &self.members[j];
        let s = dot(v3(a) - v3(m.a), m.way());
        if !square || s < -MEET || s > m.long() + MEET {
            return Ok([a, b]);
        }
        let to = v3(m.a) + m.way() * s;
        Ok([a, [to.x, to.y, to.z]])
    }
    pub fn turn(&mut self, p: P3, by: f64) -> Result<(), String> {
        let i = self.bar_at(p)?;
        self.members[i] = turned(self.members[i].clone(), by);
        Ok(())
    }

    pub fn nodes(&self) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        for (i, m) in self.members.iter().enumerate() {
            for (e, p) in [m.a, m.b].into_iter().enumerate() {
                match (out.iter_mut()).find(|n| size(v3(n.at) - v3(p)) < MEET) {
                    Some(n) => n.ends.push((i, e)),
                    None => out.push(Node {
                        at: p,
                        ends: vec![(i, e)],
                        past: Vec::new(),
                    }),
                }
            }
        }
        for n in &mut out {
            for (i, m) in self.members.iter().enumerate() {
                let d = v3(n.at) - v3(m.a);
                let s = dot(d, m.way());
                if s > MEET && s < m.long() - MEET && size(d - m.way() * s) < MEET {
                    n.past.push(i);
                }
            }
        }
        out
    }

    /// The same frame turned, moved or mirrored; none if it was scaled.
    pub fn placed(&self, lin: Turn, d: P3) -> Option<Frame> {
        let turn = |v: Vec3| {
            let v = [v.x, v.y, v.z];
            v3([0, 1, 2].map(|r| (0..3).map(|k| lin[r][k] * v[k]).sum()))
        };
        let col = |c: usize| Vec3::new(lin[0][c], lin[1][c], lin[2][c]);
        let true_to_size = (0..3).all(|a| {
            (0..=a).all(|b| (dot(col(a), col(b)) - f64::from(u8::from(a == b))).abs() < 1e-6)
        });
        if !true_to_size {
            return None;
        }
        let put = |p: P3| {
            let q = turn(v3(p)) + v3(d);
            [q.x, q.y, q.z]
        };
        let mut f = self.clone();
        for m in &mut f.members {
            (m.a, m.b, m.x, m.y) = (put(m.a), put(m.b), turn(m.x), turn(m.y));
        }
        for j in &mut f.joints {
            j.0 = put(j.0);
            j.2 = j.2.map(put);
        }
        for g in &mut f.gussets {
            g.0 = put(g.0);
        }
        Some(f)
    }

    fn usual(&self, i: usize) -> Joint {
        self.joint.unwrap_or(match self.members[i].profile.family {
            // Slotted bar is bolted, and beams and channels are too deep to saw
            // at a slant.
            Family::Slot | Family::Beam | Family::Channel => Joint::Butt,
            _ => Joint::Mitre,
        })
    }

    /// Everything about it: how each end is cut, and the solids.
    pub fn made(&self) -> Result<Made, String> {
        self.work(0.0)
    }
    fn work(&self, hair: f64) -> Result<Made, String> {
        let nodes = self.nodes();
        let mut out = Made {
            ends: vec![<[End; 2]>::default(); self.members.len()],
            bars: Vec::new(),
            plates: Vec::new(),
            notes: Vec::new(),
            nodes: Vec::new(),
        };
        // Bars as cut so far, by number; one that is cut again is made anew.
        let mut so_far = vec![None; self.members.len()];
        for n in &nodes {
            self.join(n, &mut out, &mut so_far);
        }
        if let Some(t) = self.caps {
            self.cap(&nodes, t, &mut out);
        }
        for i in 0..self.members.len() {
            let b = match so_far[i].take() {
                Some(b) if hair == 0.0 && self.caps.is_none() => b,
                _ => self.bar(i, &out.ends[i], hair),
            };
            if b.is_empty() {
                return Err(format!(
                    "nothing is left of the bar from {:?} to {:?} once its ends are cut. It is too short for the bars it meets",
                    self.members[i].a, self.members[i].b
                ));
            }
            out.bars.push(b);
        }
        self.brace(&nodes, &mut out)?;
        out.nodes = nodes;
        Ok(out)
    }

    pub fn solid(&self) -> Result<Manifold, String> {
        // Faces that only touch stay two skins. A hair of overlap, less than
        // any saw can hold, makes them one piece.
        let m = self.work(0.0005)?;
        let mut l = m.bars;
        l.extend(m.plates.into_iter().map(|p| p.1));
        Ok(Manifold::batch_boolean(&l, OpType::Add))
    }

    /// One bar with its ends cut, each a `hair` longer where it touches
    /// another.
    fn bar(&self, i: usize, ends: &[End; 2], hair: f64) -> Manifold {
        let m = &self.members[i];
        let far = |e: usize| {
            // Far enough for its longest corner, along the tightest cut.
            let on = |(p, n, _): &(Vec3, Vec3, bool)| {
                (m.corners().iter())
                    .map(|c| dot(*p - m.end(e) - *c, *n) / dot(*n, m.from(e) * -1.0).max(0.05))
                    .fold(f64::MIN, f64::max)
            };
            let l = ends[e].planes.iter().map(on);
            l.fold(f64::MAX, f64::min)
        };
        let past = [0, 1].map(|e| match far(e) {
            f64::MAX => 0.0,
            v => v + 1.0,
        });
        // A cut may lie inside the line's end, so the run may be shorter too.
        let (lo, hi) = (-past[0], m.long() + past[1]);
        if hi - lo < 1e-3 {
            return Manifold::empty();
        }
        let mut b = m.run(&m.profile.outline, lo, hi);
        for (e, end) in ends.iter().enumerate() {
            for (p, n, touch) in &end.planes {
                let past = if *touch { hair } else { 0.0 };
                b = b.trim_by_plane(*n * -1.0, -dot(*n, *p) - past);
            }
            for o in &end.copes {
                let o = &self.members[*o];
                let mut c = o.profile.filled();
                if self.gap != hair {
                    c = c.offset_with_params(self.gap - hair, 2, 2.0, 24);
                }
                let long = m.long() + o.long();
                b = b.difference(&o.run(&c, -long, o.long() + long));
                // What is beyond the other bar falls off.
                let l = b.decompose();
                if l.len() > 1 {
                    let mid = |x: &Manifold| {
                        let b = x.bounding_box();
                        dot((b.min + b.max) * 0.5 - m.end(e), m.from(e))
                    };
                    let main = l.iter().map(|x| x.volume()).fold(0.0, f64::max);
                    b = (l.into_iter())
                        .filter(|x| x.volume() > 0.05 * main)
                        .max_by(|x, y| mid(x).total_cmp(&mid(y)))
                        .unwrap_or_else(Manifold::empty);
                }
            }
        }
        b
    }

    /// Stops one end short of another bar.
    fn stop(&self, (i, e): (usize, usize), at: usize, cope: bool, ends: &mut [[End; 2]]) {
        let (m, o) = (&self.members[i], &self.members[at]);
        let away = m.from(e);
        if !cope && !o.profile.is_round() {
            let (x, y) = (o.x, o.y);
            let face = [x, x * -1.0, y, y * -1.0]
                .into_iter()
                .max_by(|a, b| dot(*a, away).total_cmp(&dot(*b, away)))
                .unwrap_or(x);
            if dot(face, away) > 0.15 && o.shuts(face) {
                let p = v3(o.a) + face * (o.reach(face) + self.gap);
                ends[i][e].planes.push((p, face * -1.0, true));
                return;
            }
        }
        ends[i][e].copes.push(at);
    }

    fn join(&self, n: &Node, out: &mut Made, so_far: &mut [Option<Manifold>]) {
        let own = (self.joints.iter()).rfind(|j| size(v3(j.0) - v3(n.at)) < 1.0);
        let mut left = n.ends.clone();
        let mut done: Vec<usize> = n.past.clone();
        if let Some(q) = own.and_then(|j| j.2)
            && let Some((i, _)) = self.nearest(q)
        {
            // The one that is to run on goes first.
            left.sort_by_key(|e| e.0 != i);
        }
        let kind = own.map_or_else(|| self.usual(n.ends[0].0), |j| j.1);
        if kind == Joint::Open {
            return;
        }
        if done.is_empty() && left.len() > 1 {
            let d = |e: &(usize, usize)| self.members[e.0].from(e.1);
            let pair = |ok: &dyn Fn(usize, usize) -> bool| {
                (0..left.len())
                    .flat_map(|i| (i + 1..left.len()).map(move |j| (i, j)))
                    .find(|(i, j)| ok(*i, *j))
            };
            let same = |i: usize, j: usize| {
                self.members[left[i].0].profile.name == self.members[left[j].0].profile.name
            };
            let line = |i: usize, j: usize| dot(d(&left[i]), d(&left[j])) < -0.9999;
            let told = own.is_some_and(|j| j.2.is_some());
            let straight = pair(&line).filter(|_| !told);
            let fits = |i: usize, j: usize| {
                same(i, j) && !line(i, j) && dot(d(&left[i]), d(&left[j])) < 0.94
            };
            let mitre = pair(&fits).filter(|_| kind == Joint::Mitre && !told);
            if let Some((i, j)) = straight.or(mitre) {
                let (a, b) = (left[i], left[j]);
                let half = unit(d(&a) - d(&b));
                for (e, n1) in [(a, half * -1.0), (b, half)] {
                    out.ends[e.0][e.1]
                        .planes
                        .push((v3(n.at) - n1 * (self.gap / 2.0), n1, true));
                }
                left.remove(j);
                left.remove(i);
                done.extend([a.0, b.0]);
            } else {
                if kind == Joint::Mitre && left.len() == 2 {
                    out.notes.push(format!(
                        "The bars at {} are not alike or meet too sharply for a mitre, so the second stops against the first.",
                        say(n.at)
                    ));
                }
                // The first runs on to the far side of the second.
                let (a, b) = (left[0], left[1]);
                let (m, o) = (&self.members[a.0], &self.members[b.0]);
                let out_of = m.from(a.1) * -1.0;
                let side = out_of - o.way() * dot(out_of, o.way());
                if size(side) > 0.15 {
                    let side = unit(side);
                    // Square to itself, as far as the other reaches.
                    let far = o.reach(side) / dot(side, out_of).max(0.15);
                    let p = v3(n.at) + out_of * far;
                    out.ends[a.0][a.1].planes.push((p, out_of, false));
                }
                left.remove(0);
                done.push(a.0);
            }
        }
        for (i, _) in &n.ends {
            so_far[*i] = None;
        }
        let cope = kind == Joint::Cope;
        for (k, e) in left.iter().enumerate() {
            for (z, s) in done.clone().into_iter().enumerate() {
                // The first it meets always, others only if it would run into
                // them.
                let sure = z == 0 && (k == 0 || !n.past.is_empty()) && n.past.contains(&s);
                if !sure {
                    for i in [e.0, s] {
                        if so_far[i].is_none() {
                            so_far[i] = Some(self.bar(i, &out.ends[i], 0.0));
                        }
                    }
                    let (Some(a), Some(b)) = (&so_far[e.0], &so_far[s]) else {
                        continue;
                    };
                    if a.is_empty() || b.is_empty() || a.intersection(b).volume() < 1e-3 {
                        continue;
                    }
                }
                so_far[e.0] = None;
                self.stop(*e, s, cope, &mut out.ends);
            }
            done.push(e.0);
        }
    }

    /// Plates over the ends of tubes that nothing is joined to. The bar gives
    /// way, so that the whole keeps its length.
    fn cap(&self, nodes: &[Node], t: f64, out: &mut Made) {
        for n in nodes
            .iter()
            .filter(|n| n.ends.len() == 1 && n.past.is_empty())
        {
            let (i, e) = n.ends[0];
            let m = &self.members[i];
            if !m.profile.is_tube() {
                continue;
            }
            let away = m.from(e) * -1.0;
            let at = m.end(e) - away * t;
            out.ends[i][e].planes.push((at, away, true));
            let p = Plate {
                kind: "cap",
                t,
                outline: m.profile.filled(),
                o: at,
                x: m.x,
                y: m.y,
                z: away,
            };
            let s = p.solid();
            out.plates.push((p, s));
        }
    }

    /// Three-cornered plates in the corners between bars.
    fn brace(&self, nodes: &[Node], out: &mut Made) -> Result<(), String> {
        for (at, leg, t) in &self.gussets {
            let Some(n) = nodes.iter().find(|n| size(v3(n.at) - v3(*at)) < 1.0) else {
                continue;
            };
            // Every way a bar leaves from here.
            let mut ways: Vec<(usize, Vec3)> = (n.ends.iter())
                .map(|(i, e)| (*i, self.members[*i].from(*e)))
                .collect();
            for i in &n.past {
                let d = self.members[*i].way();
                ways.extend([(*i, d), (*i, d * -1.0)]);
            }
            let mut any = false;
            for (k, (i, d)) in ways.iter().enumerate() {
                for (j, e) in &ways[k + 1..] {
                    let c = dot(*d, *e);
                    if i == j || !(-0.95..0.95).contains(&c) {
                        continue;
                    }
                    let z = unit(cross(*d, *e));
                    let (p, q) = (unit(*e - *d * c), unit(*d - *e * c));
                    let (s, u) = (self.members[*i].reach(p), self.members[*j].reach(q));
                    // Where the two inner faces meet: s off the first line, u
                    // off the second.
                    let sin = (1.0 - c * c).sqrt();
                    let o = v3(n.at) + (*d * (u / sin)) + (*e * (s / sin));
                    let (x, y) = (*d, cross(z, *d));
                    let far = [dot(*e, x) * leg, dot(*e, y) * leg];
                    let outline = CrossSection::new(vec![vec![
                        Vec2::new(0.0, 0.0),
                        Vec2::new(*leg, 0.0),
                        Vec2::new(far[0], far[1]),
                    ]]);
                    let g = Plate {
                        kind: "gusset",
                        t: *t,
                        outline,
                        o: o - z * (t / 2.0),
                        x,
                        y,
                        z,
                    };
                    let mut s = g.solid();
                    for (b, _) in &ways {
                        s = s.difference(&out.bars[*b]);
                    }
                    if !s.is_empty() {
                        any = true;
                        out.plates.push((g, s));
                    }
                }
            }
            if !any {
                return Err(format!(
                    "there is no corner between two bars at {} to put a gusset in",
                    say(*at)
                ));
            }
        }
        Ok(())
    }

    /// Bars that run through each other, and by how much, mm3.
    pub fn clashes(&self, m: &Made) -> Vec<(usize, usize, f64)> {
        let b: Vec<_> = m.bars.iter().map(|b| b.bounding_box()).collect();
        let mut out = Vec::new();
        for i in 0..b.len() {
            for j in i + 1..b.len() {
                let (p, q) = (&b[i], &b[j]);
                let miss = p.max.x < q.min.x
                    || q.max.x < p.min.x
                    || p.max.y < q.min.y
                    || q.max.y < p.min.y
                    || p.max.z < q.min.z
                    || q.max.z < p.min.z;
                if miss {
                    continue;
                }
                let v = m.bars[i].intersection(&m.bars[j]).volume();
                if v > 1.0 {
                    out.push((i, j, v));
                }
            }
        }
        out
    }
}
impl Default for Frame {
    fn default() -> Frame {
        Frame::new()
    }
}

impl Member {
    /// Is that side of the profile a face to stand something against? The
    /// open side of a channel or a beam is not.
    fn shuts(&self, face: Vec3) -> bool {
        let p = &self.profile;
        let (x, y) = (dot(face, self.x), dot(face, self.y));
        let (at, u, wide) = if x.abs() > y.abs() {
            ([x.signum() * (p.w / 2.0 - 1e-3), 0.0], [0.0, 1.0], p.h)
        } else {
            ([0.0, y.signum() * (p.h / 2.0 - 1e-3)], [1.0, 0.0], p.w)
        };
        let on: f64 = (crate::sheet::crossings(&p.outline, at, u).iter())
            .map(|c| c.1 - c.0)
            .sum();
        on > 0.5 * wide
    }
}
impl Plate {
    fn solid(&self) -> Manifold {
        Manifold::extrude(
            &self.outline.to_polygons(),
            self.t,
            0,
            0.0,
            Vec2::new(1.0, 1.0),
        )
        .transform(&Mat3x4::from_cols(self.x, self.y, self.z, self.o))
    }
}

fn turned(mut m: Member, by: f64) -> Member {
    let (s, c) = by.to_radians().sin_cos();
    (m.x, m.y) = (m.x * c + m.y * s, m.y * c - m.x * s);
    m
}
fn say(p: P3) -> String {
    let l = p.map(|v| crate::script::short((v * 100.0).round() / 100.0));
    format!("[{}]", l.join(", "))
}
