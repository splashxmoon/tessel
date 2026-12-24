//! Friction: viscous stresses, the Spalart-Allmaras model of turbulence and
//! what the wall takes from the gas.
//!
//! The cells are cubes, so close to a wall they are seldom thin enough for a
//! boundary layer. The stress at the wall is therefore read from the speed a
//! cell and a half away from it, by Spalding's law of the wall for turbulent
//! flow (with van Driest's stretching for fast gas) or by the straight line
//! it starts with for laminar flow.
use super::air::{Air, Kept, R, State};
use super::cut::Kind;
use super::grid::{Face, Grid};
use super::solve::{Solver, around};
use rayon::prelude::*;

type P = [f64; 3];

const PRANDTL: f64 = 0.72;
const PRANDTL_T: f64 = 0.9;
const KAPPA: f64 = 0.41;
/// Constants of Spalart and Allmaras.
const CB1: f64 = 0.1355;
const CB2: f64 = 0.622;
const SIGMA: f64 = 2.0 / 3.0;
const CW1: f64 = CB1 / (KAPPA * KAPPA) + (1.0 + CB2) / SIGMA;
const CV1_3: f64 = 357.911;

/// Where the law of the wall is fed from.
struct Probe {
    edge: u32,
    cell: u32,
    at: P,
    out: P,
    height: f64,
}

pub struct Skin {
    pub turbulent: bool,
    /// The model's working viscosity, m2/s, and the eddy viscosity, Pa s.
    working: Vec<f64>,
    pub eddy: Vec<f64>,
    far: f64,
    /// Distance to the nearest wall.
    pub distance: Vec<f64>,
    probes: Vec<Probe>,
    /// For each edge of the grid: the pull on the wall as a force, how stiff
    /// it is, and the height of the probe in wall units.
    pub drag: Vec<P>,
    pub stiff: Vec<f64>,
    pub y_plus: Vec<f64>,
    /// Cells at a wall, where the working viscosity follows from the wall.
    fixed: Vec<f64>,
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Friction speed for a speed `u` at height `y`, by Spalding's law.
fn friction_speed(u: f64, y: f64, nu: f64) -> f64 {
    const B: f64 = 5.0;
    let e = (-KAPPA * B).exp();
    let re = u * y / nu;
    // u+ times y+ is known; both grow with u+.
    let (mut lo, mut hi) = (0.0, re.sqrt().min(60.0) + 1e-12);
    for _ in 0..45 {
        let p = 0.5 * (lo + hi);
        let k = KAPPA * p;
        let y = p + e * (k.exp() - 1.0 - k - k * k / 2.0 - k * k * k / 6.0);
        if p * y < re {
            lo = p;
        } else {
            hi = p;
        }
    }
    if lo > 0.0 { u / lo } else { 0.0 }
}

impl Skin {
    pub fn new(g: &Grid, far: &State, turbulent: bool) -> Skin {
        let n = g.len();
        // The nearest wall spreads from cell to cell.
        let mut near = vec![u32::MAX; n];
        let mut distance = vec![f64::MAX; n];
        let gap = |i: usize, e: u32| -> f64 {
            let e = &g.edges[e as usize];
            let a = dot(e.area, e.area).sqrt().max(1e-300);
            let d: P = std::array::from_fn(|k| e.centre[k] - g.centre[i][k]);
            let up = dot(d, e.area) / a;
            let side = (dot(d, d) - up * up).max(0.0).sqrt() - 0.75 * g.cell;
            up.hypot(side.max(0.0))
        };
        for (n, e) in g.edges.iter().enumerate() {
            let i = e.cell as usize;
            if e.kind == Kind::Wall {
                let d = gap(i, n as u32).max(0.05 * g.cell);
                if d < distance[i] {
                    (distance[i], near[i]) = (d, n as u32);
                }
            }
        }
        for _ in 0..2000 {
            let new: Vec<(f64, u32)> = (0..n)
                .into_par_iter()
                .with_min_len(512)
                .map(|i| {
                    let mut best = (distance[i], near[i]);
                    for (j, _, _) in around(g, i) {
                        if near[j] != u32::MAX && near[j] != near[i] {
                            let d = gap(i, near[j]).max(0.05 * g.cell);
                            if d < best.0 * (1.0 - 1e-9) {
                                best = (d, near[j]);
                            }
                        }
                    }
                    best
                })
                .collect();
            let mut changed = false;
            for (i, (d, e)) in new.into_iter().enumerate() {
                changed |= e != near[i];
                (distance[i], near[i]) = (d, e);
            }
            if !changed {
                break;
            }
        }
        let probes = g
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == Kind::Wall)
            .filter_map(|(n, e)| {
                let a = dot(e.area, e.area).sqrt();
                if a < 1e-9 * g.cell * g.cell {
                    return None;
                }
                let out = e.area.map(|v| v / a);
                // A cell and a half off; nearer in a corner too tight for it.
                let (cell, at, height) = [1.5, 1.0]
                    .into_iter()
                    .find_map(|h| {
                        let at: P = std::array::from_fn(|k| e.centre[k] - out[k] * h * g.cell);
                        let c = g.at(at.map(|v| v / g.cell))?;
                        Some((c, at, h * g.cell))
                    })
                    .unwrap_or_else(|| {
                        let i = e.cell as usize;
                        let d: P = std::array::from_fn(|k| e.centre[k] - g.centre[i][k]);
                        (e.cell, g.centre[i], dot(d, out).max(0.1 * g.cell))
                    });
                Some(Probe {
                    edge: n as u32,
                    cell,
                    at,
                    out,
                    height,
                })
            })
            .collect();
        let nu = Air::viscosity(far.t) / far.rho;
        Skin {
            turbulent,
            working: vec![if turbulent { 3.0 * nu } else { 0.0 }; n],
            eddy: vec![0.0; n],
            far: 3.0 * nu,
            distance,
            probes,
            drag: vec![[0.0; 3]; g.edges.len()],
            stiff: vec![0.0; g.edges.len()],
            y_plus: vec![0.0; g.edges.len()],
            fixed: vec![-1.0; n],
        }
    }

