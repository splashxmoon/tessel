//! The board as a grid of points a track may run over, and the search on it.
//!
//! A point says whether the middle of a track of a given width may stand
//! there, worked out from exact distances. Steps between points were made safe
//! too, so a path over the grid keeps the rules without being checked again.
use super::geo::*;
use super::judge::*;
use crate::board::{Design, P};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Shut to every net; otherwise 0 is open and n + 1 is open to net n alone.
const SHUT: u32 = u32::MAX;
/// Millimetres of track a via is worth, and a corner of 45 and of 90 degrees.
const VIA: f32 = 3.0;
const CORNER: [f32; 3] = [0.0, 0.1, 0.5];
/// Plated holes stay this far apart, edge to edge.
const WEB: f64 = 0.25;
const STEPS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

pub struct Grid {
    pub g: f64,
    pub from: P,
    pub w: usize,
    pub h: usize,
    pub layers: usize,
    kinds: Vec<Need>,
    /// Which kind each net is; copper without a net is only ever in the way.
    pub kind: Vec<usize>,
    pub via: f64,
    pub drill: f64,
    /// For each kind, each point: may a track stand here, may a via.
    wall: Vec<Vec<u32>>,
    via_wall: Vec<Vec<u32>>,
    /// The same for tracks being laid: how many nets are too near.
    busy: Vec<Vec<u16>>,
    via_busy: Vec<Vec<u16>>,
    /// n + 1 where net n has a copper area; empty when there are none.
    zone: Vec<u32>,
    /// What it has cost to fight over a point so far.
    pub past: Vec<f32>,
    /// Points round a track of kind a that shut one of kind b: from a point,
    /// from the middle of a slanted step, and the same for a via's middle.
    discs: Vec<Vec<Discs>>,
    mark: Vec<u32>,
    marks: u32,
    cost: Vec<f32>,
    seen: Vec<u32>,
    came: Vec<u8>,
    goal: Vec<u32>,
    goal_cost: Vec<f32>,
    round: u32,
}

#[derive(Default, Clone)]
struct Discs {
    track: Vec<(i32, i32)>,
    track_mid: Vec<(i32, i32)>,
    to_via: Vec<(i32, i32)>,
    to_via_mid: Vec<(i32, i32)>,
    via: Vec<(i32, i32)>,
    via_via: Vec<(i32, i32)>,
}

/// The points one net's copper shuts, for each kind: for tracks and for vias.
pub type Cells = Vec<(Vec<u32>, Vec<u32>)>;

/// Points of the grid nearer than `r` to a point, or to the middle of the
/// square whose upper right corner it is.
fn disc(r: f64, g: f64, middle: bool) -> Vec<(i32, i32)> {
    let o = if middle { -0.5 } else { 0.0 };
    let n = (r / g).ceil() as i32 + 1;
    let mut v = vec![];
    for y in -n..=n {
        for x in -n..=n {
            if (x as f64 - o).hypot(y as f64 - o) * g < r - EPS {
                v.push((x, y));
            }
        }
    }
    v
}

/// A slanted step can cut nearer to a corner than either of its ends. Where
/// that would happen, this makes the distance just big enough to shut them.
fn safe(r: f64, g: f64) -> f64 {
    let q = (r / g).powi(2);
    for a in 0..200 {
        let a = a as f64;
        let mid = 2.0 * a * a + 2.0 * a + 0.5;
        if q > mid + 1e-6 && q <= mid + 0.5 + 1e-6 {
            return g * (mid + 0.5).sqrt() + 1e-5;
        }
    }
    r
}

