//! The block beside a print of several filaments, where the old one is pushed
//! out of the nozzle before the next one touches the model.
use crate::plate::flat::{P, grow, rect};
use crate::plate::{infill, loops};
use crate::print::Machine;
use crate::slicer::{Job, Kind, Layer, Path, free_spot};
use manifold_rust::cross_section::CrossSection;

/// Pushed through at each change, mm3: PrusaSlicer's own figure for one nozzle
/// that is fed several filaments (70 to unload and 70 to load).
pub const PURGE: f64 = 140.0;

/// The filaments of a layer in the order to print them, the one that is in the
/// nozzle first.
fn sequence(paths: &[Path], now: usize) -> Vec<usize> {
    let mut t: Vec<usize> = (paths.iter())
        .filter(|p| !helper(p.kind))
        .map(|p| p.tool)
        .collect();
    t.sort_unstable();
    t.dedup();
    if let Some(i) = t.iter().position(|x| *x == now) {
        t.remove(i);
        t.insert(0, now);
    }
    t
}
/// Lines that may be in any colour.
fn helper(k: Kind) -> bool {
    matches!(k, Kind::Support | Kind::Roof | Kind::Raft | Kind::Skirt)
}

/// Sorts the lines of each layer by filament and puts the block in, when there
/// is more than one. Gives back where the block stands.
pub fn add(
    layers: &mut [Layer],
    job: &Job,
    foot: &CrossSection,
    m: &Machine,
    w: f64,
    notes: &mut Vec<String>,
) -> Result<Option<CrossSection>, String> {
    if job.stuff.len() < 2 {
        return Ok(None);
    }
    // Which filaments each layer needs, in order.
    let mut now = (layers.iter())
        .flat_map(|l| &l.paths)
        .find(|p| !helper(p.kind))
        .map_or(0, |p| p.tool);
    let mut plan: Vec<(usize, Vec<usize>)> = Vec::new();
    for l in layers.iter() {
        let s = sequence(&l.paths, now);
        let before = now;
        now = s.last().copied().unwrap_or(now);
        plan.push((before, s));
    }
    let swaps = |p: &(usize, Vec<usize>)| p.1.iter().filter(|t| **t != p.0).count();
    let last = plan.iter().rposition(|p| swaps(p) > 0);
    // Props, rafts and skirts go in whatever is in the nozzle.
    for (l, (before, s)) in layers.iter_mut().zip(&plan) {
        let first = s.first().copied().unwrap_or(*before);
        for p in &mut l.paths {
            if helper(p.kind) {
                p.tool = first;
            }
        }
    }
    let Some(last) = last else {
        return Ok(None);
    };
    let most = plan.iter().map(swaps).max().unwrap_or(0);
    let thin = (layers.iter().zip(&plan))
        .filter(|x| swaps(x.1) > 0)
        .map(|x| x.0.h)
        .fold(f64::MAX, f64::min);
    let purge = if job.purge.is_finite() {
        job.purge.clamp(10.0, 1000.0)
    } else {
        PURGE
    };
    // Wide enough to stand by itself, up to a fifth of its height.
    let band = purge / thin;
    let tall = layers[last].z;
    let area = (band * most as f64).max((tall / 5.0).powi(2)).max(100.0);
    let spot = [1.0, 2.0, 0.5, 4.0, 0.25].iter().find_map(|k: &f64| {
        let size = [(area * k).sqrt(), (area / k).sqrt()];
        free_spot(foot, size, m).map(|at| (at, size))
    });
    let Some((at, size)) = spot else {
        return Err("There is no room on the bed for the block where colours are changed over. Print fewer pieces at once, or in one filament.".into());
    };
    let deep = size[1] / most as f64;
    let whole = rect(at, [at[0] + size[0], at[1] + size[1]]);
    for (i, (l, (before, order))) in layers.iter_mut().zip(&plan).enumerate() {
        let mut old = std::mem::take(&mut l.paths);
        let mut out: Vec<Path> = Vec::with_capacity(old.len());
        let mut tool = *before;
        let mut take = |t: usize, out: &mut Vec<Path>| {
            let (mine, rest): (Vec<Path>, Vec<Path>) = old.drain(..).partition(|p| p.tool == t);
            old = rest;
            out.extend(mine);
        };
        let mut used = 0;
        let draw = |t: usize, k: usize, full: bool, out: &mut Vec<Path>| {
            let lo: P = [at[0], at[1] + deep * k as f64];
            let c = rect(lo, [at[0] + size[0], lo[1] + deep]);
            let from = out.len();
            loops(&grow(&c, -w / 2.0), Kind::Purge, w, out);
            let step = if full {
                w - l.h * (1.0 - std::f64::consts::FRAC_PI_4)
            } else {
                4.0
            };
            let turn = if i % 2 == 0 { 0.0 } else { 90.0 };
            infill::lines(
                &grow(&c, -0.9 * w),
                step,
                turn,
                0.0,
                Kind::Purge,
                w,
                true,
                out,
            );
            out[from..].iter_mut().for_each(|p| p.tool = t);
        };
        let first = order.first().copied().unwrap_or(tool);
        if i <= last && first == tool {
            // What this layer does not need of the block still has to be
            // there for the next one to stand on.
            let need = swaps(&(*before, order.clone()));
            for k in need..most {
                draw(tool, k, false, &mut out);
            }
        }
        for t in order {
            if *t != tool {
                draw(*t, used, true, &mut out);
                used += 1;
                if used == 1 && first != tool {
                    let need = swaps(&(*before, order.clone()));
                    for k in need..most {
                        draw(*t, k, false, &mut out);
                    }
                }
                tool = *t;
            }
            take(*t, &mut out);
        }
        out.append(&mut old);
        l.paths = out;
    }
    let n: usize = plan.iter().map(swaps).sum();
    notes.push(format!(
        "The filament changes {n} time{}, each over a block beside the print. That is a fixed {purge:.0} mm³; dark to light may want more.",
        if n == 1 { "" } else { "s" }
    ));
    Ok(Some(whole))
}
