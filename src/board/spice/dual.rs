//! A number that carries how it changes with N others, so a part's slope is
//! always the slope of the very formula that gave its current.
use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug)]
pub struct Dual<const N: usize> {
    pub v: f64,
    pub d: [f64; N],
}

impl<const N: usize> Dual<N> {
    pub fn of(v: f64) -> Self {
        Dual { v, d: [0.0; N] }
    }
    /// The i-th of the numbers the others change with.
    pub fn var(v: f64, i: usize) -> Self {
        let mut d = [0.0; N];
        d[i] = 1.0;
        Dual { v, d }
    }
    /// A function whose value and slope at `self.v` are known.
    pub fn chain(self, v: f64, slope: f64) -> Self {
        Dual {
            v,
            d: self.d.map(|d| if d == 0.0 { 0.0 } else { d * slope }),
        }
    }
    /// Goes on straight past 80, so nothing overflows.
    pub fn exp(self) -> Self {
        if self.v > 80.0 {
            let e = 80f64.exp();
            self.chain(e * (1.0 + self.v - 80.0), e)
        } else {
            let e = self.v.exp();
            self.chain(e, e)
        }
    }
    pub fn ln(self) -> Self {
        self.chain(self.v.ln(), 1.0 / self.v)
    }
    pub fn sqrt(self) -> Self {
        let r = self.v.max(0.0).sqrt();
        self.chain(r, 0.5 / r.max(1e-12))
    }
    pub fn tanh(self) -> Self {
        let t = self.v.tanh();
        self.chain(t, 1.0 - t * t)
    }
    pub fn max(self, o: Self) -> Self {
        if self.v >= o.v { self } else { o }
    }
    pub fn min(self, o: Self) -> Self {
        if self.v <= o.v { self } else { o }
    }
}

impl<const N: usize> Add for Dual<N> {
    type Output = Self;
    fn add(mut self, o: Self) -> Self {
        self.v += o.v;
        for i in 0..N {
            self.d[i] += o.d[i];
        }
        self
    }
}
impl<const N: usize> Sub for Dual<N> {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        self + -o
    }
}
impl<const N: usize> Neg for Dual<N> {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}
impl<const N: usize> Mul for Dual<N> {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        let mut r = Self::of(self.v * o.v);
        for i in 0..N {
            r.d[i] = self.d[i] * o.v + self.v * o.d[i];
        }
        r
    }
}
impl<const N: usize> Div for Dual<N> {
    type Output = Self;
    fn div(self, o: Self) -> Self {
        let q = self.v / o.v;
        let mut r = Self::of(q);
        for i in 0..N {
            r.d[i] = (self.d[i] - q * o.d[i]) / o.v;
        }
        r
    }
}
impl<const N: usize> Add<f64> for Dual<N> {
    type Output = Self;
    fn add(mut self, o: f64) -> Self {
        self.v += o;
        self
    }
}
impl<const N: usize> Sub<f64> for Dual<N> {
    type Output = Self;
    fn sub(mut self, o: f64) -> Self {
        self.v -= o;
        self
    }
}
impl<const N: usize> Mul<f64> for Dual<N> {
    type Output = Self;
    fn mul(mut self, o: f64) -> Self {
        self.v *= o;
        for d in &mut self.d {
            *d *= o;
        }
        self
    }
}
impl<const N: usize> Div<f64> for Dual<N> {
    type Output = Self;
    fn div(self, o: f64) -> Self {
        self * (1.0 / o)
    }
}
