//! Laying the tracks: every net at once, at first through each other, then
//! with crossing dearer and dearer until each has its own way (PathFinder).
use super::geo::*;
use super::grid::*;
use super::judge::*;
use super::{tell, tidy};
use crate::board::{Design, P, Pin};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    /// One or two plain sentences.
    pub says: String,
    /// Every join of the circuit is there.
    pub finished: bool,
    /// Joins the circuit needs, and those that are there.
    #[serde(rename = "total")]
    pub joins: usize,
    #[serde(rename = "joined")]
    pub done: usize,
    pub missing: Vec<Missing>,
    /// All the track on the board, and the vias.
    #[serde(rename = "length")]
    pub length_mm: f64,
    pub vias: usize,
    pub stopped: bool,
    pub seconds: f64,
    pub notes: Vec<String>,
}

/// Two pins the copper does not join yet.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Missing {
    pub net: String,
    pub from: Pin,
    pub to: Option<Pin>,
    pub why: String,
    pub at: Option<P>,
}

/// One net while it is being laid.
#[derive(Clone)]
struct Net {
    id: usize,
    /// The points of each thing that stands still: its pads and kept copper.
    still: Vec<Vec<(u32, f32)>>,
    middle: Vec<P>,
    /// Which of those touch.
    touch: Vec<(usize, usize)>,
    /// Points of all of those, to which.
    whose: HashMap<u32, usize>,
    vias: Vec<u32>,
    zone: bool,
    paths: Vec<Vec<u32>>,
}

/// Which things of a net hang together: first the still ones, then the paths,
/// then the copper areas.
struct Islands {
    groups: Groups,
    zones: usize,
}

impl Net {
    fn islands(&self, grid: &Grid, pour: Option<&[u32]>) -> Islands {
        let zones = self.still.len() + self.paths.len();
        let mut groups = Groups::new(zones + 1);
        for &(a, b) in &self.touch {
            groups.join(a, b);
        }
        let mut whose = HashMap::new();
        let mut pieces = HashMap::new();
        let mut wet = |i: u32, a: usize, g: &mut Groups| {
            if !self.zone || !grid.in_zone(self.id, i) {
                return;
            }
            match pour {
                Some(p) if p[i as usize] == 0 => {}
                Some(p) => g.join(*pieces.entry(p[i as usize]).or_insert(a), a),
                None if grid.open(self.id, i) => g.join(zones, a),
                None => {}
            }
        };
        if self.zone {
            for (a, points) in self.still.iter().enumerate() {
                points.iter().for_each(|p| wet(p.0, a, &mut groups));
            }
        }
        for (k, path) in self.paths.iter().enumerate() {
            let a = self.still.len() + k;
            for i in points(grid, path) {
                if let Some(&b) = self.whose.get(&i) {
                    groups.join(a, b);
                }
                let b = *whose.entry(i).or_insert(a);
                groups.join(a, b);
                wet(i, a, &mut groups);
            }
        }
        Islands { groups, zones }
    }

    /// Joins still open, taking every area to be whole.
    fn left(&self, grid: &Grid) -> usize {
        let mut i = self.islands(grid, None);
        let mut held: Vec<_> = (0..self.still.len()).map(|k| i.groups.of(k)).collect();
        if self.zone {
            held.push(i.groups.of(i.zones));
        }
        held.sort_unstable();
        held.dedup();
        held.len() - 1
    }

    fn all_vias(&self, grid: &Grid) -> Vec<u32> {
        let mut v = self.vias.clone();
        for p in &self.paths {
            v.extend(drops(grid, p));
        }
        v
    }

    fn cost(&self, grid: &Grid) -> f64 {
        (self.paths.iter())
            .map(|p| {
                let l: f64 = p
                    .windows(2)
                    .map(|w| far(grid.at(w[0]), grid.at(w[1])))
                    .sum();
                l + 3.0 * drops(grid, p).len() as f64
            })
            .sum()
    }
}

/// Where a path goes through the board.
fn drops(grid: &Grid, path: &[u32]) -> Vec<u32> {
    (path.windows(2))
        .filter(|w| grid.flat(w[0]) == grid.flat(w[1]))
        .map(|w| grid.flat(w[0]))
        .collect()
}

