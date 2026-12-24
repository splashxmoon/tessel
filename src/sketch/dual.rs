//! Numbers that carry their own slopes, so a rule is written once and its
//! gradient comes with it.
use std::ops::{Add, Mul, Neg, Sub};

/// The most numbers one equation depends on.
pub const MOST: usize = 12;

#[derive(Clone, Copy)]
pub struct Dual {
    pub v: f64,
    pub d: [f64; MOST],
}
impl Dual {
    pub fn just(v: f64) -> Dual {
        Dual { v, d: [0.0; MOST] }
    }
    pub fn var(v: f64, i: usize) -> Dual {
        let mut d = [0.0; MOST];
        d[i] = 1.0;
        Dual { v, d }
    }
    /// A function of this number with the given value and slope.
    fn chain(self, v: f64, slope: f64) -> Dual {
        Dual {
            v,
            d: self.d.map(|d| d * slope),
        }
    }
    pub fn sqrt(self) -> Dual {
        let r = self.v.max(0.0).sqrt();
        self.chain(r, 0.5 / r.max(1e-12))
    }
    pub fn over(self, o: Dual) -> Dual {
        let k = if o.v.abs() < 1e-12 {
            1e-12f64.copysign(o.v)
        } else {
            o.v
        };
        self * o.chain(1.0 / k, -1.0 / (k * k))
    }
    /// The angle of the direction (x, y).
    pub fn angle(x: Dual, y: Dual) -> Dual {
        let l = (x.v * x.v + y.v * y.v).max(1e-24);
        let mut d = [0.0; MOST];
        for i in 0..MOST {
            d[i] = (x.v * y.d[i] - y.v * x.d[i]) / l;
        }
        Dual {
            v: y.v.atan2(x.v),
            d,
        }
    }
    pub fn times(self, k: f64) -> Dual {
        self.chain(self.v * k, k)
    }
    pub fn plus(mut self, k: f64) -> Dual {
        self.v += k;
        self
    }
}
impl Add for Dual {
    type Output = Dual;
    fn add(mut self, o: Dual) -> Dual {
        self.v += o.v;
        for i in 0..MOST {
            self.d[i] += o.d[i];
        }
        self
    }
}
impl Sub for Dual {
    type Output = Dual;
    fn sub(mut self, o: Dual) -> Dual {
        self.v -= o.v;
        for i in 0..MOST {
            self.d[i] -= o.d[i];
        }
        self
    }
}
impl Mul for Dual {
    type Output = Dual;
    fn mul(self, o: Dual) -> Dual {
        let mut d = [0.0; MOST];
        for i in 0..MOST {
            d[i] = self.d[i] * o.v + self.v * o.d[i];
        }
        Dual { v: self.v * o.v, d }
    }
}
impl Neg for Dual {
    type Output = Dual;
    fn neg(self) -> Dual {
        self.times(-1.0)
    }
}

/// A pair of them: a point or a direction.
#[derive(Clone, Copy)]
pub struct Two(pub Dual, pub Dual);
impl Two {
    pub fn dot(self, o: Two) -> Dual {
        self.0 * o.0 + self.1 * o.1
    }
    pub fn cross(self, o: Two) -> Dual {
        self.0 * o.1 - self.1 * o.0
    }
    pub fn size(self) -> Dual {
        self.dot(self).sqrt()
    }
    pub fn unit(self) -> Two {
        let l = self.size();
        Two(self.0.over(l), self.1.over(l))
    }
    pub fn times(self, k: Dual) -> Two {
        Two(self.0 * k, self.1 * k)
    }
    /// Turned about the origin.
    pub fn turned(self, cos: f64, sin: f64) -> Two {
        Two(
            self.0.times(cos) - self.1.times(sin),
            self.0.times(sin) + self.1.times(cos),
        )
    }
}
impl Add for Two {
    type Output = Two;
    fn add(self, o: Two) -> Two {
        Two(self.0 + o.0, self.1 + o.1)
    }
}
impl Sub for Two {
    type Output = Two;
    fn sub(self, o: Two) -> Two {
        Two(self.0 - o.0, self.1 - o.1)
    }
}
