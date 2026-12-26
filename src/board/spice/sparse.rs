//! Sparse linear equations, over real and over complex numbers: a column at a
//! time (Gilbert and Peierls), fewest neighbours first, with a pivot taken off
//! the diagonal only where the diagonal is weak.
use std::collections::BTreeSet;
use std::ops::{Add, Div, Mul, Neg, Sub};

pub trait Num:
    Copy
    + Default
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
{
    fn size(self) -> f64;
}
impl Num for f64 {
    fn size(self) -> f64 {
        self.abs()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}
pub const fn cx(re: f64, im: f64) -> Complex {
    Complex { re, im }
}
impl Add for Complex {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        cx(self.re + o.re, self.im + o.im)
    }
}
impl Sub for Complex {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        cx(self.re - o.re, self.im - o.im)
    }
}
impl Mul for Complex {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        cx(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
}
impl Div for Complex {
    type Output = Self;
    fn div(self, o: Self) -> Self {
        let d = o.re * o.re + o.im * o.im;
        cx(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
        )
    }
}
impl Neg for Complex {
    type Output = Self;
    fn neg(self) -> Self {
        cx(-self.re, -self.im)
    }
}
impl Num for Complex {
    fn size(self) -> f64 {
        self.re.hypot(self.im)
    }
}

/// Where a matrix has entries, column by column.
#[derive(Clone, Debug, Default)]
pub struct Pattern {
    pub n: usize,
    start: Vec<usize>,
    row: Vec<usize>,
    order: Vec<usize>,
}

const NONE: usize = usize::MAX;

impl Pattern {
    /// The pattern, and for each (row, column) given the slot it adds into.
    pub fn new(n: usize, at: &[(usize, usize)]) -> (Pattern, Vec<usize>) {
        let mut cols = vec![BTreeSet::new(); n];
        for &(r, c) in at {
            cols[c].insert(r);
        }
        let (mut start, mut row) = (vec![0], vec![]);
        for c in &cols {
            row.extend(c.iter().copied());
            start.push(row.len());
        }
        let slot = at
            .iter()
            .map(|&(r, c)| start[c] + row[start[c]..start[c + 1]].binary_search(&r).unwrap())
            .collect();
        let order = fewest_first(n, at);
        (
            Pattern {
                n,
                start,
                row,
                order,
            },
            slot,
        )
    }
    pub fn len(&self) -> usize {
        self.row.len()
    }
}

/// Minimum degree on the pattern and its mirror image.
fn fewest_first(n: usize, at: &[(usize, usize)]) -> Vec<usize> {
    let mut near = vec![BTreeSet::new(); n];
    for &(r, c) in at {
        if r != c {
            near[r].insert(c);
            near[c].insert(r);
        }
    }
    let mut left: BTreeSet<(usize, usize)> = (0..n).map(|i| (near[i].len(), i)).collect();
    let mut order = Vec::with_capacity(n);
    while let Some((_, i)) = left.pop_first() {
        order.push(i);
        let around: Vec<usize> = std::mem::take(&mut near[i]).into_iter().collect();
        for &a in &around {
            left.remove(&(near[a].len(), a));
            near[a].remove(&i);
            for &b in &around {
                if a != b {
                    near[a].insert(b);
                }
            }
            left.insert((near[a].len(), a));
        }
    }
    order
}

/// A matrix taken apart into a lower and an upper triangle.
pub struct Lu<T> {
    n: usize,
    /// The place in the elimination each row has.
    place: Vec<usize>,
    lstart: Vec<usize>,
    lrow: Vec<usize>,
    lval: Vec<T>,
    ustart: Vec<usize>,
    urow: Vec<usize>,
    uval: Vec<T>,
    diag: Vec<T>,
    order: Vec<usize>,
}

impl<T: Num> Lu<T> {
    /// Fails with the column that nothing holds.
    pub fn new(p: &Pattern, a: &[T]) -> Result<Lu<T>, usize> {
        let n = p.n;
        let mut lu = Lu {
            n,
            place: vec![NONE; n],
            lstart: vec![0],
            lrow: vec![],
            lval: vec![],
            ustart: vec![0],
            urow: vec![],
            uval: vec![],
            diag: vec![],
            order: p.order.clone(),
        };
        let mut x = vec![T::default(); n];
        let mut seen = vec![NONE; n];
        let mut topo: Vec<usize> = vec![];
        let mut stack: Vec<(usize, usize)> = vec![];
        for k in 0..n {
            let col = p.order[k];
            topo.clear();
            for &r0 in &p.row[p.start[col]..p.start[col + 1]] {
                if seen[r0] == k {
                    continue;
                }
                seen[r0] = k;
                stack.push((r0, 0));
                while let Some(&(r, i)) = stack.last() {
                    let j = lu.place[r];
                    let kids = if j == NONE {
                        &[][..]
                    } else {
                        &lu.lrow[lu.lstart[j]..lu.lstart[j + 1]]
                    };
                    if let Some(&c) = kids.get(i) {
                        stack.last_mut().unwrap().1 += 1;
                        if seen[c] != k {
                            seen[c] = k;
                            stack.push((c, 0));
                        }
                    } else {
                        topo.push(r);
                        stack.pop();
                    }
                }
            }
            for &r in &topo {
                x[r] = T::default();
            }
            for s in p.start[col]..p.start[col + 1] {
                x[p.row[s]] = a[s];
            }
            for &r in topo.iter().rev() {
                let j = lu.place[r];
                if j == NONE {
                    continue;
                }
                let v = x[r];
                lu.urow.push(j);
                for s in lu.lstart[j]..lu.lstart[j + 1] {
                    let i = lu.lrow[s];
                    x[i] = x[i] - lu.lval[s] * v;
                }
            }
            let (mut best, mut most) = (NONE, 0.0);
            for &r in &topo {
                if lu.place[r] == NONE && x[r].size() >= most {
                    (best, most) = (r, x[r].size());
                }
            }
            if best == NONE || most.is_nan() || most < 1e-30 {
                return Err(col);
            }
            if seen[col] == k && lu.place[col] == NONE && x[col].size() > 1e-3 * most {
                best = col;
            }
            let from = lu.ustart[k];
            lu.urow[from..].sort_unstable();
            // Rows by place, to read the values back in that order.
            let mut by: Vec<(usize, T)> = topo
                .iter()
                .filter(|r| lu.place[**r] != NONE)
                .map(|r| (lu.place[*r], x[*r]))
                .collect();
            by.sort_unstable_by_key(|e| e.0);
            lu.uval.extend(by.iter().map(|e| e.1));
            lu.ustart.push(lu.urow.len());
            let pivot = x[best];
            lu.diag.push(pivot);
            for &r in &topo {
                if lu.place[r] == NONE && r != best {
                    lu.lrow.push(r);
                    lu.lval.push(x[r] / pivot);
                }
            }
            lu.lstart.push(lu.lrow.len());
            lu.place[best] = k;
        }
        for r in &mut lu.lrow {
            *r = lu.place[*r];
        }
        Ok(lu)
    }

