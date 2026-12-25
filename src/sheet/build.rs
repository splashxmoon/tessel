//! What is done to a sheet to make a part of it: flanges, hems, folds, jogs,
//! tabs and slots, with the relief cuts and corners they need.
use super::*;

/// What is cut beside a bend that ends next to flat metal, so that it does not
/// tear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relief {
    Square,
    Round,
    /// Nothing: the metal tears there, or is slit.
    Tear,
}
/// What happens where two flanges meet at a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    /// Edge to edge, with the gap of the part between them.
    Closed,
    /// The first runs on over the end of the second.
    Overlap,
    /// Both stop where their bends stop.
    Open,
}
/// Where a flange stands on the edge it is put on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Its outside is where the edge was: the outline is the outside size.
    Inside,
    /// Its inside is where the edge was: the outline is the inside size.
    Outside,
    /// The bend starts at the edge.
    Bend,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hem {
    Closed,
    Open,
    Teardrop,
    Rolled,
}

/// How a flange is made, besides its height.
pub struct Edge {
    pub angle: f64,
    pub radius: Option<f64>,
    pub place: Place,
    /// Left free at either end.
    pub inset: [f64; 2],
    pub width: Option<f64>,
    /// Its outline, instead of a rectangle: x along the edge from its middle,
    /// y up from the outside of the bend.
    pub outline: Option<CrossSection>,
    pub kind: &'static str,
}
impl Default for Edge {
    fn default() -> Edge {
        Edge {
            angle: 90.0,
            radius: None,
            place: Place::Inside,
            inset: [0.0; 2],
            width: None,
            outline: None,
            kind: "flange",
        }
    }
}

/// A straight free edge of a panel. The metal is on the left of `u`.
struct Free {
    panel: usize,
    p: P2,
    u: P2,
    w: P2,
    long: f64,
}

fn say(v: f64) -> String {
    crate::script::short(v)
}
fn told(p: [f64; 3]) -> String {
    format!("[{}]", p.map(say).join(", "))
}

/// Everything on one side of a line, as far as any part reaches.
fn half(p: P2, u: P2, w: P2) -> CrossSection {
    const FAR: f64 = 2e4;
    outline(&[
        add(p, u, -FAR),
        add(p, u, FAR),
        add(add(p, u, FAR), w, FAR),
        add(add(p, u, -FAR), w, FAR),
    ])
}
fn boxed(p: P2, u: P2, w: P2, a: [f64; 2], s: [f64; 2]) -> CrossSection {
    let at = |x: f64, y: f64| add(add(p, u, x), w, y);
    outline(&[
        at(a[0], s[0]),
        at(a[1], s[0]),
        at(a[1], s[1]),
        at(a[0], s[1]),
    ])
}
fn round(p: P2, r: f64) -> CrossSection {
    CrossSection::circle(r, facets(r)).translate(Vec2::new(p[0], p[1]))
}
/// The whole stretch over which metal touches a line, just inside of it.
fn contact(c: &CrossSection, p: P2, u: P2, w: P2) -> Option<[f64; 2]> {
    let l = crossings(c, add(p, w, -1e-4), u);
    Some([l.first()?.0, l.last()?.1])
}

