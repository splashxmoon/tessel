//! What can be said about a run from its force history: when it had settled,
//! how sure its averages are, whether the wake sheds eddies at a steady beat,
//! and how far three grids say the answer still is from a grid with no cells.

pub(super) fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

pub(super) fn spread(v: &[f64]) -> f64 {
    let m = mean(v);
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt()
}

/// Where the start-up ends: the earliest of a few starting points from which
/// the first and second halves of what is left average the same to within
/// 1% of `scale`. Failing that, the second half of the run, which counts as
/// settled if its own halves agree within 3%. Returns the index averaging
/// starts at and whether the signal had settled.
pub(super) fn settle(v: &[f64], scale: f64) -> (usize, bool) {
    let n = v.len();
    let drift = |from: usize| {
        let rest = &v[from..];
        let (early, late) = rest.split_at(rest.len() / 2);
        (mean(early) - mean(late)).abs() / scale
    };
    for tenth in 2..5 {
        let from = n * tenth / 10;
        if n - from >= 8 && drift(from) <= 0.01 {
            return (from, true);
        }
    }
    (n / 2, n >= 4 && drift(n / 2) <= 0.03)
}

/// The standard error of the mean of a signal whose samples follow each
/// other closely: from the scatter of the means of eight stretches of it.
pub(super) fn error_of_mean(v: &[f64]) -> f64 {
    let batches = 8;
    let size = v.len() / batches;
    if size == 0 {
        return f64::NAN;
    }
    let means: Vec<f64> = v.chunks_exact(size).map(mean).collect();
    let m = mean(&means);
    let var = means.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (means.len() - 1) as f64;
    (var / means.len() as f64).sqrt()
}

/// The beat of a signal sampled every `dt`: its strongest frequency, if one
/// stands well clear of the rest and the signal holds at least four of its
/// periods. Returns the frequency and the signal's size at it.
pub(super) fn beat(v: &[f64], dt: f64) -> Option<(f64, f64)> {
    let n = v.len();
    if n < 32 {
        return None;
    }
    // Take out the mean and any steady drift, and fade the ends.
    let m = mean(v);
    let middle = (n - 1) as f64 / 2.0;
    let slope = v
        .iter()
        .enumerate()
        .map(|(i, x)| (i as f64 - middle) * (x - m))
        .sum::<f64>()
        / (0..n).map(|i| (i as f64 - middle).powi(2)).sum::<f64>();
    let x: Vec<f64> = v
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let fade = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (n - 1) as f64).cos();
            (x - m - slope * (i as f64 - middle)) * fade
        })
        .collect();
    // Four periods in the signal at least, four samples in a period at least.
    let (first, last) = (4, n / 4);
    if last <= first + 2 {
        return None;
    }
    let power: Vec<f64> = (first..=last)
        .map(|k| {
            let w = std::f64::consts::TAU * k as f64 / n as f64;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, x) in x.iter().enumerate() {
                let (s, c) = (w * i as f64).sin_cos();
                re += x * c;
                im += x * s;
            }
            re * re + im * im
        })
        .collect();
    let (top, peak) = power
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, p)| (i, *p))?;
    let mut sorted = power.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    // A beat, not noise: the peak and its two neighbours hold a good part
    // of everything, and tower over the typical frequency.
    let near: f64 = power[top.saturating_sub(1)..(top + 2).min(power.len())]
        .iter()
        .sum();
    let all: f64 = power.iter().sum();
    if !(peak > 25.0 * median && near > 0.5 * all) {
        return None;
    }
    // Sharpen the frequency with a parabola through the peak.
    let shift = if top > 0 && top + 1 < power.len() {
        let (a, b, c) = (power[top - 1].ln(), peak.ln(), power[top + 1].ln());
        let d = a - 2.0 * b + c;
        if d.abs() > 1e-12 {
            (0.5 * (a - c) / d).clamp(-0.5, 0.5)
        } else {
            0.0
        }
    } else {
        0.0
    };
    let k = (first + top) as f64 + shift;
    // The fade halves a steady wave's sum; amplitude from what is left.
    let size = 4.0 * peak.sqrt() / n as f64;
    Some((k / (n as f64 * dt), size))
}

