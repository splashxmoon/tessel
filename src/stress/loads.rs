//! What pushes on a part, turned into forces on bits of its true surface and
//! a pull all through it. Both kinds of cells take their loads from here.
use super::cells::{Cells, P, Patch};
use super::{GRAVITY, Hold, Load, along, cross, dot, small};

/// A force on a bit of surface.
pub(crate) struct Spot {
    pub patch: Patch,
    pub force: P,
    /// Put on by hand at a place: the stress right under it is a quirk.
    pub pushed: bool,
}

/// What pulls on every bit of the part by its mass, mm/s2.
#[derive(Clone, Default)]
pub(crate) struct Pull {
    pub even: P,
    /// Axis, a point on it, and the turning speed squared, 1/s2.
    pub spins: Vec<(P, P, f64)>,
    pub any: bool,
}

impl Pull {
    pub fn at(&self, p: P) -> P {
        let mut a = self.even;
        for (axis, centre, fast) in &self.spins {
            let r = [0, 1, 2].map(|k| p[k] - centre[k]);
            let up = dot(&r, axis);
            (0..3).for_each(|k| a[k] += fast * (r[k] - up * axis[k]));
        }
        a
    }
}

fn wide(v: [f32; 3]) -> P {
    v.map(|v| v as f64)
}

/// The surface in a box, and of that only what faces one way, if asked.
pub(crate) fn chosen(
    cells: &Cells,
    lo: [f32; 3],
    hi: [f32; 3],
    facing: Option<[f32; 3]>,
) -> Vec<Patch> {
    let mut found = cells.inside(wide(lo), wide(hi));
    if let Some(way) = facing {
        let size = dot(&wide(way), &wide(way)).sqrt();
        found.retain(|p| dot(&wide(p.normal), &wide(way)) > 0.97 * size);
    }
    found
}

/// The surface within reach of a push, always at least a spot about a cell
/// across.
fn spot(cells: &Cells, at: P, spread: f64, name: &str, notes: &mut Vec<String>) -> Vec<Patch> {
    let h = cells.grid.h;
    let found = cells.near(at, spread);
    let area: f64 = found.iter().map(|p| p.area as f64).sum();
    if area > 0.1 * h * h {
        return found;
    }
    let (at, off) = cells.nearest(at);
    if off > spread.max(2.0 * h) {
        notes.push(format!(
            "{name} at a point {off:.1} mm away from the part. It was put on the nearest bit of surface."
        ));
    }
    let longest = cells.grid.dims().into_iter().max().unwrap_or(1) as f64 * h;
    let mut reach = (0.5 * h).max(spread);
    loop {
        let found = cells.near(at, reach);
        if !found.is_empty() || reach > 4.0 * longest {
            return found;
        }
        reach *= 2.0;
    }
}

/// A force and a turning push about the middle of some surface, spread over
/// it: the force evenly, the turn as if the surface were a disc being turned.
/// `about` is the point the force goes through.
fn spread(patches: Vec<Patch>, force: P, about: Option<P>, turn: P, out: &mut Vec<Spot>) {
    let area: f64 = patches.iter().map(|p| p.area as f64).sum();
    let mut middle = [0.0; 3];
    for p in &patches {
        (0..3).for_each(|k| middle[k] += p.area as f64 / area * p.at[k] as f64);
    }
    let arm = |to: P| [0, 1, 2].map(|k| to[k] - middle[k]);
    let mut turn = turn;
    if let Some(at) = about {
        let more = cross(arm(at), force);
        (0..3).for_each(|k| turn[k] += more[k]);
    }
    let mut by = [0.0; 3];
    if turn != [0.0; 3] {
        let mut hard = [[0.0; 3]; 3];
        for p in &patches {
            let r = arm(wide(p.at));
            for a in 0..3 {
                hard[a][a] += p.area as f64 * dot(&r, &r);
                (0..3).for_each(|b| hard[a][b] -= p.area as f64 * r[a] * r[b]);
            }
        }
        by = small(hard, turn.map(|v| [v])).map(|v| v[0]);
    }
    for patch in patches {
        let push = cross(by, arm(wide(patch.at)));
        let share = patch.area as f64;
        out.push(Spot {
            patch,
            force: [0, 1, 2].map(|k| share * (force[k] / area + push[k])),
            pushed: true,
        });
    }
}

