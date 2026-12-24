//! A drawing as numbers and equations.
use super::form::{Arg, DEGREE, Eq, Form, Spot};
use super::relax::{CLOSE, Island, islands, relax};
use super::{Ask, Drawing, Geo, Kind, P, Pull, Repeat, Rule};
use std::collections::HashMap;

/// What a name in a rule stands for.
#[derive(Clone, Copy, PartialEq)]
enum Ref {
    /// A point of the drawing, by its place in the list of all points.
    Point(usize),
    Origin,
    Whole(usize),
    AxisX,
    AxisY,
}
/// How a copy lies to what it is a copy of.
enum Way {
    Moved(f64, f64),
    Turned(Spot, f64, f64),
    Mirrored([Arg; 4]),
}

pub struct Net<'a> {
    d: &'a Drawing,
    size: f64,
    /// Where the numbers start.
    x: Vec<f64>,
    /// The first point of each geometry in the list of all points.
    first: Vec<usize>,
    /// Where every point is, joined ones sharing their numbers.
    spots: Vec<Spot>,
    /// The size of each round thing, its place in `x`.
    rounds: Vec<Option<usize>>,
    pub eqs: Vec<Eq>,
    /// What each dimension measures; not solved for.
    probes: Vec<Option<Eq>>,
    pub isles: Vec<Island>,
    /// Places along smooth curves, with where along its stretch each is.
    slides: Vec<(usize, bool, bool)>,
    pub repeats: Vec<Repeat>,
    /// Points said to lie on a curve.
    touches: Vec<(Spot, usize)>,
    names: HashMap<&'a str, usize>,
}

fn sum(l: &[&[Arg]]) -> Vec<Arg> {
    l.concat()
}
const ZERO: Spot = [Arg::Is(0.0), Arg::Is(0.0)];

