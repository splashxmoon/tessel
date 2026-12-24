//! The flow through the cells: second order in space, implicit in time on
//! the way to a steady flow, or explicit where the flow in time is wanted.
use super::air::{Air, Kept, State, speed2};
use super::cut::Kind;
use super::flux::{Feed, change, hllc, outlet, through};
use super::grid::Grid;
use super::turb::Skin;
use rayon::prelude::*;

type P = [f64; 3];

/// Cells handed to a thread at a time. The implicit sweeps depend on it, so
/// it is fixed: a run gives the same answer on every computer.
const BLOCK: usize = 2048;
/// Sweeps over the cells per implicit step, forwards and backwards in turn.
const SWEEPS: usize = 4;

/// A cell's share in a marked region.
pub struct Share {
    pub cell: u32,
    /// The part of the cell inside, m3.
    pub volume: f64,
    /// The way the disc turns there.
    pub turn: P,
    /// Speed added there over that asked for: less near the axis.
    pub swirl: f64,
}

/// A fan, compressor or turbine as a disc that pushes, turns and works on
/// the gas going through it.
pub struct Actuator {
    pub shares: Vec<Share>,
    pub axis: P,
    pub length: f64,
    pub pressure_ratio: Option<f64>,
    pub pressure: Option<f64>,
    pub work: f64,
    pub efficiency: f64,
    pub swirl: f64,
    /// Cells just ahead of the disc.
    pub ahead: Vec<u32>,
    /// Work going into the gas, W.
    pub power: f64,
}

/// Heat put in evenly over a region.
pub struct Burner {
    pub shares: Vec<Share>,
    pub power: f64,
}

pub struct Case {
    pub air: Air,
    pub far: State,
    pub feed: Feed,
    pub outlet_p: f64,
    pub discs: Vec<Actuator>,
    pub burners: Vec<Burner>,
}

pub struct Solver<'a> {
    pub g: &'a Grid,
    pub case: Case,
    pub kept: Vec<Kept>,
    pub now: Vec<State>,
    /// Slopes of pressure, velocity and temperature, before limiting.
    pub slope: Vec<[P; 5]>,
    pub limit: Vec<[f64; 5]>,
    /// What flows through each face, and out through each edge.
    pub flux: Vec<Kept>,
    pub out: Vec<Kept>,
    /// Speed of the fastest wave across each face, times its area.
    wave: Vec<f64>,
    edge_wave: Vec<f64>,
    /// What each cell gains in a second.
    gain: Vec<Kept>,
    source: Vec<Kept>,
    step: Vec<Kept>,
    inverse: Vec<[f64; 6]>,
    pub skin: Option<Skin>,
    /// The largest jump in pressure around each cell.
    jump: Vec<f64>,
    /// Second order on.
    pub sharp: bool,
    /// Holds the limiter and the shock sensor as they are. Both switch back
    /// and forth in a shock that has found its place, and keep it from rest.
    pub frozen: bool,
    /// Share of the common step each cell takes: less where a step had to be
    /// cut short lately, as in the near vacuum behind a sharp edge.
    pace: Vec<f64>,
    /// Cells whose last step had to be cut short.
    pub held: usize,
}

#[inline]
pub fn five(s: &State) -> [f64; 5] {
    [s.p, s.u[0], s.u[1], s.u[2], s.t]
}
#[inline]
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Inverse of a symmetric 3 x 3 matrix given as xx, yy, zz, xy, xz, yz.
fn invert(m: [f64; 6]) -> [f64; 6] {
    // A hair on the diagonal, for a cell with no neighbour along some axis.
    let e = 1e-6 * (m[0] + m[1] + m[2]) + 1e-30;
    let (a, b, c, d, f, g) = (m[0] + e, m[1] + e, m[2] + e, m[3], m[4], m[5]);
    let (x, y, z) = (b * c - g * g, f * g - d * c, d * g - b * f);
    let i = 1.0 / (a * x + d * y + f * z);
    [
        x * i,
        (a * c - f * f) * i,
        (a * b - d * d) * i,
        y * i,
        z * i,
        (d * f - a * g) * i,
    ]
}