/// The forces the loads put on the surface of one part. `mine` says whether a
/// load, by its place in the list, is this part's to take.
pub(crate) fn surface(
    cells: &Cells,
    loads: &[Load],
    mine: &dyn Fn(usize) -> bool,
    notes: &mut Vec<String>,
) -> Result<Vec<Spot>, String> {
    let mut out = Vec::new();
    for (i, load) in loads.iter().enumerate() {
        let odd = |what: &str| Err(format!("Load {}, {what}", i + 1));
        let bad = |v: &[&[f32]]| v.iter().any(|v| v.iter().any(|v| !v.is_finite()));
        match load {
            Load::Force {
                at,
                newtons,
                spread_mm,
            } => {
                if bad(&[at, newtons]) {
                    return odd("a push, needs proper numbers for where it is and how hard.");
                }
                if mine(i) {
                    let reach = (*spread_mm as f64).max(0.0);
                    let name = format!("Load {} pushes", i + 1);
                    let found = spot(cells, wide(*at), reach, &name, notes);
                    spread(found, wide(*newtons), None, [0.0; 3], &mut out);
                }
            }
            Load::Torque {
                at,
                newton_metres,
                spread_mm,
            } => {
                if bad(&[at, newton_metres]) {
                    return odd(
                        "a turning push, needs proper numbers for where it is and how hard.",
                    );
                }
                if mine(i) {
                    let reach = (*spread_mm as f64).max(0.0);
                    let name = format!("Load {} turns", i + 1);
                    let found = spot(cells, wide(*at), reach, &name, notes);
                    let turn = newton_metres.map(|v| v as f64 * 1000.0);
                    spread(found, [0.0; 3], None, turn, &mut out);
                }
            }
            Load::Pressure { lo, hi, pascals } => {
                if lo.iter().chain(hi).any(|v| v.is_nan()) || !pascals.is_finite() {
                    return odd("a pressure, needs proper numbers for where it is and how hard.");
                }
                press(chosen(cells, *lo, *hi, None), *pascals, &mut out);
            }
            Load::Press {
                lo,
                hi,
                facing,
                pascals,
            } => {
                if bad(&[lo, hi]) || !pascals.is_finite() {
                    return odd("a pressure, needs proper numbers for where it is and how hard.");
                }
                press(chosen(cells, *lo, *hi, *facing), *pascals, &mut out);
            }
            Load::Carry {
                lo,
                hi,
                facing,
                at,
                newtons,
                newton_metres,
            } => {
                if bad(&[lo, hi, newtons, newton_metres]) || at.is_some_and(|a| bad(&[&a])) {
                    return odd("carried to a face, needs proper numbers.");
                }
                let found = chosen(cells, *lo, *hi, *facing);
                if mine(i) && !found.is_empty() {
                    let turn = newton_metres.map(|v| v as f64 * 1000.0);
                    spread(found, wide(*newtons), at.map(wide), turn, &mut out);
                }
            }
            Load::Bearing { lo, hi, newtons } => {
                if bad(&[lo, hi, newtons]) {
                    return odd("a pin in a hole, needs proper numbers.");
                }
                let force = wide(*newtons);
                let size = dot(&force, &force).sqrt();
                if size == 0.0 || !mine(i) {
                    continue;
                }
                let way = force.map(|v| v / size);
                // A pin presses on the half of the hole it is pushed against,
                // most where it is pushed straight on (a cosine).
                let mut found = chosen(cells, *lo, *hi, None);
                let faces = |p: &Patch| -dot(&wide(p.normal), &way);
                found.retain(|p| faces(p) > 0.02);
                let sum: f64 = found.iter().map(|p| p.area as f64 * faces(p).powi(2)).sum();
                for p in found {
                    let by = -size / sum * faces(&p) * p.area as f64;
                    out.push(Spot {
                        force: wide(p.normal).map(|n| n * by),
                        patch: p,
                        pushed: false,
                    });
                }
            }
            Load::Weight { .. } | Load::Accelerate { .. } | Load::Spin { .. } => {}
        }
    }
    Ok(out)
}

fn press(found: Vec<Patch>, pascals: f64, out: &mut Vec<Spot>) {
    out.extend(found.into_iter().map(|p| {
        // Pascals on mm2 are millionths of a newton.
        let by = -pascals * 1e-6 * p.area as f64;
        Spot {
            force: wide(p.normal).map(|n| n * by),
            patch: p,
            pushed: false,
        }
    }));
}