impl Sheet {
    /// The free straight edge nearest a point of the model.
    fn edge(&self, at: [f64; 3]) -> Result<Free, String> {
        let p = self.home(at);
        let frames = self.frames(1.0);
        let mut best: Option<(f64, Free, bool, Vec3)> = None;
        for (i, panel) in self.panels.iter().enumerate() {
            let f = &frames[i];
            for r in panel.region.to_polygons() {
                let l = runs(&r);
                for j in 0..l.len() {
                    let (a, b) = (l[j], l[(j + 1) % l.len()]);
                    let d = from(b, a);
                    let long = d[0].hypot(d[1]);
                    if long < 1e-6 {
                        continue;
                    }
                    let u = [d[0] / long, d[1] / long];
                    let w = [u[1], -u[0]];
                    let mid = add(a, u, long / 2.0);
                    // Where a bend joins on there is no edge.
                    let bent = self.bends.iter().any(|b| {
                        let s = if b.a == i {
                            0.0
                        } else if b.b == i {
                            b.ba
                        } else {
                            return false;
                        };
                        let q = b.read(mid);
                        (q[1] - s).abs() < 1e-3
                            && dot2(u, b.w).abs() < 1e-3
                            && q[0] > -1e-3
                            && q[0] < b.long + 1e-3
                    });
                    if bent {
                        continue;
                    }
                    let off = [0.0, self.t]
                        .map(|h| {
                            let (a, b) = (f.at(a, h), f.at(b, h));
                            let d = unit(b - a);
                            let s = dot(p - a, d).clamp(0.0, long);
                            size(p - a - d * s)
                        })
                        .into_iter()
                        .fold(f64::MAX, f64::min);
                    // One step of a curve: both its neighbours turn a little.
                    let turn = |x: usize| {
                        let n = l.len();
                        let (a, b, c) = (l[(x + n - 1) % n], l[x % n], l[(x + 1) % n]);
                        let (d, e) = (from(b, a), from(c, b));
                        (d[0] * e[1] - d[1] * e[0]).atan2(dot2(d, e)).to_degrees()
                    };
                    let (x, y) = (turn(j), turn(j + 1));
                    let curved = x * y > 0.0 && x.abs() < 20.0 && y.abs() < 20.0;
                    // Ends of edges are as near as the edge itself: prefer the
                    // one whose middle is nearer.
                    let off = off + 1e-6 * size(p - f.at(mid, self.t / 2.0));
                    if best.as_ref().is_none_or(|b| off < b.0) {
                        let e = Free {
                            panel: i,
                            p: a,
                            u,
                            w,
                            long,
                        };
                        best = Some((off, e, curved, f.at(mid, self.t / 2.0)));
                    }
                }
            }
        }
        let (off, e, curved, mid) = best.ok_or("this sheet has no free edge left")?;
        let most = (2.0 * self.t).max(3.0);
        if off > most {
            return Err(format!(
                "there is no free edge at {}. The nearest one is {} mm away, with its middle at {}",
                told(at),
                say((off * 10.0).round() / 10.0),
                told(self.away(mid).map(|v| (v * 100.0).round() / 100.0))
            ));
        }
        if curved {
            return Err(format!(
                "the edge at {} is curved, and sheet is bent along straight lines only",
                told(at)
            ));
        }
        Ok(e)
    }

