//! The linear algebra of joints: rows that say how bodies may move against
//! each other, a direct solver for those that always hold, and an iterative
//! one for those with limits (motors, friction, stops, contact).
use super::{M, V, dot, scale, turned};

/// How a body moves: its centre's speed, then its turning, in the world.
pub type Speed = [f64; 6];

/// One rate of change across up to four bodies: the sum of `term . speed`.
/// An impulse on the row pushes each body along the same term.
#[derive(Clone, Copy, Debug, Default)]
pub struct Row {
    pub n: usize,
    pub terms: [(usize, Speed); 4],
}

pub fn six(a: V, b: V) -> Speed {
    [a[0], a[1], a[2], b[0], b[1], b[2]]
}
pub fn halves(s: &Speed) -> (V, V) {
    ([s[0], s[1], s[2]], [s[3], s[4], s[5]])
}
fn dot6(a: &Speed, b: &Speed) -> f64 {
    (0..6).map(|k| a[k] * b[k]).sum()
}

impl Row {
    pub fn add(&mut self, body: usize, term: Speed) {
        let n = self.n;
        match self.terms[..n].iter_mut().find(|t| t.0 == body) {
            Some(t) => (0..6).for_each(|k| t.1[k] += term[k]),
            None => {
                self.terms[n] = (body, term);
                self.n += 1;
            }
        }
    }
    /// This row and `k` times another.
    pub fn plus(mut self, other: &Row, k: f64) -> Row {
        for (b, t) in other.each() {
            self.add(*b, t.map(|x| x * k));
        }
        self
    }
    pub fn each(&self) -> &[(usize, Speed)] {
        &self.terms[..self.n]
    }
    pub fn rate(&self, w: &[Speed]) -> f64 {
        self.each().iter().map(|(b, t)| dot6(t, &w[*b])).sum()
    }
    /// How each body's speed changes for an impulse of one.
    pub fn answer(&self, heft: &[Heft]) -> Row {
        let mut r = *self;
        for (b, t) in &mut r.terms[..r.n] {
            let (f, m) = halves(t);
            *t = six(scale(f, heft[*b].mass), turned(&heft[*b].inertia, m));
        }
        r
    }
    pub fn push(&self, w: &mut [Speed], by: f64) {
        for (b, t) in self.each() {
            (0..6).for_each(|k| w[*b][k] += t[k] * by);
        }
    }
    fn against(&self, answer: &Row) -> f64 {
        let mut sum = 0.0;
        for (b, t) in self.each() {
            for (c, u) in answer.each() {
                if b == c {
                    sum += dot6(t, u);
                }
            }
        }
        sum
    }
}

/// One over the mass, and the inverse inertia in the world; zero when held.
#[derive(Clone, Copy)]
pub struct Heft {
    pub mass: f64,
    pub inertia: M,
}

/// Rows that always hold, factored: solves (G W G^T) x = b.
///
/// A flat linkage of hinges has more rows than it needs, which leaves this
/// matrix singular. A tiny stiffening makes it solvable and a few rounds of
/// refinement take its effect out again, so what the rows agree on is met
/// exactly and the doubtful share is spread as evenly as can be.
pub struct Firm {
    pub rows: Vec<Row>,
    pub answers: Vec<Row>,
    size: Vec<f64>,
    a: Vec<f64>,
    l: Vec<f64>,
    /// The first column of each line that is not zero.
    first: Vec<usize>,
}
const SOFT: f64 = 1e-7;

