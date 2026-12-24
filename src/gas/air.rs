//! Air as a gas: heat capacity that rises with temperature, and what follows
//! from it.
//!
//! The heat capacity is that of a mixture of nitrogen, oxygen and argon whose
//! molecules store heat in moving, turning and, once hot, vibrating (the
//! harmonic oscillator). No molecule breaks up, so above some 2500 K the real
//! gas takes up more heat than this one.

/// Share of the molecules and vibration temperature in kelvin, per species.
const VIBRATING: [(f64, f64); 2] = [(0.7812, 3393.0), (0.2095, 2273.0)];
/// Heat capacity at constant pressure over R while nothing vibrates.
const COLD: f64 = 3.5 * (0.7812 + 0.2095) + 2.5 * 0.0093;
/// What stretching molecules, uneven vibration and excited electrons add to
/// that per kelvin, fitted to the tables from 300 to 2000 K.
const EXTRA: f64 = 2.3e-5;
pub const R: f64 = 287.05;

/// Table step in kelvin and its end. Energy between two entries is taken as a
/// straight line, which is off by under one part in a million.
const STEP: f64 = 2.0;
const TOP: f64 = 8000.0;

/// The state of the gas at a point: density, velocity, pressure, temperature.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub rho: f64,
    pub u: [f64; 3],
    pub p: f64,
    pub t: f64,
}

/// What a cell keeps: density, momentum along x, y, z and energy, per volume.
pub type Kept = [f64; 5];

pub struct Air {
    /// Constant ratio of heat capacities, if one was asked for.
    gamma: Option<f64>,
    /// Internal energy at each table step.
    energy: Vec<f64>,
}

impl Air {
    pub fn new(gamma: Option<f64>) -> Air {
        let mut a = Air {
            gamma,
            energy: Vec::new(),
        };
        a.energy = (0..=(TOP / STEP) as usize + 1)
            .map(|i| a.exact_energy(i as f64 * STEP))
            .collect();
        a
    }

    fn exact_energy(&self, t: f64) -> f64 {
        if let Some(g) = self.gamma {
            return R * t / (g - 1.0);
        }
        let mut e = (COLD - 1.0) * t + 0.5 * EXTRA * t * t;
        if t > 1.0 {
            for (x, th) in VIBRATING {
                e += x * th / ((th / t).exp() - 1.0);
            }
        }
        R * e
    }

    /// Internal energy in J/kg at temperature `t`.
    #[inline]
    pub fn e(&self, t: f64) -> f64 {
        let s = (t / STEP).clamp(0.0, TOP / STEP);
        let i = s as usize;
        let (a, b) = (self.energy[i], self.energy[i + 1]);
        a + (b - a) * (t / STEP - i as f64)
    }

    /// Heat capacity at constant volume.
    #[inline]
    pub fn cv(&self, t: f64) -> f64 {
        let i = (t / STEP).clamp(0.0, TOP / STEP) as usize;
        (self.energy[i + 1] - self.energy[i]) / STEP
    }

    pub fn cp(&self, t: f64) -> f64 {
        self.cv(t) + R
    }

    #[inline]
    pub fn gamma(&self, t: f64) -> f64 {
        1.0 + R / self.cv(t)
    }

    /// Enthalpy in J/kg.
    #[inline]
    pub fn h(&self, t: f64) -> f64 {
        self.e(t) + R * t
    }

    #[inline]
    pub fn sound(&self, t: f64) -> f64 {
        (self.gamma(t) * R * t).sqrt()
    }

    /// Temperature at internal energy `e`. `COLD` bounds it from above, and a
    /// step or two along the table does the rest.
    #[inline]
    pub fn t_of_e(&self, e: f64) -> f64 {
        let cold = self.energy[1] / STEP;
        let last = self.energy.len() - 2;
        let mut i = ((e / cold / STEP).max(0.0) as usize).min(last);
        // Newton on the table: energy is convex in temperature, so this walks
        // down to the right entry without overshooting it by much.
        for _ in 0..50 {
            let slope = self.energy[i + 1] - self.energy[i];
            let s = i as f64 + (e - self.energy[i]) / slope;
            let j = (s.max(0.0) as usize).min(last);
            if j == i {
                return s * STEP;
            }
            i = j;
        }
        i as f64 * STEP
    }