    /// A flange along the free edge nearest a point, `high` measured over the
    /// outside of the bend.
    pub fn flange(&mut self, at: [f64; 3], high: f64, how: &Edge) -> Result<(), String> {
        let e = self.edge(at)?;
        let t = self.t;
        let angle = how.angle.to_radians();
        if !(1.0..=330.0).contains(&how.angle.abs()) {
            return Err("a bend turns 1 to 330 degrees; below zero it goes down".into());
        }
        let r = how.radius.unwrap_or(self.radius);
        if r < 0.0 {
            return Err("an inside radius can't be below zero".into());
        }
        let ba = self.rule.allowance(angle, r, t)?;
        let used = bend::setback(angle, r, t);
        let leg = high - used;
        if leg < -1e-9 || (leg < 1e-6 && how.kind == "flange") {
            return Err(format!(
                "a flange {} mm high would be all bend: with a {} mm radius in {} mm sheet the bend alone takes {} mm",
                say(high),
                say(r),
                say(t),
                say((used * 100.0).round() / 100.0)
            ));
        }
        let back = match how.place {
            Place::Inside => used,
            Place::Outside => bend::setback(angle, r, 0.0),
            Place::Bend => 0.0,
        };

        // Which end is which: the one with the smaller x, then y, then z.
        let f = self.frames(1.0)[e.panel];
        let ends = [0.0, e.long].map(|a| self.away(f.at(add(e.p, e.u, a), 0.0)));
        let first = (0..3).find(|k| (ends[0][*k] - ends[1][*k]).abs() > 1e-6);
        let turned = first.is_some_and(|k| ends[1][k] < ends[0][k]);
        let mut inset = how.inset;
        if let Some(w) = how.width {
            if w > e.long + 1e-6 {
                return Err(format!(
                    "a flange {} mm wide does not fit an edge of {} mm",
                    say(w),
                    say((e.long * 100.0).round() / 100.0)
                ));
            }
            inset = [(e.long - w) / 2.0; 2];
        }
        if turned {
            inset.reverse();
        }
        let mut a = [inset[0], e.long - inset[1]];
        if a[1] - a[0] < 1e-3 || inset.iter().any(|i| *i < 0.0) {
            return Err(format!(
                "nothing is left of that edge, which is {} mm long",
                say((e.long * 100.0).round() / 100.0)
            ));
        }

        let p = add(e.p, e.w, -back);
        let before: Vec<Option<[f64; 2]>> = (self.bends.iter())
            .map(|b| contact(&self.panels[b.a].region, b.p, b.u, b.w))
            .collect();
        let panel = &mut self.panels[e.panel];
        if back > 0.0 {
            let off = boxed(p, e.u, e.w, a, [0.0, back + 1.0]);
            panel.region = panel.region.difference(&off);
        }
        // A side that slants inwards leaves less to bend.
        let Some(on) = contact(&panel.region, p, e.u, e.w) else {
            return Err("nothing is left of the panel to bend that flange from".into());
        };
        a = [a[0].max(on[0]), a[1].min(on[1])];
        if a[1] - a[0] < 1e-3 {
            return Err("nothing is left of the panel to bend that flange from".into());
        }
        if panel.region.decompose().len() > 1 {
            return Err("that flange would cut the panel in two".into());
        }

        let new = Bend {
            a: e.panel,
            b: self.panels.len(),
            p: add(p, e.u, a[0]),
            u: e.u,
            w: e.w,
            long: a[1] - a[0],
            angle,
            r,
            ba,
            region: CrossSection::default(),
            kind: how.kind,
        };
        let region = match &how.outline {
            Some(c) => {
                let mid = (a[0] + a[1]) / 2.0;
                let flip = !turned;
                let side = if turned { -1.0 } else { 1.0 };
                let c = moved(c, flip, |v| {
                    add(add(p, e.u, mid + side * v[0]), e.w, ba + (v[1] - used))
                });
                let c = c.intersection(&half(add(p, e.w, ba), e.u, e.w));
                if contact(&c, add(p, e.w, ba + 2e-4), e.u, e.w).is_none() {
                    return Err("that outline does not reach down to the bend: its y runs up from the outside of the bend, starting at 0".into());
                }
                c
            }
            None if leg < 1e-6 => CrossSection::default(),
            None => boxed(p, e.u, e.w, a, [ba, ba + leg]),
        };
        self.panels.push(Panel {
            region,
            plain: how.outline.is_none().then_some(leg),
        });
        let strip = new.strip([0.0, new.long], [0.0, ba]);
        self.bends.push(new);
        let i = self.bends.len() - 1;
        self.bends[i].region = strip;
        // An outline narrower than the edge bends only what it needs.
        if how.outline.is_some() {
            self.narrow(i);
        }
        let met = self.corners(i, &before);
        self.relieve(i, met);
        Ok(())
    }

    /// Bends no wider than the flange behind it.
    fn narrow(&mut self, i: usize) {
        let b = &self.bends[i];
        let far = add(b.p, b.w, b.ba + 2e-4);
        if let Some([lo, hi]) = contact(&self.panels[b.b].region, far, b.u, b.w) {
            let (lo, hi) = (lo.max(0.0), hi.min(b.long));
            let b = &mut self.bends[i];
            b.p = add(b.p, b.u, lo);
            b.long = hi - lo;
            b.region = b.strip([0.0, b.long], [0.0, b.ba]);
        }
    }

