//! What each kind of part does: the amps it lets through and the charge it
//! holds, for the volts across it. Slopes come from `dual`.
use super::dual::Dual;
use super::expr::Ex;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

pub const Q: f64 = 1.602176634e-19;
pub const K: f64 = 1.380649e-23;
/// Where makers measure: 27 °C.
pub const NOMINAL: f64 = 300.15;
const EPS_OX: f64 = 3.9 * 8.854187817e-12;
const EPS_SI: f64 = 11.7 * 8.854187817e-12;

/// A `.model` card.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub name: String,
    pub kind: String,
    pub p: HashMap<String, f64>,
}

/// Reads the figures of a model and remembers which nobody asked for.
pub struct Take<'a> {
    m: &'a Model,
    asked: HashSet<&'static str>,
}
impl<'a> Take<'a> {
    pub fn new(m: &'a Model) -> Self {
        Take {
            m,
            asked: HashSet::new(),
        }
    }
    pub fn get(&mut self, k: &'static str, or: f64) -> f64 {
        self.maybe(k).unwrap_or(or)
    }
    pub fn maybe(&mut self, k: &'static str) -> Option<f64> {
        self.asked.insert(k);
        self.m.p.get(k).copied()
    }
    pub fn unread(&self) -> Vec<String> {
        // Labels and figures for other temperatures, which change nothing at 27 °C.
        const QUIET: &[&str] = &[
            "level",
            "tnom",
            "tref",
            "t_measured",
            "mfg",
            "type",
            "vceo",
            "icrating",
            "iave",
            "vpk",
            "vds",
            "ron",
            "qg",
            "tbv1",
            "tbv2",
            "trs1",
            "trs2",
            "tikf",
            "xtb",
            "tcv",
            "lambda",
            "eg",
            "xti",
            "tnbv",
        ];
        let mut l: Vec<String> = self
            .m
            .p
            .keys()
            .filter(|k| !self.asked.contains(k.as_str()) && !QUIET.contains(&k.as_str()))
            .map(|k| k.to_uppercase())
            .collect();
        l.sort();
        l
    }
}

/// How a source goes up and down.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Steady,
    Sine {
        mid: f64,
        high: f64,
        hz: f64,
        delay: f64,
        decay: f64,
        degrees: f64,
    },
    Pulse {
        low: f64,
        high: f64,
        delay: f64,
        rise: f64,
        fall: f64,
        width: f64,
        period: f64,
    },
    Points(Vec<(f64, f64)>),
    Exp {
        low: f64,
        high: f64,
        d1: f64,
        t1: f64,
        d2: f64,
        t2: f64,
    },
}

#[derive(Clone, Debug)]
pub struct Wave {
    pub dc: Option<f64>,
    /// Size and degrees, for a run over frequency.
    pub ac: (f64, f64),
    pub shape: Shape,
}
impl Wave {
    pub fn at(&self, t: f64) -> f64 {
        match &self.shape {
            Shape::Steady => self.dc.unwrap_or(0.0),
            Shape::Sine {
                mid,
                high,
                hz,
                delay,
                decay,
                degrees,
            } => {
                let s = (t - delay).max(0.0);
                mid + high * (2.0 * PI * hz * s + degrees.to_radians()).sin() * (-s * decay).exp()
            }
            Shape::Pulse {
                low,
                high,
                delay,
                rise,
                fall,
                width,
                period,
            } => {
                if t < *delay {
                    return *low;
                }
                let mut s = t - delay;
                if *period > 0.0 {
                    s -= (s / period + 1e-9).floor() * period;
                    s = s.max(0.0);
                }
                if s < *rise {
                    low + (high - low) * s / rise
                } else if s < rise + width {
                    *high
                } else if s < rise + width + fall {
                    high + (low - high) * (s - rise - width) / fall
                } else {
                    *low
                }
            }
            Shape::Points(p) => {
                let i = p.partition_point(|q| q.0 <= t);
                if i == 0 {
                    return p.first().map_or(0.0, |q| q.1);
                }
                let Some(b) = p.get(i) else { return p[i - 1].1 };
                let a = p[i - 1];
                a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
            }
            Shape::Exp {
                low,
                high,
                d1,
                t1,
                d2,
                t2,
            } => {
                let up = |d: f64, tau: f64| {
                    if t > d {
                        1.0 - (-(t - d) / tau).exp()
                    } else {
                        0.0
                    }
                };
                low + (high - low) * (up(*d1, *t1) - up(*d2, *t2))
            }
        }
    }
    /// The value for a run that stands still.
    pub fn still(&self) -> f64 {
        self.dc.unwrap_or_else(|| self.at(0.0))
    }
    /// Corners a step must land on, up to `end`.
    pub fn corners(&self, end: f64, out: &mut Vec<f64>) {
        match &self.shape {
            Shape::Pulse {
                delay,
                rise,
                fall,
                width,
                period,
                ..
            } => {
                let mut t = *delay;
                loop {
                    let on = t + rise;
                    out.extend([t, on, on + width, on + width + fall]);
                    t += period;
                    if *period <= 0.0 || t > end || out.len() > 4_000_000 {
                        break;
                    }
                }
            }
            Shape::Points(p) => out.extend(p.iter().map(|q| q.0)),
            Shape::Sine { delay, .. } => out.push(*delay),
            Shape::Exp { d1, d2, .. } => out.extend([*d1, *d2]),
            Shape::Steady => {}
        }
    }
    /// The longest step that still sees its shape.
    pub fn longest(&self) -> f64 {
        match &self.shape {
            Shape::Sine { hz, .. } if *hz > 0.0 => 1.0 / hz / 150.0,
            Shape::Pulse { period, .. } if *period > 0.0 => period / 20.0,
            Shape::Exp { t1, t2, .. } => t1.min(*t2) / 5.0,
            _ => f64::INFINITY,
        }
    }
}

