//! Moves the numbers of a sketch as little as it can until every equation
//! holds: damped Gauss-Newton with the smallest step that does.
use super::form::{Arg, Eq};

/// Equations that hang together, in an order that keeps neighbours close.
pub struct Island {
    pub eqs: Vec<usize>,
}

/// The equations sorted into groups that share no numbers.
pub fn islands(eqs: &[Eq], vars: usize) -> Vec<Island> {
    let mut by: Vec<Vec<usize>> = vec![Vec::new(); vars];
    for (i, e) in eqs.iter().enumerate() {
        for a in &e.args {
            if let Arg::Var(v) = a
                && by[*v].last() != Some(&i)
            {
                by[*v].push(i);
            }
        }
    }
    let near = |i: usize| {
        let mut l: Vec<usize> = eqs[i]
            .args
            .iter()
            .filter_map(|a| match a {
                Arg::Var(v) => Some(*v),
                Arg::Is(_) => None,
            })
            .flat_map(|v| by[v].iter().copied())
            .filter(|j| *j != i)
            .collect();
        l.sort_unstable();
        l.dedup();
        l
    };
    let all: Vec<Vec<usize>> = (0..eqs.len()).map(near).collect();
    let mut seen = vec![false; eqs.len()];
    let mut start: Vec<usize> = (0..eqs.len()).collect();
    start.sort_by_key(|i| all[*i].len());
    let mut out = Vec::new();
    for s in start {
        if seen[s] {
            continue;
        }
        let mut order = vec![s];
        seen[s] = true;
        let mut at = 0;
        while at < order.len() {
            let mut next: Vec<usize> = all[order[at]]
                .iter()
                .copied()
                .filter(|j| !seen[*j])
                .collect();
            next.sort_by_key(|j| all[*j].len());
            for j in next {
                seen[j] = true;
                order.push(j);
            }
            at += 1;
        }
        order.reverse();
        out.push(Island { eqs: order });
    }
    out
}

/// A symmetric matrix kept from the first entry of each row to its diagonal.
#[derive(Default)]
struct Skyline {
    first: Vec<usize>,
    at: Vec<usize>,
    v: Vec<f64>,
}
impl Skyline {
    fn shaped(first: Vec<usize>) -> Skyline {
        let mut at = Vec::with_capacity(first.len() + 1);
        let mut n = 0;
        for (i, f) in first.iter().enumerate() {
            at.push(n);
            n += i + 1 - f;
        }
        at.push(n);
        Skyline {
            first,
            at,
            v: vec![0.0; n],
        }
    }
    fn row(&self, i: usize) -> &[f64] {
        &self.v[self.at[i]..self.at[i + 1]]
    }
    /// Into its lower root, in place. False when it is not positive.
    fn root(&mut self) -> bool {
        for i in 0..self.first.len() {
            let fi = self.first[i];
            for j in fi..=i {
                let fj = self.first[j];
                let from = fi.max(fj);
                let (done, rest) = self.v.split_at_mut(self.at[i]);
                let ri = &mut rest[..i + 1 - fi];
                let sum = if j == i {
                    ri[from - fi..j - fi].iter().map(|v| v * v).sum::<f64>()
                } else {
                    let rj = &done[self.at[j]..self.at[j + 1]];
                    dot(&ri[from - fi..j - fi], &rj[from - fj..j - fj])
                };
                let v = ri[j - fi] - sum;
                ri[j - fi] = if j == i {
                    if v <= 0.0 {
                        return false;
                    }
                    v.sqrt()
                } else {
                    v / done[self.at[j + 1] - 1]
                };
            }
        }
        true
    }
    fn solve(&self, b: &mut [f64]) {
        for i in 0..b.len() {
            let r = self.row(i);
            let l = r.len() - 1;
            b[i] = (b[i] - dot(&r[..l], &b[self.first[i]..i])) / r[l];
        }
        for i in (0..b.len()).rev() {
            let r = self.row(i);
            let l = r.len() - 1;
            b[i] /= r[l];
            let v = b[i];
            for (k, a) in r[..l].iter().enumerate() {
                b[self.first[i] + k] -= a * v;
            }
        }
    }
}
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    // Four at a time, so the compiler can use the wide registers.
    let n = a.len().min(b.len());
    let (mut s, whole) = ([0.0; 4], n / 4 * 4);
    for (x, y) in a[..whole].chunks_exact(4).zip(b[..whole].chunks_exact(4)) {
        for k in 0..4 {
            s[k] += x[k] * y[k];
        }
    }
    let rest: f64 = (whole..n).map(|i| a[i] * b[i]).sum();
    s[0] + s[1] + s[2] + s[3] + rest
}