    /// Where the new bend meets others at a corner of its panel: shortens
    /// those, closes the flanges, and cuts the corner free. Says which of its
    /// own ends lie at such a corner.
    fn corners(&mut self, i: usize, before: &[Option<[f64; 2]>]) -> [bool; 2] {
        let mut met = [false; 2];
        let panel = self.bends[i].a;
        for j in 0..i {
            if self.bends[j].a != panel {
                continue;
            }
            let e = &self.bends[j];
            let now = contact(&self.panels[panel].region, e.p, e.u, e.w);
            let (Some(was), Some(now)) = (before[j], now) else {
                continue;
            };
            let (mut lo, mut hi) = (0.0, e.long);
            if now[0] - was[0] > 1e-4 {
                lo = now[0].max(0.0);
            }
            if was[1] - now[1] > 1e-4 {
                hi = now[1].min(e.long);
            }
            if (lo, hi) != (0.0, e.long) {
                // The flange behind it stops there too, for now.
                let b = e.b;
                let keep = half(e.spot(lo, 0.0), e.w, e.u).intersection(&half(
                    e.spot(hi, 0.0),
                    e.w,
                    [-e.u[0], -e.u[1]],
                ));
                let e = &mut self.bends[j];
                e.p = add(e.p, e.u, lo);
                e.long = hi - lo;
                e.region = e.region.intersection(&keep);
                if self.panels[b].plain.is_some() && !self.bends.iter().any(|x| x.a == b) {
                    self.panels[b].region = self.panels[b].region.intersection(&keep);
                }
            }
            for x in 0..2 {
                for y in 0..2 {
                    let (n, e) = (&self.bends[i], &self.bends[j]);
                    let c = n.spot(n.long * x as f64, 0.0);
                    let d = from(c, e.spot(e.long * y as f64, 0.0));
                    if d[0].hypot(d[1]) < 0.02 {
                        met[x] = true;
                        self.close(j, y, i, x, false);
                        self.free(c, [i, j]);
                    }
                }
            }
        }
        met
    }

    /// Bends of a part that was only drawn, where they run into each other at
    /// a corner: each stops there, and the walls behind them stand edge to edge.
    pub(crate) fn meet_corners(&mut self) {
        for i in 0..self.bends.len() {
            let b = &self.bends[i];
            let Some(on) = contact(&self.panels[b.a].region, b.p, b.u, b.w) else {
                continue;
            };
            let (lo, hi) = (on[0].max(0.0), on[1].min(b.long));
            if hi - lo > 1e-3 && hi - lo < b.long - 1e-4 {
                let b = &mut self.bends[i];
                b.p = add(b.p, b.u, lo);
                b.long = hi - lo;
                b.region = b.strip([0.0, b.long], [0.0, b.ba]);
            }
        }
        for i in 0..self.bends.len() {
            for j in 0..i {
                if self.bends[i].a != self.bends[j].a {
                    continue;
                }
                for x in 0..2 {
                    for y in 0..2 {
                        let (n, e) = (&self.bends[i], &self.bends[j]);
                        let c = n.spot(n.long * x as f64, 0.0);
                        let d = from(c, e.spot(e.long * y as f64, 0.0));
                        if d[0].hypot(d[1]) < 0.02 {
                            self.close(j, y, i, x, true);
                            self.free(c, [i, j]);
                        }
                    }
                }
            }
        }
    }