/// Venkatakrishnan's limiter: how much of a slope that adds `d` may stay when
/// the neighbours are only `most` away. `e` is a change too small to matter.
#[inline]
fn venkat(d: f64, most: f64, e: f64) -> f64 {
    let (m2, e2) = (most * most, e * e);
    let top = m2 + e2 + 2.0 * d * most;
    top / (m2 + 2.0 * d * d + d * most + e2)
}

impl<'a> Solver<'a> {
    pub fn new(g: &'a Grid, case: Case, start: Vec<State>, skin: Option<Skin>) -> Solver<'a> {
        let n = g.len();
        let inverse = (0..n)
            .into_par_iter()
            .map(|i| {
                let mut m = [0.0; 6];
                for (j, _, _) in around(g, i) {
                    let d: P = std::array::from_fn(|k| g.centre[j][k] - g.centre[i][k]);
                    let w = 1.0 / dot(d, d);
                    for (e, (a, b)) in [(0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2)]
                        .into_iter()
                        .enumerate()
                    {
                        m[e] += w * d[a] * d[b];
                    }
                }
                invert(m)
            })
            .collect();
        Solver {
            g,
            kept: start.iter().map(|s| case.air.keep(s)).collect(),
            now: start,
            case,
            slope: vec![[[0.0; 3]; 5]; n],
            limit: vec![[0.0; 5]; n],
            flux: vec![[0.0; 5]; g.faces.len()],
            out: vec![[0.0; 5]; g.edges.len()],
            wave: vec![0.0; g.faces.len()],
            edge_wave: vec![0.0; g.edges.len()],
            gain: vec![[0.0; 5]; n],
            source: vec![[0.0; 5]; n],
            step: vec![[0.0; 5]; n],
            inverse,
            skin,
            jump: vec![0.0; n],
            sharp: true,
            frozen: false,
            pace: vec![1.0; n],
            held: 0,
        }
    }

    /// The state at point `x` as seen from cell `i`.
    #[inline]
    pub fn seen(&self, i: usize, x: P) -> State {
        let s = &self.now[i];
        if !self.sharp {
            return *s;
        }
        let d: P = std::array::from_fn(|k| x[k] - self.g.centre[i][k]);
        let (g, l) = (&self.slope[i], &self.limit[i]);
        let q = five(s);
        let v: [f64; 5] = std::array::from_fn(|k| q[k] + l[k] * dot(g[k], d));
        // Never near empty, however steep the slope.
        if v[0] < 0.1 * s.p || v[4] < 0.1 * s.t {
            return *s;
        }
        self.case.air.state(v[0], v[4], [v[1], v[2], v[3]])
    }

    fn slopes(&mut self) {
        let (g, now, inverse, jump) = (self.g, &self.now, &self.inverse, &self.jump);
        let (air, frozen) = (&self.case.air, self.frozen);
        self.slope
            .par_iter_mut()
            .zip(&mut self.limit)
            .enumerate()
            .with_min_len(512)
            .for_each(|(i, (slope, limit))| {
                let (c, q) = (g.centre[i], five(&now[i]));
                let mut b = [[0.0; 3]; 5];
                let (mut lo, mut hi) = ([0.0f64; 5], [0.0f64; 5]);
                for (j, _, _) in around(g, i) {
                    let d: P = std::array::from_fn(|k| g.centre[j][k] - c[k]);
                    let w = 1.0 / dot(d, d);
                    let r = five(&now[j]);
                    for v in 0..5 {
                        let e = r[v] - q[v];
                        lo[v] = lo[v].min(e);
                        hi[v] = hi[v].max(e);
                        for k in 0..3 {
                            b[v][k] += w * e * d[k];
                        }
                    }
                }
                let m = &inverse[i];
                for v in 0..5 {
                    let r = b[v];
                    slope[v] = [
                        m[0] * r[0] + m[3] * r[1] + m[4] * r[2],
                        m[3] * r[0] + m[1] * r[1] + m[5] * r[2],
                        m[4] * r[0] + m[5] * r[1] + m[2] * r[2],
                    ];
                }
                if frozen {
                    return;
                }
                let sound = air.sound(now[i].t);
                let small = [q[0], sound, sound, sound, q[4]].map(|v| 0.01 * v);
                let mut l = [1.0f64; 5];
                for (_, f, _) in around(g, i) {
                    let d: P = std::array::from_fn(|k| g.faces[f].centre[k] - c[k]);
                    for v in 0..5 {
                        let e = dot(slope[v], d);
                        if e > 0.0 {
                            l[v] = l[v].min(venkat(e, hi[v], small[v]));
                        } else if e < 0.0 {
                            l[v] = l[v].min(venkat(-e, -lo[v], small[v]));
                        }
                    }
                }
                // Nothing is smooth where the pressure changes by more than
                // itself from one cell to the next.
                let rough = 1.0 / jump[i].max(1.0);
                *limit = l.map(|v| v * rough);
            });
    }

    /// Works out `gain`: what each cell gains per second as things stand.
    fn balance(&mut self) {
        let g = self.g;
        if !self.frozen {
            let now = &self.now;
            self.jump
                .par_iter_mut()
                .enumerate()
                .with_min_len(512)
                .for_each(|(i, jump)| {
                    let p = now[i].p;
                    *jump = around(g, i)
                        .map(|(j, _, _)| {
                            let o = now[j].p;
                            (o - p).abs() / o.min(p)
                        })
                        .fold(0.0, f64::max);
                });
        }
        if self.sharp || self.skin.is_some() {
            self.slopes();
        }
        let mut flux = std::mem::take(&mut self.flux);
        let mut wave = std::mem::take(&mut self.wave);
        let mut out = std::mem::take(&mut self.out);
        let mut edge_wave = std::mem::take(&mut self.edge_wave);
        let me = &*self;
        let air = &me.case.air;
        flux.par_iter_mut()
            .zip(&mut wave)
            .zip(&g.faces)
            .with_min_len(512)
            .for_each(|((flux, wave), f)| {
                let (a, b, axis) = (f.a as usize, f.b as usize, f.axis as usize);
                let shock = ((me.jump[a].max(me.jump[b]) - 0.25) * 2.0).clamp(0.0, 1.0);
                let (l, r) = (me.seen(a, f.centre), me.seen(b, f.centre));
                *flux = hllc(air, &l, &r, axis, shock).map(|v| v * f.area);
                let (sa, sb) = (&me.now[a], &me.now[b]);
                let mut w =
                    (sa.u[axis].abs() + air.sound(sa.t)).max(sb.u[axis].abs() + air.sound(sb.t));
                if let Some(skin) = &me.skin {
                    let (rub, v) = skin.rub(me, f);
                    for k in 0..5 {
                        flux[k] -= rub[k];
                    }
                    w += v;
                }
                *wave = w * f.area;
            });
        out.par_iter_mut()
            .zip(&mut edge_wave)
            .zip(&g.edges)
            .enumerate()
            .with_min_len(256)
            .for_each(|(n, ((out, wave), e))| {
                let i = e.cell as usize;
                let s = me.seen(i, e.centre);
                let size = dot(e.area, e.area).sqrt();
                let unit = e.area.map(|v| v / size.max(1e-300));
                *out = match e.kind {
                    Kind::Wall => {
                        let mut f = [0.0, s.p * e.area[0], s.p * e.area[1], s.p * e.area[2], 0.0];
                        if let Some(skin) = &me.skin {
                            for k in 0..3 {
                                f[1 + k] += skin.drag[n][k];
                            }
                        }
                        f
                    }
                    Kind::Far => {
                        let axis = (0..3).find(|k| e.area[*k] != 0.0).unwrap_or(0);
                        let a = e.area[axis];
                        if a > 0.0 {
                            hllc(air, &s, &me.case.far, axis, 0.0).map(|v| v * a)
                        } else {
                            hllc(air, &me.case.far, &s, axis, 0.0).map(|v| v * a)
                        }
                    }
                    Kind::Inlet => {
                        let b = me.case.feed.state(air, &s, unit.map(|v| -v));
                        through(air, &b, e.area)
                    }
                    Kind::Outlet => through(air, &outlet(air, &s, unit, me.case.outlet_p), e.area),
                };
                let s = &me.now[i];
                // Twice what a face would add: the ends and walls answer
                // to the gas next to them, which the sweeps do not see.
                *wave = 2.0 * (dot(s.u, unit).abs() + air.sound(s.t)) * size
                    + me.skin.as_ref().map_or(0.0, |k| k.stiff[n]);
            });
        let mut gain = std::mem::take(&mut self.gain);
        let me = &*self;
        gain.par_iter_mut()
            .enumerate()
            .with_min_len(512)
            .for_each(|(i, gain)| {
                let mut r = me.source[i];
                for (_, f, sign) in around(g, i) {
                    for k in 0..5 {
                        r[k] -= sign * flux[f][k];
                    }
                }
                for e in g.edge_first[i]..g.edge_first[i + 1] {
                    for k in 0..5 {
                        r[k] -= out[e as usize][k];
                    }
                }
                *gain = r;
            });
        self.gain = gain;
        self.flux = flux;
        self.wave = wave;
        self.out = out;
        self.edge_wave = edge_wave;
    }

    /// What the discs and burners add as things stand.
    fn sources(&mut self) {
        if self.case.discs.is_empty() && self.case.burners.is_empty() {
            return;
        }
        let (now, g) = (&self.now, self.g);
        let Case {
            air,
            discs,
            burners,
            feed,
            ..
        } = &mut self.case;
        for s in discs.iter().flat_map(|d| &d.shares) {
            self.source[s.cell as usize] = [0.0; 5];
        }
        for b in burners.iter() {
            for s in &b.shares {
                self.source[s.cell as usize] = [0.0; 5];
            }
        }
        for b in burners.iter() {
            let whole: f64 = b.shares.iter().map(|s| s.volume).sum();
            for s in &b.shares {
                self.source[s.cell as usize][4] += b.power * s.volume / whole;
            }
        }
        for d in discs {
            if let Some(ratio) = d.pressure_ratio {
                let (mut heat, mut mass) = (0.0, 0.0);
                for i in &d.ahead {
                    let s = &now[*i as usize];
                    let m = s.rho * dot(s.u, d.axis).max(0.0) * g.volume[*i as usize];
                    heat += m * air.total_t(s);
                    mass += m;
                }
                let t = if mass > 0.0 {
                    heat / mass
                } else {
                    feed.total_t
                };
                let e = if ratio > 1.0 {
                    1.0 / d.efficiency
                } else {
                    d.efficiency
                };
                let work = air.h(air.t_after(t, ratio.powf(e))) - air.h(t);
                d.work += 0.1 * (work - d.work);
            }
            d.power = 0.0;
            for s in &d.shares {
                let w = &now[s.cell as usize];
                let un = dot(w.u, d.axis);
                let swirl = d.swirl * s.swirl;
                let turn = w.rho * un.max(0.0) * swirl / d.length;
                let turning = turn * dot(w.u, s.turn);
                let (push, power) = match d.pressure {
                    Some(p) => {
                        let push = p / d.length;
                        let useful = push * un + turning;
                        let e = d.efficiency;
                        (push, if useful > 0.0 { useful / e } else { useful * e })
                    }
                    None => {
                        // The part of the work that is not lost pushes the
                        // gas; what is lost only heats it.
                        let e = if d.work > 0.0 {
                            d.efficiency
                        } else {
                            1.0 / d.efficiency
                        };
                        let work = w.rho * d.work / d.length;
                        (e * work - turning / un.max(1.0), work * un.max(0.0))
                    }
                };
                let q = &mut self.source[s.cell as usize];
                for k in 0..3 {
                    q[1 + k] += (push * d.axis[k] + turn * s.turn[k]) * s.volume;
                }
                q[4] += power * s.volume;
                d.power += power * s.volume;
            }
        }
    }

    /// One implicit step towards the steady flow, each cell at its own pace.
    /// Returns the sum of what the cells still gain in mass, kg/s.
    pub fn towards_steady(&mut self, cfl: f64) -> f64 {
        self.refresh();
        let g = self.g;
        let me = &*self;
        let air = &me.case.air;
        let diagonal: Vec<f64> = (0..g.len())
            .into_par_iter()
            .with_min_len(512)
            .map(|i| {
                let mut s = 0.0;
                for (_, f, _) in around(g, i) {
                    s += me.wave[f];
                }
                for e in g.edge_first[i]..g.edge_first[i + 1] {
                    s += me.edge_wave[e as usize];
                }
                2.0 / (s * (1.0 + 1.0 / (cfl * me.pace[i])))
            })
            .collect();
        let mut step: Vec<Kept> = me
            .gain
            .par_iter()
            .zip(&diagonal)
            .map(|(g, d)| g.map(|v| v * d))
            .collect();
        for pass in 0..SWEEPS {
            let old = step.clone();
            step.par_chunks_mut(BLOCK)
                .enumerate()
                .for_each(|(b, mine)| {
                    let from = b * BLOCK;
                    for n in 0..mine.len() {
                        let n = if pass % 2 == 0 { n } else { mine.len() - 1 - n };
                        let i = from + n;
                        let mut r = me.gain[i];
                        for (j, f, sign) in around(g, i) {
                            let d = if j >= from && j < from + mine.len() {
                                mine[j - from]
                            } else {
                                old[j]
                            };
                            let face = &g.faces[f];
                            let c = change(air, &me.now[j], &d, face.axis as usize);
                            let (a, w) = (0.5 * sign * face.area, 0.5 * me.wave[f]);
                            for k in 0..5 {
                                r[k] -= a * c[k] - w * d[k];
                            }
                        }
                        mine[n] = r.map(|v| v * diagonal[i]);
                    }
                });
        }
        let still = me.gain.par_iter().map(|g| g[0].abs()).sum();
        let air = &self.case.air;
        let held = self
            .kept
            .par_iter_mut()
            .zip(&mut self.now)
            .zip(&step)
            .zip(&mut self.pace)
            .with_min_len(512)
            .map(|(((k, s), d), pace)| {
                // A step that would empty a cell, or more than double what it
                // holds, is taken part of the way.
                let mut part = 1.0;
                for tries in 0..12 {
                    let new: Kept = std::array::from_fn(|i| k[i] + part * d[i]);
                    if new[0] > 0.5 * k[0] && new[0] < 2.0 * k[0] {
                        let e = new[4] / new[0]
                            - 0.5 * speed2([new[1], new[2], new[3]]) / (new[0] * new[0]);
                        if e > 0.0 {
                            let t = air.read(&new);
                            if t.p > 0.5 * s.p && t.p < 2.0 * s.p {
                                *k = new;
                                *s = t;
                                *pace = if tries > 0 {
                                    (0.5 * *pace).max(0.02)
                                } else {
                                    (1.1 * *pace).min(1.0)
                                };
                                return (tries > 0) as usize;
                            }
                        }
                    }
                    part *= 0.5;
                }
                *pace = 0.02;
                1
            })
            .sum();
        self.held = held;
        self.step = step;
        if let Some(mut skin) = self.skin.take() {
            skin.advance(self, cfl);
            self.skin = Some(skin);
        }
        still
    }

    /// Brings slopes, fluxes and walls up to date with the last step.
    pub fn refresh(&mut self) {
        self.sources();
        if let Some(mut skin) = self.skin.take() {
            skin.walls(self);
            self.skin = Some(skin);
        }
        self.balance();
    }

    /// The longest step in time the explicit scheme may take.
    fn courant(&mut self) -> f64 {
        let (g, me) = (self.g, &*self);
        (0..g.len())
            .into_par_iter()
            .map(|i| {
                let mut s = 0.0;
                for (_, f, _) in around(g, i) {
                    s += me.wave[f];
                }
                for e in g.edge_first[i]..g.edge_first[i + 1] {
                    s += me.edge_wave[e as usize];
                }
                2.0 * g.volume[i] / s
            })
            .reduce(|| f64::MAX, f64::min)
    }

    /// One step in time, every cell together, by Heun's method. Returns the
    /// time that went by, at most `most`.
    pub fn in_time(&mut self, cfl: f64, most: f64) -> f64 {
        self.sources();
        self.balance();
        let dt = (cfl * self.courant()).min(most);
        let before = self.kept.clone();
        for stage in 0..2 {
            if stage == 1 {
                self.balance();
            }
            let (air, volume, gain) = (&self.case.air, &self.g.volume, &self.gain);
            self.kept
                .par_iter_mut()
                .zip(&mut self.now)
                .enumerate()
                .with_min_len(512)
                .for_each(|(i, (k, s))| {
                    for v in 0..5 {
                        let on = k[v] + dt / volume[i] * gain[i][v];
                        k[v] = if stage == 0 {
                            on
                        } else {
                            0.5 * (before[i][v] + on)
                        };
                    }
                    *s = air.read(k);
                });
        }
        dt
    }

    pub fn worst(&self) {
        let mut o: Vec<usize> = (0..self.g.len()).collect();
        o.sort_by(|a, b| self.gain[*b][0].abs().total_cmp(&self.gain[*a][0].abs()));
        let all: f64 = self.gain.iter().map(|g| g[0].abs()).sum();
        eprintln!("all {all:.3e}");
        for i in o.into_iter().take(12) {
            let c = self.g.centre[i].map(|v| (v / self.g.cell * 100.0).round() / 100.0);
            eprintln!("{c:?} size {} vol {:.2} gain {:.2e} p {:.0} T {:.0} u {:.0?} limit {:.2?} edges {} faces {}", self.g.size[i] / self.g.cell, self.g.volume[i] / self.g.cell.powi(3), self.gain[i][0], self.now[i].p, self.now[i].t, self.now[i].u, self.limit[i], self.g.edge_first[i + 1] - self.g.edge_first[i], self.g.first[i + 1] - self.g.first[i]);
        }
    }

    pub fn mass(&self) -> f64 {
        self.kept
            .iter()
            .zip(&self.g.volume)
            .map(|(k, v)| k[0] * v)
            .sum()
    }

    /// Flux out through all edges of a kind.
    pub fn leaving(&self, kind: Kind) -> Kept {
        let mut s = [0.0; 5];
        for (e, f) in self.g.edges.iter().zip(&self.out) {
            if e.kind == kind {
                for k in 0..5 {
                    s[k] += f[k];
                }
            }
        }
        s
    }
}

/// The neighbours of a cell: number, face, and +1 where the face looks out of
/// the cell along its axis.
#[inline]
pub fn around(g: &Grid, i: usize) -> impl Iterator<Item = (usize, usize, f64)> + '_ {
    g.around[g.first[i] as usize..g.first[i + 1] as usize]
        .iter()
        .map(move |e| {
            let f = (*e >> 1) as usize;
            let face = &g.faces[f];
            if e & 1 == 0 {
                (face.b as usize, f, 1.0)
            } else {
                (face.a as usize, f, -1.0)
            }
        })
}
