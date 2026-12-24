//! The flow through the cells: second order in space, implicit in time on
//! the way to a steady flow, or explicit where the flow in time is wanted.
use super::air::{Air, Kept, R, State, speed2};
use super::cut::Kind;
use super::flux::{Feed, change, hllc, outlet, through};
use super::grid::{Edge, Grid};
use super::turb::Skin;
use rayon::prelude::*;

type P = [f64; 3];

/// Cells handed to a thread at a time. The implicit sweeps depend on it, so
/// it is fixed: a run gives the same answer on every computer.
const BLOCK: usize = 2048;
/// Most directions searched per implicit step, and how far the linear system
/// is to be solved.
const SEARCH: usize = 10;
const CLOSE: f64 = 0.1;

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
    /// Work going into the gas, W, and force on it, N.
    pub power: f64,
    pub force: P,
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

/// What went through the edges, summed over steps.
#[derive(Default)]
pub struct Tally {
    out: Vec<Kept>,
    drag: Vec<P>,
    count: f64,
}

/// The linear system is only solved to a tenth, so half the digits do.
type Low = [f32; 5];

/// What it takes to follow a small change of a cell's state into its flux.
struct Linear {
    rho: f32,
    sound: f32,
    u: [f32; 3],
    /// Total enthalpy per mass.
    heat: f32,
    /// Change of pressure with density and with energy.
    by_rho: f32,
    by_energy: f32,
}

impl Linear {
    fn of(air: &Air, s: &State) -> Linear {
        let ke = 0.5 * speed2(s.u);
        let e = air.e(s.t);
        let k = R / air.cv(s.t);
        Linear {
            rho: s.rho as f32,
            sound: air.sound(s.t) as f32,
            u: s.u.map(|v| v as f32),
            heat: (e + ke + s.p / s.rho) as f32,
            by_rho: (R * s.t + k * (ke - e)) as f32,
            by_energy: k as f32,
        }
    }

    /// The same as `flux::change`.
    #[inline(always)]
    fn change(&self, d: &Low, axis: usize) -> Low {
        let u = &self.u;
        let un = u[axis];
        let dp =
            self.by_rho * d[0] + self.by_energy * (d[4] - u[0] * d[1] - u[1] * d[2] - u[2] * d[3]);
        // Density times the change of the speed through the face.
        let m = d[1 + axis] - un * d[0];
        let mut f = [
            d[1 + axis],
            d[1] * un + u[0] * m,
            d[2] * un + u[1] * m,
            d[3] * un + u[2] * m,
            (d[4] + dp) * un + self.heat * m,
        ];
        f[1 + axis] += dp;
        f
    }
}