/// The charge of a junction whose capacitance falls as it is pulled apart.
#[derive(Clone, Copy, Debug, Default)]
pub struct Junction {
    c: f64,
    v: f64,
    m: f64,
    fc: f64,
}
impl Junction {
    fn new(c: f64, v: f64, m: f64, fc: f64) -> Self {
        Junction {
            c,
            v: v.max(0.05),
            m: m.clamp(0.0, 0.95),
            fc: fc.clamp(0.0, 0.95),
        }
    }
    fn charge<const N: usize>(&self, u: Dual<N>) -> Dual<N> {
        let Junction { c, v, m, fc } = *self;
        if c == 0.0 {
            return Dual::of(0.0);
        }
        let full = |x: f64| c * v / (1.0 - m) * (1.0 - (1.0 - x / v).powf(1.0 - m));
        if u.v < fc * v {
            return u.chain(full(u.v), c * (1.0 - u.v / v).powf(-m));
        }
        let (f2, f3) = ((1.0 - fc).powf(1.0 + m), 1.0 - fc * (1.0 + m));
        let w = u.v - fc * v;
        let sq = u.v * u.v - fc * v * fc * v;
        u.chain(
            full(fc * v) + c / f2 * (f3 * w + m / (2.0 * v) * sq),
            c / f2 * (f3 + m * u.v / v),
        )
    }
}

#[derive(Clone, Debug)]
pub struct Diode {
    is: f64,
    n: f64,
    isr: f64,
    nr: f64,
    ikf: f64,
    bv: f64,
    ibv: f64,
    nbv: f64,
    tt: f64,
    j: Junction,
    pub rs: f64,
    kf: f64,
    af: f64,
    vt: f64,
}
/// How a junction's leakage grows with heat.
fn hotter(t: f64, n: f64, eg: f64, xti: f64) -> f64 {
    let r = t / NOMINAL;
    ((xti / n) * r.ln() + (r - 1.0) * eg / (n * K * t / Q)).exp()
}
impl Diode {
    pub fn new(t: &mut Take, area: f64, kelvin: f64) -> Self {
        let n = t.get("n", 1.0).max(0.1);
        let (eg, xti) = (t.get("eg", 1.11), t.get("xti", 3.0));
        let bv = t
            .maybe("bv")
            .or(t.maybe("vb"))
            .map_or(f64::INFINITY, f64::abs);
        Diode {
            is: t.get("is", 1e-14) * area * hotter(kelvin, n, eg, xti),
            n,
            isr: t.get("isr", 0.0) * area,
            nr: t.get("nr", 2.0),
            ikf: t.get("ikf", 0.0) * area,
            bv: if bv == 0.0 { f64::INFINITY } else { bv },
            ibv: t.get("ibv", 1e-3).abs() * area,
            nbv: t.get("nbv", 1.0),
            tt: t.get("tt", 0.0),
            j: Junction::new(
                t.maybe("cjo")
                    .or(t.maybe("cj0"))
                    .or(t.maybe("cj"))
                    .unwrap_or(0.0)
                    * area,
                t.maybe("vj").or(t.maybe("pb")).unwrap_or(1.0),
                t.maybe("m").or(t.maybe("mj")).unwrap_or(0.5),
                t.get("fc", 0.5),
            ),
            rs: t.get("rs", 0.0) / area,
            kf: t.get("kf", 0.0),
            af: t.get("af", 1.0),
            vt: K * kelvin / Q,
        }
    }
    fn amps<const N: usize>(&self, v: Dual<N>) -> (Dual<N>, Dual<N>) {
        let mut on = ((v / (self.n * self.vt)).exp() - 1.0) * self.is;
        if self.ikf > 0.0 && on.v > 0.0 {
            on = on * (Dual::of(self.ikf) / (on + self.ikf)).sqrt();
        }
        let mut i = on;
        if self.isr > 0.0 {
            i = i + ((v / (self.nr * self.vt)).exp() - 1.0) * self.isr;
        }
        if self.bv.is_finite() {
            i = i - ((-v - self.bv) / (self.nbv * self.vt)).exp() * self.ibv;
        }
        (i, on)
    }
    fn hold(&self, v: f64, old: f64) -> f64 {
        let vt = self.n * self.vt;
        if self.bv.is_finite() && v < (-self.bv + 10.0 * vt).min(0.0) {
            let vt = self.nbv * self.vt;
            let crit = vt * (vt / (std::f64::consts::SQRT_2 * self.ibv)).ln();
            return -(ease(-v - self.bv, -old - self.bv, vt, crit) + self.bv);
        }
        ease(
            v,
            old,
            vt,
            vt * (vt / (std::f64::consts::SQRT_2 * self.is.max(1e-100))).ln(),
        )
    }
}
/// Holds back a junction's volts between two tries, where its amps explode.
fn ease(v: f64, old: f64, vt: f64, crit: f64) -> f64 {
    if v <= crit || (v - old).abs() <= 2.0 * vt {
        return v;
    }
    if old > 0.0 {
        let a = 1.0 + (v - old) / vt;
        if a > 0.0 { old + vt * a.ln() } else { crit }
    } else {
        vt * (v / vt).max(1e-9).ln()
    }
}

