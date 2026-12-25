//! What the versions tested so far say about one that has not been: a Gaussian
//! process (kriging) with a Matern 5/2 kernel and a length for every size, as
//! in Rasmussen and Williams, "Gaussian Processes for Machine Learning" (MIT
//! Press, 2006). Places are in a box from 0 to 1 along every size.

pub struct Guess {
    at: Vec<Vec<f64>>,
    /// The natural log of each size's length, then of the jitter.
    shape: Vec<f64>,
    /// Lower triangle, row by row.
    root: Vec<f64>,
    /// The kernel's inverse on what is left after the mean, and on ones.
    pull: Vec<f64>,
    mean: f64,
    /// Variance far from every tested version.
    spread: f64,
}

fn alike(a: &[f64], b: &[f64], shape: &[f64]) -> f64 {
    let far: f64 = (a.iter().zip(b).zip(shape))
        .map(|((a, b), l)| ((a - b) * (-l).exp()).powi(2))
        .sum();
    let r = (5.0 * far).sqrt();
    (1.0 + r + r * r / 3.0) * (-r).exp()
}

/// Cholesky's root of a positive matrix, in place. None when it is not one.
fn root(mut m: Vec<f64>, n: usize) -> Option<Vec<f64>> {
    for i in 0..n {
        let (above, here) = m.split_at_mut(i * n);
        for j in 0..i {
            let row = &above[j * n..j * n + j + 1];
            let sum: f64 = here[..j].iter().zip(row).map(|(a, b)| a * b).sum();
            here[j] = (here[j] - sum) / row[j];
        }
        let left = here[i] - here[..i].iter().map(|v| v * v).sum::<f64>();
        if left <= 0.0 || !left.is_finite() {
            return None;
        }
        here[i] = left.sqrt();
    }
    Some(m)
}
fn down(root: &[f64], n: usize, mut b: Vec<f64>) -> Vec<f64> {
    for i in 0..n {
        let sum: f64 = root[i * n..i * n + i]
            .iter()
            .zip(&b)
            .map(|(l, x)| l * x)
            .sum();
        b[i] = (b[i] - sum) / root[i * n + i];
    }
    b
}
fn up(root: &[f64], n: usize, mut b: Vec<f64>) -> Vec<f64> {
    for i in (0..n).rev() {
        b[i] /= root[i * n + i];
        for j in 0..i {
            b[j] -= root[i * n + j] * b[i];
        }
    }
    b
}

/// The process for one shape, and how unlikely it makes what was found.
fn with(at: &[Vec<f64>], y: &[f64], shape: &[f64]) -> Option<(f64, Guess)> {
    let (n, d) = (at.len(), shape.len() - 1);
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..i {
            m[i * n + j] = alike(&at[i], &at[j], &shape[..d]);
        }
        m[i * n + i] = 1.0 + shape[d].exp();
    }
    let root = root(m, n)?;
    let ones = down(&root, n, vec![1.0; n]);
    let half = down(&root, n, y.to_vec());
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mean = dot(&ones, &half) / dot(&ones, &ones);
    let rest: Vec<f64> = half.iter().zip(&ones).map(|(h, o)| h - mean * o).collect();
    let spread = (dot(&rest, &rest) / n as f64).max(1e-18);
    let size: f64 = (0..n).map(|i| root[i * n + i].ln()).sum();
    // With a handful of versions many shapes fit equally well: lean towards
    // lengths near the box's own size and little jitter.
    let lean: f64 = shape[..d]
        .iter()
        .map(|l| (l - 0.7f64.ln()).powi(2) / 2.0)
        .sum::<f64>()
        + (shape[d] - 1e-6f64.ln()).powi(2) / 32.0;
    let odd = 0.5 * n as f64 * spread.ln() + size + lean;
    let pull = up(&root, n, rest);
    let g = Guess {
        at: at.to_vec(),
        shape: shape.to_vec(),
        root,
        pull,
        mean,
        spread,
    };
    odd.is_finite().then_some((odd, g))
}

