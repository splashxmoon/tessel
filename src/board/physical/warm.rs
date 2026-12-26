//! How warm the parts and the board get, once nothing changes any more.
//!
//! `heat::run` takes a part of one material. A board is thin glass with
//! copper that carries a thousand times the heat, so it has its own model
//! here: every copper layer is a flat sheet of cells, joined to the next one
//! through the glass and the vias, and both faces give heat to the air and
//! glow it away. The heat of a part goes in at its pads.
//!
//! Sources of the figures:
//! - Glass epoxy: 0.81 W/(m K) along the board and 0.29 through it, Azar and
//!   Graebner, "Experimental determination of thermal conductivity of printed
//!   wiring boards", SEMI-THERM XII, 1996.
//! - Still air: Holman, "Heat Transfer", table 7-2, simple forms for laminar
//!   air: 1.42 (ΔT/L)^¼ upright, 1.32 (ΔT/L)^¼ above and 0.59 (ΔT/L)^¼ below
//!   a warm plate that lies.
//! - Glowing: Stefan-Boltzmann with 0.9, usual for a coated board.
use super::shape::{self, named};
use crate::board::check::{self, Shape, inside};
use crate::board::{Design, Finding, P};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

const SIGMA: f64 = 5.670374e-8;
const GLOWS: f64 = 0.9;
/// Copper on the wall of a via, mm. Shops plate 0.018 to 0.025.
const PLATED: f64 = 0.02;
/// What ordinary FR-4 is rated for in long use, UL 796.
const BOARD_MAX: f64 = 130.0;
/// Each cell is looked at in this many places a side.
const FINE: usize = 4;

/// What the materials carry, W/(m K).
#[derive(Clone, Copy, Debug)]
pub struct Stuff {
    pub along: f64,
    pub through: f64,
    pub copper: f64,
}
impl Default for Stuff {
    fn default() -> Stuff {
        Stuff {
            along: 0.81,
            through: 0.29,
            copper: 390.0,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Ask {
    /// Watts by part.
    pub watts: BTreeMap<u32, f64>,
    /// Where they are from: "simulation", "fields" or both.
    pub air: f64,
    pub upright: bool,
    /// A film of one figure on both faces, glowing and all, W/(m² K): for a
    /// fan, or to check against sums.
    pub film: Option<f64>,
    pub cells: usize,
    pub stuff: Stuff,
}
impl Default for Ask {
    fn default() -> Ask {
        Ask {
            watts: BTreeMap::new(),
            air: 25.0,
            upright: false,
            film: None,
            cells: 100,
            stuff: Stuff::default(),
        }
    }
}

/// A figure as people write it: "0.25 W", "250mW", "1/4 W", "85 °C".
pub fn amount(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | '/')))
        .unwrap_or(s.len());
    let (n, unit) = s.split_at(end);
    let v = match n.split_once('/') {
        Some((a, b)) => a.parse::<f64>().ok()? / b.parse::<f64>().ok()?,
        None => n.parse().ok()?,
    };
    let unit = unit.trim();
    let by = match unit.chars().next() {
        Some('m') if unit.len() > 1 => 1e-3,
        Some('u' | 'µ') if unit.len() > 1 => 1e-6,
        Some('k') => 1e3,
        _ => 1.0,
    };
    Some(v * by).filter(|v| v.is_finite())
}