#[derive(Clone, Debug)]
pub struct Bipolar {
    is: f64,
    bf: f64,
    nf: f64,
    vaf: f64,
    ikf: f64,
    ise: f64,
    ne: f64,
    br: f64,
    nr: f64,
    var: f64,
    ikr: f64,
    isc: f64,
    nc: f64,
    pub rb: f64,
    pub re: f64,
    pub rc: f64,
    je: Junction,
    jc: Junction,
    tf: f64,
    tr: f64,
    kf: f64,
    af: f64,
    vt: f64,
}
impl Bipolar {
    pub fn new(t: &mut Take, area: f64, kelvin: f64) -> Self {
        let inf =
            |v: Option<f64>, by: f64| v.filter(|v| *v != 0.0).map_or(f64::INFINITY, |v| v * by);
        let fc = t.get("fc", 0.5);
        let hot = hotter(kelvin, 1.0, t.get("eg", 1.11), t.get("xti", 3.0));
        let gain = (kelvin / NOMINAL).powf(t.get("xtb", 0.0));
        let (ne, nc) = (t.get("ne", 1.5), t.get("nc", 2.0));
        Bipolar {
            is: t.get("is", 1e-16) * area * hot,
            bf: t.get("bf", 100.0) * gain,
            nf: t.get("nf", 1.0),
            vaf: inf(t.maybe("vaf").or(t.maybe("va")), 1.0),
            ikf: inf(t.maybe("ikf").or(t.maybe("ik")), area),
            ise: t.get("ise", 0.0) * area * hot.powf(1.0 / ne) / gain,
            ne,
            br: t.get("br", 1.0) * gain,
            nr: t.get("nr", 1.0),
            var: inf(t.maybe("var").or(t.maybe("vb")), 1.0),
            ikr: inf(t.maybe("ikr"), area),
            isc: t.get("isc", 0.0) * area * hot.powf(1.0 / nc) / gain,
            nc,
            rb: t.get("rb", 0.0) / area,
            re: t.get("re", 0.0) / area,
            rc: t.get("rc", 0.0) / area,
            je: Junction::new(
                t.get("cje", 0.0) * area,
                t.get("vje", 0.75),
                t.get("mje", 0.33),
                fc,
            ),
            jc: Junction::new(
                t.get("cjc", 0.0) * area,
                t.get("vjc", 0.75),
                t.get("mjc", 0.33),
                fc,
            ),
            tf: t.get("tf", 0.0),
            tr: t.get("tr", 0.0),
            kf: t.get("kf", 0.0),
            af: t.get("af", 1.0),
            vt: K * kelvin / Q,
        }
    }
    /// Collector to emitter, base to emitter, base to collector; then the two charges.
    fn run(&self, be: Dual<2>, bc: Dual<2>) -> [Dual<2>; 5] {
        let j = |v: Dual<2>, i: f64, n: f64| {
            if i == 0.0 {
                Dual::of(0.0)
            } else {
                ((v / (n * self.vt)).exp() - 1.0) * i
            }
        };
        let (f, r) = (j(be, self.is, self.nf), j(bc, self.is, self.nr));
        let early = (-bc / self.vaf - be / self.var + 1.0).max(Dual::of(1e-3));
        let high = (f / self.ikf + r / self.ikr) * 4.0 + 1.0;
        let qb = (high.max(Dual::of(0.0)).sqrt() + 1.0) / (early * 2.0);
        [
            (f - r) / qb,
            f / self.bf + j(be, self.ise, self.ne),
            r / self.br + j(bc, self.isc, self.nc),
            f / qb * self.tf + self.je.charge(be),
            r * self.tr + self.jc.charge(bc),
        ]
    }
}