    /// Brings the flanges behind two bends together at the corner they share.
    /// With `trim` nothing is added to them.
    fn close(&mut self, first: usize, y: usize, second: usize, x: usize, trim: bool) {
        if self.corner == Corner::Open
            || self.bends[first].angle * self.bends[second].angle < 0.0
            || [first, second]
                .iter()
                .any(|b| self.bends[*b].angle.abs() > 2.7)
        {
            return;
        }
        let (e, n) = (&self.bends[first], &self.bends[second]);
        // Only round the outside of a corner; in a notch they fall apart.
        let away = |b: &Bend, end: usize| if end == 1 { b.u } else { [-b.u[0], -b.u[1]] };
        if dot2(away(e, y), n.w) < 0.02 || dot2(away(n, x), e.w) < 0.02 {
            return;
        }
        let over = self.corner == Corner::Overlap;
        let frames = self.frames(1.0);
        for (me, end, other, deep) in [
            (first, y, second, if over { -self.t } else { self.gap }),
            (second, x, first, self.gap),
        ] {
            let (b, o) = (&self.bends[me], &self.bends[other]);
            let deepest = || {
                let l = self.panels[b.b].region.to_polygons();
                let l = l.iter().flatten().map(|v| b.read([v.x, v.y])[1] - b.ba);
                l.fold(0.0, f64::max)
            };
            let leg = match self.panels[b.b].plain {
                Some(l) => l,
                None if trim => deepest(),
                None => continue,
            };
            let (f, g) = (&frames[b.b], &frames[o.b]);
            // The inside face of the other flange, and the way into the corner.
            let (h, n) = if o.angle > 0.0 {
                (self.t, g.z)
            } else {
                (0.0, g.z * -1.0)
            };
            let on = g.at(o.spot(0.0, o.ba), h);
            let inner = if b.angle > 0.0 { self.t } else { 0.0 };
            // How far a place on this flange is inside of that face.
            let deep_at = |p: P2, h: f64| dot(f.at(p, h) - on, n) - deep;
            let u = away(b, end);
            let base = b.spot(b.long * end as f64, b.ba);
            let slope = dot(f.way(u), n);
            if slope > -0.05 {
                continue;
            }
            // How far it can run on at the foot and at the top.
            let heights: &[f64] = if over && me == first {
                &[0.0, 1.0]
            } else {
                &[-1.0]
            };
            let reach = |s: f64| {
                let p = add(base, b.w, s);
                heights
                    .iter()
                    .map(|h| {
                        let h = if *h < 0.0 { inner } else { h * self.t };
                        deep_at(p, h) / -slope
                    })
                    .fold(f64::MAX, f64::min)
            };
            let (lo, hi) = (reach(0.0), reach(leg));
            let far = 3.0 * (leg + b.r + self.t) + 10.0;
            if lo.abs() > far || hi.abs() > far {
                continue;
            }
            let back = -(b.long.min(far));
            let at = |x: f64, s: f64| add(add(base, u, x), b.w, s);
            let more = outline(&[at(back, 0.0), at(lo, 0.0), at(hi, leg), at(back, leg)]);
            // What is beyond the line goes, what is short of it is filled.
            let side = outline(&[
                at(lo, 0.0),
                at(far + lo.max(hi), 0.0),
                at(far + lo.max(hi), leg),
                at(hi, leg),
            ]);
            let r = &mut self.panels[b.b].region;
            *r = if trim { r.clone() } else { r.union(&more) }.difference(&side);
        }
    }

    /// Cuts the point where two bends meet free.
    fn free(&mut self, c: P2, l: [usize; 2]) {
        let r = match self.relief {
            Relief::Tear => return,
            _ => 0.75 * self.t,
        };
        let cut = if self.relief == Relief::Round {
            round(c, r)
        } else {
            let (u, w) = (self.bends[l[0]].u, self.bends[l[0]].w);
            boxed(c, u, w, [-r, r], [-r, r])
        };
        let p = self.bends[l[0]].a;
        self.panels[p].region = self.panels[p].region.difference(&cut);
        for i in l {
            let b = self.bends[i].b;
            self.bends[i].region = self.bends[i].region.difference(&cut);
            self.panels[b].region = self.panels[b].region.difference(&cut);
        }
    }

