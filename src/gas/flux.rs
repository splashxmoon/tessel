//! What flows through a face between two states of the gas, and through the
//! ends of a duct.
use super::air::{Air, Kept, R, State, speed2};

/// Flux of a state along an axis.
#[inline]
fn plain(s: &State, k: &Kept, axis: usize) -> Kept {
    let un = s.u[axis];
    let mut f = [
        k[0] * un,
        k[1] * un,
        k[2] * un,
        k[3] * un,
        (k[4] + s.p) * un,
    ];
    f[1 + axis] += s.p;
    f
}

/// Flux of a state through an area given as a vector.
pub fn through(air: &Air, s: &State, area: [f64; 3]) -> Kept {
    let un = s.u[0] * area[0] + s.u[1] * area[1] + s.u[2] * area[2];
    let k = air.keep(s);
    [
        k[0] * un,
        k[1] * un + s.p * area[0],
        k[2] * un + s.p * area[1],
        k[3] * un + s.p * area[2],
        (k[4] + s.p) * un,
    ]
}

/// The HLLC flux (Toro) along the positive axis, `l` being on the lower
/// side. Where `shock` is above zero it is mixed with HLLE's, which smears
/// layers sliding along each other but does not break up a strong shock that
/// lies along the grid.
#[inline]
pub fn hllc(air: &Air, l: &State, r: &State, axis: usize, shock: f64) -> Kept {
    let (kl, kr) = (air.keep(l), air.keep(r));
    let (cl, cr) = (air.sound(l.t), air.sound(r.t));
    let (ul, ur) = (l.u[axis], r.u[axis]);
    let (wl, wr) = (l.rho.sqrt(), r.rho.sqrt());
    let w = 1.0 / (wl + wr);
    let mean = (wl * ul + wr * ur) * w;
    let c =
        ((wl * cl * cl + wr * cr * cr) * w + 0.5 * wl * wr * w * w * (ur - ul) * (ur - ul)).sqrt();
    let sl = (ul - cl).min(mean - c);
    let sr = (ur + cr).max(mean + c);
    if sl >= 0.0 {
        return plain(l, &kl, axis);
    }
    if sr <= 0.0 {
        return plain(r, &kr, axis);
    }
    let (fl, fr) = (plain(l, &kl, axis), plain(r, &kr, axis));
    let (ml, mr) = (l.rho * (sl - ul), r.rho * (sr - ur));
    let star = (r.p - l.p + ml * ul - mr * ur) / (ml - mr);
    let side = |s: &State, k: &Kept, f: &Kept, speed: f64, m: f64| -> Kept {
        let rho = m / (speed - star);
        let un = s.u[axis];
        let mut u = [rho, rho * s.u[0], rho * s.u[1], rho * s.u[2], 0.0];
        u[1 + axis] = rho * star;
        u[4] = rho * (k[4] / k[0] + (star - un) * (star + s.p / m));
        std::array::from_fn(|i| f[i] + speed * (u[i] - k[i]))
    };
    let sharp = if star >= 0.0 {
        side(l, &kl, &fl, sl, ml)
    } else {
        side(r, &kr, &fr, sr, mr)
    };
    if shock <= 0.0 {
        return sharp;
    }
    let d = 1.0 / (sr - sl);
    let mut soft: Kept =
        std::array::from_fn(|i| (sr * fl[i] - sl * fr[i] + sl * sr * (kr[i] - kl[i])) * d);
    // The gas crossing from each side brings its own total enthalpy. HLLE's
    // own energy flux left it 2 to 3% too high behind a steady bow shock,
    // which has to leave it as it is.
    let enthalpy = |s: &State, k: &Kept| (k[4] + s.p) / k[0];
    soft[4] =
        (l.rho * sr * (ul - sl) * enthalpy(l, &kl) + r.rho * sl * (sr - ur) * enthalpy(r, &kr)) * d;
    std::array::from_fn(|i| sharp[i] + shock * (soft[i] - sharp[i]))
}

/// The change of the flux along `axis` with a small change `d` of what a
/// cell holds.
#[inline]
pub fn change(air: &Air, s: &State, d: &Kept, axis: usize) -> Kept {
    let ke = 0.5 * speed2(s.u);
    let (e, cv) = (air.e(s.t), air.cv(s.t));
    let un = s.u[axis];
    let inner = d[4] - s.u[0] * d[1] - s.u[1] * d[2] - s.u[2] * d[3] + ke * d[0];
    let dp = R * s.t * d[0] + R / cv * (inner - e * d[0]);
    let mn = d[1 + axis];
    let dun = (mn - un * d[0]) / s.rho;
    let mut f = [
        mn,
        d[1] * un + s.rho * s.u[0] * dun,
        d[2] * un + s.rho * s.u[1] * dun,
        d[3] * un + s.rho * s.u[2] * dun,
        (d[4] + dp) * un + (s.rho * (e + ke) + s.p) * dun,
    ];
    f[1 + axis] += dp;
    f
}

/// What a duct's inlet holds fixed.
#[derive(Clone, Copy, Debug)]
pub struct Feed {
    pub total_p: f64,
    pub total_t: f64,
    /// Mass flow per area in kg/s m2, in place of the total pressure.
    pub flow: Option<f64>,
    /// At Mach 1 and above everything is fixed.
    pub mach: Option<f64>,
}