#[derive(Clone, Debug)]
pub struct Mos {
    level: u8,
    vto: f64,
    gamma: f64,
    phi: f64,
    lambda: f64,
    beta: f64,
    // Level 3
    theta: f64,
    eta: f64,
    kappa: f64,
    vmax: f64,
    delta: f64,
    nfs: f64,
    u0: f64,
    length: f64,
    width: f64,
    cox: f64,
    xd: f64,
    xj: f64,
    ld: f64,
    gate: f64,
    cgs: f64,
    cgd: f64,
    cgb: f64,
    // Power parts: what the gate to drain capacitance falls from and to.
    cgd_most: f64,
    cgd_least: f64,
    cgd_a: f64,
    pub rd: f64,
    pub rs: f64,
    pub rg: f64,
    pub rds: f64,
    pub body: Option<Diode>,
    jd: Junction,
    js: Junction,
    leak: f64,
    kf: f64,
    af: f64,
    vt: f64,
}
impl Mos {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        t: &mut Take,
        w: f64,
        l: f64,
        areas: [f64; 4],
        m: f64,
        power: bool,
        flip: f64,
        kelvin: f64,
    ) -> Result<Self, String> {
        let level = t.get("level", 1.0) as u8;
        if !power && level != 1 && level != 3 {
            return Err(format!(
                "the MOSFET model {} is level {level}; levels 1 and 3 are known here",
                t.m.name
            ));
        }
        let vt0 = K * NOMINAL / Q;
        let ld = t.get("ld", 0.0);
        let len = l - 2.0 * ld;
        if len <= 0.0 || w <= 0.0 {
            return Err(format!(
                "the MOSFET model {} has no channel left: check L, W and LD",
                t.m.name
            ));
        }
        let tox = t.maybe("tox").or((level == 3 && !power).then_some(1e-7));
        let cox = tox.map_or(0.0, |x| EPS_OX / x);
        let u0 = t.maybe("uo").or(t.maybe("u0")).unwrap_or(600.0) * 1e-4;
        let nsub = t.maybe("nsub").map(|n| n * 1e6).filter(|n| *n > 1.45e16);
        let phi = t
            .maybe("phi")
            .unwrap_or_else(|| nsub.map_or(0.6, |n| (2.0 * vt0 * (n / 1.45e16).ln()).max(0.1)));
        let gamma = t.maybe("gamma").unwrap_or_else(|| match nsub {
            Some(n) if cox > 0.0 => (2.0 * Q * EPS_SI * n).sqrt() / cox,
            _ => 0.0,
        });
        let hot = (kelvin / NOMINAL).powf(-1.5);
        let kp = t
            .maybe("kp")
            .unwrap_or(if cox > 0.0 { u0 * cox } else { 2e-5 })
            * hot;
        let vto = flip
            * t.maybe("vto")
                .or(t.maybe("vth0"))
                .or(t.maybe("vt0"))
                .unwrap_or(0.0);
        let (pb, mj, fc) = (
            t.maybe("pb").or(t.maybe("vj")).unwrap_or(0.8),
            t.maybe("mj").or(t.maybe("m")).unwrap_or(0.5),
            t.get("fc", 0.5),
        );
        let (cj, cjsw) = (t.get("cj", 0.0), t.get("cjsw", 0.0));
        let [ad, as_, pd, ps] = areas;
        let xd = nsub.map_or(0.0, |n| (2.0 * EPS_SI / (Q * n)).sqrt());
        let mut out = Mos {
            level: if power { 1 } else { level },
            vto,
            gamma,
            phi,
            lambda: t.get("lambda", 0.0),
            beta: if power { kp * m } else { kp * w / len * m },
            theta: t.get("theta", 0.0),
            eta: t.get("eta", 0.0),
            kappa: t.get("kappa", 0.2),
            vmax: t.get("vmax", 0.0),
            delta: t.get("delta", 0.0),
            nfs: t.get("nfs", 0.0) * 1e4,
            u0,
            length: len,
            width: w,
            cox,
            xd,
            xj: t.get("xj", 0.0),
            ld,
            gate: if power { 0.0 } else { cox * w * len * m },
            cgs: if power {
                t.get("cgs", 0.0) * m
            } else {
                t.get("cgso", 0.0) * w * m
            },
            cgd: if power {
                0.0
            } else {
                t.get("cgdo", 0.0) * w * m
            },
            cgb: if power {
                0.0
            } else {
                t.get("cgbo", 0.0) * len * m
            },
            cgd_most: 0.0,
            cgd_least: 0.0,
            cgd_a: 1.0,
            rd: t.get("rd", 0.0) / m,
            rs: t.get("rs", 0.0) / m,
            rg: t.get("rg", 0.0) / m,
            rds: t.get("rds", 0.0) / m,
            body: None,
            jd: Junction::new((t.get("cbd", 0.0) + cj * ad + cjsw * pd) * m, pb, mj, fc),
            js: Junction::new((t.get("cbs", 0.0) + cj * as_ + cjsw * ps) * m, pb, mj, fc),
            leak: 0.0,
            kf: t.get("kf", 0.0),
            af: t.get("af", 1.0),
            vt: K * kelvin / Q,
        };
        if power {
            out.cgd_most = t.get("cgdmax", 0.0) * m;
            out.cgd_least = t.get("cgdmin", 0.0) * m;
            out.cgd_a = t.get("a", 1.0);
            let mut p = t.m.p.clone();
            p.insert("rs".into(), t.get("rb", 0.0));
            let d = Model {
                name: String::new(),
                kind: "d".into(),
                p,
            };
            for k in [
                "is", "n", "bv", "ibv", "nbv", "tt", "cjo", "vj", "m", "eg", "xti",
            ] {
                t.asked.insert(k);
            }
            out.body = Some(Diode::new(&mut Take::new(&d), m, kelvin));
        } else {
            out.leak = t.get("is", 1e-14) * m;
            let js = t.get("js", 0.0);
            if js > 0.0 && ad > 0.0 {
                out.leak = js * ad * m;
            }
        }
        Ok(out)
    }

    /// Drain to source with the drain the higher of the two.
    fn channel<const N: usize>(&self, gs: Dual<N>, ds: Dual<N>, bs: Dual<N>) -> Dual<N> {
        let root = self.phi.sqrt();
        let body = if bs.v <= 0.0 {
            (-bs + self.phi).sqrt()
        } else {
            (Dual::of(root) - bs / (2.0 * root)).max(Dual::of(0.0))
        };
        let zero = Dual::of(0.0);
        if self.level == 1 {
            let over = gs - (body - root) * self.gamma - self.vto;
            if over.v <= 0.0 {
                return zero;
            }
            let k = (ds * self.lambda + 1.0) * self.beta;
            return if over.v <= ds.v {
                k * over * over * 0.5
            } else {
                k * ds * (over - ds * 0.5)
            };
        }
        let deep = body * body;
        // Charge the drain and source take from under a short gate.
        let fs = if self.xj > 0.0 && self.xd > 0.0 {
            let wp = body * self.xd / self.xj;
            let wc = wp * 0.8013292 + 0.0631353 - wp * wp * 0.01110777;
            let r = wp / (wp + 1.0);
            let k = (-(r * r) + 1.0).sqrt();
            -((wc + self.ld / self.xj) * k - self.ld / self.xj) * (self.xj / self.length) + 1.0
        } else {
            Dual::of(1.0)
        };
        let narrow = self.delta * PI * EPS_SI / (2.0 * self.cox * self.width);
        let sigma = self.eta * 8.15e-22 / (self.cox * self.length.powi(3));
        let bulk = fs * body * self.gamma + deep * narrow;
        let vth = bulk - ds * sigma + (self.vto - self.gamma * root);
        let weak = if self.nfs > 0.0 {
            bulk / (deep * 2.0).max(Dual::of(1e-6)) + 1.0 + Q * self.nfs / self.cox
        } else {
            Dual::of(1.0)
        };
        let von = if self.nfs > 0.0 {
            vth + weak * self.vt
        } else {
            vth
        };
        if gs.v <= von.v && self.nfs == 0.0 {
            return zero;
        }
        let g = gs.max(von);
        let over = g - vth;
        let fb = fs * self.gamma / (body * 4.0).max(Dual::of(1e-6)) + narrow;
        let slow = Dual::of(1.0) / (over * self.theta + 1.0);
        let mut sat = over / (fb + 1.0);
        let vc = (self.vmax > 0.0).then(|| Dual::of(self.vmax * self.length / self.u0) / slow);
        if let Some(vc) = vc {
            sat = sat + vc - (sat * sat + vc * vc).sqrt();
        }
        let v = ds.min(sat);
        let drag = vc.map_or(Dual::of(1.0), |vc| Dual::of(1.0) / (v / vc + 1.0));
        let mut i = (over - (fb + 1.0) * v * 0.5) * v * slow * drag * self.beta;
        if ds.v > sat.v && self.kappa > 0.0 && self.xd > 0.0 {
            let a = self.xd * self.xd;
            let far = (ds - sat) * (self.kappa * a);
            let cut = match vc {
                Some(vc) => {
                    let e = vc * self.kappa / ((-drag + 1.0).max(Dual::of(1e-6)) * self.length)
                        * (0.5 * a);
                    (e * e + far).sqrt() - e
                }
                None => far.sqrt(),
            };
            let short = cut / self.length;
            // Past half the channel it bends off, so it never closes.
            i = if short.v <= 0.5 {
                i / (-short + 1.0)
            } else {
                i * short * 4.0
            };
        }
        if gs.v < von.v {
            i = i * ((gs - von) / (weak * self.vt)).exp();
        }
        i
    }
    fn amps(&self, gs: Dual<3>, ds: Dual<3>, bs: Dual<3>) -> Dual<3> {
        if ds.v >= 0.0 {
            self.channel(gs, ds, bs)
        } else {
            -self.channel(gs - ds, -ds, bs - ds)
        }
    }
    /// The charge under the gate that faces the channel, and the bulk below it.
    fn under(&self, gs: Dual<3>, ds: Dual<3>) -> (Dual<3>, Dual<3>) {
        let zero = Dual::of(0.0);
        let (a, b) = ((gs - self.vto).max(zero), (gs - ds - self.vto).max(zero));
        let s = a + b;
        let q = if s.v > 1e-9 {
            (a * a + a * b + b * b) / s * (2.0 / 3.0 * self.gate)
        } else {
            zero
        };
        let near = if ds.v >= 0.0 { gs } else { gs - ds };
        (q, (near - self.vto).min(zero) * self.gate)
    }
    fn miller<const N: usize>(&self, gd: Dual<N>) -> Dual<N> {
        // C = C0 + C1 tanh(a v) with the gate above the drain, atan below.
        let s = 1.0 + 2.0 / PI;
        let c1 = (self.cgd_most - self.cgd_least) / s;
        let c0 = self.cgd_most - c1;
        let u = self.cgd_a * gd.v;
        if gd.v > 0.0 {
            gd.chain(
                c0 * gd.v + c1 * u.cosh().ln() / self.cgd_a,
                c0 + c1 * u.tanh(),
            )
        } else {
            let k = 2.0 / PI;
            gd.chain(
                c0 * gd.v + c1 * k * (u * u.atan() - 0.5 * (1.0 + u * u).ln()) / self.cgd_a,
                c0 + c1 * k * u.atan(),
            )
        }
    }
}

