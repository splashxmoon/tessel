//! Air and what burning kerosene in it leaves behind.
//!
//! Heat capacities are the NASA seven-coefficient fits in the GRI-Mech 3.0
//! thermodynamic file (`thermo30.dat`), 200 or 300 K to 3500 K or more. The
//! burnt gas is that of complete burning: no dissociation, which starts to
//! matter above about 2000 K and makes a real flame a little cooler.

use serde::{Deserialize, Serialize};

/// Which heat capacities to use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GasModel {
    /// They rise with temperature and with fuel burnt.
    #[default]
    Real,
    /// Textbook constants: 1005 J/kg K and 1.4 for air, 1148 and 1.333 for
    /// burnt gas, fuel mass left out of the flow. To check hand calculations.
    Textbook,
    /// The ideal cycle's: 1005 J/kg K and 1.4 throughout, heat added without
    /// changing the gas.
    AirStandard,
}

const RU: f64 = 8.314_462;
/// Where sensible heat is counted from, K; heating values are quoted there.
const T_REF: f64 = 298.15;
/// Fuel burnt with every last bit of oxygen, kg per kg of air.
pub const STOICHIOMETRIC: f64 = 0.2314 / O2_PER_FUEL;
/// kg for each kg of CnH2n burnt.
const CO2_PER_FUEL: f64 = 44.0095 / 14.0266;
const H2O_PER_FUEL: f64 = 18.0153 / 14.0266;
const O2_PER_FUEL: f64 = 1.5 * 31.9988 / 14.0266;

struct Species {
    mass: f64,
    /// Below 1000 K, then above: a1 to a5 of the fit. The constants of
    /// enthalpy and entropy cancel in every difference taken here.
    fit: [[f64; 5]; 2],
    /// Step in h/R and s/R at 1000 K between the two fits, from a6 and a7.
    join: [[f64; 2]; 2],
}

/// Nitrogen, oxygen, argon, carbon dioxide, water.
const SPECIES: [Species; 5] = [
    Species {
        mass: 28.0134,
        fit: [
            [
                3.298677,
                1.4082404e-3,
                -3.963222e-6,
                5.641515e-9,
                -2.444854e-12,
            ],
            [
                2.92664,
                1.4879768e-3,
                -5.68476e-7,
                1.0097038e-10,
                -6.753351e-15,
            ],
        ],
        join: [[-1020.8999, 3.950372], [-922.7977, 5.980528]],
    },
    Species {
        mass: 31.9988,
        fit: [
            [
                3.78245636,
                -2.99673416e-3,
                9.84730201e-6,
                -9.68129509e-9,
                3.24372837e-12,
            ],
            [
                3.28253784,
                1.48308754e-3,
                -7.57966669e-7,
                2.09470555e-10,
                -2.16717794e-14,
            ],
        ],
        join: [[-1063.94356, 3.65767573], [-1088.45772, 5.45323129]],
    },
    Species {
        mass: 39.948,
        fit: [[2.5, 0.0, 0.0, 0.0, 0.0], [2.5, 0.0, 0.0, 0.0, 0.0]],
        join: [[-745.375, 4.366], [-745.375, 4.366]],
    },
    Species {
        mass: 44.0095,
        fit: [
            [
                2.35677352,
                8.98459677e-3,
                -7.12356269e-6,
                2.45919022e-9,
                -1.43699548e-13,
            ],
            [
                3.85746029,
                4.41437026e-3,
                -2.21481404e-6,
                5.23490188e-10,
                -4.72084164e-14,
            ],
        ],
        join: [[-48371.9697, 9.90105222], [-48759.166, 2.27163806]],
    },
    Species {
        mass: 18.0153,
        fit: [
            [
                4.19864056,
                -2.0364341e-3,
                6.52040211e-6,
                -5.48797062e-9,
                1.77197817e-12,
            ],
            [
                3.03399249,
                2.17691804e-3,
                -1.64072518e-7,
                -9.7041987e-11,
                1.68200992e-14,
            ],
        ],
        join: [[-30293.7267, -0.849032208], [-30004.2971, 4.9667701]],
    },
];
const AIR: [f64; 5] = [0.7552, 0.2314, 0.0129, 0.0005, 0.0];

/// A gas of fixed make-up.
#[derive(Clone, Copy, Debug)]
pub struct Gas {
    parts: [f64; 5],
    /// cp and R, for the textbook gases.
    fixed: Option<(f64, f64)>,
}

impl Gas {
    /// Air in which `fuel` kg has been burnt for each kg of air.
    pub fn new(model: GasModel, fuel: f64) -> Gas {
        let mut parts = AIR;
        parts[1] = (parts[1] - fuel * O2_PER_FUEL).max(0.0);
        parts[3] += fuel * CO2_PER_FUEL;
        parts[4] += fuel * H2O_PER_FUEL;
        let all: f64 = parts.iter().sum();
        let fixed = match model {
            GasModel::Real => None,
            GasModel::Textbook if fuel > 0.0 => Some((1148.0, 1148.0 / 4.0)),
            _ => Some((1005.0, 1005.0 / 3.5)),
        };
        Gas {
            parts: parts.map(|p| p / all),
            fixed,
        }
    }

