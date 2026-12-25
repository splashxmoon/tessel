//! Parts that mates tie to each other, and finding where they go. A big
//! assembly is mostly parts that hang on one other part; those are taken off
//! and placed one by one, and only what goes round in a ring is solved as one.
use super::*;

/// Parts solved together. The rules may also speak of parts already placed.
pub(super) struct Knot<'a> {
    pub rules: Vec<&'a Rule>,
    /// The parts free to go, by number, and the middles they turn about.
    pub loose: Vec<usize>,
    pub mid: &'a [Vec3],
    /// The arm that turns are counted at, mm.
    pub l: f64,
}
impl<'a> Knot<'a> {
    pub fn miss(&self, pose: &[Pose]) -> Vec<f64> {
        self.rules
            .iter()
            .flat_map(|r| r.miss(pose, self.l))
            .collect()
    }
    fn stepped(&self, pose: &Pose, i: usize, x: &[f64]) -> Pose {
        pose.then(
            pose.put(self.mid[i]),
            Vec3::new(x[3], x[4], x[5]) * (1.0 / self.l),
            Vec3::new(x[0], x[1], x[2]),
        )
    }
    pub fn nudged(&self, pose: &[Pose], x: &[f64]) -> Vec<Pose> {
        let mut out = pose.to_vec();
        for (k, i) in self.loose.iter().enumerate() {
            out[*i] = self.stepped(&pose[*i], *i, &x[k * 6..k * 6 + 6]);
        }
        out
    }
    /// How every miss changes with every way to move, one row to a miss. Only
    /// the rules that speak of a part are asked about it.
    fn slope(&self, pose: &[Pose]) -> Vec<Vec<f64>> {
        let n = self.loose.len() * 6;
        let h = self.l * 1e-6;
        let mut from = Vec::with_capacity(self.rules.len());
        let mut rows = 0;
        for r in &self.rules {
            from.push(rows);
            rows += r.miss(pose, self.l).len();
        }
        let mut j = vec![vec![0.0; n]; rows];
        let mut at = pose.to_vec();
        for (k, i) in self.loose.iter().enumerate() {
            for (r, from) in self.rules.iter().zip(&from) {
                if r.a != *i && r.b != *i {
                    continue;
                }
                for c in 0..6 {
                    let mut step = |s: f64| {
                        let mut x = [0.0; 6];
                        x[c] = s;
                        at[*i] = self.stepped(&pose[*i], *i, &x);
                        r.miss(&at, self.l)
                    };
                    let (a, b) = (step(h), step(-h));
                    for (q, (a, b)) in a.iter().zip(&b).enumerate() {
                        j[from + q][k * 6 + c] = (a - b) / (2.0 * h);
                    }
                }
            }
            at[*i] = pose[*i];
        }
        j
    }
    fn normal(&self, pose: &[Pose]) -> (Vec<Vec<f64>>, Vec<f64>) {
        let n = self.loose.len() * 6;
        let (j, r) = (self.slope(pose), self.miss(pose));
        let (mut a, mut g) = (vec![vec![0.0; n]; n], vec![0.0; n]);
        for (row, r) in j.iter().zip(&r) {
            let on: Vec<usize> = (0..n).filter(|i| row[*i] != 0.0).collect();
            for i in &on {
                g[*i] -= row[*i] * r;
                for k in &on {
                    a[*i][*k] += row[*i] * row[*k];
                }
            }
        }
        (a, g)
    }
    fn worst(&self, p: &[Pose]) -> f64 {
        self.miss(p).iter().fold(0.0f64, |m, v| m.max(v.abs()))
    }
    fn close(&self) -> f64 {
        1e-4 * (self.l / 100.0).max(1.0)
    }
    /// Goes downhill from `pose` until every rule holds, or no further.
    pub fn settle(&self, mut pose: Vec<Pose>) -> Option<Vec<Pose>> {
        let (mut damp, mut last) = (1e-6, sum(&self.miss(&pose)));
        for _ in 0..80 {
            if self.worst(&pose) < 1e-8 * self.l.max(1.0) {
                break;
            }
            let (a, g) = self.normal(&pose);
            let mut better = false;
            for _ in 0..12 {
                let Some(x) = solved(&a, &g, damp) else { break };
                let next = self.nudged(&pose, &x);
                let now = sum(&self.miss(&next));
                if now < last {
                    better = now < last * (1.0 - 1e-9);
                    (pose, last) = (next, now);
                    damp = (damp * 0.2).max(1e-9);
                    break;
                }
                damp *= 8.0;
            }
            if !better {
                break;
            }
        }
        (self.worst(&pose) < self.close()).then_some(pose)
    }
    /// Brings the parts to where the rules hold, by the shortest way it finds.
    /// None when they cannot all hold.
    pub fn solve(&self, from: &[Pose]) -> Option<Vec<Pose>> {
        for attempt in 0..6 {
            let mut pose = from.to_vec();
            if attempt > 0 {
                // Stuck on the wrong side of something: start from elsewhere.
                let n = self.loose.len() * 6;
                let x: Vec<f64> = (0..n)
                    .map(|i| ((i * 7 + attempt * 13) as f64).sin() * self.l * 0.35 * attempt as f64)
                    .collect();
                pose = self.nudged(&pose, &x);
            }
            self.line_up(&mut pose);
            if let Some(p) = self.settle(pose) {
                return Some(p);
            }
        }
        None
    }
    /// The rules, by their place here, of which not one can be spared for the
    /// contradiction: the one that broke it first, then what it runs against.
    pub fn quarrel(&self, from: &[Pose]) -> Vec<usize> {
        let holds = |l: &[usize]| {
            let part = Knot {
                rules: l.iter().map(|i| self.rules[*i]).collect(),
                loose: self.loose.clone(),
                ..*self
            };
            part.solve(from).is_some()
        };
        let n = self.rules.len();
        // The first that the ones before it cannot live with.
        let (mut good, mut bad) = (0, n);
        while bad - good > 1 {
            let k = (good + bad) / 2;
            if holds(&(0..k).collect::<Vec<_>>()) {
                good = k;
            } else {
                bad = k;
            }
        }
        let k = bad - 1;
        let r = self.rules[k];
        let same = |i: &usize| {
            let o = self.rules[*i];
            (o.a, o.b) == (r.a, r.b) || (o.a, o.b) == (r.b, r.a)
        };
        // Mostly it is between the same two parts, which is quick to try.
        let near: Vec<usize> = (0..k).filter(same).chain([k]).collect();
        let mut left = if near.len() > 1 && !holds(&near) {
            near
        } else {
            (0..=k).collect()
        };
        for i in (0..k).rev() {
            if !left.contains(&i) || left.len() == 1 {
                continue;
            }
            let without: Vec<usize> = left.iter().copied().filter(|j| *j != i).collect();
            if !holds(&without) {
                left = without;
            }
        }
        left.retain(|i| *i != k);
        left.insert(0, k);
        left
    }
    /// The motions the rules leave, each over all the loose parts, of size one
    /// and square to each other.
    pub fn free(&self, pose: &[Pose]) -> Vec<Vec<f64>> {
        let n = self.loose.len() * 6;
        if n <= 48 {
            let (a, _) = self.normal(pose);
            let (e, v) = eigen(a);
            let most = e.iter().fold(1.0f64, |m, v| m.max(*v));
            return (0..n)
                .filter(|i| e[*i] < most * 1e-8)
                .map(|i| v[i].clone())
                .collect();
        }
        kernel(self.slope(pose), n)
    }
    /// Turns each part once so that its first face looks the right way. From
    /// exactly the wrong way round there is no slope to follow.
    fn line_up(&self, pose: &mut [Pose]) {
        let mut done: Vec<usize> = Vec::new();
        for r in &self.rules {
            if !r.lines_up() {
                continue;
            }
            let go = [(r.a, &r.fa, r.b, &r.fb), (r.b, &r.fb, r.a, &r.fa)]
                .into_iter()
                .find(|(i, ..)| self.loose.contains(i) && !done.contains(i));
            let Some((i, f, j, g)) = go else { continue };
            done.push(i);
            let (u, w) = (way(&pose[i].form(*f)), way(&pose[j].form(*g)) * r.sense);
            let (x, c) = (cross(u, w), dot(u, w));
            let x = if size(x) > 1e-7 {
                unit(x)
            } else if c > 0.0 {
                continue;
            } else {
                faces::stand_way(u, Vec3::new(1.0, 0.0, 0.0))
            };
            let mid = pose[i].put(self.mid[i]);
            pose[i] = pose[i].then(mid, x * c.clamp(-1.0, 1.0).acos(), HERE);
        }
    }
}
/// What a matrix takes to nothing, by clearing it column by column. For big
/// rings of parts, where finding every eigenvector would take seconds.
fn kernel(mut a: Vec<Vec<f64>>, n: usize) -> Vec<Vec<f64>> {
    let mut lead: Vec<usize> = Vec::new();
    let mut open: Vec<usize> = (0..n).collect();
    loop {
        let row = lead.len();
        let best = (row..a.len())
            .flat_map(|r| open.iter().map(move |c| (r, *c)))
            .map(|(r, c)| (a[r][c].abs(), r, c))
            .max_by(|x, y| x.0.total_cmp(&y.0));
        let Some((_, r, c)) = best.filter(|b| b.0 > 1e-5) else {
            break;
        };
        a.swap(row, r);
        open.retain(|x| *x != c);
        let k = 1.0 / a[row][c];
        a[row].iter_mut().for_each(|v| *v *= k);
        let top = a[row].clone();
        for (i, line) in a.iter_mut().enumerate() {
            let f = line[c];
            if i != row && f != 0.0 {
                for (v, t) in line.iter_mut().zip(&top) {
                    *v -= f * t;
                }
            }
        }
        lead.push(c);
    }
    let mut out: Vec<Vec<f64>> = Vec::new();
    for f in open {
        let mut x = vec![0.0; n];
        x[f] = 1.0;
        for (r, c) in lead.iter().enumerate() {
            x[*c] = -a[r][f];
        }
        // Twice, for the digits the first pass loses.
        for _ in 0..2 {
            for o in &out {
                let k: f64 = x.iter().zip(o).map(|(a, b)| a * b).sum();
                x.iter_mut().zip(o).for_each(|(a, b)| *a -= k * b);
            }
        }
        let l = sum(&x).sqrt();
        if l > 1e-9 {
            x.iter_mut().for_each(|v| *v /= l);
            out.push(x);
        }
    }
    out
}