/// The grid convergence index of Roache, as Celik and others set it out
/// (2008): from one figure on three grids, finest first, and the cell sizes
/// they had. Returns the order the three show and, in percent of the finest
/// grid's figure, how far it may still be from the answer of an endlessly
/// fine grid.
pub(super) fn gci(f: [f64; 3], h: [f64; 3]) -> Option<(f64, f64)> {
    let (r21, r32) = (h[1] / h[0], h[2] / h[1]);
    if !(r21 > 1.05 && r32 > 1.05) || f[0].abs() < 1e-12 {
        return None;
    }
    let (e21, e32) = (f[1] - f[0], f[2] - f[1]);
    let formal = 2.0;
    // Too close to tell, or going back and forth: no order can be read off,
    // so take first order and a wider margin.
    let ratio = if e21.abs() > 1e-12 { e32 / e21 } else { 0.0 };
    let (order, safety) = if ratio > 0.0 {
        let s = 1.0;
        // Solve for the order by fixed-point steps when the two ratios differ.
        let mut p = (ratio.ln() / r21.ln()).abs();
        for _ in 0..50 {
            let q = ((r21.powf(p) - s) / (r32.powf(p) - s)).ln();
            let next = (ratio.ln() + q).abs() / r21.ln();
            if !next.is_finite() {
                break;
            }
            if (next - p).abs() < 1e-6 {
                p = next;
                break;
            }
            p = next;
        }
        if p.is_finite() && p > 0.3 {
            (p.clamp(0.5, formal), 1.25)
        } else {
            (1.0, 3.0)
        }
    } else {
        (1.0, 3.0)
    };
    let index = safety * (e21 / f[0]).abs() / (r21.powf(order) - 1.0) * 100.0;
    Some((order, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steady_wave_is_found() {
        let dt = 0.05;
        let wave: Vec<f64> = (0..600)
            .map(|i| 0.3 + 0.2 * (std::f64::consts::TAU * 0.83 * i as f64 * dt).sin())
            .collect();
        let (f, size) = beat(&wave, dt).unwrap();
        assert!((f / 0.83 - 1.0).abs() < 0.01, "{f}");
        assert!((size / 0.2 - 1.0).abs() < 0.1, "{size}");
        // Noise has no beat.
        let mut seed = 7u32;
        let noise: Vec<f64> = (0..600)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 8) as f64 / 16777216.0
            })
            .collect();
        assert!(beat(&noise, dt).is_none());
    }

    #[test]
    fn second_order_figures_give_second_order() {
        // f = 1 + 0.5 h^2 on cells of 1, 1.4 and 1.96.
        let h = [1.0, 1.4, 1.96];
        let f = h.map(|h: f64| 1.0 + 0.5 * h * h);
        let (order, index) = gci(f, h).unwrap();
        assert!((order - 2.0).abs() < 0.01, "{order}");
        // The true error is 0.5 of 1.5, a third; the index is 1.25 times it.
        assert!((index / (1.25 * 100.0 / 3.0) - 1.0).abs() < 0.02, "{index}");
        // Figures that go back and forth get the wide margin.
        let (order, _) = gci([1.0, 1.1, 1.05], h).unwrap();
        assert_eq!(order, 1.0);
    }

    #[test]
    fn the_start_up_is_left_out() {
        let v: Vec<f64> = (0..200)
            .map(|i| 1.0 + 2.0 * (-(i as f64) / 10.0).exp())
            .collect();
        let (from, found) = settle(&v, 1.0);
        assert!(found && from <= 80, "{from}");
        let ramp: Vec<f64> = (0..200).map(|i| i as f64).collect();
        assert_eq!(settle(&ramp, 100.0), (100, false));
    }
}