/// What a load is called, the two corners of its box and which way the face in
/// it looks.
type Wanted = (&'static str, [f32; 3], [f32; 3], Option<[f32; 3]>);

/// Whether a load needs surface in a box, and what to say if there is none.
fn wants(load: &Load) -> Option<Wanted> {
    match load {
        Load::Pressure { lo, hi, .. } => Some(("a pressure", *lo, *hi, None)),
        Load::Press { lo, hi, facing, .. } => Some(("a pressure", *lo, *hi, *facing)),
        Load::Carry { lo, hi, facing, .. } => Some(("carried to a face", *lo, *hi, *facing)),
        Load::Bearing { lo, hi, .. } => Some(("a pin in a hole", *lo, *hi, None)),
        _ => None,
    }
}

/// Every load that goes on a face must have some of it.
pub(crate) fn check(all: &[&Cells], loads: &[Load]) -> Result<(), String> {
    for (i, load) in loads.iter().enumerate() {
        if let Some((what, lo, hi, facing)) = wants(load)
            && all
                .iter()
                .all(|cells| chosen(cells, lo, hi, facing).is_empty())
        {
            return Err(format!(
                "Load {}, {what}, has none of the part's surface in its box.",
                i + 1
            ));
        }
    }
    Ok(())
}

/// The loads that pull on the mass.
pub(crate) fn pull(loads: &[Load]) -> Result<Pull, String> {
    let mut out = Pull::default();
    for (i, load) in loads.iter().enumerate() {
        let odd = |what: &str| Err(format!("Load {}, {what}", i + 1));
        match load {
            Load::Weight { g } => {
                if !g.is_finite() {
                    return odd("the part's weight, needs a proper number of g.");
                }
                out.even[2] -= GRAVITY * g;
            }
            Load::Accelerate { m_s2 } => {
                if m_s2.iter().any(|v| !v.is_finite()) {
                    return odd("speeding up, needs proper numbers.");
                }
                (0..3).for_each(|k| out.even[k] -= 1000.0 * m_s2[k]);
            }
            Load::Spin { axis, centre, rpm } => {
                if !rpm.is_finite() || centre.iter().any(|v| !v.is_finite()) {
                    return odd("spinning, needs proper numbers.");
                }
                let fast = (rpm * std::f64::consts::PI / 30.0).powi(2);
                out.spins.push((along(*axis)?, wide(*centre), fast));
            }
            _ => continue,
        }
        out.any = true;
    }
    Ok(out)
}

/// One bit of surface that is held: which ways, how hard, and where to.
pub(crate) struct Grip {
    pub patch: Patch,
    /// The place in the list of holds.
    pub hold: usize,
    /// Only along this way; none is every way.
    pub way: Option<P>,
    /// N/mm for all of the hold together, or none for as hard as can be.
    pub hard: Option<f64>,
    /// Where it is held, mm from where it was made.
    pub to: P,
}

/// What a hold asks: the box and how it holds.
pub(crate) fn grip(cells: &Cells, i: usize, hold: &Hold, lowest: f64) -> Result<Vec<Grip>, String> {
    let odd = || {
        Err(format!(
            "Hold {} needs proper numbers for where it is and how it holds.",
            i + 1
        ))
    };
    let far = [f64::MAX; 3];
    let make = |patch: Patch, way, hard, to| Grip {
        patch,
        hold: i,
        way,
        hard,
        to,
    };
    let firm = |p: Vec<Patch>, to: P| p.into_iter().map(|p| make(p, None, None, to)).collect();
    Ok(match hold {
        Hold::Floor => {
            let hi = [far[0], far[1], lowest];
            firm(cells.inside([f64::MIN; 3], hi), [0.0; 3])
        }
        Hold::Box { lo, hi } => firm(cells.inside(wide(*lo), wide(*hi)), [0.0; 3]),
        Hold::Face { lo, hi, facing } => firm(chosen(cells, *lo, *hi, Some(*facing)), [0.0; 3]),
        Hold::Moved { lo, hi, facing, mm } => {
            if mm.iter().any(|v| !v.is_finite()) {
                return odd();
            }
            firm(chosen(cells, *lo, *hi, *facing), wide(*mm))
        }
        Hold::Slide { lo, hi, facing } => chosen(cells, *lo, *hi, *facing)
            .into_iter()
            .map(|p| make(p, Some(wide(p.normal)), None, [0.0; 3]))
            .collect(),
        Hold::Spring {
            lo,
            hi,
            facing,
            n_per_mm,
        } => {
            if !(n_per_mm.is_finite() && *n_per_mm > 0.0) {
                return odd();
            }
            chosen(cells, *lo, *hi, *facing)
                .into_iter()
                .map(|p| make(p, None, Some(*n_per_mm), [0.0; 3]))
                .collect()
        }
    })
}