    /// Cuts beside a bend that ends next to flat metal.
    fn relieve(&mut self, i: usize, met: [bool; 2]) {
        if self.relief == Relief::Tear {
            return;
        }
        let b = self.bends[i].clone();
        let (wide, deep) = (self.t.max(0.5), 0.5 * self.t);
        for end in 0..2 {
            if met[end] {
                continue;
            }
            let x = b.long * end as f64;
            let s = if end == 1 { 1.0 } else { -1.0 };
            let side = |k: f64| {
                let (a, b) = (x, x + s * k);
                [a.min(b), a.max(b)]
            };
            let r = &self.panels[b.a].region;
            // Is there metal right beside it, as far in as the bend starts?
            let probe = boxed(
                b.p,
                b.u,
                b.w,
                side(0.1 * self.t),
                [-0.05 * self.t, 0.05 * self.t],
            );
            if r.intersection(&probe).area() < 0.2 * probe.area() {
                continue;
            }
            let far = b.r + 2.0 * self.t + 1.0;
            let cut = if self.relief == Relief::Round {
                let c = b.spot(x + s * wide / 2.0, 0.0);
                boxed(b.p, b.u, b.w, side(wide), [0.0, far]).union(&round(c, wide / 2.0 + 1e-3))
            } else {
                boxed(b.p, b.u, b.w, side(wide), [-deep, far])
            };
            self.panels[b.a].region = r.difference(&cut);
        }
    }