/// An op-amp or a comparator with the limits of a real one.
#[derive(Clone, Debug)]
pub struct Amp {
    pub gain: f64,
    pub hz: f64,
    /// Volts a second.
    pub slew: f64,
    pub offset: f64,
    pub bias: f64,
    pub rin: f64,
    pub rout: f64,
    pub amps: f64,
    /// How near the output gets to the plus and the minus supply.
    pub top: f64,
    pub bottom: f64,
    pub idle: f64,
    /// Volts for a root hertz.
    pub noise: f64,
    /// The output only pulls down, as in an LM393.
    pub open: bool,
}
impl Amp {
    pub fn new(t: &mut Take) -> Self {
        Amp {
            gain: t.get("gain", 1e5),
            hz: t.get("gbw", 1e6),
            slew: t.get("slew", 0.5e6),
            offset: t.get("vos", 0.0),
            bias: t.get("ib", 0.0),
            rin: t.get("rin", 1e12),
            rout: t.get("rout", 50.0),
            amps: t.get("imax", 0.02),
            top: t.get("top", 0.05),
            bottom: t.get("bottom", 0.05),
            idle: t.get("iq", 1e-3),
            noise: t.get("en", 20e-9),
            open: t.get("open", 0.0) > 0.5,
        }
    }
}

/// A linear regulator.
#[derive(Clone, Debug)]
pub struct Regulator {
    /// What it holds between its output and its middle pin.
    pub volts: f64,
    pub drop: f64,
    pub amps: f64,
    pub idle: f64,
    pub rout: f64,
    /// It holds its feedback pin at `volts` above ground instead.
    pub feedback: bool,
}
impl Regulator {
    pub fn new(t: &mut Take) -> Self {
        Regulator {
            volts: t.get("vout", 5.0),
            drop: t.get("drop", 1.2),
            amps: t.get("imax", 1.0),
            idle: t.get("iq", 5e-3),
            rout: t.get("rout", 0.01),
            feedback: t.get("fb", 0.0) > 0.5,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    R {
        ohms: f64,
    },
    C {
        farads: f64,
        start: Option<f64>,
    },
    /// `with`: the branches of coils it shares its field with, and how much.
    L {
        henries: f64,
        br: usize,
        start: Option<f64>,
        with: Vec<(usize, f64)>,
    },
    V {
        wave: Wave,
        br: usize,
    },
    I {
        wave: Wave,
    },
    /// A sum sets the volts (with a branch) or the amps.
    B {
        br: Option<usize>,
        sum: Ex,
        reads: Vec<(usize, usize)>,
    },
    D(Box<Diode>),
    /// Collector, base and emitter inside the leads.
    Q {
        m: Box<Bipolar>,
        at: [usize; 3],
        pnp: bool,
    },
    /// Drain, gate and source inside the leads.
    M {
        m: Box<Mos>,
        at: [usize; 3],
        pmos: bool,
    },
    /// Opens and closes with the volts on its last two pins.
    S {
        on: f64,
        off: f64,
        low: f64,
        high: f64,
        latch: bool,
    },
    /// Opens and closes at set times.
    T {
        on: f64,
        off: f64,
        closed: bool,
        at: Vec<f64>,
    },
    Amp {
        m: Amp,
        stage: usize,
    },
    Reg(Regulator),
    /// The latch of a 555: trigger, its level, threshold, its level, reset,
    /// output, discharge, supply, ground.
    Timer {
        rout: f64,
        top: f64,
        rdis: f64,
    },
}

#[derive(Clone, Debug)]
pub struct Elem {
    pub name: String,
    pub nodes: Vec<usize>,
    pub kind: Kind,
}

/// What is asked for and what has been found while going through the parts.
pub struct Sheet<'a> {
    pub x: &'a [f64],
    pub t: f64,
    /// A run that stands still, before time starts.
    pub still: bool,
    /// Share of the sources that is switched on.
    pub scale: f64,
    pub gmin: f64,
    /// Volts of the last try, to hold junctions back. None takes them as they are.
    pub last: Option<&'a mut [f64]>,
    pub at: usize,
    pub held: bool,
    pub f: &'a mut [f64],
    pub busy: &'a mut [f64],
    pub g: &'a mut Vec<(usize, usize, f64)>,
    pub q: &'a mut Vec<f64>,
    pub rows: &'a mut Vec<(usize, usize)>,
    pub c: &'a mut Vec<(usize, usize, f64)>,
}

type Pair = (usize, usize);
impl Sheet<'_> {
    fn volts(&self, p: Pair) -> f64 {
        self.x[p.0] - self.x[p.1]
    }
    fn row(&mut self, r: usize, v: f64) {
        self.f[r] += v;
        self.busy[r] += v.abs();
    }
    /// Amps from a to b, set by the volts over `ctl`; `over` is how far the
    /// real volts are from the ones it was worked out with.
    fn flow<const N: usize>(&mut self, (a, b): Pair, i: Dual<N>, ctl: &[Pair; N], over: &[f64; N]) {
        let v = i.v + (0..N).map(|k| i.d[k] * over[k]).sum::<f64>();
        self.row(a, v);
        self.row(b, -v);
        for (k, (p, m)) in ctl.iter().enumerate() {
            let d = i.d[k];
            self.g
                .extend([(a, *p, d), (a, *m, -d), (b, *p, -d), (b, *m, d)]);
        }
    }
    fn store<const N: usize>(&mut self, ab: Pair, q: Dual<N>, ctl: &[Pair; N], over: &[f64; N]) {
        let s = self.q.len();
        self.q
            .push(q.v + (0..N).map(|k| q.d[k] * over[k]).sum::<f64>());
        self.rows.push(ab);
        for (k, (p, m)) in ctl.iter().enumerate() {
            self.c.extend([(s, *p, q.d[k]), (s, *m, -q.d[k])]);
        }
    }
    fn ohms(&mut self, p: Pair, siemens: f64) {
        let v = self.volts(p);
        self.flow(
            p,
            Dual {
                v: v * siemens,
                d: [siemens],
            },
            &[p],
            &[0.0],
        );
    }
    fn hold(&mut self, v: f64, f: impl Fn(f64, f64) -> f64) -> f64 {
        let Some(last) = self.last.as_deref_mut() else {
            return v;
        };
        let new = f(v, last[self.at]);
        last[self.at] = new;
        self.at += 1;
        if (new - v).abs() > 1e-6 * v.abs() + 1e-6 {
            self.held = true;
        }
        new
    }
    fn diode(&mut self, p: Pair, m: &Diode) {
        let v = self.volts(p);
        let u = self.hold(v, |v, o| m.hold(v, o));
        let d = Dual::<1>::var(u, 0);
        let (i, on) = m.amps(d);
        self.flow(p, i, &[p], &[v - u]);
        self.store(p, on * m.tt + m.j.charge(d), &[p], &[v - u]);
        self.ohms(p, self.gmin);
    }
}

