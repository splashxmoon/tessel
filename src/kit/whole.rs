//! All parts of a model as one solid.
//!
//! Joining hundreds of touching parts in one go takes minutes: the work grows
//! much faster than the count. Most of them never meet, so those that could
//! are joined among themselves, near ones first, and the groups are then laid
//! side by side as they are.

use manifold_rust::{linalg::Vec3, manifold::Manifold, types::OpType};
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Up to here the library's own way is as quick.
const FEW: usize = 8;

fn bounds(m: &Manifold) -> [[f64; 3]; 2] {
    let b = m.bounding_box();
    let v = |p: Vec3| [p.x, p.y, p.z];
    [v(b.min), v(b.max)]
}

/// Sets of boxes that touch each other, directly or through others.
fn clusters(b: &[[[f64; 3]; 2]]) -> Vec<Vec<usize>> {
    let mut by: Vec<usize> = (0..b.len()).collect();
    by.sort_by(|i, j| b[*i][0][0].total_cmp(&b[*j][0][0]));
    let mut of: Vec<usize> = (0..b.len()).collect();
    fn top(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    // A hair wider than the parts, so that what touches counts.
    const E: f64 = 1e-6;
    for (k, &i) in by.iter().enumerate() {
        for &j in &by[k + 1..] {
            if b[j][0][0] > b[i][1][0] + E {
                break;
            }
            if (1..3).all(|a| b[j][0][a] <= b[i][1][a] + E && b[i][0][a] <= b[j][1][a] + E) {
                let (x, y) = (top(&mut of, i), top(&mut of, j));
                of[x.max(y)] = x.min(y);
            }
        }
    }
    let mut sets = std::collections::BTreeMap::<usize, Vec<usize>>::new();
    for i in 0..b.len() {
        let t = top(&mut of, i);
        sets.entry(t).or_default().push(i);
    }
    sets.into_values().collect()
}

/// Joins near ones first, so that the last joins have little in common.
fn halves(
    all: &[Manifold],
    b: &[[[f64; 3]; 2]],
    mut of: Vec<usize>,
    stop: &AtomicBool,
) -> Manifold {
    if stop.load(Ordering::Relaxed) {
        return Manifold::empty();
    }
    if of.len() <= FEW {
        let l: Vec<_> = of.iter().map(|i| all[*i].clone()).collect();
        return Manifold::batch_boolean(&l, OpType::Add);
    }
    let mid = |i: usize, a: usize| b[i][0][a] + b[i][1][a];
    let wide = |a: usize| {
        let v = of.iter().map(|i| mid(*i, a));
        v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min)
    };
    let a = (0..3)
        .max_by(|x, y| wide(*x).total_cmp(&wide(*y)))
        .unwrap_or(0);
    of.sort_by(|i, j| mid(*i, a).total_cmp(&mid(*j, a)).then(i.cmp(j)));
    let rest = of.split_off(of.len() / 2);
    let (l, r) = rayon::join(|| halves(all, b, of, stop), || halves(all, b, rest, stop));
    Manifold::batch_boolean(&[l, r], OpType::Add)
}

/// All parts as one solid. Once `stop` is set, what comes back is of no use.
pub fn together(all: &[Manifold], stop: &AtomicBool) -> Manifold {
    if all.len() <= FEW {
        return Manifold::batch_boolean(all, OpType::Add);
    }
    let all: Vec<_> = all.iter().filter(|m| !m.is_empty()).cloned().collect();
    let b: Vec<_> = all.iter().map(bounds).collect();
    let l: Vec<_> = clusters(&b)
        .into_par_iter()
        .map(|c| halves(&all, &b, c, stop))
        .collect();
    Manifold::compose(&l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_parts_are_one_solid_either_way() {
        // Rows of overlapping, touching and separate blocks.
        let one = Manifold::cube(Vec3::new(10.0, 10.0, 10.0), false);
        let l: Vec<_> = (0..36)
            .map(|i| {
                let (x, y) = ((i % 6) as f64, (i / 6) as f64);
                one.translate(Vec3::new(x * [8.0, 10.0, 14.0][i / 6 % 3], y * 20.0, x))
            })
            .collect();
        let (a, b) = (
            together(&l, &AtomicBool::new(false)),
            Manifold::batch_boolean(&l, OpType::Add),
        );
        assert!((a.volume() - b.volume()).abs() < 1e-6 * b.volume());
        assert!((a.surface_area() - b.surface_area()).abs() < 1e-6 * b.surface_area());
        assert_eq!(a.decompose().len(), b.decompose().len());
    }
}