    pub fn t_of_h(&self, h: f64) -> f64 {
        let mut t = h / self.cp(300.0);
        for _ in 0..30 {
            let d = (h - self.h(t)) / self.cp(t);
            t += d;
            if d.abs() < 1e-9 * t.abs() {
                break;
            }
        }
        t
    }

    /// The part of the entropy that depends on temperature, over R: pressure
    /// goes as its exponential when nothing is lost.
    pub fn phi(&self, t: f64) -> f64 {
        if let Some(g) = self.gamma {
            return g / (g - 1.0) * t.ln();
        }
        let mut s = COLD * t.ln() + EXTRA * t;
        for (x, th) in VIBRATING {
            let a = th / t;
            if a < 500.0 {
                s += x * (a / (a.exp() - 1.0) - (1.0 - (-a).exp()).ln());
            }
        }
        s
    }

    /// The temperature reached from `t` when the pressure changes by the
    /// factor `ratio` without loss.
    pub fn t_after(&self, t: f64, ratio: f64) -> f64 {
        let want = self.phi(t) + ratio.ln();
        let mut x = t * ratio.powf(R / self.cp(t));
        for _ in 0..40 {
            let d = (want - self.phi(x)) * R * x / self.cp(x);
            x = (x + d).max(0.2 * x);
            if d.abs() < 1e-10 * x {
                break;
            }
        }
        x
    }

    pub fn total_t(&self, s: &State) -> f64 {
        self.t_of_h(self.h(s.t) + 0.5 * speed2(s.u))
    }

    /// Pressure after stopping the gas without loss.
    pub fn total_p(&self, s: &State) -> f64 {
        s.p * (self.phi(self.total_t(s)) - self.phi(s.t)).exp()
    }

    pub fn mach(&self, s: &State) -> f64 {
        speed2(s.u).sqrt() / self.sound(s.t)
    }

    pub fn state(&self, p: f64, t: f64, u: [f64; 3]) -> State {
        State {
            rho: p / (R * t),
            u,
            p,
            t,
        }
    }

    #[inline]
    pub fn keep(&self, s: &State) -> Kept {
        [
            s.rho,
            s.rho * s.u[0],
            s.rho * s.u[1],
            s.rho * s.u[2],
            s.rho * (self.e(s.t) + 0.5 * speed2(s.u)),
        ]
    }

    #[inline]
    pub fn read(&self, k: &Kept) -> State {
        let i = 1.0 / k[0];
        let u = [k[1] * i, k[2] * i, k[3] * i];
        let t = self.t_of_e(k[4] * i - 0.5 * speed2(u));
        State {
            rho: k[0],
            u,
            p: k[0] * R * t,
            t,
        }
    }

    /// Sutherland's law for the viscosity of air, Pa s.
    pub fn viscosity(t: f64) -> f64 {
        1.716e-5 * (t / 273.15).powf(1.5) * (273.15 + 110.4) / (t + 110.4)
    }
}

#[inline]
pub fn speed2(u: [f64; 3]) -> f64 {
    u[0] * u[0] + u[1] * u[1] + u[2] * u[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_heats_as_in_the_tables() {
        let a = Air::new(None);
        // Heat capacity of dry air at low pressure, J/kg K, from the ideal-gas
        // tables of Keenan and Kaye (as in Cengel, table A-2b).
        for (t, cp) in [(300.0, 1005.0), (600.0, 1051.0), (1000.0, 1142.0)] {
            assert!((a.cp(t) / cp - 1.0).abs() < 0.003, "{t}: {}", a.cp(t));
        }
        for t in [80.0, 301.3, 999.9, 2500.0, 6000.0] {
            assert!((a.t_of_e(a.e(t)) - t).abs() < 1e-6);
            assert!((a.t_of_h(a.h(t)) - t).abs() < 1e-6);
            assert!((a.t_after(a.t_after(t, 3.0), 1.0 / 3.0) - t).abs() < 1e-5);
        }
        let g = Air::new(Some(1.4));
        let s = g.state(1e5, 300.0, [2.0 * g.sound(300.0), 0.0, 0.0]);
        assert!((g.total_p(&s) / 1e5 - 1.8f64.powf(3.5)).abs() < 1e-6);
        assert!((g.total_t(&s) / 300.0 - 1.8).abs() < 1e-9);
    }
}