impl Ask {
    /// From a call. `watts` by part number goes before what the parts say.
    pub fn read(d: &Design, a: &Value) -> Result<Ask, String> {
        let mut out = Ask::default();
        for p in &d.parts {
            let given = &a["watts"][p.id.to_string()];
            let own = || p.fields.get("heat").and_then(|s| amount(s));
            if let Some(w) = given.as_f64().or_else(own) {
                if !(0.0..=1000.0).contains(&w) {
                    return Err(format!(
                        "{} cannot give off {w} W. Write a figure from 0 to 1000.",
                        named(p)
                    ));
                }
                out.watts.insert(p.id, w);
            }
        }
        if let Some(t) = a["air"].as_f64() {
            if !(-60.0..=150.0).contains(&t) {
                return Err("The air must be between -60 and 150 °C.".into());
            }
            out.air = t;
        }
        out.upright = a["upright"] == true;
        if let Some(h) = a["film"].as_f64() {
            if !(1.0..=1000.0).contains(&h) {
                return Err("The cooling must be between 1 and 1000 W/(m² K).".into());
            }
            out.film = Some(h);
        }
        Ok(out)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Warm {
    pub part: u32,
    pub name: String,
    pub watts: f64,
    /// The board at its pads, °C.
    pub board: f64,
    /// Inside the part, when its data say how far that is above the board or
    /// the air.
    pub inside: Option<f64>,
    /// How that was worked out.
    pub how: String,
    pub limit: Option<f64>,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub parts: Vec<Warm>,
    pub hottest: f64,
    pub hottest_at: P,
    pub air: f64,
    pub watts: f64,
    /// What leaves the faces; as much as goes in when it is solved.
    pub out: f64,
    /// Of each face, row by row from the lower left; none where there is no board.
    pub front: Vec<Option<f32>>,
    pub back: Vec<Option<f32>>,
    pub nx: usize,
    pub ny: usize,
    pub cell: f64,
    pub lo: P,
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,
}

/// The cells of the board and what is in them.
struct Grid {
    nx: usize,
    ny: usize,
    cell: f64,
    lo: P,
    /// The share of each cell that is board.
    full: Vec<f64>,
    /// Per layer, the share that is copper.
    copper: Vec<Vec<f64>>,
}
impl Grid {
    fn spot(&self, i: usize, k: usize) -> P {
        let s = self.cell / FINE as f64;
        let (x, y) = (i % self.nx, i / self.nx);
        [
            self.lo[0] + x as f64 * self.cell + ((k % FINE) as f64 + 0.5) * s,
            self.lo[1] + y as f64 * self.cell + ((k / FINE) as f64 + 0.5) * s,
        ]
    }
    /// The cells a box touches.
    fn around(&self, (lo, hi): (P, P)) -> Vec<usize> {
        let of = |v: f64, k: usize, n: usize| {
            (((v - self.lo[k]) / self.cell).floor().max(0.0) as usize).min(n - 1)
        };
        let (x0, x1) = (of(lo[0], 0, self.nx), of(hi[0], 0, self.nx));
        let (y0, y1) = (of(lo[1], 1, self.ny), of(hi[1], 1, self.ny));
        (y0..=y1)
            .flat_map(|y| (x0..=x1).map(move |x| y * self.nx + x))
            .collect()
    }
    /// The places in each cell that a shape grown by `grow` covers.
    fn mark(&self, s: &Shape, grow: f64, bits: &mut [u16], on: bool) {
        let (lo, hi) = s.bounds();
        let b = (lo.map(|v| v - grow), hi.map(|v| v + grow));
        for i in self.around(b) {
            for k in 0..FINE * FINE {
                if s.gap(&Shape::disc(self.spot(i, k), grow)).0 < 0.0 {
                    if on {
                        bits[i] |= 1 << k;
                    } else {
                        bits[i] &= !(1 << k);
                    }
                }
            }
        }
    }
}
fn share(bits: u16) -> f64 {
    f64::from(bits.count_ones()) / (FINE * FINE) as f64
}
fn bounds(l: &[P]) -> (P, P) {
    let get =
        |f: fn(f64, f64) -> f64, from: f64| [0, 1].map(|k| l.iter().map(|p| p[k]).fold(from, f));
    (get(f64::min, f64::MAX), get(f64::max, f64::MIN))
}

fn grid(d: &Design, b: &shape::Built, cells: usize) -> Grid {
    let (lo, hi) = b.bounds();
    let size = [hi[0] - lo[0], hi[1] - lo[1]];
    let cell = size[0].max(size[1]) / cells as f64;
    let n = |v: f64| ((v / cell - 1e-6).ceil() as usize).max(1);
    let mut g = Grid {
        nx: n(size[0]),
        ny: n(size[1]),
        cell,
        lo,
        full: vec![],
        copper: vec![],
    };
    let mut lines = vec![b.edge.clone()];
    lines.extend(b.cuts.iter().cloned());
    let there: Vec<u16> = (0..g.nx * g.ny)
        .map(|i| {
            (0..FINE * FINE)
                .filter(|k| inside(&lines, g.spot(i, *k)))
                .fold(0, |a, k| a | 1 << k)
        })
        .collect();
    g.full = there.iter().map(|b| share(*b)).collect();
    let all = check::copper(d, &check::pads_on_board(d));
    for layer in 0..d.board.layers.max(1) {
        let mut bits = vec![0u16; there.len()];
        for z in d.board.zones.iter().filter(|z| z.layer == layer) {
            // Filled up to its edge, but for the gaps to other nets.
            let line = [z.outline.clone()];
            let mut own = vec![0u16; there.len()];
            if z.outline.len() > 2 {
                for i in g.around(bounds(&z.outline)) {
                    own[i] = (0..FINE * FINE)
                        .filter(|k| inside(&line, g.spot(i, *k)))
                        .fold(0, |a, k| a | 1 << k);
                }
            }
            for c in all.iter().filter(|c| c.on(layer) && c.net != z.net) {
                g.mark(
                    &c.shape,
                    check::clearance(d, &z.net, &c.net),
                    &mut own,
                    false,
                );
            }
            for (a, o) in bits.iter_mut().zip(own) {
                *a |= o;
            }
        }
        for c in all.iter().filter(|c| c.on(layer)) {
            g.mark(&c.shape, 0.0, &mut bits, true);
        }
        let of = bits.iter().zip(&there).map(|(a, b)| share(a & b));
        g.copper.push(of.collect());
    }
    g
}

/// The joints between nodes, W/K, and what each node gives to the air.
struct Net {
    n: usize,
    /// To the right, up, and to the layer below.
    right: Vec<f64>,
    up: Vec<f64>,
    down: Vec<f64>,
    air: Vec<f64>,
    nx: usize,
}
impl Net {
    fn times(&self, x: &[f64], y: &mut [f64]) {
        for i in 0..x.len() {
            y[i] = self.air[i] * x[i];
        }
        let all = [(&self.right, 1), (&self.up, self.nx), (&self.down, self.n)];
        for (g, by) in all {
            for i in 0..x.len().saturating_sub(by) {
                if g[i] > 0.0 {
                    let q = g[i] * (x[i] - x[i + by]);
                    y[i] += q;
                    y[i + by] -= q;
                }
            }
        }
    }
    /// Conjugate gradients from where `x` is.
    fn solve(&self, b: &[f64], x: &mut [f64], stop: &AtomicBool) -> Result<(), String> {
        let m = x.len();
        let mut diag = self.air.clone();
        for (g, by) in [(&self.right, 1), (&self.up, self.nx), (&self.down, self.n)] {
            for i in 0..m.saturating_sub(by) {
                diag[i] += g[i];
                diag[i + by] += g[i];
            }
        }
        let over = |r: &[f64]| -> Vec<f64> {
            (r.iter().zip(&diag))
                .map(|(r, d)| if *d > 0.0 { r / d } else { 0.0 })
                .collect()
        };
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let mut ap = vec![0.0; m];
        self.times(x, &mut ap);
        let mut r: Vec<f64> = b.iter().zip(&ap).map(|(b, a)| b - a).collect();
        let mut z = over(&r);
        let mut p = z.clone();
        let mut rz = dot(&r, &z);
        let enough = dot(b, &over(b)) * 1e-16;
        for k in 0..20_000 {
            if rz <= enough {
                return Ok(());
            }
            if k % 50 == 0 && stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            self.times(&p, &mut ap);
            let a = rz / dot(&p, &ap);
            for i in 0..m {
                x[i] += a * p[i];
                r[i] -= a * ap[i];
            }
            z = over(&r);
            let new = dot(&r, &z);
            let by = new / rz;
            rz = new;
            for i in 0..m {
                p[i] = z[i] + by * p[i];
            }
        }
        Err("The temperatures did not settle.".into())
    }
}

pub fn run(d: &Design, ask: &Ask, stop: &AtomicBool) -> Result<Report, String> {
    let b = shape::built(d)?;
    let g = grid(d, &b, ask.cells.clamp(10, 400));
    let n = g.nx * g.ny;
    // One layer of copper still has two faces.
    let sheets = g.copper.len().max(2);
    let last = sheets - 1;
    let none = vec![0.0; n];
    let copper = |l: usize| g.copper.get(l).unwrap_or(&none);
    let (dz, s) = (b.thickness / last as f64, ask.stuff);
    // W/(m K) times mm is mW/K.
    let sheet: Vec<Vec<f64>> = (0..sheets)
        .map(|l| {
            let glass = if l == 0 || l == last { dz / 2.0 } else { dz };
            (0..n)
                .map(|i| {
                    let cu = s.copper * d.board.copper * copper(l)[i];
                    1e-3 * (cu + s.along * glass * g.full[i])
                })
                .collect()
        })
        .collect();
    let mut net = Net {
        n,
        nx: g.nx,
        right: vec![0.0; n * sheets],
        up: vec![0.0; n * sheets],
        down: vec![0.0; n * sheets],
        air: vec![0.0; n * sheets],
    };
    let both = |a: f64, b: f64| {
        if a > 0.0 && b > 0.0 {
            2.0 * a * b / (a + b)
        } else {
            0.0
        }
    };
    for l in 0..sheets {
        for i in 0..n {
            let at = l * n + i;
            if i % g.nx + 1 < g.nx {
                net.right[at] = both(sheet[l][i], sheet[l][i + 1]);
            }
            if i + g.nx < n {
                net.up[at] = both(sheet[l][i], sheet[l][i + g.nx]);
            }
            if l < last {
                net.down[at] = 1e-3 * s.through * g.cell * g.cell * g.full[i] / dz;
            }
        }
    }
    // Copper down the walls of vias and plated holes.
    let pads = check::pads_on_board(d);
    let holes = (d.board.vias.iter().map(|v| (v.at, v.drill))).chain(
        (pads.iter())
            .filter(|p| p.drill > 0.0 && !p.bare)
            .map(|p| (p.at, p.drill)),
    );
    for (at, drill) in holes.filter(|_| g.copper.len() > 1) {
        let wall = std::f64::consts::PI * drill * PLATED;
        let i = g.around((at, at))[0];
        for l in 0..last {
            net.down[l * n + i] += 1e-3 * s.copper * wall / dz;
        }
    }

    // The heat goes in at the pads, as much as each covers.
    let mut heat = vec![0.0; n * sheets];
    let mut feet: Vec<(u32, Vec<(usize, f64)>)> = Vec::new();
    let mut left_out = Vec::new();
    for c in &b.comps {
        let mut under = vec![];
        let own = |p: &&check::PadOnBoard| p.part == c.part && !p.bare;
        for p in pads.iter().filter(own) {
            let l = if c.place.back { last } else { 0 };
            let cells = g.around(p.shape.bounds());
            let mut some = false;
            for i in &cells {
                let k = (0..FINE * FINE)
                    .filter(|k| p.shape.gap(&Shape::disc(g.spot(*i, *k), 0.0)).0 <= 0.0)
                    .count();
                if k > 0 && g.full[*i] > 0.0 {
                    under.push((l * n + i, k as f64 / (FINE * FINE) as f64));
                    some = true;
                }
            }
            // Smaller than the places looked at.
            let i = g.around((p.at, p.at))[0];
            if !some && g.full[i] > 0.0 {
                under.push((l * n + i, p.size[0] * p.size[1] / (g.cell * g.cell)));
            }
        }
        let all: f64 = under.iter().map(|u| u.1).sum();
        under.iter_mut().for_each(|u| u.1 /= all);
        let w = ask.watts.get(&c.part).copied().unwrap_or(0.0);
        if under.is_empty() {
            if w > 0.0 {
                left_out.push(c.name.clone());
            }
            continue;
        }
        for (i, by) in &under {
            heat[*i] += w * by;
        }
        feet.push((c.part, under));
    }
    let watts: f64 = heat.iter().sum();

    // The films go with the temperature, so they are worked out in turns.
    let (lo, hi) = b.bounds();
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    // Upright: the height. Lying: area over edge length, as for plates.
    let long = if ask.upright {
        h
    } else {
        w * h / (2.0 * (w + h))
    } * 1e-3;
    let area = g.cell * g.cell * 1e-6;
    let mut over = vec![0.0; n * sheets];
    let mut settled = watts == 0.0;
    for _ in 0..60 {
        if watts == 0.0 {
            break;
        }
        for (l, first) in [(0, true), (last, false)] {
            // One flow of air for the whole face, by its mean warmth.
            let sum: f64 = (0..n).map(|i| g.full[i] * over[l * n + i]).sum();
            let mean = (sum / g.full.iter().sum::<f64>()).max(1.0);
            let c = match (ask.upright, first) {
                (true, _) => 1.42,
                (false, true) => 1.32,
                (false, false) => 0.59,
            };
            let moved = c * (mean / long).powf(0.25);
            for i in 0..n {
                let (t, a) = (ask.air + 273.15 + over[l * n + i], ask.air + 273.15);
                let glow = GLOWS * SIGMA * (t * t + a * a) * (t + a);
                net.air[l * n + i] = area * g.full[i] * ask.film.unwrap_or(moved + glow);
            }
        }
        let before = over.clone();
        net.solve(&heat, &mut over, stop)?;
        let most = before.iter().zip(&over).map(|(a, b)| (a - b).abs());
        let most = most.fold(0.0, f64::max);
        if !over.iter().all(|v| v.is_finite()) {
            return Err("The temperatures did not settle.".into());
        }
        if most < 0.01 {
            settled = true;
            break;
        }
    }
    if !settled {
        return Err("The temperatures did not settle. Is the heat of a part far too high?".into());
    }
    let mut r = Report {
        air: ask.air,
        watts,
        out: net.air.iter().zip(&over).map(|(g, t)| g * t).sum(),
        nx: g.nx,
        ny: g.ny,
        cell: g.cell,
        lo: g.lo,
        hottest: ask.air,
        ..Report::default()
    };
    let face = |l: usize| -> Vec<Option<f32>> {
        (0..n)
            .map(|i| {
                (g.full[i] > 0.0)
                    .then(|| ((ask.air + over[l * n + i]) * 100.0).round() as f32 / 100.0)
            })
            .collect()
    };
    (r.front, r.back) = (face(0), face(last));
    for (at, t) in over.iter().enumerate().filter(|(i, _)| g.full[i % n] > 0.0) {
        if ask.air + t > r.hottest {
            r.hottest = ask.air + t;
            let i = at % n;
            r.hottest_at = [
                g.lo[0] + ((i % g.nx) as f64 + 0.5) * g.cell,
                g.lo[1] + ((i / g.nx) as f64 + 0.5) * g.cell,
            ];
        }
    }
    parts(d, ask, &feet, &over, &mut r);
    says(d, ask, &left_out, &mut r);
    Ok(r)
}

fn parts(d: &Design, ask: &Ask, feet: &[(u32, Vec<(usize, f64)>)], over: &[f64], r: &mut Report) {
    for (id, under) in feet {
        let Some(p) = d.parts.iter().find(|p| p.id == *id) else {
            continue;
        };
        let get = |k: &str| p.fields.get(k).and_then(|s| amount(s));
        let w = ask.watts.get(id).copied().unwrap_or(0.0);
        let board = ask.air + under.iter().map(|(i, by)| over[*i] * by).sum::<f64>();
        let by_board = get("theta_jb").map(|t| (board + t * w, "from the board under it"));
        // Measured alone on the maker's test board: never cooler than the board here.
        let by_air = get("theta_ja").map(|t| {
            (
                (ask.air + t * w).max(board),
                "from the maker's test board, not this one",
            )
        });
        let inner = by_board.or(by_air);
        let limit = get("max_temp");
        let known = inner.map_or(board, |i| i.0);
        let at = p.place.as_ref().map(|q| q.at);
        let mut find = |bad: bool, rule: &str, says: String| {
            r.findings.push(Finding {
                bad,
                rule: rule.into(),
                says,
                parts: vec![*id],
                at,
                ..Finding::default()
            });
        };
        let name = named(p);
        if let Some(most) = get("power").filter(|m| w > *m * 1.0001) {
            find(
                true,
                "power",
                format!(
                    "{name} gives off {} but is made for {}. Take a larger one, or share the heat between two.",
                    watt(w),
                    watt(most)
                ),
            );
        }
        if let Some(l) = limit {
            let is = if inner.is_some() {
                "inside"
            } else {
                "at its pads"
            };
            if known > l {
                find(
                    true,
                    "hot",
                    format!(
                        "{name} gets to about {known:.0} °C {is}; it may be {l:.0} °C at most. Give it more copper, more vias or less to do."
                    ),
                );
            } else if known > l - 15.0 {
                find(
                    false,
                    "hot",
                    format!(
                        "{name} gets to about {known:.0} °C {is}, close to its limit of {l:.0} °C. The air's part in this is easily out by a third, so leave more room."
                    ),
                );
            }
        }
        r.parts.push(Warm {
            part: *id,
            name,
            watts: w,
            board,
            inside: inner.map(|i| i.0),
            how: inner.map_or("", |i| i.1).into(),
            limit,
        });
    }
    let top = |w: &Warm| w.inside.unwrap_or(w.board);
    r.parts.sort_by(|a, b| top(b).total_cmp(&top(a)));
}
fn watt(w: f64) -> String {
    if w < 1.0 {
        format!("{} mW", crate::script::short((w * 1e4).round() / 10.0))
    } else {
        format!("{} W", crate::script::short((w * 100.0).round() / 100.0))
    }
}

fn says(d: &Design, ask: &Ask, left_out: &[String], r: &mut Report) {
    if r.hottest > BOARD_MAX {
        r.findings.push(Finding {
            bad: true,
            rule: "board".into(),
            says: format!("The board gets to about {:.0} °C. Ordinary FR-4 is made for {BOARD_MAX:.0} °C in long use.", r.hottest),
            at: Some(r.hottest_at),
            ..Finding::default()
        });
    }
    r.findings.sort_by_key(|f| !f.bad);
    if r.watts == 0.0 {
        r.notes.push("No part says how much heat it gives off, so all is as warm as the air. Fill in the heat of the parts that get warm, or run the circuit first.".into());
    }
    if !left_out.is_empty() {
        r.notes.push(format!(
            "{} has no pads on the board, so its heat is left out.",
            left_out.join(", ")
        ));
    }
    let bare = (r.parts.iter())
        .filter(|w| w.watts >= 0.1 && w.inside.is_none())
        .map(|w| w.name.clone())
        .collect::<Vec<_>>();
    if !bare.is_empty() {
        r.notes.push(format!("Not known how much warmer {} gets inside than the board under it. Fill in theta_jb from the data sheet.", bare.join(", ")));
    }
    if !d.board.zones.is_empty() {
        r.notes.push(
            "Filled areas count as copper over their whole outline but for the gaps to other nets."
                .into(),
        );
    }
    if ask.film.is_none() {
        r.notes.push("The air is still and free to move round the board. In a closed case it warms up: set the air to what it is inside, not to that of the room.".into());
    }
    r.notes.push("All heat goes into the board through the pads. What parts give off from their own tops, heat sinks, and heat that tracks make themselves are not in it. Nor are screws and cables that lead heat away. Expect it to be right within a quarter or so of the rise, not to the degree.".into());
}