impl Firm {
    pub fn new(rows: Vec<Row>, heft: &[Heft]) -> Firm {
        let n = rows.len();
        let answers: Vec<Row> = rows.iter().map(|r| r.answer(heft)).collect();
        let size: Vec<f64> = (0..n)
            .map(|i| {
                let d = rows[i].against(&answers[i]);
                if d > 0.0 { d.sqrt().recip() } else { 0.0 }
            })
            .collect();
        let (mut a, mut first) = (vec![0.0; n * n], vec![0; n]);
        for i in 0..n {
            first[i] = i;
            for j in (0..=i).rev() {
                let v = rows[i].against(&answers[j]) * size[i] * size[j];
                a[i * n + j] = v;
                a[j * n + i] = v;
                if v != 0.0 {
                    first[i] = j;
                }
            }
        }
        let mut l = a.clone();
        for i in 0..n {
            for j in first[i]..=i {
                let from = first[i].max(first[j]);
                let mut v = l[i * n + j];
                for k in from..j {
                    v -= l[i * n + k] * l[j * n + k];
                }
                l[i * n + j] = if i == j {
                    (v + SOFT).max(SOFT * 0.5).sqrt()
                } else {
                    v / l[j * n + j]
                };
            }
        }
        Firm {
            rows,
            answers,
            size,
            a,
            l,
            first,
        }
    }

    fn once(&self, x: &mut [f64]) {
        let n = x.len();
        for i in 0..n {
            for k in self.first[i]..i {
                x[i] -= self.l[i * n + k] * x[k];
            }
            x[i] /= self.l[i * n + i];
        }
        for i in (0..n).rev() {
            x[i] /= self.l[i * n + i];
            for k in self.first[i]..i {
                x[k] -= self.l[i * n + k] * x[i];
            }
        }
    }

    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = b.len();
        let b: Vec<f64> = b.iter().zip(&self.size).map(|(b, s)| b * s).collect();
        let mut x = b.clone();
        self.once(&mut x);
        for _ in 0..2 {
            let mut r: Vec<f64> = (0..n)
                .map(|i| b[i] - (0..n).map(|j| self.a[i * n + j] * x[j]).sum::<f64>())
                .collect();
            self.once(&mut r);
            x.iter_mut().zip(&r).for_each(|(x, r)| *x += r);
        }
        x.iter().zip(&self.size).map(|(x, s)| x * s).collect()
    }

    /// Push until the rows move at `want`; adds to the impulses so far.
    pub fn hold(&self, want: &[f64], w: &mut [Speed], pushed: &mut [f64]) {
        let b: Vec<f64> = (self.rows.iter().zip(want))
            .map(|(r, t)| t - r.rate(w))
            .collect();
        for (i, x) in self.solve(&b).into_iter().enumerate() {
            self.answers[i].push(w, x);
            pushed[i] += x;
        }
    }
}

/// What an impulse on a row may be.
#[derive(Clone, Copy, Debug)]
pub enum Within {
    Range(f64, f64),
    /// Pushes only.
    Normal,
    /// The first of two rows across a contact: together at most this much
    /// friction times the push of the row that many places before it.
    Rub(f64),
    /// The second of the two.
    Pair,
}

/// A row that gives way: `rate + give * impulse = want`, as far as it may push.
#[derive(Clone, Copy, Debug)]
pub struct Slack {
    pub row: Row,
    pub want: f64,
    pub give: f64,
    pub within: Within,
}