impl Grid {
    /// The board with its pads, edge and holes, and no tracks yet.
    pub fn new(d: &Design, pads: &[PadOn], finer: f64) -> Grid {
        let mut kinds: Vec<Need> = vec![];
        let kind = (0..d.nets.len())
            .map(|n| {
                let k = need(d, Some(n));
                kinds.iter().position(|o| *o == k).unwrap_or_else(|| {
                    kinds.push(k);
                    kinds.len() - 1
                })
            })
            .collect();
        if kinds.is_empty() {
            kinds.push(need(d, None));
        }
        let layers = layers(d);
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in d.board.outline.iter().flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if d.board.outline.iter().all(|l| l.is_empty()) {
            (lo, hi) = ([0.0; 2], [1.0; 2]);
        }
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        let mut g = (d.rules.track.min(d.rules.clearance.max(0.1)) / 2.0).clamp(0.05, 0.25);
        g = ((g / finer) * 200.0).round().max(5.0) / 200.0;
        let most = 24e6 / (kinds.len() * layers) as f64;
        while size[0] / g * (size[1] / g) > most {
            g *= 1.25;
        }
        // Lined up with as many pads as it can be.
        let line = |k: usize| {
            let mut n = [0; 20];
            for p in pads {
                n[((p.at[k] / g).rem_euclid(1.0) * 20.0).round() as usize % 20] += 1;
            }
            let best = (0..20).max_by_key(|&i| (n[i], Reverse(i))).unwrap_or(0);
            let off = best as f64 / 20.0 * g;
            ((lo[k] - off) / g).floor() * g + off
        };
        let from = [line(0), line(1)];
        let w = ((hi[0] - from[0]) / g).ceil() as usize + 2;
        let h = ((hi[1] - from[1]) / g).ceil() as usize + 2;
        let n = w * h;
        let all = n * layers;
        let via = d.rules.via.max(d.rules.drill + 0.1);
        let discs = (kinds.iter())
            .map(|a| {
                (kinds.iter())
                    .map(|b| {
                        let c = a.clear.max(b.clear);
                        let (a, b, v) = (a.width / 2.0, b.width / 2.0, via / 2.0);
                        let tt = safe(a + c + b, g);
                        Discs {
                            track: disc(tt, g, false),
                            track_mid: disc(tt, g, true),
                            to_via: disc(a + c + v, g, false),
                            to_via_mid: disc(a + c + v, g, true),
                            via: disc(safe(v + c + b, g), g, false),
                            via_via: disc((v + c + v).max(d.rules.drill + WEB), g, false),
                        }
                    })
                    .collect()
            })
            .collect();
        let mut out = Grid {
            g,
            from,
            w,
            h,
            layers,
            wall: vec![vec![0; all]; kinds.len()],
            via_wall: vec![vec![0; n]; kinds.len()],
            busy: vec![],
            via_busy: vec![],
            zone: vec![],
            past: vec![],
            discs,
            mark: vec![],
            marks: 0,
            cost: vec![],
            seen: vec![],
            came: vec![],
            goal: vec![],
            goal_cost: vec![],
            round: 0,
            via,
            drill: d.rules.drill,
            kinds,
            kind,
        };
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if !on_board(&d.board.outline, out.at(i as u32)) {
                    for k in 0..out.kinds.len() {
                        out.via_wall[k][i] = SHUT;
                        for l in 0..layers {
                            out.wall[k][l * n + i] = SHUT;
                        }
                    }
                }
            }
        }
        for e in edge_items(d) {
            out.wall(&e);
        }
        for p in pads {
            out.wall(&pad_item(d, p));
            out.holes(d, p);
        }
        for z in &d.board.zones {
            let Some(net) = net_of(d, &z.net) else {
                continue;
            };
            if z.outline.len() < 3 || z.layer as usize >= layers {
                continue;
            }
            out.zone.resize(all, 0);
            for i in 0..n {
                let j = z.layer as usize * n + i;
                if out.zone[j] == 0 && inside(&z.outline, out.at(i as u32)) {
                    out.zone[j] = net as u32 + 1;
                }
            }
        }
        out
    }

    /// Room for what only laying tracks needs.
    pub fn ready(&mut self) {
        let (n, all) = (self.w * self.h, self.w * self.h * self.layers);
        self.busy = vec![vec![0; all]; self.kinds.len()];
        self.via_busy = vec![vec![0; n]; self.kinds.len()];
        self.past = vec![0.0; all];
        self.mark = vec![0; all];
        self.cost = vec![0.0; all];
        self.seen = vec![0; all];
        self.came = vec![0; all];
        self.goal = vec![0; all];
        self.goal_cost = vec![0.0; all];
    }

    /// Where a point stands on the board, whatever its layer.
    pub fn at(&self, node: u32) -> P {
        let i = node as usize % (self.w * self.h);
        let c = |f: f64, n: usize| ((f + n as f64 * self.g) * 1e6).round() / 1e6;
        [c(self.from[0], i % self.w), c(self.from[1], i / self.w)]
    }

    pub fn layer(&self, node: u32) -> usize {
        node as usize / (self.w * self.h)
    }

    pub fn flat(&self, node: u32) -> u32 {
        (node as usize % (self.w * self.h)) as u32
    }

    fn xy(&self, node: u32) -> (i32, i32) {
        let i = node as usize % (self.w * self.h);
        ((i % self.w) as i32, (i / self.w) as i32)
    }

    pub fn on(&self, flat: u32, layer: usize) -> u32 {
        flat + (layer * self.w * self.h) as u32
    }

    /// The points within `r` of a shape, each with its distance.
    fn around(&self, s: &Shape, r: f64, mut f: impl FnMut(&Grid, usize, usize, f64)) {
        let (lo, hi) = s.bounds();
        let c =
            |v: f64, k: usize, n: usize| (((v - self.from[k]) / self.g).max(0.0) as usize).min(n);
        for y in c(lo[1] - r, 1, self.h)..c(hi[1] + r + self.g, 1, self.h - 1) + 1 {
            for x in c(lo[0] - r, 0, self.w)..c(hi[0] + r + self.g, 0, self.w - 1) + 1 {
                let d = s.point_gap(self.at((y * self.w + x) as u32));
                if d < r {
                    f(self, x, y, d);
                }
            }
        }
    }

    /// The points inside a shape, on a layer.
    pub fn under(&self, s: &Shape, layer: usize) -> Vec<u32> {
        let mut v = vec![];
        self.around(s, EPS, |g, x, y, _| {
            v.push(g.on((y * g.w + x) as u32, layer));
        });
        v
    }

    fn shut(w: &mut u32, net: Option<usize>) {
        let own = net.map_or(SHUT, |n| n as u32 + 1);
        *w = if *w == 0 || *w == own { own } else { SHUT };
    }

    /// Something that stands still and must be kept clear of.
    pub fn wall(&mut self, i: &Item) {
        let n = self.w * self.h;
        for k in 0..self.kinds.len() {
            let c = if i.gap {
                i.clear
            } else {
                i.clear.max(self.kinds[k].clear)
            };
            let r = self.kinds[k].width / 2.0 + c;
            let mut near = vec![];
            let mut rim = vec![];
            self.around(&i.shape, r + self.g, |g, x, y, d| {
                if d < r - EPS {
                    near.push(y * g.w + x);
                } else {
                    rim.push((x, y, d));
                }
            });
            // Steps that cut a corner between two open points.
            for &(x, y, d) in &rim {
                for (dx, dy) in &STEPS {
                    let (u, v) = (x as i32 + dx, y as i32 + dy);
                    if u < 0 || v < 0 || u >= self.w as i32 || v >= self.h as i32 {
                        continue;
                    }
                    let a = self.at((y * self.w + x) as u32);
                    let b = self.at((v as usize * self.w + u as usize) as u32);
                    let e = i.shape.point_gap(b);
                    if e >= d && i.shape.to(&Shape::line(a, b, 0.0)) < r - EPS {
                        near.push(y * self.w + x);
                        break;
                    }
                }
            }
            for l in i.layers.0..=i.layers.1.min(self.layers - 1) {
                for &p in &near {
                    Self::shut(&mut self.wall[k][l * n + p], i.net);
                }
            }
            let mut near = vec![];
            let r = self.via / 2.0 + c;
            self.around(&i.shape, r - EPS, |g, x, y, _| near.push(y * g.w + x));
            for p in near {
                Self::shut(&mut self.via_wall[k][p], i.net);
            }
        }
    }

    /// A via keeps out of its own net's small pads, where it would drink the
    /// solder, and off the holes that are there.
    fn holes(&mut self, d: &Design, p: &PadOn) {
        let mut near = vec![];
        if !p.bare && (p.drill > 0.0 || p.short < 3.0 * self.via) {
            let s = p.shape;
            self.around(&s, self.via / 2.0, |g, x, y, _| near.push(y * g.w + x));
        }
        if p.drill > 0.0 {
            let s = Shape::dot(p.at, p.drill / 2.0);
            let r = d.rules.drill / 2.0 + WEB;
            self.around(&s, r, |g, x, y, _| near.push(y * g.w + x));
        }
        for k in 0..self.kinds.len() {
            near.iter().for_each(|&i| self.via_wall[k][i] = SHUT);
        }
    }

    /// Shut to every via: a hole is there already.
    pub fn hole(&mut self, at: P) {
        let mut near = vec![];
        let r = (self.drill + WEB).max(self.via);
        self.around(&Shape::dot(at, 0.0), r - EPS, |g, x, y, _| {
            near.push(y * g.w + x)
        });
        for k in 0..self.kinds.len() {
            near.iter().for_each(|&i| self.via_wall[k][i] = SHUT);
        }
    }

    pub fn open(&self, net: usize, node: u32) -> bool {
        let w = self.wall[self.kind[net]][node as usize];
        w == 0 || w == net as u32 + 1
    }

    /// How many other nets' tracks are too near; its own must be lifted first.
    pub fn crowd(&self, net: usize, node: u32) -> u16 {
        self.busy[self.kind[net]][node as usize]
    }

    pub fn via_crowd(&self, net: usize, node: u32) -> u16 {
        self.via_busy[self.kind[net]][self.flat(node) as usize]
    }

    pub fn in_zone(&self, net: usize, node: u32) -> bool {
        !self.zone.is_empty() && self.zone[node as usize] == net as u32 + 1
    }

    /// Shuts the points round a net's paths, or opens them again.
    pub fn lay(&mut self, net: usize, paths: &[Vec<u32>]) -> Cells {
        let me = self.kind[net];
        let n = (self.w * self.h) as u32;
        let mut out = vec![];
        for k in 0..self.kinds.len() {
            let discs = std::mem::take(&mut self.discs[me][k]);
            let (mut tracks, mut vias) = (vec![], vec![]);
            self.marks += 1;
            let m = self.marks;
            for path in paths {
                for (i, &a) in path.iter().enumerate() {
                    self.spot(a, &discs.track, m, &mut tracks);
                    if let Some(&b) = path.get(i + 1) {
                        if self.flat(a) == self.flat(b) {
                            for l in 0..self.layers {
                                self.spot(self.on(a % n, l), &discs.via, m, &mut tracks);
                            }
                        } else if let Some(c) = self.slant(a, b) {
                            self.spot(c, &discs.track_mid, m, &mut tracks);
                        }
                    }
                }
            }
            self.marks += 1;
            let m = self.marks;
            for path in paths {
                for (i, &a) in path.iter().enumerate() {
                    self.spot(a % n, &discs.to_via, m, &mut vias);
                    if let Some(&b) = path.get(i + 1) {
                        if self.flat(a) == self.flat(b) {
                            self.spot(a % n, &discs.via_via, m, &mut vias);
                        } else if let Some(c) = self.slant(a, b) {
                            self.spot(c % n, &discs.to_via_mid, m, &mut vias);
                        }
                    }
                }
            }
            self.discs[me][k] = discs;
            out.push((tracks, vias));
        }
        self.count(&out, true);
        out
    }

    pub fn count(&mut self, c: &Cells, more: bool) {
        let add = if more { 1 } else { u16::MAX };
        for (k, (t, v)) in c.iter().enumerate() {
            for &i in t {
                let b = &mut self.busy[k][i as usize];
                *b = b.wrapping_add(add);
            }
            for &i in v {
                let b = &mut self.via_busy[k][i as usize];
                *b = b.wrapping_add(add);
            }
        }
    }

    /// The upper right corner of the square a slanted step crosses.
    fn slant(&self, a: u32, b: u32) -> Option<u32> {
        let ((ax, ay), (bx, by)) = (self.xy(a), self.xy(b));
        (ax != bx && ay != by).then(|| {
            let i = ay.max(by) as usize * self.w + ax.max(bx) as usize;
            self.on(i as u32, self.layer(a))
        })
    }

    fn spot(&mut self, node: u32, disc: &[(i32, i32)], m: u32, out: &mut Vec<u32>) {
        let (x, y) = self.xy(node);
        let base = (self.layer(node) * self.w * self.h) as i32;
        for (dx, dy) in disc {
            let (u, v) = (x + dx, y + dy);
            if u < 0 || v < 0 || u >= self.w as i32 || v >= self.h as i32 {
                continue;
            }
            let i = (base + v * self.w as i32 + u) as usize;
            if self.mark[i] != m {
                self.mark[i] = m;
                out.push(i as u32);
            }
        }
    }

    /// The connected pieces of a net's copper areas: 0 is none.
    pub fn pour(&self, net: usize) -> Vec<u32> {
        let mut out = vec![0; self.w * self.h * self.layers];
        let free = |i: u32| {
            self.in_zone(net, i)
                && self.open(net, i)
                && (self.busy.is_empty() || self.crowd(net, i) == 0)
        };
        let mut n = 0;
        let mut todo = vec![];
        for s in 0..out.len() as u32 {
            if out[s as usize] > 0 || !free(s) {
                continue;
            }
            n += 1;
            out[s as usize] = n;
            todo.push(s);
            while let Some(i) = todo.pop() {
                for step in 0..8 {
                    if let Some(j) = self.step(i, step)
                        && out[j as usize] == 0
                        && free(j)
                    {
                        out[j as usize] = n;
                        todo.push(j);
                    }
                }
            }
        }
        out
    }

    fn step(&self, node: u32, s: usize) -> Option<u32> {
        let (x, y) = self.xy(node);
        let (dx, dy) = STEPS[s];
        let (u, v) = (x + dx, y + dy);
        (u >= 0 && v >= 0 && u < self.w as i32 && v < self.h as i32)
            .then(|| (node as i32 + dy * self.w as i32 + dx) as u32)
    }

    /// The cheapest path from any of `from` to any of `to`, both with what
    /// their points cost to use. `press` is the price of being in another
    /// net's way; without it others are walls. `vias` are its own already.
    pub fn search(&mut self, ask: &Ask, stop: &AtomicBool) -> Option<Vec<u32>> {
        self.round += 1;
        let (net, k) = (ask.net, self.kind[ask.net]);
        let n = (self.w * self.h) as u32;
        let g = self.g as f32;
        let (mut lo, mut hi) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
        for &(i, c) in ask.to {
            self.goal[i as usize] = self.round;
            self.goal_cost[i as usize] = c;
        }
        for &(i, _) in ask.aim {
            let (x, y) = self.xy(i);
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
        if ask.to_zone {
            (lo, hi) = ((0, 0), (self.w as i32, self.h as i32));
        }
        let guess = |x: i32, y: i32| {
            let dx = (lo.0 - x).max(x - hi.0).max(0) as f32;
            let dy = (lo.1 - y).max(y - hi.1).max(0) as f32;
            (dx.max(dy) + (std::f32::consts::SQRT_2 - 1.0) * dx.min(dy)) * g
        };
        let mut heap = BinaryHeap::new();
        for &(i, c) in ask.from {
            let u = i as usize;
            if self.open(net, i)
                && (ask.press.is_some() || self.busy[k][u] == 0)
                && (self.seen[u] != self.round || c < self.cost[u])
            {
                self.seen[u] = self.round;
                self.cost[u] = c;
                self.came[u] = 255;
                let (x, y) = self.xy(i);
                heap.push(Reverse(((c + guess(x, y)).to_bits(), i)));
            }
        }
        let own: Vec<(i32, i32)> = ask.vias.iter().map(|&v| self.xy(v)).collect();
        let apart = ((self.drill + WEB).max(self.via) / self.g).powi(2);
        let mut best: Option<(f32, u32)> = None;
        let mut pops = 0u32;
        while let Some(Reverse((f, i))) = heap.pop() {
            pops += 1;
            if pops.is_multiple_of(4096) && stop.load(Relaxed) {
                return None;
            }
            if best.is_some_and(|b| b.0 <= f32::from_bits(f)) {
                break;
            }
            let u = i as usize;
            let c = self.cost[u];
            let (x, y) = self.xy(i);
            if f32::from_bits(f) > c + guess(x, y) + 1e-4 {
                continue;
            }
            let end = if self.goal[u] == self.round {
                Some(self.goal_cost[u])
            } else if ask.to_zone && self.in_zone(net, i) && self.busy[k][u] == 0 {
                Some(0.0)
            } else {
                None
            };
            if let Some(e) = end
                && best.is_none_or(|b| c + e < b.0)
            {
                best = Some((c + e, i));
            }
            let layer = self.layer(i);
            let came = self.came[u];
            for s in 0..8 {
                let Some(j) = self.step(i, s) else { continue };
                let v = j as usize;
                if !self.open(net, j) {
                    continue;
                }
                let busy = self.busy[k][v];
                if busy > 0 && ask.press.is_none() {
                    continue;
                }
                let bend = if came < 8 {
                    let t = (came as i32 - s as i32)
                        .rem_euclid(8)
                        .min((s as i32 - came as i32).rem_euclid(8));
                    if t > 2 {
                        continue;
                    }
                    CORNER[t as usize]
                } else {
                    0.0
                };
                let mut price = if s.is_multiple_of(2) {
                    g
                } else {
                    g * std::f32::consts::SQRT_2
                };
                // Layers take turns at running across and up.
                if self.layers > 1
                    && ask.lanes
                    && s % 4 == if layer.is_multiple_of(2) { 2 } else { 0 }
                {
                    price *= 1.3;
                }
                if !self.zone.is_empty() && self.zone[v] != 0 && self.zone[v] != net as u32 + 1 {
                    price *= 1.7;
                }
                price *= 1.0 + self.past[v];
                price *= 1.0 + busy as f32 * ask.press.unwrap_or(0.0);
                self.reach(j, c + price + bend, s as u8, &guess, &mut heap);
            }
            // Down or up through a via.
            if self.layers < 2 || came >= 8 && came != 255 {
                continue;
            }
            let flat = (i % n) as usize;
            let w = self.via_wall[k][flat];
            if w != 0 && w != net as u32 + 1 {
                continue;
            }
            let busy = self.via_busy[k][flat];
            if busy > 0 && ask.press.is_none() {
                continue;
            }
            let near = |o: &(i32, i32)| {
                let d = ((o.0 - x).pow(2) + (o.1 - y).pow(2)) as f64;
                d > 0.0 && d < apart - 1e-6
            };
            if own.iter().any(near) {
                continue;
            }
            let price = VIA * (1.0 + busy as f32 * ask.press.unwrap_or(0.0));
            for l in (0..self.layers).filter(|&l| l != layer) {
                let j = self.on(flat as u32, l);
                if self.open(net, j) && (ask.press.is_some() || self.busy[k][j as usize] == 0) {
                    let past = self.past[j as usize];
                    self.reach(
                        j,
                        c + price * (1.0 + past),
                        8 + layer as u8,
                        &guess,
                        &mut heap,
                    );
                }
            }
        }
        let mut path = vec![best?.1];
        loop {
            let i = path[path.len() - 1];
            let j = match self.came[i as usize] {
                255 => break,
                s if s < 8 => self.step(i, (s as usize + 4) % 8)?,
                l => self.on(i % n, l as usize - 8),
            };
            path.push(j);
        }
        path.reverse();
        Some(path)
    }

    fn reach(
        &mut self,
        j: u32,
        c: f32,
        came: u8,
        guess: &impl Fn(i32, i32) -> f32,
        heap: &mut BinaryHeap<Reverse<(u32, u32)>>,
    ) {
        let v = j as usize;
        if self.seen[v] != self.round || c < self.cost[v] - 1e-6 {
            self.seen[v] = self.round;
            self.cost[v] = c;
            self.came[v] = came;
            let (x, y) = self.xy(j);
            heap.push(Reverse(((c + guess(x, y)).to_bits(), j)));
        }
    }
}

pub struct Ask<'a> {
    pub net: usize,
    pub from: &'a [(u32, f32)],
    pub to: &'a [(u32, f32)],
    /// The part of `to` it heads for; it ends at whichever it meets.
    pub aim: &'a [(u32, f32)],
    pub to_zone: bool,
    pub press: Option<f32>,
    pub vias: &'a [u32],
    pub lanes: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slanted_step_never_cuts_a_corner() {
        for r in [0.35, 0.4, 0.45, 0.5, 0.6, 0.75] {
            let g = 0.1;
            let r2 = safe(r, g);
            let shut = disc(r2, g, false);
            for y in -12..12 {
                for x in -12..12 {
                    let (a, b) = ((x, y), (x + 1, y + 1));
                    if shut.contains(&a) || shut.contains(&b) {
                        continue;
                    }
                    let p = |q: (i32, i32)| [q.0 as f64 * g, q.1 as f64 * g];
                    assert!(point_line([0.0; 2], p(a), p(b)) > r - 1e-6, "{r}: {a:?}");
                }
            }
        }
    }
}