impl<'a> Net<'a> {
    /// The equations of the rules that are on, with things where `from` has
    /// them. `d` says what is fixed where.
    pub fn new(d: &'a Drawing, on: &[bool], from: &[Geo], size: f64) -> Result<Net<'a>, String> {
        let mut names = HashMap::new();
        for (i, g) in d.geos.iter().enumerate() {
            let want = match g.kind {
                Kind::Point | Kind::Circle => 1,
                Kind::Line | Kind::Ellipse => 2,
                Kind::Arc => 3,
                Kind::Spline => g.pts.len().max(2),
            };
            if g.pts.len() != want {
                return Err(format!("\"{}\" does not have the points it needs", g.id));
            }
            if matches!(g.id.as_str(), "origin" | "x_axis" | "y_axis") || g.id.contains('.') {
                return Err(format!(
                    "\"{}\" cannot be the name of something drawn",
                    g.id
                ));
            }
            if names.insert(g.id.as_str(), i).is_some() {
                return Err(format!("two things in the sketch are called \"{}\"", g.id));
            }
        }
        let (mut first, mut at) = (Vec::new(), Vec::new());
        for g in from {
            first.push(at.len());
            at.extend(g.pts.iter().copied());
        }
        let mut n = Net {
            d,
            size,
            x: Vec::new(),
            first,
            spots: Vec::new(),
            rounds: Vec::new(),
            eqs: Vec::new(),
            probes: vec![None; d.rules.len()],
            isles: Vec::new(),
            slides: Vec::new(),
            repeats: Vec::new(),
            touches: Vec::new(),
            names,
        };
        n.join(on, &at)?;
        for (i, g) in from.iter().enumerate() {
            let r = match g.kind {
                Kind::Circle | Kind::Ellipse => Some(g.r),
                Kind::Arc => Some((g.pts[1][0] - g.pts[0][0]).hypot(g.pts[1][1] - g.pts[0][1])),
                _ => None,
            };
            let r = r.map(|r| n.new_number(r.max(size * 1e-6)));
            n.rounds.push(r);
            if g.kind == Kind::Arc {
                let [c, s, e] = [0, 1, 2].map(|k| n.spots[n.first[i] + k]);
                let r = n.round(i);
                for p in [s, e] {
                    n.put(None, Form::ApartRound, sum(&[&p, &c, &[r]]), 0.0);
                }
            }
        }
        for (i, r) in d.rules.iter().enumerate() {
            if on[i] && r.ask == Ask::On {
                n.touch(r)?;
            }
        }
        for (i, r) in d.rules.iter().enumerate() {
            let before = n.eqs.len();
            n.rule(i, r).map_err(|e| {
                if e.contains(&r.show()) {
                    e
                } else {
                    format!("{}: {e}", r.show())
                }
            })?;
            if r.ask.sized() {
                n.probes[i] = n.eqs.get(before).cloned();
            }
            if !on[i] || r.measures() {
                n.eqs.truncate(before);
            }
        }
        // What nothing depends on cannot be asked for, only checked.
        n.isles = islands(&n.eqs, n.x.len());
        Ok(n)
    }
    fn new_number(&mut self, v: f64) -> usize {
        self.x.push(v);
        self.x.len() - 1
    }
    /// Points that are one share their numbers.
    fn join(&mut self, on: &[bool], at: &[P]) -> Result<(), String> {
        // The last place stands for the origin.
        let zero = at.len();
        let mut up: Vec<usize> = (0..=zero).collect();
        fn top(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        let mut links: Vec<(usize, usize, usize)> = Vec::new();
        let d = self.d;
        for (i, r) in d.rules.iter().enumerate() {
            if !on[i] || !matches!(r.ask, Ask::Coincident | Ask::Concentric) {
                continue;
            }
            let mut l = Vec::new();
            for name in &r.on {
                l.push(
                    match self.find(name).map_err(|e| format!("{}: {e}", r.show()))? {
                        Ref::Origin => Some(zero),
                        Ref::Point(p) => Some(p),
                        Ref::Whole(g) if r.ask == Ask::Concentric && self.rounded(g) => {
                            Some(self.first[g])
                        }
                        _ => None,
                    },
                );
            }
            let Some(l) = l.into_iter().collect::<Option<Vec<_>>>() else {
                continue;
            };
            if l.len() < 2 {
                continue;
            }
            let mut new = false;
            for p in &l[1..] {
                let (a, b) = (top(&mut up, l[0]), top(&mut up, *p));
                if a != b {
                    // The origin stays on top.
                    if a == zero {
                        up[b] = a
                    } else {
                        up[a] = b
                    }
                    new = true;
                }
            }
            if !new {
                let with = way(&links, l[0], l[1]);
                self.repeats.push(Repeat { rule: i, with });
            }
            l[1..].iter().for_each(|p| links.push((l[0], *p, i)));
        }
        let mut sums: HashMap<usize, (P, f64)> = HashMap::new();
        for (i, p) in at.iter().enumerate() {
            let s = sums.entry(top(&mut up, i)).or_insert(([0.0; 2], 0.0));
            s.0 = [s.0[0] + p[0], s.0[1] + p[1]];
            s.1 += 1.0;
        }
        let mut made: HashMap<usize, Spot> = HashMap::from([(top(&mut up, zero), ZERO)]);
        for i in 0..at.len() {
            let t = top(&mut up, i);
            let spot = match made.get(&t) {
                Some(s) => *s,
                None => {
                    let (s, k) = sums[&t];
                    let s = s.map(|v| Arg::Var(self.new_number(v / k)));
                    made.insert(t, s);
                    s
                }
            };
            self.spots.push(spot);
        }
        Ok(())
    }

    // ---- Names ----

    fn find(&self, name: &str) -> Result<Ref, String> {
        match name {
            "origin" => return Ok(Ref::Origin),
            "x_axis" => return Ok(Ref::AxisX),
            "y_axis" => return Ok(Ref::AxisY),
            _ => {}
        }
        let (id, part) = match name.split_once('.') {
            Some((a, b)) => (a, Some(b)),
            None => (name, None),
        };
        let Some(g) = self.names.get(id).copied() else {
            let mut all: Vec<&str> = self.d.geos.iter().map(|g| g.id.as_str()).collect();
            all.truncate(24);
            return Err(format!(
                "nothing in the sketch is called \"{id}\"; it has {}",
                all.join(", ")
            ));
        };
        let (kind, at) = (self.d.geos[g].kind, self.first[g]);
        let last = self.d.geos[g].pts.len() - 1;
        let closed = self.d.geos[g].closed;
        let Some(part) = part else {
            return Ok(if kind == Kind::Point {
                Ref::Point(at)
            } else {
                Ref::Whole(g)
            });
        };
        let k = match (kind, part) {
            (Kind::Line, "start") => 0,
            (Kind::Line, "end") => 1,
            (Kind::Spline, "start") if !closed => 0,
            (Kind::Spline, "end") if !closed => last,
            (Kind::Arc, "start") => 1,
            (Kind::Arc, "end") => 2,
            (Kind::Circle | Kind::Arc | Kind::Ellipse, "centre" | "center") => 0,
            (Kind::Ellipse, "tip") => 1,
            (Kind::Spline, p) => match p.strip_prefix('p').and_then(|n| n.parse::<usize>().ok()) {
                Some(n) if (1..=last + 1).contains(&n) => n - 1,
                _ => {
                    return Err(format!(
                        "\"{name}\" is no point of a smooth curve: it has .p1 to .p{}{}",
                        last + 1,
                        if closed { "" } else { ", .start and .end" }
                    ));
                }
            },
            _ => {
                let has = match kind {
                    Kind::Point => "no points of its own",
                    Kind::Line => ".start and .end",
                    Kind::Circle => ".centre",
                    Kind::Arc => ".centre, .start and .end",
                    _ => ".centre and .tip",
                };
                return Err(format!("\"{name}\" does not exist: \"{id}\" has {has}"));
            }
        };
        Ok(Ref::Point(at + k))
    }
    fn rounded(&self, g: usize) -> bool {
        matches!(
            self.d.geos[g].kind,
            Kind::Circle | Kind::Arc | Kind::Ellipse
        )
    }
    fn circular(&self, r: Ref) -> Option<(Spot, Arg)> {
        match r {
            Ref::Whole(g) if matches!(self.d.geos[g].kind, Kind::Circle | Kind::Arc) => {
                Some((self.spots[self.first[g]], self.round(g)))
            }
            _ => None,
        }
    }
    fn oval(&self, r: Ref) -> Option<[Arg; 5]> {
        match r {
            Ref::Whole(g) if self.d.geos[g].kind == Kind::Ellipse => {
                let (c, m) = (self.spots[self.first[g]], self.spots[self.first[g] + 1]);
                Some([c[0], c[1], m[0], m[1], self.round(g)])
            }
            _ => None,
        }
    }
    fn round(&self, g: usize) -> Arg {
        self.rounds[g].map_or(Arg::Is(0.0), Arg::Var)
    }
    /// A point; a round thing stands for its middle.
    fn spot(&self, r: Ref) -> Option<Spot> {
        match r {
            Ref::Point(p) => Some(self.spots[p]),
            Ref::Origin => Some(ZERO),
            Ref::Whole(g) if self.rounded(g) => Some(self.spots[self.first[g]]),
            _ => None,
        }
    }
    /// The two ends of a straight line.
    fn ends(&self, r: Ref) -> Option<[Arg; 4]> {
        match r {
            Ref::Whole(g) if self.d.geos[g].kind == Kind::Line => {
                let (a, b) = (self.spots[self.first[g]], self.spots[self.first[g] + 1]);
                Some([a[0], a[1], b[0], b[1]])
            }
            Ref::AxisX => Some([0.0, 0.0, 1.0, 0.0].map(Arg::Is)),
            Ref::AxisY => Some([0.0, 0.0, 0.0, 1.0].map(Arg::Is)),
            _ => None,
        }
    }
    fn now(&self, a: Arg) -> f64 {
        match a {
            Arg::Var(v) => self.x[v],
            Arg::Is(v) => v,
        }
    }
    fn place(&self, s: Spot) -> P {
        s.map(|a| self.now(a))
    }

    // ---- Equations ----

    fn put(&mut self, rule: Option<usize>, form: Form, args: Vec<Arg>, k: f64) {
        self.eqs.push(Eq {
            rule,
            form,
            args,
            k,
            from: k,
        });
    }
    /// An equation whose size changes in steps from what it is now.
    fn aim(&mut self, rule: usize, form: Form, args: Vec<Arg>, k: f64) {
        self.put(Some(rule), form, args, k);
        let e = self.eqs.last().unwrap();
        let now = e.at(&self.x, 0.0).v;
        let from = match form {
            Form::Turn => k + super::form::wrap(now - k),
            _ => now,
        };
        self.eqs.last_mut().unwrap().from = from;
    }
    /// How far a point is to the left of a line, as things stand.
    fn side(&self, p: Spot, l: [Arg; 4]) -> f64 {
        let e = Eq {
            rule: None,
            form: Form::Beside,
            args: sum(&[&p, &l]),
            k: 0.0,
            from: 0.0,
        };
        e.at(&self.x, 0.0).v
    }
    fn touch(&mut self, r: &Rule) -> Result<(), String> {
        if let [p, c] = &r.on[..]
            && let (Some(p), Ref::Whole(g)) = (self.spot(self.find(p)?), self.find(c)?)
        {
            self.touches.push((p, g));
        }
        Ok(())
    }
    /// The points at the ends of a line, arc or open curve.
    fn tips(&self, g: usize) -> Vec<Spot> {
        let at = self.first[g];
        match self.d.geos[g].kind {
            Kind::Line => vec![self.spots[at], self.spots[at + 1]],
            Kind::Arc => vec![self.spots[at + 1], self.spots[at + 2]],
            Kind::Spline if !self.d.geos[g].closed => {
                vec![
                    self.spots[at],
                    self.spots[at + self.d.geos[g].pts.len() - 1],
                ]
            }
            _ => Vec::new(),
        }
    }
    /// Where two curves are already held together.
    fn contact(&self, a: Ref, b: Ref) -> Option<Spot> {
        let (Ref::Whole(a), Ref::Whole(b)) = (a, b) else {
            // An axis: a tip that is said to lie on it does not count.
            return None;
        };
        let (ta, tb) = (self.tips(a), self.tips(b));
        ta.iter()
            .find(|p| tb.contains(p) || self.touches.contains(&(**p, b)))
            .or(tb.iter().find(|p| self.touches.contains(&(**p, a))))
            .or_else(|| {
                // Any other point held on both.
                let on = |g: usize| self.touches.iter().filter(move |t| t.1 == g).map(|t| &t.0);
                on(a).find(|p| on(b).any(|q| q == *p))
            })
            .copied()
    }

    fn rule(&mut self, i: usize, r: &Rule) -> Result<(), String> {
        let refs =
            r.on.iter()
                .map(|n| self.find(n))
                .collect::<Result<Vec<_>, _>>()?;
        let me = Some(i);
        let v = |k: usize| r.sizes.get(k).map(|s| s.v);
        if r.sizes.iter().any(|s| !s.v.is_finite()) {
            return Err("a size came out as infinite or not a number".into());
        }
        let need = |n: usize| {
            if refs.len() == n {
                Ok(())
            } else {
                Err(format!(
                    "{} takes {n} name{}",
                    r.ask.name(),
                    if n == 1 { "" } else { "s" }
                ))
            }
        };
        let many = || {
            if refs.len() < 2 {
                Err(format!("{} takes two or more names", r.ask.name()))
            } else {
                Ok(())
            }
        };
        let lines = |n: &Net| -> Result<Vec<[Arg; 4]>, String> {
            refs.iter()
                .map(|r| n.ends(*r))
                .collect::<Option<Vec<_>>>()
                .ok_or(format!("{} is for straight lines", r.ask.name()))
        };
        let no_size = "a size must be above zero";
        match r.ask {
            Ask::Coincident => {
                many()?;
                // Points were joined already; a point and a curve touch.
                let whole = refs
                    .iter()
                    .filter(|r| matches!(r, Ref::Point(_) | Ref::Origin))
                    .count();
                if whole == refs.len() {
                    return Ok(());
                }
                if refs.len() == 2 && whole == 1 {
                    let (p, c) = if matches!(refs[0], Ref::Point(_) | Ref::Origin) {
                        (refs[0], refs[1])
                    } else {
                        (refs[1], refs[0])
                    };
                    let p = self.spot(p).unwrap();
                    return self.lie(me, p, c);
                }
                Err("coincident joins points, such as \"a.end\" and \"b.start\"; use concentric or collinear for whole curves".into())
            }
            Ask::Concentric => {
                many()?;
                if refs.iter().any(|r| self.spot(*r).is_none()) {
                    return Err("concentric is for circles, arcs, ellipses and points".into());
                }
                Ok(())
            }
            Ask::Horizontal | Ask::Vertical => {
                let k = usize::from(r.ask == Ask::Horizontal);
                let pair = if refs.len() == 2 {
                    refs.iter()
                        .map(|r| self.spot(*r))
                        .collect::<Option<Vec<_>>>()
                } else {
                    None
                };
                if let Some(p) = pair {
                    self.put(me, Form::Diff, vec![p[0][k], p[1][k]], 0.0);
                    return Ok(());
                }
                if refs.is_empty() {
                    return Err("it takes a line, or two points".into());
                }
                for l in lines(self)? {
                    self.put(me, Form::Diff, vec![l[k], l[k + 2]], 0.0);
                }
                Ok(())
            }
            Ask::Parallel | Ask::Perpendicular => {
                many()?;
                let l = lines(self)?;
                let form = if r.ask == Ask::Parallel {
                    Form::Along
                } else {
                    if l.len() != 2 {
                        return Err("perpendicular takes two lines".into());
                    }
                    Form::Square
                };
                for b in &l[1..] {
                    self.put(me, form, sum(&[&l[0], b]), 0.0);
                }
                Ok(())
            }
            Ask::Collinear => {
                many()?;
                let l = lines(self)?;
                for b in &l[1..] {
                    self.put(me, Form::Along, sum(&[&l[0], b]), 0.0);
                    let tips = [[l[0][0], l[0][1]], [l[0][2], l[0][3]]];
                    let (s, e) = ([b[0], b[1]], [b[2], b[3]]);
                    // Lines that share an end only have to run the same way.
                    if !tips.contains(&s) && !tips.contains(&e) {
                        self.put(me, Form::Beside, sum(&[&s, &l[0]]), 0.0);
                    }
                }
                Ok(())
            }
            Ask::Tangent => {
                need(2)?;
                self.tangent(me, refs[0], refs[1])
            }
            Ask::Equal => {
                many()?;
                if let Some(l) = refs
                    .iter()
                    .map(|r| self.ends(*r))
                    .collect::<Option<Vec<_>>>()
                {
                    for b in &l[1..] {
                        self.put(me, Form::SameLength, sum(&[&l[0], b]), 0.0);
                    }
                    return Ok(());
                }
                let Some(c) = refs
                    .iter()
                    .map(|r| self.circular(*r))
                    .collect::<Option<Vec<_>>>()
                else {
                    return Err(
                        "equal compares lines with lines, or circles and arcs with each other"
                            .into(),
                    );
                };
                for b in &c[1..] {
                    self.put(me, Form::Diff, vec![b.1, c[0].1], 0.0);
                }
                Ok(())
            }
            Ask::Midpoint => {
                need(2)?;
                let (Some(p), Some(l)) = (self.spot(refs[0]), self.ends(refs[1])) else {
                    return Err("midpoint takes a point, then the line it is the middle of".into());
                };
                for k in 0..2 {
                    self.put(me, Form::Middle, vec![p[k], l[k], l[k + 2]], 0.0);
                }
                Ok(())
            }
            Ask::Symmetric => {
                need(3)?;
                let Some(l) = self.ends(refs[2]) else {
                    return Err("the third name is the line to mirror in".into());
                };
                if let (Ref::Whole(a), Ref::Whole(b)) = (refs[0], refs[1]) {
                    return self.copy(i, b, a, &Way::Mirrored(l));
                }
                let (Some(p), Some(q)) = (self.spot(refs[0]), self.spot(refs[1])) else {
                    return Err(
                        "symmetric takes two points or two of the same kind, then a line".into(),
                    );
                };
                self.mirror(me, p, q, l);
                Ok(())
            }
            Ask::Fixed => {
                if refs.is_empty() {
                    return Err("fixed takes what is to stay where it is".into());
                }
                for r in &refs {
                    match *r {
                        Ref::Point(p) => {
                            let g = self.first.partition_point(|f| *f <= p) - 1;
                            let home = self.d.geos[g].pts[p - self.first[g]];
                            for k in 0..2 {
                                self.put(
                                    me,
                                    Form::Diff,
                                    vec![self.spots[p][k], Arg::Is(home[k])],
                                    0.0,
                                );
                            }
                        }
                        Ref::Whole(g) => self.pin(me, g),
                        _ => return Err("the origin and the axes never move".into()),
                    }
                }
                Ok(())
            }
            Ask::On => {
                need(2)?;
                let Some(p) = self.spot(refs[0]) else {
                    return Err("on takes a point, then the curve it lies on".into());
                };
                self.lie(me, p, refs[1])
            }
            Ask::Offset => {
                need(2)?;
                let d = v(0).ok_or("offset takes the distance between them")?;
                if d <= 0.0 {
                    return Err(no_size.into());
                }
                if let (Some(b), Some(a)) = (self.ends(refs[0]), self.ends(refs[1])) {
                    let way = self.side([b[0], b[1]], a) + self.side([b[2], b[3]], a);
                    self.put(me, Form::Along, sum(&[&a, &b]), 0.0);
                    self.aim(
                        i,
                        Form::Beside,
                        sum(&[&b[..2], &a]),
                        if way < 0.0 { -d } else { d },
                    );
                    return Ok(());
                }
                let (Some(b), Some(a)) = (self.circular(refs[0]), self.circular(refs[1])) else {
                    return Err("offset takes two lines, or two circles or arcs".into());
                };
                for k in 0..2 {
                    self.put(me, Form::Diff, vec![b.0[k], a.0[k]], 0.0);
                }
                let way = self.now(b.1) - self.now(a.1);
                self.aim(
                    i,
                    Form::Diff,
                    vec![b.1, a.1],
                    if way < 0.0 { -d } else { d },
                );
                Ok(())
            }
            Ask::Shifted | Ask::Turned => {
                let turned = r.ask == Ask::Turned;
                need(if turned { 3 } else { 2 })?;
                let way = if turned {
                    let Some(c) = self.spot(refs[2]) else {
                        return Err("the third name is the point to turn about".into());
                    };
                    let (s, k) = (v(0).ok_or("turned takes an angle")? * DEGREE).sin_cos();
                    Way::Turned(c, k, s)
                } else {
                    Way::Moved(
                        v(0).ok_or("shifted takes how far along x and y")?,
                        v(1).unwrap_or(0.0),
                    )
                };
                match (refs[0], refs[1]) {
                    (Ref::Whole(b), Ref::Whole(a)) => self.copy(i, b, a, &way),
                    (Ref::Point(b), Ref::Point(a)) => {
                        self.carry(me, self.spots[b], self.spots[a], &way);
                        Ok(())
                    }
                    _ => Err("it takes the copy, then what it is a copy of".into()),
                }
            }
            Ask::Length => {
                need(1)?;
                if v(0).is_some_and(|v| v <= 0.0) {
                    return Err(no_size.into());
                }
                if let Ref::Whole(g) = refs[0]
                    && self.d.geos[g].kind == Kind::Arc
                {
                    let at = self.first[g];
                    let args = sum(&[
                        &self.spots[at],
                        &self.spots[at + 1],
                        &self.spots[at + 2],
                        &[self.round(g)],
                    ]);
                    self.aim(i, Form::ArcLength, args, v(0).unwrap_or(0.0));
                    return Ok(());
                }
                let l = self
                    .ends(refs[0])
                    .filter(|_| matches!(refs[0], Ref::Whole(_)));
                let l = l.ok_or("length is for lines and arcs")?;
                self.aim(i, Form::Apart, l.to_vec(), v(0).unwrap_or(0.0));
                Ok(())
            }
            Ask::Distance => {
                need(2)?;
                let d = v(0).unwrap_or(0.0);
                if d < 0.0 {
                    return Err("a distance cannot be below zero".into());
                }
                let (p, q) = (self.spot(refs[0]), self.spot(refs[1]));
                if let (Some(p), Some(q)) = (p, q) {
                    if v(0) == Some(0.0) {
                        return Err("points that are no distance apart are coincident".into());
                    }
                    self.aim(i, Form::Apart, sum(&[&p, &q]), d);
                    return Ok(());
                }
                let (p, l) = match (p, q, self.ends(refs[0]), self.ends(refs[1])) {
                    (Some(p), _, _, Some(l)) | (_, Some(p), Some(l), _) => (p, l),
                    // Between lines: from the start of the one to the other.
                    (_, _, Some(a), Some(b)) => ([b[0], b[1]], a),
                    _ => {
                        return Err(
                            "distance is between points, lines and the middles of circles".into(),
                        );
                    }
                };
                let way = self.side(p, l);
                self.aim(
                    i,
                    Form::Beside,
                    sum(&[&p, &l]),
                    if way < 0.0 { -d } else { d },
                );
                Ok(())
            }
            Ask::DistanceX | Ask::DistanceY => {
                need(2)?;
                let k = usize::from(r.ask == Ask::DistanceY);
                let (Some(p), Some(q)) = (self.spot(refs[0]), self.spot(refs[1])) else {
                    return Err(format!("{} is between two points", r.ask.name()));
                };
                let way = self.now(q[k]) - self.now(p[k]);
                let d = v(0).unwrap_or(0.0);
                self.aim(
                    i,
                    Form::Diff,
                    vec![q[k], p[k]],
                    if way < 0.0 { -d } else { d },
                );
                Ok(())
            }
            Ask::Angle => {
                let a = v(0);
                if a.is_some_and(|a| !(0.0..360.0).contains(&a) || a == 0.0) {
                    return Err("an angle is above 0 and below 360 degrees".into());
                }
                let a = a.unwrap_or(0.0) * DEGREE;
                if let [Ref::Whole(g)] = refs[..]
                    && self.d.geos[g].kind == Kind::Arc
                {
                    let at = self.first[g];
                    let args = sum(&[&self.spots[at], &self.spots[at + 1], &self.spots[at + 2]]);
                    self.aim(i, Form::Sweep, args, a);
                    return Ok(());
                }
                need(2)?;
                let l = lines(self)
                    .map_err(|_| "angle is between two lines, or how far round one arc goes")?;
                let (u, w) = corner(l[0], l[1]);
                let args = sum(&[&u, &w]);
                let way = Eq {
                    rule: None,
                    form: Form::Turn,
                    args: args.clone(),
                    k: 0.0,
                    from: 0.0,
                };
                let way = way.at(&self.x, 0.0).v;
                self.aim(i, Form::Turn, args, if way < 0.0 { -a } else { a });
                Ok(())
            }
            Ask::Radius | Ask::Diameter => {
                need(1)?;
                let Some((_, c)) = self.circular(refs[0]) else {
                    return Err(format!("{} is for circles and arcs", r.ask.name()));
                };
                if v(0).is_some_and(|v| v <= 0.0) {
                    return Err(no_size.into());
                }
                let k = if r.ask == Ask::Radius { 1.0 } else { 0.5 };
                self.aim(
                    i,
                    Form::Diff,
                    vec![c, Arg::Is(0.0)],
                    v(0).unwrap_or(0.0) * k,
                );
                Ok(())
            }
        }
    }
    fn mirror(&mut self, me: Option<usize>, p: Spot, q: Spot, l: [Arg; 4]) {
        self.put(me, Form::Mirrored, sum(&[&p, &q, &l]), 0.0);
        // Square to the line; of two points on it, that they are one.
        let near = {
            let (a, b) = (self.place(p), self.place(q));
            (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9 * self.size
        };
        if near && p != q {
            // No direction to go by yet, so start a little apart.
            if let Arg::Var(v) = q[0] {
                self.x[v] += 1e-3 * self.size;
            }
        }
        self.put(me, Form::Square, sum(&[&p, &q, &l]), 0.0);
    }
    /// Stays where it is.
    fn pin(&mut self, me: Option<usize>, g: usize) {
        let home = &self.d.geos[g];
        let at = self.first[g];
        for (k, p) in home.pts.iter().enumerate() {
            if home.kind == Kind::Arc && k == 2 {
                // On its circle already, so only the way to it is left to hold.
                let [c, e] = [home.pts[0], *p].map(|p| p.map(Arg::Is));
                let args = sum(&[&self.spots[at], &self.spots[at + 2], &c, &e]);
                self.put(me, Form::TurnedWay(1.0, 0.0), args, 0.0);
                continue;
            }
            for a in 0..2 {
                self.put(
                    me,
                    Form::Diff,
                    vec![self.spots[at + k][a], Arg::Is(p[a])],
                    0.0,
                );
            }
        }
        if matches!(home.kind, Kind::Circle | Kind::Ellipse) {
            self.put(me, Form::Diff, vec![self.round(g), Arg::Is(home.r)], 0.0);
        }
    }
    /// A point where another one lands.
    fn carry(&mut self, me: Option<usize>, to: Spot, p: Spot, way: &Way) {
        match way {
            Way::Moved(x, y) => {
                self.put(me, Form::Diff, vec![to[0], p[0]], *x);
                self.put(me, Form::Diff, vec![to[1], p[1]], *y);
            }
            Way::Turned(c, cos, sin) => {
                for k in 0..2 {
                    self.put(me, Form::Turned(*cos, *sin, k), sum(&[&to, &p, c]), 0.0);
                }
            }
            Way::Mirrored(l) => self.mirror(me, to, p, *l),
        }
    }
    /// The whole of `b` as a copy of `a`.
    fn copy(&mut self, i: usize, b: usize, a: usize, way: &Way) -> Result<(), String> {
        let (gb, ga) = (&self.d.geos[b], &self.d.geos[a]);
        if gb.kind != ga.kind || gb.pts.len() != ga.pts.len() {
            return Err("a copy has to be of the same kind".into());
        }
        let me = Some(i);
        let (fb, fa, n) = (self.first[b], self.first[a], ga.pts.len());
        if ga.kind != Kind::Arc {
            for k in 0..n {
                self.carry(me, self.spots[fb + k], self.spots[fa + k], way);
            }
        } else {
            let (cb, ca) = (self.spots[fb], self.spots[fa]);
            self.carry(me, cb, ca, way);
            for k in 1..3 {
                // Seen in a mirror an arc runs the other way.
                let from = if matches!(way, Way::Mirrored(_)) {
                    3 - k
                } else {
                    k
                };
                let mut args = sum(&[&cb, &self.spots[fb + k], &ca, &self.spots[fa + from]]);
                let form = match way {
                    Way::Moved(..) => Form::TurnedWay(1.0, 0.0),
                    Way::Turned(_, c, s) => Form::TurnedWay(*c, *s),
                    Way::Mirrored(l) => {
                        args.extend(l);
                        Form::MirroredWay
                    }
                };
                self.put(me, form, args, 0.0);
            }
        }
        if self.rounds[a].is_some() {
            self.put(me, Form::Diff, vec![self.round(b), self.round(a)], 0.0);
        }
        Ok(())
    }
    /// A point on a curve.
    fn lie(&mut self, me: Option<usize>, p: Spot, on: Ref) -> Result<(), String> {
        if let Some(l) = self.ends(on) {
            self.put(me, Form::Beside, sum(&[&p, &l]), 0.0);
        } else if let Some((c, r)) = self.circular(on) {
            self.put(me, Form::ApartRound, sum(&[&p, &c, &[r]]), 0.0);
        } else if let Some(e) = self.oval(on) {
            self.put(me, Form::OnEllipse, sum(&[&p, &e]), 0.0);
        } else if let Ref::Whole(g) = on {
            self.slide(me, p, g);
        } else {
            return Err("there is no curve to lie on".into());
        }
        Ok(())
    }
    /// A point on a smooth curve, on the stretch nearest to it.
    fn slide(&mut self, me: Option<usize>, p: Spot, g: usize) {
        let geo = &self.d.geos[g];
        let (n, at) = (geo.pts.len(), self.first[g]);
        let q = self.place(p);
        let pts: Vec<P> = (0..n).map(|k| self.place(self.spots[at + k])).collect();
        let legs = if geo.closed { n } else { n - 1 };
        let mut best = (f64::MAX, 0, 0.0);
        for leg in 0..legs {
            for s in 0..=24 {
                let t = f64::from(s) / 24.0;
                let c = super::regions::smooth(&pts, geo.closed, leg, t);
                let d = (c[0] - q[0]).hypot(c[1] - q[1]);
                if d < best.0 {
                    best = (d, leg, t);
                }
            }
        }
        let (_, leg, t) = best;
        let t = self.new_number(t);
        let (first, last) = (!geo.closed && leg == 0, !geo.closed && leg == n - 2);
        self.slides.push((t, first, last));
        let near = [leg + n - 1, leg, leg + 1, leg + 2].map(|k| self.spots[at + k % n]);
        for k in 0..2 {
            let args = vec![
                p[k],
                near[0][k],
                near[1][k],
                near[2][k],
                near[3][k],
                Arg::Var(t),
            ];
            self.put(me, Form::OnSpline(first, last), args, 0.0);
        }
    }
    fn tangent(&mut self, me: Option<usize>, a: Ref, b: Ref) -> Result<(), String> {
        let held = self.contact(a, b);
        // The way a smooth curve leaves its end is towards its next point.
        let leaves = |n: &Net, r: Ref| -> Option<[Arg; 4]> {
            let (Ref::Whole(g), Some(p)) = (r, held) else {
                return None;
            };
            let geo = &n.d.geos[g];
            if geo.kind != Kind::Spline || geo.closed {
                return None;
            }
            let (at, z) = (n.first[g], geo.pts.len() - 1);
            let q = if n.spots[at] == p {
                n.spots[at + 1]
            } else if n.spots[at + z] == p {
                n.spots[at + z - 1]
            } else {
                return None;
            };
            Some([p[0], p[1], q[0], q[1]])
        };
        let curvy =
            |n: &Net, r: Ref| matches!(r, Ref::Whole(g) if n.d.geos[g].kind == Kind::Spline);
        if [a, b]
            .iter()
            .any(|r| curvy(self, *r) && leaves(self, *r).is_none())
        {
            return Err(
                "a smooth curve is tangent at its ends: join its end to the other curve first"
                    .into(),
            );
        }
        let straight = |n: &Net, r: Ref| n.ends(r).or_else(|| leaves(n, r));
        match (straight(self, a), straight(self, b)) {
            (Some(l), Some(m)) => {
                if !curvy(self, a) && !curvy(self, b) {
                    return Err("two straight lines cannot be tangent; use collinear".into());
                }
                self.put(me, Form::Along, sum(&[&l, &m]), 0.0);
                Ok(())
            }
            (Some(l), None) => self.brush(me, l, b, held),
            (None, Some(l)) => self.brush(me, l, a, held),
            (None, None) => self.kiss(me, a, b, held),
        }
    }
    /// A straight line along a round thing.
    fn brush(
        &mut self,
        me: Option<usize>,
        l: [Arg; 4],
        c: Ref,
        held: Option<Spot>,
    ) -> Result<(), String> {
        if let Some((c, r)) = self.circular(c) {
            match held {
                Some(p) => self.put(me, Form::Square, sum(&[&c, &p, &l]), 0.0),
                None => {
                    let way = if self.side(c, l) < 0.0 { -1.0 } else { 1.0 };
                    self.put(me, Form::BesideRound(way), sum(&[&c, &l, &[r]]), 0.0);
                }
            }
            return Ok(());
        }
        let e = self
            .oval(c)
            .ok_or("tangent is between lines and curves, not points")?;
        match held {
            Some(p) => self.put(me, Form::EllipseLine, sum(&[&p, &e, &l]), 0.0),
            None => {
                let way = if self.side([e[0], e[1]], l) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                self.put(me, Form::LineEllipse(way), sum(&[&l, &e]), 0.0);
            }
        }
        Ok(())
    }
    /// Two round things that touch.
    fn kiss(
        &mut self,
        me: Option<usize>,
        a: Ref,
        b: Ref,
        held: Option<Spot>,
    ) -> Result<(), String> {
        let what = "tangent is between lines and curves, not points";
        if let (Some((c1, r1)), Some((c2, r2))) = (self.circular(a), self.circular(b)) {
            if let Some(p) = held {
                self.put(me, Form::Along, sum(&[&c1, &p, &c2, &p]), 0.0);
                return Ok(());
            }
            let (p, q) = (self.place(c1), self.place(c2));
            let d = (p[0] - q[0]).hypot(p[1] - q[1]);
            let (x, y) = (self.now(r1), self.now(r2));
            // Side by side, or one inside the other: whichever is nearer.
            let (s, t) = if (d - x - y).abs() <= (d - (x - y).abs()).abs() {
                (1.0, 1.0)
            } else if x > y {
                (1.0, -1.0)
            } else {
                (-1.0, 1.0)
            };
            self.put(
                me,
                Form::ApartRounds(s, t),
                sum(&[&c1, &c2, &[r1, r2]]),
                0.0,
            );
            return Ok(());
        }
        let (oval, other) = match (self.oval(a), self.oval(b)) {
            (Some(e), _) => (e, b),
            (None, Some(e)) => (e, a),
            _ => return Err(what.into()),
        };
        let p = match held {
            Some(p) => p,
            None => {
                // The point where they will touch is found along with the rest.
                let to = self.place(self.spot(other).ok_or(what)?);
                let e = oval.map(|a| self.now(a));
                let (u, l) = (
                    [e[2] - e[0], e[3] - e[1]],
                    (e[2] - e[0]).hypot(e[3] - e[1]).max(1e-9),
                );
                let r = self.circular(other).map_or(0.0, |c| self.now(c.1));
                let mut best = (f64::MAX, [0.0; 2]);
                for i in 0..72 {
                    let (s, c) = (f64::from(i) * 5.0 * DEGREE).sin_cos();
                    let q = [
                        e[0] + u[0] * c - u[1] / l * e[4] * s,
                        e[1] + u[1] * c + u[0] / l * e[4] * s,
                    ];
                    let d = ((q[0] - to[0]).hypot(q[1] - to[1]) - r).abs();
                    if d < best.0 {
                        best = (d, q);
                    }
                }
                let p = best.1.map(|v| Arg::Var(self.new_number(v)));
                self.put(me, Form::OnEllipse, sum(&[&p, &oval]), 0.0);
                self.lie(me, p, other)?;
                p
            }
        };
        match self.circular(other) {
            Some((c, _)) => self.put(me, Form::EllipseRound, sum(&[&p, &oval, &c]), 0.0),
            None => {
                let e = self.oval(other).ok_or(what)?;
                self.put(me, Form::Ellipses, sum(&[&p, &oval, &e]), 0.0);
            }
        }
        Ok(())
    }

    // ---- Solving ----

    pub fn vars(&self) -> usize {
        self.x.len()
    }
    /// Moves everything to where the rules hold, in as many steps as the
    /// changes are large. Returns the numbers, and how far off they are.
    pub fn run(&self, pulls: &[Pull]) -> Result<(Vec<f64>, f64), String> {
        let mut x = self.x.clone();
        let mut stiff = vec![1.0; x.len()];
        let mut goals: Vec<(usize, f64, f64)> = Vec::new();
        for p in pulls {
            let set = |a: Arg, to: f64, goals: &mut Vec<_>| {
                if let Arg::Var(v) = a {
                    goals.push((v, x[v], to));
                }
            };
            match self.find(&p.what)? {
                Ref::Point(s) => {
                    for k in 0..2 {
                        set(self.spots[s][k], p.to[k], &mut goals);
                    }
                }
                Ref::Whole(g) if self.rounds[g].is_some() => {
                    let c = self.place(self.spots[self.first[g]]);
                    let (r, was) = (
                        (p.to[0] - c[0]).hypot(p.to[1] - c[1]).max(1e-6),
                        self.now(self.round(g)),
                    );
                    set(self.round(g), r, &mut goals);
                    if self.d.geos[g].kind == Kind::Arc {
                        for s in self.tips(g) {
                            let q = self.place(s);
                            for k in 0..2 {
                                set(s[k], c[k] + (q[k] - c[k]) * r / was, &mut goals);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        // What is held under the pointer gives way last.
        goals.iter().for_each(|g| stiff[g.0] = 1e-3);
        let far = goals
            .iter()
            .map(|g| (g.2 - g.1).abs() / (0.12 * self.size))
            .fold(0.0, f64::max);
        let change = |e: &Eq| match e.form {
            Form::Turn | Form::Sweep => (e.k - e.from).abs() / (12.0 * DEGREE),
            _ => (e.k - e.from).abs() / (0.12 * self.size),
        };
        let most = self.eqs.iter().map(change).fold(far, f64::max);
        let steps = most.ceil().clamp(1.0, 24.0) as usize;
        let mut off = 0.0;
        for s in 1..=steps {
            let part = s as f64 / steps as f64;
            for (v, from, to) in &goals {
                x[*v] = from + (to - from) * part;
            }
            off = 0.0;
            for isle in &self.isles {
                off = relax(&self.eqs, isle, &mut x, &stiff, self.size, part).max(off);
            }
        }
        if goals.is_empty() && off > CLOSE * self.size * 1e3 && steps < 24 {
            // Once more in smaller steps.
            x.copy_from_slice(&self.x);
            for s in 1..=24 {
                off = 0.0;
                for isle in &self.isles {
                    off = relax(
                        &self.eqs,
                        isle,
                        &mut x,
                        &stiff,
                        self.size,
                        f64::from(s) / 24.0,
                    )
                    .max(off);
                }
            }
        }
        // A circle turned inside out is no circle.
        if self.rounds.iter().flatten().any(|r| x[*r] <= 0.0) {
            off = off.max(self.size);
        }
        Ok((x, off))
    }
    pub fn slipped(&self, x: &[f64]) -> bool {
        self.slides
            .iter()
            .any(|(t, first, last)| (x[*t] < -1e-6 && !first) || (x[*t] > 1.0 + 1e-6 && !last))
    }
    /// The geometry at these numbers.
    pub fn read(&self, x: &[f64]) -> Vec<Geo> {
        let v = |a: Arg| match a {
            Arg::Var(i) => x[i],
            Arg::Is(v) => v,
        };
        let mut out = self.d.geos.clone();
        for (i, g) in out.iter_mut().enumerate() {
            for (k, p) in g.pts.iter_mut().enumerate() {
                *p = self.spots[self.first[i] + k].map(v);
            }
            if let Some(r) = self.rounds[i] {
                g.r = x[r];
            }
        }
        out
    }
    /// The rules that are not met.
    pub fn unmet(&self, x: &[f64]) -> Vec<usize> {
        let mut row = Vec::new();
        let off: Vec<(usize, f64)> = self
            .eqs
            .iter()
            .filter_map(|e| Some((e.rule?, e.row(x, e.k, &mut row).abs())))
            .collect();
        let most = off.iter().map(|o| o.1).fold(0.0, f64::max);
        let mut l: Vec<usize> = off
            .iter()
            .filter(|o| o.1 > most * 1e-3)
            .map(|o| o.0)
            .collect();
        l.sort_unstable();
        l.dedup();
        l
    }
    /// How far this rule is from holding where things start.
    pub fn off_by(&self, rule: usize) -> f64 {
        let mut row = Vec::new();
        self.eqs
            .iter()
            .filter(|e| e.rule == Some(rule))
            .map(|e| e.row(&self.x, e.k, &mut row).abs())
            .fold(0.0, f64::max)
    }
    pub fn settled_points(&self, g: usize, settled: &[bool]) -> Vec<bool> {
        let at = self.first[g];
        (0..self.d.geos[g].pts.len())
            .map(|k| {
                self.spots[at + k].iter().all(|a| match a {
                    Arg::Var(v) => settled[*v],
                    Arg::Is(_) => true,
                })
            })
            .collect()
    }
    pub fn settled_round(&self, g: usize, settled: &[bool]) -> bool {
        self.rounds[g].is_none_or(|r| settled[r])
    }
    pub fn measured(&self, x: &[f64]) -> Vec<Option<f64>> {
        let one = |(e, r): (&Option<Eq>, &Rule)| {
            let e = e.as_ref()?;
            let v = e.at(x, 0.0).v;
            Some(match r.ask {
                Ask::Angle if e.form == Form::Sweep => v / DEGREE,
                // Told the long way round when it was asked for that way.
                Ask::Angle if r.sizes.first().is_some_and(|s| s.v > 180.0) => {
                    360.0 - v.abs() / DEGREE
                }
                Ask::Angle => v.abs() / DEGREE,
                Ask::Diameter => v * 2.0,
                _ => v.abs(),
            })
        };
        self.probes.iter().zip(&self.d.rules).map(one).collect()
    }
}

/// Two lines as the rays that leave the corner they share, or as they run.
fn corner(a: [Arg; 4], b: [Arg; 4]) -> ([Arg; 4], [Arg; 4]) {
    let turned = |l: [Arg; 4]| [l[2], l[3], l[0], l[1]];
    for u in [a, turned(a)] {
        for w in [b, turned(b)] {
            if u[..2] == w[..2] {
                return (u, w);
            }
        }
    }
    (a, b)
}

/// The rules that already join two points.
fn way(links: &[(usize, usize, usize)], from: usize, to: usize) -> Vec<usize> {
    let mut back: HashMap<usize, (usize, usize)> = HashMap::from([(from, (from, usize::MAX))]);
    let mut line = vec![from];
    let mut at = 0;
    while at < line.len() && !back.contains_key(&to) {
        let p = line[at];
        at += 1;
        for (a, b, r) in links {
            let q = if *a == p {
                *b
            } else if *b == p {
                *a
            } else {
                continue;
            };
            back.entry(q).or_insert_with(|| {
                line.push(q);
                (p, *r)
            });
        }
    }
    let (mut out, mut p) = (Vec::new(), to);
    while p != from {
        let Some((q, r)) = back.get(&p) else { break };
        out.push(*r);
        p = *q;
    }
    out.sort_unstable();
    out.dedup();
    out
}