/// All the points a path is on, its vias on every layer.
fn points(grid: &Grid, path: &[u32]) -> Vec<u32> {
    let mut v = path.to_vec();
    for f in drops(grid, path) {
        v.extend((0..grid.layers).map(|l| grid.on(f, l)));
    }
    v
}

struct Work<'a> {
    grid: Grid,
    nets: Vec<Net>,
    cells: Vec<Cells>,
    stop: &'a AtomicBool,
}

impl Work<'_> {
    fn lift(&mut self, n: usize) {
        let c = std::mem::take(&mut self.cells[n]);
        self.grid.count(&c, false);
    }

    fn drop(&mut self, n: usize) {
        self.cells[n] = self.grid.lay(self.nets[n].id, &self.nets[n].paths);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }

    /// Joins what is apart in a net whose own cells are lifted. Gives how many
    /// islands are left over.
    fn connect(&mut self, n: usize, press: Option<f32>, lanes: bool, pour: bool) -> usize {
        let mut stuck: Vec<usize> = vec![];
        loop {
            let net = &self.nets[n];
            let pieces = (pour && net.zone).then(|| self.grid.pour(net.id));
            let Islands { mut groups, zones } = net.islands(&self.grid, pieces.as_deref());
            let still = net.still.len();
            // A stretch that hangs on nothing is of no use.
            let held: Vec<usize> = (0..still).map(|i| groups.of(i)).collect();
            let loose = |k: usize, g: &mut Groups| !held.contains(&g.of(still + k));
            if (0..net.paths.len()).any(|k| loose(k, &mut groups)) {
                let keep: Vec<bool> = (0..net.paths.len())
                    .map(|k| !loose(k, &mut groups))
                    .collect();
                let mut k = keep.iter();
                self.nets[n].paths.retain(|_| *k.next().unwrap());
                continue;
            }
            let wet = net.zone && pieces.is_none();
            let zone = groups.of(zones);
            let mut apart = held.clone();
            apart.sort_unstable();
            apart.dedup();
            let halted: Vec<usize> = stuck.iter().map(|&s| groups.of(s)).collect();
            let free: Vec<usize> = (apart.iter().copied())
                .filter(|g| !halted.contains(g) && !(wet && *g == zone))
                .collect();
            let goals = apart.len() + (wet && !apart.contains(&zone)) as usize;
            if free.is_empty() || goals < 2 || self.stopped() {
                return goals - 1;
            }
            // The two nearest things of different islands; in a net with an
            // area the way is down into it, so any island will do.
            let mut best: Option<(f64, usize, usize)> = None;
            for i in (0..still).filter(|&i| free.contains(&held[i])) {
                if wet {
                    best = Some((0.0, i, i));
                    break;
                }
                for j in (0..still).filter(|&j| held[j] != held[i]) {
                    let l = far(net.middle[i], net.middle[j]);
                    if best.is_none_or(|b| l < b.0) {
                        best = Some((l, i, j));
                    }
                }
            }
            let Some((_, a, b)) = best else {
                return goals - 1;
            };
            let own = held[a];
            let (mut from, mut to) = (vec![], vec![]);
            for i in 0..still {
                let list = if held[i] == own { &mut from } else { &mut to };
                list.extend_from_slice(&net.still[i]);
            }
            for (k, p) in net.paths.iter().enumerate() {
                let mine = groups.of(still + k) == own;
                let list = if mine { &mut from } else { &mut to };
                list.extend(points(&self.grid, p).into_iter().map(|i| (i, 0.0)));
            }
            if let Some(pieces) = &pieces {
                // Copper that is poured already may be used from any point of it.
                let mut side: HashMap<u32, bool> = HashMap::new();
                for (list, mine) in [(&from, true), (&to, false)] {
                    for &(i, _) in list {
                        if pieces[i as usize] > 0 {
                            side.insert(pieces[i as usize], mine);
                        }
                    }
                }
                for (i, p) in pieces.iter().enumerate().filter(|(_, p)| **p > 0) {
                    match side.get(p) {
                        Some(true) => from.push((i as u32, 0.0)),
                        Some(false) => to.push((i as u32, 0.0)),
                        None => {}
                    }
                }
            }
            let ask = Ask {
                net: net.id,
                from: &from,
                to: &to,
                aim: &net.still[b],
                to_zone: wet,
                press,
                vias: &net.all_vias(&self.grid),
                lanes,
            };
            match self.grid.search(&ask, self.stop) {
                Some(p) => self.nets[n].paths.push(p),
                None => stuck.push(a),
            }
        }
    }

    /// The paths of a lifted net that are in another's way.
    fn crossed(&self, n: usize) -> Vec<bool> {
        let net = &self.nets[n];
        (net.paths.iter())
            .map(|p| {
                p.iter().any(|&i| self.grid.crowd(net.id, i) > 0)
                    || drops(&self.grid, p)
                        .iter()
                        .any(|&i| self.grid.via_crowd(net.id, i) > 0)
            })
            .collect()
    }

    fn remove_crossed(&mut self, n: usize) -> usize {
        let c = self.crossed(n);
        let mut k = c.iter();
        self.nets[n].paths.retain(|_| !*k.next().unwrap());
        c.iter().filter(|c| **c).count()
    }

    fn paths(&self) -> Vec<Vec<Vec<u32>>> {
        self.nets.iter().map(|n| n.paths.clone()).collect()
    }

    fn put_back(&mut self, paths: Vec<Vec<Vec<u32>>>) {
        for (n, p) in paths.into_iter().enumerate() {
            if self.nets[n].paths != p {
                self.lift(n);
                self.nets[n].paths = p;
                self.drop(n);
            }
        }
    }

    /// How many joins are still open.
    fn open_joins(&mut self) -> usize {
        let mut open = 0;
        for n in 0..self.nets.len() {
            let area = self.nets[n].zone;
            if area {
                self.lift(n);
            }
            let net = &self.nets[n];
            let pieces = area.then(|| self.grid.pour(net.id));
            let mut i = net.islands(&self.grid, pieces.as_deref());
            let mut held: Vec<_> = (0..net.still.len()).map(|k| i.groups.of(k)).collect();
            held.sort_unstable();
            held.dedup();
            open += held.len() - 1;
            if area {
                self.drop(n);
            }
        }
        open
    }

    fn run(&mut self, joins: usize, turn: usize, share: Option<(f64, f64)>) {
        let mut order: Vec<usize> = (0..self.nets.len()).collect();
        // Short nets have the least choice; those with an area the most.
        let size = |n: &Net| {
            let mut l = 0.0;
            for k in 0..2 {
                let v = n.middle.iter().map(|p| p[k]);
                l += v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min);
            }
            l
        };
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.nets[a], &self.nets[b]);
            let by = match turn {
                0 => size(a).total_cmp(&size(b)),
                1 => size(b).total_cmp(&size(a)),
                _ => a.id.cmp(&b.id),
            };
            (a.zone.cmp(&b.zone)).then(by)
        });
        let say = |f: f64, open: usize| {
            if let Some((a, b)) = share {
                let says = format!("{} of {joins} joined", joins.saturating_sub(open));
                tell(a + (b - a) * f, says);
            }
        };
        let mut best: Option<(usize, Vec<Vec<Vec<u32>>>)> = None;
        let mut since = 0;
        let mut mended = 0;
        let mut press = 0.5f32;
        const ROUNDS: usize = 70;
        for round in 0..ROUNDS {
            let mut changed = false;
            for &n in &order {
                if self.stopped() {
                    break;
                }
                self.lift(n);
                let hit = self.remove_crossed(n);
                if hit > 0 || round == 0 {
                    changed = true;
                    self.connect(n, Some(press), true, false);
                }
                self.drop(n);
            }
            // Count the fights and make their places dearer.
            let mut fights = 0;
            for n in 0..self.nets.len() {
                self.lift(n);
                let c = self.crossed(n);
                fights += c.iter().filter(|c| **c).count();
                let net = &self.nets[n];
                for (p, _) in net.paths.iter().zip(&c).filter(|(_, c)| **c) {
                    for &i in p {
                        if self.grid.crowd(net.id, i) > 0 {
                            self.grid.past[i as usize] += 1.0;
                        }
                    }
                    // Vias fight over more room than tracks do.
                    for f in drops(&self.grid, p) {
                        if self.grid.via_crowd(net.id, f) > 0 {
                            for l in 0..self.grid.layers {
                                let i = self.grid.on(f, l) as usize;
                                self.grid.past[i] += 1.0;
                            }
                        }
                    }
                }
                self.drop(n);
            }
            say(0.8 * round as f64 / ROUNDS as f64, fights);
            since += 1;
            if best.as_ref().is_none_or(|b| fights < b.0) {
                best = Some((fights, self.paths()));
                since = 0;
            }
            if fights == 0 && mended < 8 && !self.stopped() {
                // Tracks may have cut an area apart. What is cut off gets a
                // track of its own, and the rest makes way for it.
                mended += 1;
                let mut more = false;
                for n in 0..self.nets.len() {
                    if !self.nets[n].zone {
                        continue;
                    }
                    self.lift(n);
                    let had = self.nets[n].paths.len();
                    self.connect(n, Some(press), true, true);
                    more |= self.nets[n].paths.len() > had;
                    self.drop(n);
                }
                if more {
                    best = None;
                    continue;
                }
            }
            if fights == 0 || !changed || since > 25 || self.stopped() {
                break;
            }
            press = (press * 1.35).min(10.0);
        }
        if let Some((_, p)) = best {
            self.put_back(p);
        }
        // From here on nobody is in another's way. The most crossed go first.
        let mut worst: Vec<(usize, usize)> = vec![];
        for n in 0..self.nets.len() {
            self.lift(n);
            worst.push((self.crossed(n).iter().filter(|c| **c).count(), n));
            self.drop(n);
        }
        worst.sort_by_key(|w| (std::cmp::Reverse(w.0), w.1));
        for &(_, n) in &worst {
            self.lift(n);
            self.remove_crossed(n);
            self.drop(n);
        }
        self.grid.past.fill(0.0);
        for &n in &order {
            let area = self.nets[n].zone;
            self.lift(n);
            self.connect(n, None, false, area);
            self.drop(n);
        }
        // What found no way pushes others aside, if they find another.
        let mut open = self.open_joins();
        for k in 0..4 {
            for &n in &order {
                if open == 0 || self.stopped() {
                    break;
                }
                let area = self.nets[n].zone;
                let before = self.paths();
                self.lift(n);
                let left = self.connect(n, None, false, area);
                if left > 0 {
                    self.connect(n, Some([4.0, 12.0, 2.0, 30.0][k]), false, area);
                }
                self.drop(n);
                if left == 0 {
                    open = self.open_joins();
                    continue;
                }
                let mut moved = vec![];
                for &m in &order {
                    if m != n {
                        self.lift(m);
                        if self.remove_crossed(m) > 0 {
                            moved.push(m);
                        }
                        self.drop(m);
                    }
                }
                for m in moved {
                    let area = self.nets[m].zone;
                    self.lift(m);
                    self.connect(m, None, false, area);
                    self.drop(m);
                }
                let now = self.open_joins();
                if now < open {
                    open = now;
                } else {
                    self.put_back(before);
                }
            }
            say(0.8 + 0.03 * k as f64, open);
        }
        let safe = self.paths();
        // Each once more, now that the rest is where it is: shorter, fewer vias.
        for pass in 0..2 {
            for &n in &order {
                for k in 0..self.nets[n].paths.len() {
                    if self.stopped() {
                        return;
                    }
                    let area = self.nets[n].zone;
                    let old = self.nets[n].paths.clone();
                    if k >= old.len() {
                        break;
                    }
                    let cost = self.nets[n].cost(&self.grid);
                    self.lift(n);
                    let left = self.nets[n].left(&self.grid);
                    self.nets[n].paths.remove(k);
                    if area && self.nets[n].left(&self.grid) == left {
                        // It joins up an area that tracks have cut apart.
                        self.nets[n].paths = old;
                        self.drop(n);
                        continue;
                    }
                    let now = self.connect(n, None, false, false);
                    if now > left || self.nets[n].cost(&self.grid) > cost - 1e-6 {
                        self.nets[n].paths = old;
                    }
                    self.drop(n);
                }
            }
            say(0.92 + 0.03 * pass as f64, open);
        }
        // Moving tracks may have cut an area apart that was whole.
        for &n in &order {
            if self.nets[n].zone && !self.stopped() {
                self.lift(n);
                self.connect(n, None, false, true);
                self.drop(n);
            }
        }
        if self.open_joins() > open {
            self.put_back(safe);
        }
    }
}