    fn sum(&self, f: impl Fn(&Species) -> f64) -> f64 {
        let each = SPECIES.iter().zip(self.parts);
        each.map(|(s, p)| p * RU * 1000.0 / s.mass * f(s)).sum()
    }
    /// J/kg K.
    pub fn r(&self) -> f64 {
        self.fixed.map_or_else(|| self.sum(|_| 1.0), |f| f.1)
    }
    /// J/kg K.
    pub fn cp(&self, t: f64) -> f64 {
        if let Some((cp, _)) = self.fixed {
            return cp;
        }
        self.sum(|s| {
            let a = &s.fit[usize::from(t > 1000.0)];
            a[0] + t * (a[1] + t * (a[2] + t * (a[3] + t * a[4])))
        })
    }
    pub fn gamma(&self, t: f64) -> f64 {
        let cp = self.cp(t);
        cp / (cp - self.r())
    }
    /// Heat held above 298.15 K, J/kg.
    pub fn h(&self, t: f64) -> f64 {
        if let Some((cp, _)) = self.fixed {
            return cp * (t - T_REF);
        }
        let at = |s: &Species, t: f64| {
            let k = usize::from(t > 1000.0);
            let a = &s.fit[k];
            let up = a[2] / 3.0 + t * (a[3] / 4.0 + t * a[4] / 5.0);
            t * (a[0] + t * (a[1] / 2.0 + t * up)) + s.join[k][0]
        };
        self.sum(|s| at(s, t) - at(s, T_REF))
    }
    /// Entropy at one fixed pressure, J/kg K: a change without loss from T1
    /// to T2 has `phi(T2) - phi(T1) = R ln(p2 / p1)`.
    pub fn phi(&self, t: f64) -> f64 {
        if let Some((cp, _)) = self.fixed {
            return cp * t.ln();
        }
        self.sum(|s| {
            let k = usize::from(t > 1000.0);
            let a = &s.fit[k];
            let up = a[2] / 2.0 + t * (a[3] / 3.0 + t * a[4] / 4.0);
            a[0] * t.ln() + t * (a[1] + t * up) + s.join[k][1]
        })
    }
    /// The temperature that holds this much heat.
    pub fn t_of_h(&self, h: f64) -> f64 {
        let mut t: f64 = (T_REF + h / 1100.0).clamp(150.0, 3500.0);
        for _ in 0..40 {
            let d = (self.h(t) - h) / self.cp(t);
            t = (t - d).max(t * 0.3);
            if d.abs() < 1e-9 * t {
                break;
            }
        }
        t
    }
    pub fn t_of_phi(&self, phi: f64, near: f64) -> f64 {
        let mut t = near;
        for _ in 0..60 {
            let d = (self.phi(t) - phi) / self.cp(t);
            t *= (-d).clamp(-0.7, 0.7).exp();
            if d.abs() < 1e-12 {
                break;
            }
        }
        t
    }
    /// Where a change without loss ends up when pressure rises `ratio` times.
    pub fn t_after(&self, t: f64, ratio: f64) -> f64 {
        self.t_of_phi(self.phi(t) + self.r() * ratio.ln(), t)
    }
    pub fn sound(&self, t: f64) -> f64 {
        (self.gamma(t) * self.r() * t).sqrt()
    }
    /// The gas at rest temperature and pressure `t0`, `p0`, moving at `v`:
    /// its own temperature and pressure.
    pub fn moving(&self, t0: f64, p0: f64, v: f64) -> (f64, f64) {
        let t = self.t_of_h(self.h(t0) - v * v / 2.0);
        (t, p0 * ((self.phi(t) - self.phi(t0)) / self.r()).exp())
    }
    /// Speed at which a flow from rest at `t0` reaches its own speed of sound.
    pub fn sonic(&self, t0: f64) -> f64 {
        let mut v = self.sound(t0) * 0.91;
        for _ in 0..40 {
            let t = self.t_of_h(self.h(t0) - v * v / 2.0);
            let next = self.sound(t);
            if (next - v).abs() < 1e-9 * v {
                break;
            }
            v += 0.8 * (next - v);
        }
        v
    }
    /// kg/s through a square metre at `v`.
    pub fn flux(&self, t0: f64, p0: f64, v: f64) -> f64 {
        let (t, p) = self.moving(t0, p0, v);
        p / (self.r() * t) * v
    }
    /// The slower of the two speeds that pass `flux` kg/s per square metre,
    /// or None when even the speed of sound does not pass it.
    pub fn speed_for(&self, t0: f64, p0: f64, flux: f64) -> Option<f64> {
        let top = self.sonic(t0);
        if flux > self.flux(t0, p0, top) {
            return None;
        }
        let (mut lo, mut hi) = (0.0, top);
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if self.flux(t0, p0, mid) < flux {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some((lo + hi) / 2.0)
    }
}

/// Fuel to add, kg per kg of air, to bring gas that already has `burnt` in it
/// from `t` to `target`. `heat` is what the fuel gives, J/kg, after losses.
pub fn fuel_for(burnt: f64, t: f64, target: f64, heat: f64) -> Result<f64, String> {
    let start = Gas::new(GasModel::Real, burnt).h(t) * (1.0 + burnt);
    let short = |f: f64| {
        let after = Gas::new(GasModel::Real, burnt + f).h(target);
        (1.0 + burnt + f) * after - start - f * heat
    };
    if target <= t {
        return Err(format!(
            "the gas already arrives at {t:.0} K, so it cannot be burnt up to only {target:.0} K"
        ));
    }
    let most = STOICHIOMETRIC - burnt;
    if most <= 0.0 || short(most) > 0.0 {
        return Err(format!(
            "{target:.0} K needs more fuel than the oxygen in the air can burn"
        ));
    }
    let (mut lo, mut hi) = (0.0, most);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if short(mid) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok((lo + hi) / 2.0)
}