impl Elem {
    /// How many junction volts it remembers between tries.
    pub fn memory(&self) -> usize {
        match &self.kind {
            Kind::D(_) => 1,
            Kind::Q { .. } => 2,
            Kind::M { m, .. } => 3 + usize::from(m.body.is_some()),
            _ => 0,
        }
    }
    pub fn load(&self, s: &mut Sheet, on: bool) {
        let n = &self.nodes;
        match &self.kind {
            Kind::R { ohms } => s.ohms((n[0], n[1]), 1.0 / ohms),
            Kind::C { farads, .. } => {
                let p = (n[0], n[1]);
                let q = Dual {
                    v: farads * s.volts(p),
                    d: [*farads],
                };
                s.store(p, q, &[p], &[0.0]);
            }
            Kind::L {
                henries, br, with, ..
            } => {
                let i = s.x[*br];
                s.row(n[0], i);
                s.row(n[1], -i);
                let v = s.volts((n[0], n[1]));
                s.row(*br, v);
                s.busy[*br] += s.x[n[0]].abs() + s.x[n[1]].abs();
                s.g.extend([
                    (n[0], *br, 1.0),
                    (n[1], *br, -1.0),
                    (*br, n[0], 1.0),
                    (*br, n[1], -1.0),
                ]);
                let at = s.q.len();
                s.q.push(-henries * i - with.iter().map(|w| w.1 * s.x[w.0]).sum::<f64>());
                s.rows.push((*br, 0));
                s.c.push((at, *br, -henries));
                for w in with {
                    s.c.push((at, w.0, -w.1));
                }
            }
            Kind::V { wave, br } => {
                let e = s.scale * if s.still { wave.still() } else { wave.at(s.t) };
                self.branch(s, *br, e, &[]);
            }
            Kind::I { wave } => {
                let i = s.scale * if s.still { wave.still() } else { wave.at(s.t) };
                s.row(n[0], i);
                s.row(n[1], -i);
            }
            Kind::B { br, sum, reads } => {
                let u: Vec<f64> = reads.iter().map(|p| s.volts(*p)).collect();
                let v = s.scale * sum.at(&u, usize::MAX, s.t).v;
                let d: Vec<(Pair, f64)> = reads
                    .iter()
                    .enumerate()
                    .map(|(k, p)| (*p, s.scale * sum.at(&u, k, s.t).d[0]))
                    .collect();
                if let Some(br) = br {
                    self.branch(s, *br, v, &d);
                } else {
                    s.row(n[0], v);
                    s.row(n[1], -v);
                    for ((p, m), d) in d {
                        s.g.extend([(n[0], p, d), (n[0], m, -d), (n[1], p, -d), (n[1], m, d)]);
                    }
                }
            }
            Kind::D(m) => s.diode((n[0], n[1]), m),
            Kind::Q {
                m,
                at: [c, b, e],
                pnp,
            } => {
                let turn = |p: Pair| if *pnp { (p.1, p.0) } else { p };
                let ctl = [turn((*b, *e)), turn((*b, *c))];
                let (v0, v1) = (s.volts(ctl[0]), s.volts(ctl[1]));
                let crit = m.vt * (m.vt / (std::f64::consts::SQRT_2 * m.is)).ln();
                let u0 = s.hold(v0, |v, o| ease(v, o, m.vt * m.nf, crit));
                let u1 = s.hold(v1, |v, o| ease(v, o, m.vt * m.nr, crit));
                let over = [v0 - u0, v1 - u1];
                let [ce, be, bc, qe, qc] = m.run(Dual::var(u0, 0), Dual::var(u1, 1));
                s.flow(turn((*c, *e)), ce, &ctl, &over);
                s.flow(ctl[0], be, &ctl, &over);
                s.flow(ctl[1], bc, &ctl, &over);
                s.store(ctl[0], qe, &ctl, &over);
                s.store(ctl[1], qc, &ctl, &over);
                s.ohms(ctl[0], s.gmin);
                s.ohms(ctl[1], s.gmin);
                for (r, p) in [(m.rc, (n[0], *c)), (m.rb, (n[1], *b)), (m.re, (n[2], *e))] {
                    if r > 0.0 {
                        s.ohms(p, 1.0 / r);
                    }
                }
            }
            Kind::M {
                m,
                at: [d, g, sr],
                pmos,
            } => {
                let b = n[3];
                let turn = |p: Pair| if *pmos { (p.1, p.0) } else { p };
                let ctl = [turn((*g, *sr)), turn((*d, *sr)), turn((b, *sr))];
                let v = ctl.map(|p| s.volts(p));
                let step = |v: f64, o: f64, by: f64| o + (v - o).clamp(-by, by);
                let u = [
                    s.hold(v[0], |v, o| step(v, o, 1.0 + (o - m.vto).abs())),
                    s.hold(v[1], |v, o| step(v, o, 4.0 + 2.0 * o.abs())),
                    s.hold(v[2], |v, o| {
                        if m.body.is_some() {
                            v
                        } else {
                            ease(v, o, m.vt, 0.6)
                        }
                    }),
                ];
                let over = [v[0] - u[0], v[1] - u[1], v[2] - u[2]];
                let (gs, ds, bs) = (Dual::var(u[0], 0), Dual::var(u[1], 1), Dual::var(u[2], 2));
                let bs0 = if m.body.is_some() { Dual::of(0.0) } else { bs };
                s.flow(turn((*d, *sr)), m.amps(gs, ds, bs0), &ctl, &over);
                s.ohms(
                    (*d, *sr),
                    s.gmin + if m.rds > 0.0 { 1.0 / m.rds } else { 0.0 },
                );
                if m.gate > 0.0 {
                    let (q, bulk) = m.under(gs, ds);
                    s.store(turn((*g, *sr)), q * 0.5, &ctl, &over);
                    s.store(turn((*g, *d)), q * 0.5, &ctl, &over);
                    s.store(turn((*g, b)), bulk, &ctl, &over);
                }
                for (c, p) in [(m.cgs, (*g, *sr)), (m.cgd, (*g, *d)), (m.cgb, (*g, b))] {
                    if c > 0.0 {
                        let q = Dual {
                            v: c * s.volts(p),
                            d: [c],
                        };
                        s.store(p, q, &[p], &[0.0]);
                    }
                }
                if m.cgd_most > 0.0 {
                    let p = turn((*g, *d));
                    let q = m.miller(Dual::var(s.volts(p), 0));
                    s.store(p, q, &[p], &[0.0]);
                }
                if let Some(body) = &m.body {
                    s.diode(turn((*sr, *d)), body);
                } else {
                    for (j, leak, v) in [(&m.jd, m.leak, bs - ds), (&m.js, m.leak, bs)] {
                        let to = if std::ptr::eq(j, &m.jd) { *d } else { *sr };
                        let i = ((v / m.vt).exp() - 1.0) * leak;
                        s.flow(turn((b, to)), i, &ctl, &over);
                        s.store(turn((b, to)), j.charge(v), &ctl, &over);
                        s.ohms((b, to), s.gmin);
                    }
                }
                for (r, p) in [(m.rd, (n[0], *d)), (m.rg, (n[1], *g)), (m.rs, (n[2], *sr))] {
                    if r > 0.0 {
                        s.ohms(p, 1.0 / r);
                    }
                }
            }
            Kind::S {
                on: ron,
                off,
                low,
                high,
                latch,
            } => {
                if *latch {
                    s.ohms((n[0], n[1]), 1.0 / if on { ron } else { off });
                    return;
                }
                // Between open and closed its resistance goes evenly on a log scale.
                let ctl = [(n[0], n[1]), (n[2], n[3])];
                let (v, c) = (
                    Dual::var(s.volts(ctl[0]), 0),
                    Dual::<2>::var(s.volts(ctl[1]), 1),
                );
                let w = ((c - *low) / (high - low))
                    .max(Dual::of(0.0))
                    .min(Dual::of(1.0));
                let w = w * w * (-w * 2.0 + 3.0);
                let g = (w * (off / ron).ln() - off.ln()).exp();
                s.flow(ctl[0], v * g, &ctl, &[0.0; 2]);
            }
            Kind::T {
                on: ron,
                off,
                closed,
                at,
            } => {
                let flips = if s.still {
                    0
                } else {
                    at.iter().filter(|t| **t < s.t).count()
                };
                let on = *closed ^ (flips % 2 == 1);
                s.ohms((n[0], n[1]), 1.0 / if on { ron } else { off });
            }
            Kind::Amp { m, stage } => {
                let [p, i, o, vp, vn] = [n[0], n[1], n[2], n[3], n[4]];
                let st = *stage;
                s.ohms((p, i), 1.0 / m.rin);
                for x in [p, i] {
                    s.row(x, m.bias);
                }
                // One stage whose amps are limited fills a 100 pF capacitor.
                let c = 100e-12;
                let (gm, most) = (2.0 * PI * m.hz * c, m.slew * c);
                let u = Dual::<1>::var(s.volts((p, i)), 0);
                s.flow(
                    (0, st),
                    ((u + m.offset) * (gm / most)).tanh() * most,
                    &[(p, i)],
                    &[0.0],
                );
                let q = Dual {
                    v: c * s.x[st],
                    d: [c],
                };
                s.store((st, 0), q, &[(st, 0)], &[0.0]);
                let ctl = [(st, 0), (vp, 0), (vn, 0)];
                let [v, hi, lo] = [
                    Dual::<3>::var(s.x[st], 0),
                    Dual::var(s.x[vp], 1),
                    Dual::var(s.x[vn], 2),
                ];
                let mut leak = (v - (hi + lo) * 0.5) * (gm / m.gain);
                let past = |x: Dual<3>| {
                    if x.v > 0.0 {
                        x * x / (x + 0.01) * (most / 0.005)
                    } else {
                        Dual::of(0.0)
                    }
                };
                leak = leak + past(v - hi + m.top) - past(lo + m.bottom - v);
                s.flow((st, 0), leak, &ctl, &[0.0; 3]);
                let ctl = [(st, o)];
                let out = (Dual::var(s.volts((st, o)), 0) / (m.rout * m.amps)).tanh() * m.amps;
                let none = Dual::of(0.0);
                s.flow(
                    (vp, o),
                    if m.open { none } else { out.max(none) },
                    &ctl,
                    &[0.0],
                );
                s.flow((o, vn), (-out).max(none), &ctl, &[0.0]);
                // It draws its own amps once it has a volt or so.
                let ctl = [(vp, vn)];
                s.flow(
                    (vp, vn),
                    Dual::var(s.volts(ctl[0]), 0).tanh() * m.idle,
                    &ctl,
                    &[0.0],
                );
            }
            Kind::Reg(m) => {
                let [i, mid, o] = [n[0], n[1], n[2]];
                let fb = n.get(3).copied().unwrap_or(mid);
                let ctl = [(i, mid), (o, mid), (fb, mid)];
                let [vi, vo, vf] = [0, 1, 2].map(|k| Dual::<3>::var(s.volts(ctl[k]), k));
                let want = if m.feedback {
                    (-vf + m.volts) * 2000.0
                } else {
                    Dual::of(m.volts)
                };
                let give = ((want.min(vi - m.drop) - vo) / (m.rout * m.amps)).tanh() * m.amps;
                s.flow((i, o), give.max(Dual::of(0.0)), &ctl, &[0.0; 3]);
                let ctl = [(i, mid)];
                let u = Dual::<1>::var(s.volts(ctl[0]), 0);
                s.flow((i, mid), u.max(Dual::of(0.0)).tanh() * m.idle, &ctl, &[0.0]);
                s.ohms((o, mid), 1e-7);
            }
            Kind::Timer { rout, top, rdis } => {
                let [o, dis, vp, vn] = [n[5], n[6], n[7], n[8]];
                // Both halves are always written, so the pattern stays the same.
                let u = (Dual::<1>::var(s.volts((vp, o)), 0) - *top) / *rout;
                s.flow(
                    (vp, o),
                    if on { u } else { Dual::of(0.0) },
                    &[(vp, o)],
                    &[0.0],
                );
                s.ohms((o, vn), if on { 0.0 } else { 1.0 / rout });
                s.ohms((dis, vn), if on { 1e-10 } else { 1.0 / rdis });
            }
        }
    }
    /// A branch whose volts are given: V(a) - V(b) = e.
    fn branch(&self, s: &mut Sheet, br: usize, e: f64, d: &[(Pair, f64)]) {
        let (a, b, i) = (self.nodes[0], self.nodes[1], s.x[br]);
        s.row(a, i);
        s.row(b, -i);
        let v = s.volts((a, b)) - e;
        s.row(br, v);
        s.busy[br] += s.x[a].abs() + s.x[b].abs() + e.abs();
        s.g.extend([(a, br, 1.0), (b, br, -1.0), (br, a, 1.0), (br, b, -1.0)]);
        for ((p, m), d) in d {
            s.g.extend([(br, *p, -d), (br, *m, *d)]);
        }
    }