/// Parts to solve together, and the rules that say where they go.
pub(super) struct Bunch {
    pub parts: Vec<usize>,
    pub rules: Vec<usize>,
    /// The loose part a single part hangs on, and is carried by.
    pub on: Option<usize>,
}
/// Cuts an assembly into bunches, each after those it hangs on. All parts that
/// stand still count as one. `keep` is not taken off, nor what holds it.
pub(super) fn untie(rules: &[Rule], loose: &[bool], keep: Option<usize>) -> Vec<Bunch> {
    const STAND: usize = usize::MAX;
    let n = loose.len();
    let node = |i: usize| if loose[i] { i } else { STAND };
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, r) in rules.iter().enumerate() {
        for (i, j) in [(r.a, r.b), (r.b, r.a)] {
            if loose[i] {
                of[i].push(k);
                if !beside[i].contains(&node(j)) {
                    beside[i].push(node(j));
                }
            }
        }
    }
    let mut left: Vec<bool> = (0..n).map(|i| loose[i] && !of[i].is_empty()).collect();
    let leaf = |i: usize, left: &[bool], beside: &[Vec<usize>]| {
        left[i] && keep != Some(i) && beside[i].len() == 1
    };
    let mut next: Vec<usize> = (0..n).filter(|i| leaf(*i, &left, &beside)).collect();
    let mut hung = Vec::new();
    while let Some(i) = next.pop() {
        if !leaf(i, &left, &beside) {
            continue;
        }
        left[i] = false;
        let on = beside[i][0];
        hung.push(Bunch {
            parts: vec![i],
            rules: std::mem::take(&mut of[i]),
            on: (on != STAND).then_some(on),
        });
        if on != STAND {
            beside[on].retain(|j| *j != i);
            let gone = &hung[hung.len() - 1].rules;
            of[on].retain(|k| !gone.contains(k));
            if leaf(on, &left, &beside) {
                next.push(on);
            }
        }
    }
    // What is left hangs together in rings.
    let mut out: Vec<Bunch> = Vec::new();
    for i in 0..n {
        if !left[i] {
            continue;
        }
        let (mut parts, mut rules) = (vec![i], Vec::new());
        left[i] = false;
        let mut k = 0;
        while k < parts.len() {
            let p = parts[k];
            rules.extend(of[p].iter().copied());
            for j in &beside[p] {
                if *j != STAND && left[*j] {
                    left[*j] = false;
                    parts.push(*j);
                }
            }
            k += 1;
        }
        rules.sort_unstable();
        rules.dedup();
        parts.sort_unstable();
        out.push(Bunch {
            parts,
            rules,
            on: None,
        });
    }
    out.extend(hung.into_iter().rev());
    out
}
fn sum(l: &[f64]) -> f64 {
    l.iter().map(|v| v * v).sum()
}
/// Solves (a + damp) x = g.
pub(super) fn solved(a: &[Vec<f64>], g: &[f64], damp: f64) -> Option<Vec<f64>> {
    let n = g.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i][j] + if i == j { damp } else { 0.0 };
            for k in 0..j {
                s -= l[i][k] * l[j][k];
            }
            if i == j {
                if s <= 0.0 {
                    return None;
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    let mut x = g.to_vec();
    for i in 0..n {
        for k in 0..i {
            x[i] -= l[i][k] * x[k];
        }
        x[i] /= l[i][i];
    }
    for i in (0..n).rev() {
        for k in i + 1..n {
            x[i] -= l[k][i] * x[k];
        }
        x[i] /= l[i][i];
    }
    Some(x)
}