/// How near is near enough, against the size of the sketch.
pub const CLOSE: f64 = 1e-10;

/// Brings one island to where its equations hold, from where `x` is. `part`
/// is how much of the way to their new sizes to go. Says how far off it is
/// left.
pub fn relax(eqs: &[Eq], isle: &Island, x: &mut [f64], stiff: &[f64], size: f64, part: f64) -> f64 {
    let n = isle.eqs.len();
    let goal = CLOSE * size;
    let k = |e: &Eq| e.from + (e.k - e.from) * part;
    let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut r = vec![0.0; n];
    let look = |x: &[f64], rows: &mut [Vec<(usize, f64)>], r: &mut [f64]| {
        for (i, e) in isle.eqs.iter().enumerate() {
            r[i] = eqs[*e].row(x, k(&eqs[*e]), &mut rows[i]);
        }
    };
    let worst = |r: &[f64]| r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let total = |r: &[f64]| dot(r, r);
    look(x, &mut rows, &mut r);
    let mut off = worst(&r);
    if off <= goal {
        return off;
    }
    // Which equations share each number, and the shape of the matrix.
    let mut vars: Vec<usize> = isle
        .eqs
        .iter()
        .flat_map(|e| eqs[*e].args.iter())
        .filter_map(|a| match a {
            Arg::Var(v) => Some(*v),
            Arg::Is(_) => None,
        })
        .collect();
    vars.sort_unstable();
    vars.dedup();
    let local = |v: usize| vars.binary_search(&v).unwrap();
    let mut first_of = vec![usize::MAX; vars.len()];
    let mut first: Vec<usize> = (0..n).collect();
    for (i, e) in isle.eqs.iter().enumerate() {
        for a in &eqs[*e].args {
            if let Arg::Var(v) = a {
                let v = local(*v);
                first_of[v] = first_of[v].min(i);
                first[i] = first[i].min(first_of[v]);
            }
        }
    }
    let mut trial_rows = rows.clone();
    let mut trial_r = r.clone();
    let mut damp = 1e-10;
    let mut slow = 0;
    let mut users: Vec<Vec<(usize, f64)>> = vec![Vec::new(); vars.len()];
    let mut next = x.to_vec();
    for _ in 0..100 {
        users.iter_mut().for_each(Vec::clear);
        for (i, row) in rows.iter().enumerate() {
            for (v, d) in row {
                users[local(*v)].push((i, *d));
            }
        }
        let mut m = Skyline::shaped(first.clone());
        for (u, v) in users.iter().zip(&vars) {
            for (a, (i, di)) in u.iter().enumerate() {
                for (j, dj) in &u[..=a] {
                    let at = m.at[*i] + j - m.first[*i];
                    m.v[at] += di * dj * stiff[*v];
                }
            }
        }
        for i in 0..n {
            let d = m.at[i + 1] - 1;
            m.v[d] += damp;
        }
        if !m.root() {
            damp = (damp * 100.0f64).max(1e-9);
            if damp > 1e4 {
                break;
            }
            continue;
        }
        let mut y = r.clone();
        m.solve(&mut y);
        let mut step = vec![0.0; vars.len()];
        for (row, y) in rows.iter().zip(&y) {
            for (v, d) in row {
                step[local(*v)] -= d * y * stiff[*v];
            }
        }
        // Long leaps are where a shape would turn itself inside out.
        let long = worst(&step) / (0.35 * size);
        if long > 1.0 {
            step.iter_mut().for_each(|s| *s /= long);
        }
        let before = total(&r);
        next.copy_from_slice(x);
        for (v, s) in vars.iter().zip(&step) {
            next[*v] += s;
        }
        look(&next, &mut trial_rows, &mut trial_r);
        let after = total(&trial_r);
        if after.is_finite() && after < before {
            x.copy_from_slice(&next);
            std::mem::swap(&mut rows, &mut trial_rows);
            std::mem::swap(&mut r, &mut trial_r);
            damp = (damp * 0.1).max(1e-12);
            off = worst(&r);
            if off <= goal {
                break;
            }
            slow = if after > before * 0.98 { slow + 1 } else { 0 };
            if slow > 8 {
                break;
            }
        } else {
            if off <= goal * 100.0 {
                break;
            }
            damp = (damp * 30.0f64).max(1e-6);
            if damp > 1e6 {
                break;
            }
        }
    }
    off
}