impl Guess {
    /// The process that makes what was found most likely.
    pub fn new(at: &[Vec<f64>], y: &[f64]) -> Option<Guess> {
        let d = at.first()?.len();
        let mut best: Option<(f64, Guess)> = None;
        for first in [0.3f64, 1.2] {
            let mut shape = vec![first.ln(); d];
            shape.push(1e-6f64.ln());
            let Some(mut here) = with(at, y, &shape) else {
                continue;
            };
            let mut step = 1.0;
            while step > 0.2 {
                let mut better = false;
                for k in 0..=d {
                    // The jitter spans many tens, the lengths a few.
                    let (by, lo, hi) = if k == d {
                        (3.0 * step, 1e-9f64.ln(), 0.3f64.ln())
                    } else {
                        (step, 0.05f64.ln(), 20f64.ln())
                    };
                    for by in [by, -by] {
                        let mut s = here.1.shape.clone();
                        s[k] = (s[k] + by).clamp(lo, hi);
                        if let Some(new) = with(at, y, &s)
                            && new.0 < here.0 - 1e-6
                        {
                            here = new;
                            better = true;
                        }
                    }
                }
                if !better {
                    step /= 2.0;
                }
            }
            if best.as_ref().is_none_or(|b| here.0 < b.0) {
                best = Some(here);
            }
        }
        best.map(|b| b.1)
    }

    /// What to expect at a place, and how sure that is (one standard deviation).
    pub fn at(&self, p: &[f64]) -> (f64, f64) {
        let n = self.at.len();
        let near: Vec<f64> = (self.at.iter().map(|q| alike(p, q, &self.shape))).collect();
        let mean = self.mean + near.iter().zip(&self.pull).map(|(a, b)| a * b).sum::<f64>();
        let known = down(&self.root, n, near);
        let left = 1.0 - known.iter().map(|v| v * v).sum::<f64>();
        (mean, (self.spread * left.max(1e-12)).sqrt())
    }
}

/// The log of the complementary error function for x of nought or more, by the
/// Chebyshev fit in "Numerical Recipes" (good to 1.2e-7 of itself).
fn log_erfc(x: f64) -> f64 {
    const C: [f64; 10] = [
        -1.26551223,
        1.00002368,
        0.37409196,
        0.09678418,
        -0.18628806,
        0.27886807,
        -1.13520398,
        1.48851587,
        -0.82215223,
        0.17087277,
    ];
    let t = 1.0 / (1.0 + 0.5 * x);
    t.ln() - x * x + C.iter().rev().fold(0.0, |s, c| s * t + c)
}
/// The log of the chance that a standard normal number is below z.
pub fn log_chance(z: f64) -> f64 {
    let half = log_erfc(z.abs() / std::f64::consts::SQRT_2) - std::f64::consts::LN_2;
    if z < 0.0 { half } else { (-half.exp()).ln_1p() }
}
/// How far below `c` a normal number is expected to come, counting nothing
/// when it is above: the expected improvement.
pub fn gain(c: f64, mean: f64, sure: f64) -> f64 {
    let z = (c - mean) / sure;
    let bell = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
    (sure * (z * log_chance(z).exp() + bell)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_passes_through_what_it_was_told_and_is_unsure_elsewhere() {
        let at: Vec<Vec<f64>> = (0..8).map(|i| vec![f64::from(i) / 7.0]).collect();
        let y: Vec<f64> = at.iter().map(|p| (5.0 * p[0]).sin()).collect();
        let g = Guess::new(&at, &y).unwrap();
        for (p, y) in at.iter().zip(&y) {
            let (m, s) = g.at(p);
            assert!((m - y).abs() < 1e-3 && s < 0.01, "{m} {y} {s}");
        }
        let (m, _) = g.at(&[0.5]);
        assert!((m - 2.5f64.sin()).abs() < 0.01, "{m}");
        assert!(g.at(&[3.0]).1 > 10.0 * g.at(&[0.5]).1);
    }

    #[test]
    fn chances_and_gains_are_the_tables() {
        for (z, p) in [
            (0.0, 0.5),
            (1.0, 0.841_344_7),
            (-1.96, 0.024_997_9),
            (-6.0, 9.865_9e-10),
        ] {
            assert!((log_chance(z).exp() / p - 1.0).abs() < 1e-4, "{z}");
        }
        assert!(log_chance(-60.0).is_finite());
        assert!((gain(0.0, 0.0, 1.0) - 0.398_942).abs() < 1e-5);
        assert!((gain(3.0, 0.0, 1e-9) - 3.0).abs() < 1e-6);
    }
}