impl Case {
    /// What leaves through an edge when the gas there is in state `s`,
    /// friction apart.
    fn edge(&self, e: &Edge, s: &State) -> Kept {
        let air = &self.air;
        let size = dot(e.area, e.area).sqrt();
        let unit = e.area.map(|v| v / size.max(1e-300));
        match e.kind {
            Kind::Wall => [0.0, s.p * e.area[0], s.p * e.area[1], s.p * e.area[2], 0.0],
            Kind::Far => {
                let axis = (0..3).find(|k| e.area[*k] != 0.0).unwrap_or(0);
                let a = e.area[axis];
                if a > 0.0 {
                    hllc(air, s, &self.far, axis, 0.0).map(|v| v * a)
                } else {
                    hllc(air, &self.far, s, axis, 0.0).map(|v| v * a)
                }
            }
            Kind::Inlet => through(air, &self.feed.state(air, s, unit.map(|v| -v)), e.area),
            Kind::Outlet => through(air, &outlet(air, s, unit, self.outlet_p), e.area),
        }
    }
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
                *out = me.case.edge(e, &s);
                if let (Kind::Wall, Some(skin)) = (e.kind, &me.skin) {
                    for k in 0..3 {
                        out[1 + k] += skin.drag[n][k];
                    }
                }
                let size = dot(e.area, e.area).sqrt();
                let unit = e.area.map(|v| v / size.max(1e-300));
                let s = &me.now[i];
                *wave = (dot(s.u, unit).abs() + air.sound(s.t)) * size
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
            d.force = [0.0; 3];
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
                    let f = (push * d.axis[k] + turn * s.turn[k]) * s.volume;
                    q[1 + k] += f;
                    d.force[k] += f;
                }
                q[4] += power * s.volume;
                d.power += power * s.volume;
            }
        }
    }

    /// Solves the linear system of an implicit step, whose diagonal is one
    /// over `diagonal`: by GMRES (Saad and Schultz) with a sweep forwards and
    /// one backwards over the cells as the preconditioner. The sweeps alone
    /// take hundreds of steps to push a slow stream through a long duct.
    fn solve(&self, diagonal: &[f64]) -> Vec<Low> {
        let (g, air) = (self.g, &self.case.air);
        let diagonal: Vec<f32> = diagonal.iter().map(|d| *d as f32).collect();
        let near: Vec<Linear> = self
            .now
            .par_iter()
            .with_min_len(1024)
            .map(|s| Linear::of(air, s))
            .collect();
        // Half of each face's area and of its wave.
        let half: Vec<[f32; 2]> = g
            .faces
            .par_iter()
            .zip(&self.wave)
            .with_min_len(1024)
            .map(|(f, w)| [(0.5 * f.area) as f32, (0.5 * w) as f32])
            .collect();
        // How the flux through each edge follows the cell, less the half of
        // the plain flux that the faces around the cell leave over.
        let ends: Vec<[Low; 5]> = g
            .edges
            .par_iter()
            .with_min_len(256)
            .map(|e| {
                let i = e.cell as usize;
                let (k, s) = (&self.kept[i], &self.now[i]);
                let c = air.sound(s.t);
                let base = self.case.edge(e, s);
                std::array::from_fn(|v| {
                    let d = 1e-5 * s.rho * [1.0, c, c, c, c * c][v];
                    let mut moved = *k;
                    moved[v] += d;
                    let f = self.case.edge(e, &air.read(&moved));
                    let mut one = [0.0; 5];
                    one[v] = 1.0;
                    let mut row: Kept = std::array::from_fn(|n| (f[n] - base[n]) / d);
                    for axis in 0..3 {
                        if e.area[axis] != 0.0 {
                            let c = change(air, s, &one, axis);
                            for n in 0..5 {
                                row[n] -= 0.5 * e.area[axis] * c[n];
                            }
                        }
                    }
                    row.map(|v| v as f32)
                })
            })
            .collect();
        // What the neighbours' changes take from a cell.
        #[inline(always)]
        fn from(
            g: &Grid,
            near: &[Linear],
            half: &[[f32; 2]],
            i: usize,
            of: impl Fn(usize) -> Low,
        ) -> Low {
            let mut r = [0.0; 5];
            for (j, f, sign) in around(g, i) {
                let d = of(j);
                let c = near[j].change(&d, g.faces[f].axis as usize);
                let [a, w] = half[f];
                let a = a * sign as f32;
                for k in 0..5 {
                    r[k] += a * c[k] - w * d[k];
                }
            }
            r
        }
        let sweep = |r: &[Low]| -> Vec<Low> {
            let mut x = vec![[0.0; 5]; r.len()];
            for pass in 0..2 {
                let old = if pass == 0 { Vec::new() } else { x.clone() };
                x.par_chunks_mut(BLOCK).enumerate().for_each(|(b, mine)| {
                    let start = b * BLOCK;
                    let len = mine.len();
                    for n in 0..len {
                        let n = if pass == 0 { n } else { len - 1 - n };
                        let i = start + n;
                        let take = from(g, &near, &half, i, |j| {
                            if j >= start && j < start + len {
                                mine[j - start]
                            } else if pass == 0 {
                                [0.0; 5]
                            } else {
                                old[j]
                            }
                        });
                        mine[n] = std::array::from_fn(|k| (r[i][k] - take[k]) * diagonal[i]);
                    }
                });
            }
            x
        };
        // Every cell's row is measured in its own density and sound speed.
        let unit = |i: usize| -> Low {
            let (rho, c) = (near[i].rho, near[i].sound);
            [rho, rho * c, rho * c, rho * c, rho * c * c].map(|v| v / diagonal[i])
        };
        let scaled = |v: &[Low]| -> Vec<Low> {
            v.par_iter()
                .enumerate()
                .with_min_len(512)
                .map(|(i, v)| {
                    let u = unit(i);
                    std::array::from_fn(|k| v[k] * u[k])
                })
                .collect()
        };
        let matrix = |x: &[Low]| -> Vec<Low> {
            (0..x.len())
                .into_par_iter()
                .with_min_len(512)
                .map(|i| {
                    let mut r = from(g, &near, &half, i, |j| x[j]);
                    for k in 0..5 {
                        r[k] += x[i][k] / diagonal[i];
                    }
                    for e in g.edge_first[i]..g.edge_first[i + 1] {
                        // The edge's own flux stands in for the wave speed
                        // that the diagonal has for it.
                        let stiff = self.skin.as_ref().map_or(0.0, |s| s.stiff[e as usize]);
                        let less = (0.5 * (self.edge_wave[e as usize] - stiff)) as f32;
                        for k in 0..5 {
                            r[k] -= less * x[i][k];
                        }
                        for (v, row) in ends[e as usize].iter().enumerate() {
                            for k in 0..5 {
                                r[k] += row[k] * x[i][v];
                            }
                        }
                    }
                    let u = unit(i);
                    std::array::from_fn(|k| r[k] / u[k])
                })
                .collect()
        };

        let right: Vec<Low> = self
            .gain
            .par_iter()
            .enumerate()
            .with_min_len(1024)
            .map(|(i, v)| {
                let u = unit(i);
                std::array::from_fn(|k| (v[k] / u[k] as f64) as f32)
            })
            .collect();
        let size = total(&right, |v| v.iter().map(|x| (x * x) as f64).sum()).sqrt();
        if size < 1e-300 {
            return vec![[0.0; 5]; right.len()];
        }
        let mut basis = vec![right];
        shrink(&mut basis[0], 1.0 / size as f32);
        // The least-squares problem, kept triangular by plane rotations.
        let mut upper: Vec<Vec<f64>> = Vec::new();
        let mut turns: Vec<(f64, f64)> = Vec::new();
        let mut rest = vec![size];
        for n in 0..SEARCH {
            let mut w = matrix(&sweep(&scaled(&basis[n])));
            let mut h = Vec::with_capacity(n + 2);
            for b in &basis {
                let along = w
                    .par_chunks(BLOCK)
                    .zip(b.par_chunks(BLOCK))
                    .map(|(w, b)| {
                        let mut s = 0.0;
                        for (w, b) in w.iter().zip(b) {
                            for k in 0..5 {
                                s += (w[k] * b[k]) as f64;
                            }
                        }
                        s
                    })
                    .collect::<Vec<f64>>()
                    .iter()
                    .sum::<f64>();
                let part = along as f32;
                w.par_iter_mut()
                    .zip(b)
                    .with_min_len(1024)
                    .for_each(|(w, b)| {
                        for k in 0..5 {
                            w[k] -= part * b[k];
                        }
                    });
                h.push(along);
            }
            let long = total(&w, |v| v.iter().map(|x| (x * x) as f64).sum()).sqrt();
            for (k, (c, s)) in turns.iter().enumerate() {
                (h[k], h[k + 1]) = {
                    let (a, b) = (h[k], h.get(k + 1).copied().unwrap_or(0.0));
                    (c * a + s * b, c * b - s * a)
                };
            }
            let r = h[n].hypot(long).max(1e-300);
            let (c, s) = (h[n] / r, long / r);
            h[n] = r;
            turns.push((c, s));
            upper.push(h);
            let last = rest[n];
            rest[n] = c * last;
            rest.push(-s * last);
            if rest[n + 1].abs() < CLOSE * size || long < 1e-300 {
                break;
            }
            shrink(&mut w, 1.0 / long as f32);
            basis.push(w);
        }
        let n = upper.len();
        let mut y = rest;
        for i in (0..n).rev() {
            for j in i + 1..n {
                y[i] -= upper[j][i] * y[j];
            }
            y[i] /= upper[i][i];
        }
        let y: Vec<f32> = y.iter().map(|v| *v as f32).collect();
        let sum: Vec<Low> = (0..g.len())
            .into_par_iter()
            .with_min_len(1024)
            .map(|i| std::array::from_fn(|k| (0..n).map(|j| y[j] * basis[j][i][k]).sum()))
            .collect();
        sweep(&scaled(&sum))
    }

    /// One implicit step towards the steady flow, each cell at its own pace.
    /// Returns the sum of what the cells still gain in mass, kg/s.
    pub fn towards_steady(&mut self, cfl: f64) -> f64 {
        self.refresh();
        let g = self.g;
        let me = &*self;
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
        let step = me.solve(&diagonal);
        let still = total(&me.gain, |g| g[0].abs());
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
                    let new: Kept = std::array::from_fn(|i| k[i] + part * d[i] as f64);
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

    /// Adds what goes through the edges to a running sum.
    pub fn tally(&self, sum: &mut Tally) {
        if sum.count == 0.0 {
            sum.out = vec![[0.0; 5]; self.out.len()];
            sum.drag = vec![[0.0; 3]; self.out.len()];
        }
        for (s, o) in sum.out.iter_mut().zip(&self.out) {
            for k in 0..5 {
                s[k] += o[k];
            }
        }
        if let Some(skin) = &self.skin {
            for (s, d) in sum.drag.iter_mut().zip(&skin.drag) {
                for k in 0..3 {
                    s[k] += d[k];
                }
            }
        }
        sum.count += 1.0;
    }

    /// Puts the means of a tally in the place of the last step's values.
    pub fn settle_for(&mut self, sum: &Tally) {
        self.out = sum.out.iter().map(|o| o.map(|v| v / sum.count)).collect();
        if let Some(skin) = &mut self.skin {
            skin.drag = sum.drag.iter().map(|d| d.map(|v| v / sum.count)).collect();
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

fn shrink(v: &mut [Low], by: f32) {
    v.par_iter_mut()
        .with_min_len(1024)
        .for_each(|v| *v = v.map(|x| x * by));
}

/// A sum over cells that comes out the same however the work is shared.
fn total<const N: usize, T: Sync>(v: &[[T; N]], of: impl Fn(&[T; N]) -> f64 + Sync) -> f64 {
    v.par_chunks(BLOCK)
        .map(|c| c.iter().map(&of).sum::<f64>())
        .collect::<Vec<f64>>()
        .iter()
        .sum()
}