    /// What the walls take, from the flow as it stands.
    pub fn walls(&mut self, s: &Solver) {
        let air = &s.case.air;
        let turbulent = self.turbulent;
        let found: Vec<(P, f64, f64, f64)> = self
            .probes
            .par_iter()
            .map(|p| {
                let w = s.seen(p.cell as usize, p.at);
                let un = dot(w.u, p.out);
                let along: P = std::array::from_fn(|k| w.u[k] - un * p.out[k]);
                let u = dot(along, along).sqrt();
                if u < 1e-9 {
                    return ([0.0; 3], 0.0, 0.0, 0.0);
                }
                let e = &s.g.edges[p.edge as usize];
                let cp = air.cp(w.t);
                // The wall takes no heat, so it is as hot as the gas gets.
                let r = if turbulent { 0.89 } else { 0.85 };
                let hot = w.t + r * u * u / (2.0 * cp);
                let rho = w.p / (R * hot);
                let mu = Air::viscosity(hot);
                let (stress, friction) = if turbulent {
                    let b = (r / (2.0 * cp * hot)).sqrt();
                    let v = (b * u).min(1.0).asin() / b;
                    let f = friction_speed(v, p.height, mu / rho);
                    (rho * f * f, f)
                } else {
                    let t = mu * u / p.height;
                    (t, (t / rho).sqrt())
                };
                let area = dot(e.area, e.area).sqrt();
                let k = stress * area / u;
                (
                    along.map(|v| v * k),
                    2.0 * k / s.now[e.cell as usize].rho,
                    friction * p.height * rho / mu,
                    friction,
                )
            })
            .collect();
        self.fixed.fill(-1.0);
        for (p, (drag, stiff, y_plus, friction)) in self.probes.iter().zip(found) {
            let e = p.edge as usize;
            self.drag[e] = drag;
            self.stiff[e] = stiff;
            self.y_plus[e] = y_plus;
            let i = s.g.edges[e].cell as usize;
            self.fixed[i] = self.fixed[i].max(KAPPA * friction * self.distance[i]);
        }
    }

    /// The viscous flux through a face from `a` to `b`, and the speed it adds
    /// to the waves.
    #[inline]
    pub fn rub(&self, s: &Solver, f: &Face) -> (Kept, f64) {
        let (a, b, axis) = (f.a as usize, f.b as usize, f.axis as usize);
        let (sa, sb) = (&s.now[a], &s.now[b]);
        let (qa, qb) = (super::solve::five(sa), super::solve::five(sb));
        let d: P = std::array::from_fn(|k| s.g.centre[b][k] - s.g.centre[a][k]);
        let far2 = dot(d, d);
        // The mean slope of the two cells, made to agree with their
        // difference along the line that joins them.
        let slope: [P; 5] = std::array::from_fn(|v| {
            let m: P = std::array::from_fn(|k| 0.5 * (s.slope[a][v][k] + s.slope[b][v][k]));
            let miss = (qb[v] - qa[v] - dot(m, d)) / far2;
            std::array::from_fn(|k| m[k] + miss * d[k])
        });
        let t = 0.5 * (sa.t + sb.t);
        let mu = Air::viscosity(t);
        let eddy = 0.5 * (self.eddy[a] + self.eddy[b]);
        let full = mu + eddy;
        let heat = s.case.air.cp(t) * (mu / PRANDTL + eddy / PRANDTL_T);
        let spread = slope[1][0] + slope[2][1] + slope[3][2];
        let mut out = [0.0; 5];
        for k in 0..3 {
            let mut stress = full * (slope[1 + k][axis] + slope[1 + axis][k]);
            if k == axis {
                stress -= 2.0 / 3.0 * full * spread;
            }
            out[1 + k] = stress * f.area;
            out[4] += stress * f.area * 0.5 * (sa.u[k] + sb.u[k]);
        }
        out[4] += heat * slope[4][axis] * f.area;
        let rho = 0.5 * (sa.rho + sb.rho);
        let wide = (4.0 / 3.0 * full).max(1.4 * (mu / PRANDTL + eddy / PRANDTL_T));
        (out, 2.0 * wide / (rho * far2.sqrt()))
    }