fn start<'a>(d: &Design, pads: &[PadOn], finer: f64, stop: &'a AtomicBool) -> Work<'a> {
    let mut grid = Grid::new(d, pads, finer);
    let tracks: Vec<Vec<Item>> = (0..d.board.tracks.len())
        .map(|i| track_items(d, i))
        .collect();
    let vias: Vec<Item> = (0..d.board.vias.len()).map(|i| via_item(d, i)).collect();
    tracks
        .iter()
        .flatten()
        .chain(&vias)
        .for_each(|i| grid.wall(i));
    d.board.vias.iter().for_each(|v| grid.hole(v.at));
    grid.ready();
    let mut nets = vec![];
    for id in 0..d.nets.len() {
        let mut still: Vec<(Shape, (usize, usize), P)> = (pads.iter())
            .filter(|p| p.net == Some(id))
            .map(|p| (p.shape, p.layers, p.at))
            .collect();
        if still.len() < 2 {
            continue;
        }
        for i in tracks.iter().flatten().filter(|i| i.net == Some(id)) {
            let (lo, hi) = i.shape.bounds();
            let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
            still.push((i.shape, i.layers, middle));
        }
        let mut own = vec![];
        for (v, i) in d
            .board
            .vias
            .iter()
            .zip(&vias)
            .filter(|(_, i)| i.net == Some(id))
        {
            still.push((i.shape, i.layers, v.at));
            own.extend(grid.under(&Shape::dot(v.at, grid.g * 0.8), 0).first());
        }
        let mut touch = vec![];
        for i in 0..still.len() {
            for j in 0..i {
                let ((a, la, _), (b, lb, _)) = (&still[i], &still[j]);
                if la.0 <= lb.1 && lb.0 <= la.1 && a.to(b) <= EPS {
                    touch.push((j, i));
                }
            }
        }
        let points: Vec<Vec<(u32, f32)>> = (still.iter())
            .map(|(s, l, middle)| {
                let pad = s.corners().len() != 2;
                (l.0..=l.1)
                    .flat_map(|l| grid.under(s, l))
                    .map(|i| {
                        let off = if pad {
                            far(grid.at(i), *middle) as f32 * 1.5
                        } else {
                            0.0
                        };
                        (i, off)
                    })
                    .collect()
            })
            .collect();
        let mut whose = HashMap::new();
        for (a, p) in points.iter().enumerate() {
            p.iter().for_each(|p| {
                whose.entry(p.0).or_insert(a);
            });
        }
        let zone = (0..grid.w * grid.h * grid.layers)
            .any(|i| grid.in_zone(id, i as u32) && grid.open(id, i as u32));
        nets.push(Net {
            id,
            middle: still.iter().map(|s| s.2).collect(),
            still: points,
            touch,
            whose,
            vias: own,
            zone,
            paths: vec![],
        });
    }
    Work {
        cells: vec![vec![]; nets.len()],
        grid,
        nets,
        stop,
    }
}