/// Bring the firm rows to `want` and the slack ones to theirs, as far as each
/// may push. Returns the slack rows' impulses; adds the firm ones to `pushed`.
pub fn settle(
    firm: &Firm,
    want: &[f64],
    slack: &[Slack],
    heft: &[Heft],
    w: &mut [Speed],
    pushed: &mut [f64],
) -> Vec<f64> {
    firm.hold(want, w, pushed);
    let n = slack.len();
    let mut x = vec![0.0; n];
    if n == 0 {
        firm.hold(want, w, pushed);
        return x;
    }
    // What one impulse does to every slack row, with the firm ones holding.
    let answers: Vec<Row> = slack.iter().map(|s| s.row.answer(heft)).collect();
    let mut a = vec![0.0; n * n];
    let mut own = vec![0.0; n];
    let mut moved = vec![[0.0; 6]; w.len()];
    for j in 0..n {
        moved.iter_mut().for_each(|m| *m = [0.0; 6]);
        answers[j].push(&mut moved, 1.0);
        own[j] = slack[j].row.rate(&moved);
        if !firm.rows.is_empty() {
            let mut none = vec![0.0; want.len()];
            firm.hold(&none.clone(), &mut moved, &mut none);
        }
        for i in 0..n {
            a[i * n + j] = slack[i].row.rate(&moved);
        }
    }
    let r0: Vec<f64> = slack.iter().map(|s| s.row.rate(w) - s.want).collect();
    let off = |x: &[f64], i: usize| {
        r0[i] + slack[i].give * x[i] + (0..n).map(|j| a[i * n + j] * x[j]).sum::<f64>()
    };
    for _ in 0..3000 {
        let (mut most, mut change) = (0.0f64, 0.0f64);
        for i in 0..n {
            let d = a[i * n + i] + slack[i].give;
            // Nothing this row does can change how fast it moves.
            let stuck = d < 1e-6 * own[i];
            let was = x[i];
            match slack[i].within {
                Within::Range(lo, hi) => {
                    let r = off(&x, i);
                    x[i] = if !stuck {
                        (x[i] - r / d).clamp(lo, hi)
                    } else if lo.is_finite() && hi.is_finite() && r.abs() > 1e-9 {
                        if r > 0.0 { lo } else { hi }
                    } else {
                        0.0
                    };
                }
                Within::Normal if stuck => {}
                Within::Normal => x[i] = (x[i] - off(&x, i) / d).max(0.0),
                Within::Rub(k) => {
                    let e = a[(i + 1) * n + i + 1];
                    let d = d.max(e) + a[i * n + i + 1].abs();
                    if d < 1e-6 * own[i] {
                        continue;
                    }
                    let most = k * x[i - 1];
                    let (p, q) = (x[i] - off(&x, i) / d, x[i + 1] - off(&x, i + 1) / d);
                    let l = p.hypot(q);
                    let cut = if l > most { most / l } else { 1.0 };
                    let before = x[i + 1];
                    (x[i], x[i + 1]) = (p * cut, q * cut);
                    change = change.max((x[i + 1] - before).abs());
                }
                Within::Pair => {}
            }
            change = change.max((x[i] - was).abs());
            most = most.max(x[i].abs());
        }
        if change <= 1e-11 * most {
            break;
        }
    }
    for (r, x) in answers.iter().zip(&x) {
        r.push(w, *x);
    }
    firm.hold(want, w, pushed);
    x
}

/// Which rows say nothing new after the ones before them.
pub fn spare(rows: &[Row], heft: &[Heft]) -> Vec<bool> {
    // Gram-Schmidt in the measure of the masses, twice for good digits.
    let mut kept: Vec<Vec<f64>> = Vec::new();
    rows.iter()
        .map(|r| {
            let mut v = vec![0.0; heft.len() * 6];
            for (b, t) in r.each() {
                let h = &heft[*b];
                if h.mass == 0.0 {
                    continue;
                }
                // A length to weigh turning against moving by.
                let trace = (0..3).map(|k| h.inertia[k][k]).sum::<f64>() / 3.0;
                let (p, q) = (h.mass.sqrt(), trace.sqrt());
                for k in 0..6 {
                    v[b * 6 + k] = t[k] * if k < 3 { p } else { q };
                }
            }
            let long = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            for _ in 0..2 {
                for k in &kept {
                    let d: f64 = v.iter().zip(k).map(|(a, b)| a * b).sum();
                    v.iter_mut().zip(k).for_each(|(a, b)| *a -= d * b);
                }
            }
            let left = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            if left <= 1e-7 * long {
                return true;
            }
            v.iter_mut().for_each(|x| *x /= left);
            kept.push(v);
            false
        })
        .collect()
}

/// The inverse inertia in the world.
pub fn inverse(rot: &M, moments: V) -> M {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = dot(
                [0, 1, 2].map(|k| rot[i][k] / moments[k]),
                [rot[j][0], rot[j][1], rot[j][2]],
            );
        }
    }
    out
}