impl Feed {
    /// The still gas behind the inlet brought to speed `u` without loss.
    fn at_speed(&self, air: &Air, u: f64) -> (f64, f64) {
        let t = air.t_of_h((air.h(self.total_t) - 0.5 * u * u).max(air.h(20.0)));
        let p = self.total_p * (air.phi(t) - air.phi(self.total_t)).exp();
        (p, t)
    }

    /// Pressure, temperature and speed at a Mach number.
    pub fn at_mach(&self, air: &Air, mach: f64) -> (f64, f64, f64) {
        let h0 = air.h(self.total_t);
        let (mut lo, mut hi) = (0.0, (2.0 * h0).sqrt());
        for _ in 0..60 {
            let u = 0.5 * (lo + hi);
            let t = air.t_of_h((h0 - 0.5 * u * u).max(1.0));
            if u < mach * air.sound(t) {
                lo = u;
            } else {
                hi = u;
            }
        }
        let (p, t) = self.at_speed(air, lo);
        (p, t, lo)
    }

    /// The state at the inlet given the gas just inside it. `into` points
    /// into the duct. The wave that runs out of the duct is let through.
    pub fn state(&self, air: &Air, s: &State, into: [f64; 3]) -> State {
        let make = |p: f64, t: f64, u: f64| air.state(p, t, into.map(|v| v * u));
        if let Some(m) = self.mach {
            let (p, t, u) = self.at_mach(air, m);
            return make(p, t, u);
        }
        let ui = s.u[0] * into[0] + s.u[1] * into[1] + s.u[2] * into[2];
        let z = s.rho * air.sound(s.t);
        let h0 = air.h(self.total_t);
        let sonic = (0.33 * h0).sqrt();
        if let Some(g) = self.flow {
            let mut u = ui.clamp(1e-3 * sonic, sonic);
            for _ in 0..12 {
                let t = air.t_of_h(h0 - 0.5 * u * u);
                let e = g * R * t / u - s.p - z * (u - ui);
                let slope = -g * R * t / (u * u) - z;
                u = (u - e / slope).clamp(0.3 * u, sonic);
            }
            let t = air.t_of_h(h0 - 0.5 * u * u);
            return make(g / u * R * t, t, u);
        }
        let mut u = ui.clamp(0.0, sonic);
        for _ in 0..8 {
            let (p, t) = self.at_speed(air, u);
            let e = p - s.p - z * (u - ui);
            u = (u + e / (p / (R * t) * u + z)).clamp(0.0, sonic);
        }
        let (p, t) = self.at_speed(air, u);
        make(p, t, u)
    }
}

/// The state at an outlet held at pressure `p`, given the gas just inside it.
/// A stream at the speed of sound or above does not hear of that pressure.
pub fn outlet(air: &Air, s: &State, out: [f64; 3], p: f64) -> State {
    let un = s.u[0] * out[0] + s.u[1] * out[1] + s.u[2] * out[2];
    let c = air.sound(s.t);
    if un >= c {
        return *s;
    }
    // Let out no faster than sound: past that the opening is choked and its
    // pressure stays above the one outside.
    let choked = (c - un) * 2.0 / (air.gamma(s.t) + 1.0);
    // Only part of the way to `p` at once: a wave running out is then mostly
    // let go instead of sent back, and the pressure inside still ends at `p`.
    let more = (0.3 * (s.p - p) / (s.rho * c)).min(choked);
    let pb = (s.p - more * s.rho * c).max(0.05 * s.p);
    let rho = (s.rho + (pb - s.p) / (c * c)).max(0.05 * s.rho);
    State {
        rho,
        u: std::array::from_fn(|k| s.u[k] + more * out[k]),
        p: pb,
        t: pb / (R * rho),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluxes_agree_with_themselves() {
        let air = Air::new(None);
        let s = air.state(1.2e5, 420.0, [130.0, -40.0, 25.0]);
        let k = air.keep(&s);
        for axis in 0..3 {
            let f = hllc(&air, &s, &s, axis, 0.5);
            let g = plain(&s, &k, axis);
            for i in 0..5 {
                assert!((f[i] - g[i]).abs() < 1e-9 * k[4], "{i}: {f:?} {g:?}");
            }
            // The linear change against a difference.
            let d = [1e-5, 2e-3, -1e-3, 3e-3, 1.5];
            let t = air.read(&std::array::from_fn(|i| k[i] + d[i]));
            let g2 = plain(&t, &air.keep(&t), axis);
            let c = change(&air, &s, &d, axis);
            for i in 0..5 {
                let want = g2[i] - g[i];
                assert!(
                    (c[i] - want).abs() < 1e-3 * want.abs().max(1e-3),
                    "{i} {c:?} {want}"
                );
            }
        }
    }

    #[test]
    fn an_inlet_keeps_its_total_state() {
        let air = Air::new(None);
        let mut feed = Feed {
            total_p: 2e5,
            total_t: 600.0,
            flow: None,
            mach: None,
        };
        let inner = air.state(1.8e5, 580.0, [150.0, 0.0, 0.0]);
        let s = feed.state(&air, &inner, [1.0, 0.0, 0.0]);
        assert!((air.total_p(&s) / 2e5 - 1.0).abs() < 1e-6);
        assert!((air.total_t(&s) / 600.0 - 1.0).abs() < 1e-6);
        feed.flow = Some(150.0);
        let s = feed.state(&air, &inner, [1.0, 0.0, 0.0]);
        assert!((s.rho * s.u[0] - 150.0).abs() < 1e-6);
        assert!((air.total_t(&s) / 600.0 - 1.0).abs() < 1e-6);
    }
}