    /// Parts that click over: how far past the point they are, as
    /// (state now, how far towards leaving it).
    pub fn click(&self, x: &[f64], on: bool) -> Option<(bool, f64)> {
        let n = &self.nodes;
        match &self.kind {
            Kind::S {
                low,
                high,
                latch: true,
                ..
            } => {
                let v = x[n[2]] - x[n[3]];
                Some(if on {
                    (v >= *low, low - v)
                } else {
                    (v > *high, v - high)
                })
            }
            Kind::Timer { .. } => {
                let v = |k: usize| x[n[k]];
                let reset = 0.7 - (v(4) - v(8));
                let (trig, thr) = (v(1) - v(0), v(2) - v(3));
                if reset > 0.0 {
                    return Some((false, reset));
                }
                Some(if on {
                    (
                        trig > 0.0 || thr <= 0.0,
                        if trig > 0.0 { -trig } else { thr },
                    )
                } else {
                    (trig > 0.0, trig)
                })
            }
            _ => None,
        }
    }

    /// Its noise: from, to, amps squared per hertz at 1 Hz scale, and the share that falls with frequency.
    pub fn noise(&self, x: &[f64], kelvin: f64) -> Vec<(usize, usize, f64, f64)> {
        let n = &self.nodes;
        let heat = |r: f64| 4.0 * K * kelvin / r;
        let flick = |kf: f64, af: f64, i: f64| if kf > 0.0 { kf * i.abs().powf(af) } else { 0.0 };
        match &self.kind {
            Kind::R { ohms } => vec![(n[0], n[1], heat(*ohms), 0.0)],
            Kind::D(m) => {
                let i = m.amps(Dual::<1>::of(x[n[0]] - x[n[1]])).0.v;
                vec![(n[0], n[1], 2.0 * Q * i.abs(), flick(m.kf, m.af, i))]
            }
            Kind::Q {
                m,
                at: [c, b, e],
                pnp,
            } => {
                let s = if *pnp { -1.0 } else { 1.0 };
                let [ce, be, bc, ..] =
                    m.run(Dual::of(s * (x[*b] - x[*e])), Dual::of(s * (x[*b] - x[*c])));
                let mut l = vec![
                    (*c, *e, 2.0 * Q * ce.v.abs(), 0.0),
                    (*b, *e, 2.0 * Q * be.v.abs(), flick(m.kf, m.af, be.v)),
                    (*b, *c, 2.0 * Q * bc.v.abs(), 0.0),
                ];
                for (r, a, i) in [(m.rc, n[0], *c), (m.rb, n[1], *b), (m.re, n[2], *e)] {
                    if r > 0.0 {
                        l.push((a, i, heat(r), 0.0));
                    }
                }
                l
            }
            Kind::M {
                m,
                at: [d, g, sr],
                pmos,
            } => {
                let s = if *pmos { -1.0 } else { 1.0 };
                let v = |a: usize, b: usize, k: usize| Dual::<3>::var(s * (x[a] - x[b]), k);
                let bulk = if m.body.is_some() {
                    Dual::of(0.0)
                } else {
                    v(n[3], *sr, 2)
                };
                let i = m.amps(v(*g, *sr, 0), v(*d, *sr, 1), bulk);
                let gm = i.d[0].abs() + i.d[1].abs();
                let area = m.cox * m.width * m.length;
                let f = if area > 0.0 {
                    flick(m.kf, m.af, i.v) / (m.cox * m.length * m.length)
                } else {
                    0.0
                };
                vec![(*d, *sr, 8.0 / 3.0 * K * kelvin * gm, f)]
            }
            Kind::Amp { m, stage } => {
                let gm = 2.0 * PI * m.hz * 100e-12;
                vec![(0, *stage, (m.noise * gm).powi(2), 0.0)]
            }
            _ => vec![],
        }
    }
}