/// One whole try, and the joins it leaves open. `turn` picks which nets go
/// first; `share` is its part of the progress, when it is the one to tell it.
fn attempt(
    d: &Design,
    pads: &[PadOn],
    (finer, turn): (f64, usize),
    share: Option<(f64, f64)>,
    stop: &AtomicBool,
) -> (Design, usize) {
    let joins = gaps(d, pads).0;
    let mut work = start(d, pads, finer, stop);
    work.run(joins, turn, share);
    let paths: Vec<_> = work.nets.into_iter().map(|n| (n.id, n.paths)).collect();
    let mut out = tidy::draw(d, pads, &work.grid, &paths, true);
    let mut open = gaps(&out, pads).1.len();
    if open > 0 && d.board.zones.iter().any(|z| !z.net.is_empty()) {
        // Tidying can cut an area that only just held together.
        let plain = tidy::draw(d, pads, &work.grid, &paths, false);
        let left = gaps(&plain, pads).1.len();
        if left < open {
            (out, open) = (plain, left);
        }
    }
    (out, open)
}

/// Could this pad be reached at all, if no track were in the way.
fn why(d: &Design, pads: &[PadOn], gap: &Gap, bare: &mut Work) -> String {
    let n = need(d, Some(gap.net));
    let name = |i: usize| format!("{} pin {}", d.parts[pads[i].part].name, pads[i].pin);
    let k = bare.nets.iter().position(|n| n.id == gap.net);
    if let Some(k) = k {
        let net = &bare.nets[k];
        let place = |i: usize| (0..net.still.len()).find(|&s| far(net.middle[s], pads[i].at) < EPS);
        let ends = place(gap.a).zip(place(gap.b));
        if let Some((a, b)) = ends {
            for (i, s) in [(gap.a, a), (gap.b, b)] {
                if !net.still[s].iter().any(|p| bare.grid.open(gap.net, p.0)) {
                    return format!(
                        "A track {} mm wide does not fit at {} without coming nearer than {} mm to something else.",
                        n.width,
                        name(i),
                        n.clear
                    );
                }
            }
            let ask = Ask {
                net: gap.net,
                from: &net.still[a],
                to: &net.still[b],
                aim: &net.still[b],
                to_zone: false,
                press: None,
                vias: &net.vias,
                lanes: false,
            };
            if bare.grid.search(&ask, bare.stop).is_none() {
                return format!(
                    "Pads, edges or fixed tracks leave no way from {} to {} for a track {} mm wide.",
                    name(gap.a),
                    name(gap.b),
                    n.width
                );
            }
        }
    }
    "Other tracks take up the room. More space between the parts there, or more layers, would help."
        .into()
}