    /// The same again with other numbers and the same pivots. False when they
    /// have become too weak for that.
    pub fn again(&mut self, p: &Pattern, a: &[T]) -> bool {
        let mut w = vec![T::default(); self.n];
        for k in 0..self.n {
            let col = self.order[k];
            for s in p.start[col]..p.start[col + 1] {
                w[self.place[p.row[s]]] = a[s];
            }
            for s in self.ustart[k]..self.ustart[k + 1] {
                let j = self.urow[s];
                let v = w[j];
                self.uval[s] = v;
                w[j] = T::default();
                for t in self.lstart[j]..self.lstart[j + 1] {
                    let i = self.lrow[t];
                    w[i] = w[i] - self.lval[t] * v;
                }
            }
            let pivot = w[k];
            w[k] = T::default();
            let mut most = 0.0f64;
            for t in self.lstart[k]..self.lstart[k + 1] {
                let i = self.lrow[t];
                most = most.max(w[i].size());
                self.lval[t] = w[i] / pivot;
                w[i] = T::default();
            }
            let s = pivot.size();
            if s.is_nan() || s < 1e-30 || s < 1e-3 * most {
                return false;
            }
            self.diag[k] = pivot;
        }
        true
    }

    pub fn solve(&self, b: &mut [T]) {
        let mut y = vec![T::default(); self.n];
        for i in 0..self.n {
            y[self.place[i]] = b[i];
        }
        for k in 0..self.n {
            let v = y[k];
            for s in self.lstart[k]..self.lstart[k + 1] {
                let i = self.lrow[s];
                y[i] = y[i] - self.lval[s] * v;
            }
        }
        for k in (0..self.n).rev() {
            y[k] = y[k] / self.diag[k];
            let v = y[k];
            for s in self.ustart[k]..self.ustart[k + 1] {
                let i = self.urow[s];
                y[i] = y[i] - self.uval[s] * v;
            }
        }
        for k in 0..self.n {
            b[self.order[k]] = y[k];
        }
    }