    /// One implicit step of the turbulence model.
    pub fn advance(&mut self, s: &Solver, cfl: f64) {
        if !self.turbulent {
            return;
        }
        let g = s.g;
        let me = &*self;
        // Gain and diagonal of each cell, then sweeps over the neighbours.
        let set: Vec<(f64, f64)> = (0..g.len())
            .into_par_iter()
            .with_min_len(512)
            .map(|i| {
                let w = &s.now[i];
                let v = me.working[i];
                let nu = Air::viscosity(w.t) / w.rho;
                let u = &s.slope[i];
                let curl = [u[3][1] - u[2][2], u[1][2] - u[3][0], u[2][0] - u[1][1]];
                let turn = dot(curl, curl).sqrt();
                let x = v / nu;
                let fv1 = x * x * x / (x * x * x + CV1_3);
                let fv2 = 1.0 - x / (1.0 + x * fv1);
                let kd2 = (KAPPA * me.distance[i]).powi(2);
                let rate = (turn + v / kd2 * fv2).max(0.3 * turn).max(1e-12);
                let r = (v / (rate * kd2)).min(10.0);
                let c = r + 0.3 * (r.powi(6) - r);
                let fw = c * (65.0 / (c.powi(6) + 64.0)).powf(1.0 / 6.0);
                let made = CB1 * rate * v;
                let lost = CW1 * fw * (v / me.distance[i]).powi(2);
                let vol = w.rho * g.volume[i];
                let mut gain = vol * (made - lost);
                let mut hold = vol * 2.0 * CW1 * fw * v / me.distance[i].powi(2);
                let mut waves = 0.0;
                for (j, f, sign) in around(g, i) {
                    let into = (-sign * s.flux[f][0]).max(0.0);
                    let k = me.conductance(s, i, j, f);
                    gain += (into + k) * (me.working[j] - v);
                    hold += into + k;
                    waves += g.faces[f].area
                        * (w.u[g.faces[f].axis as usize].abs() + s.case.air.sound(w.t));
                }
                for e in g.edge_first[i]..g.edge_first[i + 1] {
                    let e = e as usize;
                    let into = (-s.out[e][0]).max(0.0);
                    if g.edges[e].kind != Kind::Wall {
                        gain += into * (me.far - v);
                        hold += into;
                    }
                }
                (gain, hold + 0.5 * w.rho * waves / cfl)
            })
            .collect();
        let mut step = vec![0.0; g.len()];
        for _ in 0..4 {
            step = (0..g.len())
                .into_par_iter()
                .with_min_len(512)
                .map(|i| {
                    if me.fixed[i] >= 0.0 {
                        return me.fixed[i] - me.working[i];
                    }
                    let mut r = set[i].0;
                    for (j, f, sign) in around(g, i) {
                        let into = (-sign * s.flux[f][0]).max(0.0);
                        r += (into + me.conductance(s, i, j, f)) * step[j];
                    }
                    r / set[i].1
                })
                .collect();
        }
        self.working
            .par_iter_mut()
            .zip(&mut self.eddy)
            .zip(&step)
            .enumerate()
            .for_each(|(i, ((v, eddy), d))| {
                *v = (*v + d).clamp(0.0, 1e5 * self.far);
                let w = &s.now[i];
                let x = *v * w.rho / Air::viscosity(w.t);
                *eddy = w.rho * *v * x * x * x / (x * x * x + CV1_3);
            });
    }

    /// How readily the working viscosity spreads between two cells. The term
    /// with the square of its slope is folded in by weighting the two sides.
    fn conductance(&self, s: &Solver, i: usize, j: usize, f: usize) -> f64 {
        let g = s.g;
        let d: P = std::array::from_fn(|k| g.centre[j][k] - g.centre[i][k]);
        let (a, b) = (&s.now[i], &s.now[j]);
        let rho = 0.5 * (a.rho + b.rho);
        let nu = Air::viscosity(0.5 * (a.t + b.t)) / rho;
        let mean = nu + 0.5 * (self.working[i] + self.working[j]);
        let own = nu + self.working[i];
        let k = ((1.0 + CB2) * mean - CB2 * own) / SIGMA;
        rho * k.max(0.0) * g.faces[f].area / dot(d, d).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_law_of_the_wall_has_both_its_ends() {
        // Close to the wall u+ = y+; at y+ = 1000 the log law gives 21.85.
        let f = friction_speed(0.01, 1e-3, 1e-5);
        assert!((0.01 / f - 1f64.sqrt()).abs() < 0.01, "{f}");
        let want = 1000f64.ln() / KAPPA + 5.0;
        let f = friction_speed(want, 1000.0, 1.0);
        assert!((f - 1.0).abs() < 0.01, "{f}");
    }
}