fn length(d: &Design) -> f64 {
    (d.board.tracks.iter())
        .flat_map(|t| t.path.windows(2).map(|w| far(w[0], w[1])))
        .sum()
}

pub fn plural(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        _ => format!("{n} {one}s"),
    }
}

fn pieces(n: usize) -> String {
    match n {
        1 => "1 track or via".into(),
        _ => format!("{n} tracks or vias"),
    }
}

pub fn route(d: &Design, again: bool, stop: &AtomicBool) -> Result<(Design, Report), String> {
    let clock = std::time::Instant::now();
    if d.board.outline.first().is_none_or(|e| e.len() < 3) {
        return Err("The board has no edge yet. Draw one, or place the parts first.".into());
    }
    if d.nets.is_empty() {
        return Err("Nothing is joined in this circuit yet, so there is nothing to route.".into());
    }
    let pads = pads(d);
    let mut r = Report::default();
    let mut base = d.clone();
    base.board.tracks.retain(|t| t.fixed || t.path.len() > 1);
    // Copper that is in the way or belongs to nothing goes first.
    let before = base.board.tracks.len() + base.board.vias.len();
    let ok = kept(&base, &pads);
    let known = |n: &str| net_of(d, n).is_some();
    let (mut t, mut v) = (ok.tracks.iter(), ok.vias.iter());
    (base.board.tracks).retain(|x| *t.next().unwrap() && !again && known(&x.net) || x.fixed);
    (base.board.vias).retain(|x| *v.next().unwrap() && !again && known(&x.net) || x.fixed);
    let gone = before - base.board.tracks.len() - base.board.vias.len();
    if gone > 0 && !again {
        r.notes.push(format!(
            "{} that broke the rules or belonged to no net {} taken away.",
            pieces(gone),
            if gone == 1 { "was" } else { "were" }
        ));
    }
    let ok = kept(&base, &pads);
    let bad = ok.tracks.iter().chain(&ok.vias).filter(|k| !**k).count();
    if bad > 0 {
        r.notes.push(format!(
            "{} held in place {} too near to something. Nothing automatic moves them.",
            pieces(bad),
            if bad == 1 { "is" } else { "are" }
        ));
    }
    let mut bare = base.clone();
    bare.board.tracks.retain(|t| t.fixed);
    bare.board.vias.retain(|v| v.fixed);
    let anew = bare != base;

    let (mut out, mut open) = attempt(&base, &pads, (1.0, 0), Some((0.0, 0.5)), stop);
    if open > 0 && anew && !stop.load(Relaxed) {
        let (o, n) = attempt(&bare, &pads, (1.0, 0), Some((0.5, 0.75)), stop);
        if n < open {
            (out, open) = (o, n);
            r.notes.push("The tracks that were there left no room, so those not held in place were laid anew.".into());
        }
    }
    if open > 0 && !stop.load(Relaxed) {
        // Another order finds other ways, and a finer grid ways between pads
        // that the first one missed.
        let from = if anew { &bare } else { &base };
        let tries: Vec<(Design, usize)> = [(1.0, 1), (1.0, 2), (1.6, 0)]
            .into_par_iter()
            .map(|how| {
                let share = (how.1 == 0).then_some((0.75, 0.98));
                attempt(from, &pads, how, share, stop)
            })
            .collect();
        for (o, n) in tries {
            if n < open {
                (out, open) = (o, n);
            }
        }
    }

    // What the finished copper really does, not what was meant.
    let ok = kept(&out, &pads);
    let (mut t, mut v) = (ok.tracks.iter(), ok.vias.iter());
    (out.board.tracks).retain(|x| *t.next().unwrap() || x.fixed);
    (out.board.vias).retain(|x| *v.next().unwrap() || x.fixed);
    let (joins, left) = gaps_for_certain(&out, &pads);
    r.joins = joins;
    r.done = joins - left.len();
    if !left.is_empty() {
        let never = AtomicBool::new(false);
        let mut bare = start(&bare, &pads, 1.0, &never);
        for g in &left {
            let pin = |i: usize| Pin {
                part: d.parts[pads[i].part].id,
                pin: pads[i].pin.clone(),
            };
            r.missing.push(Missing {
                net: d.nets[g.net].name.clone(),
                from: pin(g.a),
                to: Some(pin(g.b)),
                why: if stop.load(Relaxed) {
                    "Stopped before this one was done.".into()
                } else {
                    why(d, &pads, g, &mut bare)
                },
                at: Some(pads[g.a].at),
            });
        }
    }
    // Pins that have no pad on the board at all.
    for n in d.nets.iter().filter(|n| n.pins.len() > 1) {
        for p in &n.pins {
            let part = d.parts.iter().find(|x| x.id == p.part);
            let i = d.parts.iter().position(|x| x.id == p.part);
            if pads
                .iter()
                .any(|x| Some(x.part) == i && x.pin == p.pin && !x.bare)
            {
                continue;
            }
            r.joins += 1;
            let why = match part {
                None => "This part is not in the design any more.".into(),
                Some(x) if d.footprint(&x.footprint).is_none() => {
                    format!("{} has no known footprint, so it has no pads.", x.name)
                }
                Some(x) if x.place.is_none() => format!("{} is not on the board yet.", x.name),
                Some(x) => format!(
                    "The footprint {} of {} has no pad {}.",
                    x.footprint, x.name, p.pin
                ),
            };
            r.missing.push(Missing {
                net: n.name.clone(),
                from: p.clone(),
                to: None,
                why,
                at: None,
            });
        }
    }
    if (d.nets.iter()).any(|n| (d.rules.classes.get(&n.class)).is_some_and(|c| c.ohms.is_some())) {
        r.notes.push("Tracks that ask for a set number of ohms have the width of their class; the ohms were not worked out.".into());
    }
    r.length_mm = (length(&out) * 100.0).round() / 100.0;
    r.vias = out.board.vias.len();
    r.finished = r.missing.is_empty();
    r.stopped = stop.load(Relaxed);
    r.seconds = clock.elapsed().as_secs_f64();
    r.says = if r.joins == 0 {
        "No net has two pins to join.".into()
    } else if r.finished {
        format!(
            "All {} are made, with {:.0} mm of track and {}.",
            plural(r.joins, "join"),
            r.length_mm,
            plural(r.vias, "via")
        )
    } else {
        format!(
            "{} of {} made. {} still open, so the board is not finished.",
            r.done,
            plural(r.joins, "join"),
            match r.missing.len() {
                1 => "1 is".to_string(),
                n => format!("{n} are"),
            }
        )
    };
    if r.stopped {
        r.says = format!("Stopped early. {}", r.says);
    }
    Ok((out, r))
}