    /// The equations with rows and columns changed over.
    pub fn solve_turned(&self, b: &mut [T]) {
        let mut y: Vec<T> = self.order.iter().map(|&c| b[c]).collect();
        for k in 0..self.n {
            let mut v = y[k];
            for s in self.ustart[k]..self.ustart[k + 1] {
                v = v - self.uval[s] * y[self.urow[s]];
            }
            y[k] = v / self.diag[k];
        }
        for k in (0..self.n).rev() {
            for s in self.lstart[k]..self.lstart[k + 1] {
                y[k] = y[k] - self.lval[s] * y[self.lrow[s]];
            }
        }
        for i in 0..self.n {
            b[i] = y[self.place[i]];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_what_multiplying_undoes() {
        // A scattered matrix with holes on its diagonal, as voltage sources leave.
        let n = 40;
        let mut seed = 7u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let mut at = vec![];
        for i in 0..n {
            at.push((i, (i + 1) % n));
            at.push(((i + 1) % n, i));
            if i % 5 != 0 {
                at.push((i, i));
            }
            at.push((i, (rnd() * n as f64) as usize % n));
        }
        let (p, slot) = Pattern::new(n, &at);
        let mut lu: Option<Lu<f64>> = None;
        for _ in 0..3 {
            let mut a = vec![0.0; p.len()];
            let v: Vec<f64> = at.iter().map(|_| rnd() * 4.0 - 1.0).collect();
            for (s, v) in slot.iter().zip(&v) {
                a[*s] += v;
            }
            let want: Vec<f64> = (0..n).map(|i| i as f64 - 11.0).collect();
            let (mut b, mut bt) = (vec![0.0; n], vec![0.0; n]);
            for (&(r, c), v) in at.iter().zip(&v) {
                b[r] += v * want[c];
                bt[c] += v * want[r];
            }
            if !lu.as_mut().is_some_and(|l| l.again(&p, &a)) {
                lu = Some(Lu::new(&p, &a).unwrap());
            }
            let l = lu.as_ref().unwrap();
            l.solve(&mut b);
            l.solve_turned(&mut bt);
            for i in 0..n {
                assert!((b[i] - want[i]).abs() < 1e-7, "{i}: {}", b[i]);
                assert!((bt[i] - want[i]).abs() < 1e-7, "{i} turned: {}", bt[i]);
            }
        }
    }

    #[test]
    fn says_which_column_nothing_holds() {
        let (p, _) = Pattern::new(2, &[(0, 0), (1, 1)]);
        assert_eq!(Lu::new(&p, &[1.0, 0.0]).err(), Some(1));
    }
}
