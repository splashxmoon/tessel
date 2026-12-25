//! How far off the answer may be because the cells are not finer: the same
//! check on three grids.
use super::{Field, Options, Report, Settings, run_with};
use crate::mesh::Mesh;
use std::sync::atomic::AtomicBool;

/// The finest value's likely error in percent, from three grids, finest
/// first, each `r` times coarser than the one before (Roache's grid
/// convergence index, with his factor of 1.25). Also whether the three close
/// in on something.
pub(crate) fn index(v: [f64; 3], r: [f64; 2]) -> (f64, bool) {
    let (near, far) = (v[0] - v[1], v[1] - v[2]);
    let size = v[0].abs().max(1e-300);
    if near.abs() < 1e-9 * size {
        return (0.0, true);
    }
    // The order at which it closes in, never taken for better than the
    // cells' own 2 nor for worse than 1.
    let order = ((far / near).abs().ln() / (r[0] * r[1]).sqrt().ln()).clamp(1.0, 2.0);
    let closes = far * near < 0.0 || near.abs() < far.abs();
    // If it swings from side to side, the swing itself is the measure.
    let off = if far * near < 0.0 {
        near.abs().max(far.abs())
    } else {
        near.abs() / (r[0].powf(order) - 1.0)
    };
    (125.0 * off / size, closes)
}

/// The check on the grid asked for and two coarser ones, each 1.5 times. The
/// answer is that of the finest, with `move_error` and `stress_error` filled
/// in.
pub fn grid_study(
    mesh: &Mesh,
    s: &Settings,
    options: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Report, Field), String> {
    let mut coarse = Vec::new();
    for (i, by) in [2.25, 1.5].into_iter().enumerate() {
        let s = Settings {
            cells: ((s.cells as f64 / by).round() as u32).max(4),
            ..s.clone()
        };
        let part = |p: f32| progress(0.1 * i as f32 + 0.1 * p);
        let (r, _) = run_with(mesh, &s, options, cancel, &part).map_err(|e| {
            format!("A grid study also needs two coarser grids, and one of them failed: {e}")
        })?;
        coarse.push(r);
    }
    let (mut r, field) = run_with(mesh, s, options, cancel, &|p| progress(0.2 + 0.8 * p))?;
    let ratio = [
        coarse[1].cell_mm / r.cell_mm,
        coarse[0].cell_mm / coarse[1].cell_mm,
    ];
    if ratio.iter().any(|r| *r < 1.1) {
        r.notes.push(
            "The three grids came out too much alike to tell how far off the answer is. Use more cells."
                .into(),
        );
        return Ok((r, field));
    }
    let three = |f: &dyn Fn(&Report) -> f64| index([f(&r), f(&coarse[1]), f(&coarse[0])], ratio);
    let (moved, _) = three(&|r| r.max_move_mm);
    let (stress, closes) = three(&|r| r.max_stress_mpa);
    r.move_error = Some(moved);
    r.stress_error = Some(stress);
    if !closes && stress > 5.0 {
        r.withheld.push("max_stress_mpa: it keeps growing as the cells get finer, as it does in a sharp inside corner or beside a small push. Round the corner off or spread the push.".into());
    }
    Ok((r, field))
}

#[cfg(test)]
mod tests {
    use super::index;

    #[test]
    fn the_error_is_found_from_three_grids() {
        // Values that close in on 10 with the square of the cell size.
        let at = |h: f64| 10.0 + 0.3 * h * h;
        let (e, closes) = index([at(1.0), at(1.5), at(2.25)], [1.5, 1.5]);
        assert!((e - 125.0 * 0.3 / 10.3).abs() < 1e-9 && closes);
        // Values that grow without end.
        assert!(!index([3.0, 2.0, 1.5], [1.5, 1.5]).1);
    }
}