    /// An edge folded back on itself. `long` is measured over the outside.
    pub fn hem(&mut self, at: [f64; 3], long: f64, kind: Hem, open: f64) -> Result<(), String> {
        let t = self.t;
        let (angle, r) = match kind {
            // Pressed shut; metal never closes all the way.
            Hem::Closed => (180.0, 0.05 * t),
            Hem::Open => (180.0, open / 2.0),
            Hem::Rolled => (270.0, open / 2.0),
            Hem::Teardrop => {
                // Turned on until the tip touches: the inside face comes down
                // from r (1 + cos f) by the straight part times sin f.
                let r = open / 2.0;
                let leg = long - (r + t);
                if leg <= 0.0 {
                    return Err(format!(
                        "a teardrop hem needs to be longer than its bend, {} mm",
                        say(r + t)
                    ));
                }
                let miss = |f: f64| r * (1.0 + f.cos()) - leg * f.sin() - 0.1 * t;
                let (mut lo, mut hi) = (0.0, std::f64::consts::FRAC_PI_2);
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.0;
                    if miss(mid) > 0.0 { lo = mid } else { hi = mid }
                }
                (180.0 + lo.to_degrees(), r)
            }
        };
        let long = if kind == Hem::Rolled {
            bend::setback(angle.to_radians(), r, t)
        } else {
            long
        };
        self.flange(
            at,
            long,
            &Edge {
                angle,
                radius: Some(r),
                kind: "hem",
                ..Edge::default()
            },
        )
    }

    /// The panel two points of the model lie on, and where in the flat.
    fn on_panel(&self, p: [f64; 3], q: [f64; 3]) -> Result<(usize, P2, P2), String> {
        let (a, b) = (self.home(p), self.home(q));
        let frames = self.frames(1.0);
        let off = |i: usize| {
            let f = &frames[i];
            let r = &self.panels[i].region;
            let one = |v: Vec3| {
                let c = f.read(v);
                let high = (c[2] - self.t).max(-c[2]).max(0.0);
                let near = (r.to_polygons().iter())
                    .flat_map(|r| {
                        let n = r.len();
                        (0..n)
                            .map(|i| {
                                let (a, b) = (r[i], r[(i + 1) % n]);
                                let (a, b) = ([a.x, a.y], [b.x, b.y]);
                                let d = from(b, a);
                                let k = (dot2(from([c[0], c[1]], a), d) / dot2(d, d).max(1e-12))
                                    .clamp(0.0, 1.0);
                                let e = from([c[0], c[1]], add(a, d, k));
                                e[0].hypot(e[1])
                            })
                            .collect::<Vec<_>>()
                    })
                    .fold(f64::MAX, f64::min);
                let l = crossings(r, [c[0], c[1]], [1.0, 0.0]);
                let inside = l.iter().any(|s| s.0 <= 0.0 && s.1 >= 0.0);
                high.hypot(if inside { 0.0 } else { near })
            };
            one(a) + one(b)
        };
        let l: Vec<(usize, f64)> = (0..self.panels.len())
            .filter(|i| !self.panels[*i].region.is_empty())
            .map(|i| (i, off(i)))
            .collect();
        let (i, d) = (l.into_iter())
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .ok_or("this sheet has no flat part")?;
        if d > 2.0 * self.t + 2.0 {
            return Err(format!(
                "there is no flat part of the sheet under {} and {}",
                told(p),
                told(q)
            ));
        }
        let (x, y) = (frames[i].read(a), frames[i].read(b));
        Ok((i, [x[0], x[1]], [y[0], y[1]]))
    }

    /// Bends a flat part along a line drawn on it. The flat outline stays as it
    /// is. The side with `moves` on it goes, or the smaller one.
    pub fn fold(
        &mut self,
        p: [f64; 3],
        q: [f64; 3],
        angle: f64,
        r: Option<f64>,
        moves: Option<[f64; 3]>,
    ) -> Result<(), String> {
        let (i, a, b) = self.on_panel(p, q)?;
        let w = self.side(i, a, b, moves)?;
        self.bend_at(i, a, w, angle, r.unwrap_or(self.radius), "fold")
    }

    /// The way out of a line on a panel, towards the side that is to move.
    fn side(&self, i: usize, a: P2, b: P2, moves: Option<[f64; 3]>) -> Result<P2, String> {
        let d = from(b, a);
        let l = d[0].hypot(d[1]);
        if l < 1e-3 {
            return Err("the two points of a bend line are the same".into());
        }
        let u = [d[0] / l, d[1] / l];
        let mut w = [u[1], -u[0]];
        let turn = match (moves, self.bends.iter().find(|x| x.b == i)) {
            (Some(m), _) => {
                let c = self.frames(1.0)[i].read(self.home(m));
                dot2(from([c[0], c[1]], a), w) < 0.0
            }
            // The side it hangs from stays.
            (None, Some(x)) => dot2(from(x.spot(x.long / 2.0, x.ba), a), w) > 0.0,
            (None, None) => {
                let r = &self.panels[i].region;
                let out = r.intersection(&half(a, u, w)).area();
                out > r.area() - out
            }
        };
        if turn {
            w = [-w[0], -w[1]];
        }
        Ok(w)
    }

    /// The bend itself, its middle on the line through `a` square to `w`.
    fn bend_at(
        &mut self,
        i: usize,
        a: P2,
        w: P2,
        angle: f64,
        r: f64,
        kind: &'static str,
    ) -> Result<(), String> {
        let turn = angle.to_radians();
        if !(1.0..=180.0).contains(&angle.abs()) {
            return Err("a fold turns 1 to 180 degrees; below zero it goes down".into());
        }
        let ba = self.rule.allowance(turn, r, self.t)?;
        let u = [-w[1], w[0]];
        let p = add(a, w, -ba / 2.0);
        let region = self.panels[i].region.clone();
        let gone = half(add(p, w, ba), u, w).intersection(&region);
        let stays = region.difference(&half(p, u, w));
        if gone.area() < 1e-3 || stays.area() < 1e-3 {
            return Err(
                "that bend line does not leave flat metal on both sides of the bend".into(),
            );
        }
        let new = self.panels.len();
        // What hangs from the side that moves goes with it.
        let mut hang = Vec::new();
        for (j, b) in self.bends.iter().enumerate() {
            let s = if b.a == i {
                0.0
            } else if b.b == i {
                b.ba
            } else {
                continue;
            };
            let l = [0.0, b.long].map(|x| dot2(from(b.spot(x, s), p), w));
            let slack = 1e-3;
            if l.iter().all(|x| *x < slack) {
                continue;
            }
            if b.b == i {
                return Err("that line runs into the bend this part hangs from, or would move it. Say which side moves with `moves`".into());
            }
            if l.iter().any(|x| *x < ba - slack) {
                return Err("that line runs through another bend of this part".into());
            }
            hang.push(j);
        }
        let strip = region
            .difference(&gone)
            .difference(&stays)
            .intersection(&half(p, u, w));
        // Along the line, from one side of the metal to the other.
        let l = strip.to_polygons();
        let along = l.iter().flatten().map(|v| dot2(from([v.x, v.y], p), u));
        let (lo, hi) = along.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        self.panels[i] = Panel {
            region: stays,
            plain: None,
        };
        self.panels.push(Panel {
            region: gone,
            plain: None,
        });
        for j in hang {
            self.bends[j].a = new;
        }
        self.bends.push(Bend {
            a: i,
            b: new,
            p: add(p, u, lo),
            u,
            w,
            long: hi - lo,
            angle: turn,
            r,
            ba,
            region: strip,
            kind,
        });
        Ok(())
    }

    /// A step: two bends that cancel out, `high` from face to same face.
    pub fn jog(
        &mut self,
        p: [f64; 3],
        q: [f64; 3],
        high: f64,
        angle: Option<f64>,
        r: Option<f64>,
        moves: Option<[f64; 3]>,
    ) -> Result<(), String> {
        let r = r.unwrap_or(self.radius);
        // Square when there is room for that, else as steep as the step allows.
        let angle = angle.unwrap_or_else(|| {
            let steep = 1.0 - high.abs() / (2.0 * r + self.t);
            steep.max(0.0).acos().to_degrees() - if steep > 0.0 { 1e-6 } else { 0.0 }
        });
        if !(5.0..=90.0).contains(&angle) {
            return Err("the bends of a jog turn 5 to 90 degrees".into());
        }
        let turn = angle.to_radians();
        let bends = (2.0 * r + self.t) * (1.0 - turn.cos());
        let slope = (high.abs() - bends) / turn.sin();
        if slope < 0.0 {
            return Err(format!(
                "a jog of {} mm is less than its two bends make by themselves, {} mm. Use a smaller angle or radius",
                say(high.abs()),
                say((bends * 100.0).round() / 100.0)
            ));
        }
        let ba = self.rule.allowance(turn, r, self.t)?;
        let (i, a, b) = self.on_panel(p, q)?;
        let w = self.side(i, a, b, moves)?;
        let way = angle * high.signum();
        let mut next = self.clone();
        next.bend_at(i, a, w, way, r, "jog")?;
        let on = next.panels.len() - 1;
        next.bend_at(on, add(a, w, ba + slope.max(1e-3)), w, -way, r, "jog")?;
        *self = next;
        Ok(())
    }

    /// Tabs that stick out of a free edge, `wide` each, `n` spread evenly or
    /// one right at the point.
    pub fn tabs(&mut self, at: [f64; 3], n: usize, wide: f64, out: f64) -> Result<(), String> {
        let e = self.edge(at)?;
        if n as f64 * wide > e.long + 1e-6 {
            return Err(format!(
                "{n} tabs of {} mm do not fit an edge of {} mm",
                say(wide),
                say((e.long * 100.0).round() / 100.0)
            ));
        }
        let mids: Vec<f64> = if n == 1 {
            let f = self.frames(1.0)[e.panel];
            let c = f.read(self.home(at));
            let a = dot2(from([c[0], c[1]], e.p), e.u);
            vec![a.clamp(wide / 2.0, e.long - wide / 2.0)]
        } else {
            let each = e.long / n as f64;
            (0..n).map(|i| each * (i as f64 + 0.5)).collect()
        };
        let r = &mut self.panels[e.panel];
        r.plain = None;
        for m in mids {
            let tab = boxed(
                e.p,
                e.u,
                e.w,
                [m - wide / 2.0, m + wide / 2.0],
                [-self.t, out],
            );
            r.region = r.region.union(&tab);
        }
        Ok(())
    }
}

/// The corners of a ring, those on a straight line left out.
fn runs(r: &[Vec2]) -> Vec<P2> {
    let n = r.len();
    (0..n)
        .filter(|i| {
            let (a, b, c) = (r[(i + n - 1) % n], r[*i], r[(i + 1) % n]);
            let (d, e) = ([b.x - a.x, b.y - a.y], [c.x - b.x, c.y - b.y]);
            let sin =
                (d[0] * e[1] - d[1] * e[0]) / (d[0].hypot(d[1]) * e[0].hypot(e[1])).max(1e-12);
            sin.abs() > 1e-5 || dot2(d, e) < 0.0
        })
        .map(|i| [r[i].x, r[i].y])
        .collect()
}
