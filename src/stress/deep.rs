//! The whole check as the app runs it: on three grids, each finer than the
//! last, so that every answer comes with how far off it may be.
use super::check::{Judge, work};
use super::setup::{Grid, Setup};
use super::study::index;
use super::{Field, Options, Report, Settings};
use crate::mesh::Mesh;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// Movement and stress out by more than this, percent, are not told.
const MOVE_OFF: f64 = 15.0;
const STRESS_OFF: f64 = 20.0;

/// Check one part, or the several in the setup. Fills in `move_error`,
/// `stress_error` and `more`.
pub fn deep(
    mesh: &Mesh,
    s: &Settings,
    setup: &Setup,
    options: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Report, Field), String> {
    let clock = Instant::now();
    let mut done: Vec<Report> = Vec::new();
    let mut last = None;
    // How far off a sharp corner the stress is read as well: the same for all
    // three grids, two of the finest's cells and one of the coarsest's.
    let long = |mesh: &Mesh| {
        let (lo, hi) = mesh.bounds();
        (lo, hi)
    };
    let (mut lo, mut hi) = long(mesh);
    for b in &setup.bodies {
        let (l, h) = long(&b.mesh);
        for k in 0..3 {
            (lo[k], hi[k]) = (lo[k].min(l[k]), hi[k].max(h[k]));
        }
    }
    let longest = (0..3).map(|k| f64::from(hi[k] - lo[k])).fold(0.0, f64::max);
    let off = 2.25 * longest / f64::from(s.cells.max(4));
    const STAGES: [(f64, f32, f32); 3] = [(2.25, 0.0, 0.08), (1.5, 0.08, 0.27), (1.0, 0.27, 1.0)];
    for (by, from, to) in STAGES {
        let one = Settings {
            cells: ((f64::from(s.cells) / by).round() as u32).max(4),
            ..s.clone()
        };
        let part = |p: f32| progress(from + p * (to - from));
        let judge = Judge {
            setup,
            off: Some(off),
        };
        let work = match work(mesh, &one, setup, options, cancel, &part) {
            Ok(w) => w,
            Err(e) if by == 1.0 || cancel.load(std::sync::atomic::Ordering::Relaxed) => {
                return Err(e);
            }
            // Too coarse for this shape: the finest one may still do.
            Err(_) => continue,
        };
        let cells = work.solid.cell.len();
        let (r, f) = work.report(&one, &judge)?;
        let grid = Grid {
            cell_mm: r.cell_mm,
            cells,
            max_move_mm: r.max_move_mm,
            max_stress_mpa: r.max_stress_mpa,
            clear_mpa: r.more.clear.as_ref().map(|c| c.stress_mpa),
        };
        // Two grids that came out alike say nothing.
        if done.last().is_some_and(|d| d.cell_mm < 1.1 * r.cell_mm) {
            done.pop();
        }
        let mut r = r;
        r.more.grids = vec![grid];
        done.push(r);
        last = Some(f);
    }
    let (mut r, field) = done.pop().zip(last).ok_or("There is nothing to check.")?;
    let mut grids: Vec<Grid> = done.iter().flat_map(|d| d.more.grids.clone()).collect();
    grids.extend(r.more.grids.clone());
    if let [a, b, c] = &grids[..] {
        let ratio = [b.cell_mm / c.cell_mm, a.cell_mm / b.cell_mm];
        let (moved, _) = index([c.max_move_mm, b.max_move_mm, a.max_move_mm], ratio);
        r.move_error = Some(moved);
        let (stress, closes) = index(
            [c.max_stress_mpa, b.max_stress_mpa, a.max_stress_mpa],
            ratio,
        );
        r.stress_error = Some(stress);
        if let (Some(clear), Some(z), Some(y), Some(x)) =
            (&mut r.more.clear, c.clear_mpa, b.clear_mpa, a.clear_mpa)
        {
            clear.error = Some(index([z, y, x], ratio).0);
        }
        // A figure to go by instead has to have settled itself.
        if (r.more.clear.as_ref().and_then(|c| c.error)).is_none_or(|e| e > STRESS_OFF) {
            r.more.clear = None;
        }
        if moved > MOVE_OFF {
            r.withheld.push(format!("max_move_mm: three finer and finer grids still differ by {moved:.0}% on it. Use a finer check"));
        }
        let by = if r.more.clear.is_some() {
            ", or go by the figure a little way off it"
        } else {
            ""
        };
        // Away from holds, pushes and sharp corners there is a true value to
        // settle on, so there the error alone decides.
        let open =
            (r.more.clear.as_ref()).is_some_and(|c| c.stress_mpa >= 0.999 * r.max_stress_mpa);
        let corner = r.more.corner.as_ref();
        if corner.is_some_and(|c| c.stress_mpa > 0.7 * r.max_stress_mpa) {
            for name in ["max_stress_mpa", "safety"] {
                r.withheld.push(format!("{name}: a sharp inside corner is among the hardest worked spots, and the stress in one has no true value: it only grows as the cells get finer. Round the corner off{by}"));
            }
        } else if stress > STRESS_OFF || (!closes && !open && stress > 5.0) {
            for name in ["max_stress_mpa", "safety"] {
                r.withheld.push(format!("{name}: the highest stress keeps changing as the cells get finer, as it does at the edge of a hold or of a face that presses. Hold it over a wider place{by}"));
            }
        }
        // The print, the wear and the yielding rest on that same stress.
        let held = r.withheld.iter().any(|w| w.starts_with("safety"));
        if held && r.more.clear.is_none() {
            (r.more.print, r.more.life, r.more.past) = (None, None, None);
            if setup.print.is_some() || setup.repeat.is_some() {
                r.notes.push("How strong the print is and how often it takes the load rest on the same stress, so they are withheld too.".into());
            }
        }
    } else {
        r.notes.push("There was no room for three grids, so how far off the answer may be is not known. Use a finer check.".into());
    }
    r.more.grids = grids;
    r.seconds = clock.elapsed().as_secs_f64();
    progress(1.0);
    Ok((r, field))
}
