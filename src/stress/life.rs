//! How long it lasts: the speed at which a spinning part bursts, and how
//! often a part takes a load that comes and goes.
use super::solve::{Extra, STOPPED};
use super::{Field, Load, Options, Part, Settings, along, figures, von_mises};
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

/// A disc bursts when the stress round it, evened out over its section,
/// reaches this much of the tensile strength (Robinson's rule; tests on discs
/// of tough metal give 0.75 to 1).
const BURST: f64 = 0.85;

#[derive(Clone, Serialize)]
pub struct Burst {
    pub rpm: f64,
    /// Where the hardest worked spot starts to give.
    pub yield_rpm: f64,
    pub burst_rpm: f64,
    /// `burst_rpm` over `rpm`.
    pub margin: f64,
    /// The stress round the axis, evened out over the section, at `rpm`.
    pub mean_hoop_mpa: f64,
    pub notes: Vec<String>,
    pub withheld: Vec<String>,
}

/// How fast a part may spin before it bursts. The settings must have one
/// `Spin` among the loads; the others are left out.
pub fn burst(
    mesh: &Mesh,
    s: &Settings,
    options: &Options,
    ultimate_mpa: f64,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Burst, String> {
    let spins: Vec<&Load> = s
        .loads
        .iter()
        .filter(|l| matches!(l, Load::Spin { .. }))
        .collect();
    let [Load::Spin { axis, centre, rpm }] = spins[..] else {
        return Err("The burst speed needs exactly one spinning load.".into());
    };
    if !(ultimate_mpa.is_finite() && ultimate_mpa > 0.0) {
        return Err("The material's tensile strength must be above zero.".into());
    }
    if *rpm == 0.0 {
        return Err("The part does not spin.".into());
    }
    let part = Part::new(mesh, s, options, true)?;
    let mut notes = part.notes.clone();
    if s.loads.len() > 1 || options.wind.is_some() {
        notes.push("Only the spinning counts here; the other loads are left out.".into());
    }
    let quiet = Options::default();
    // Heat weakens the part, but its stresses even out before it bursts.
    let cold = Part {
        options: &quiet,
        swell: Vec::new(),
        ..part
    };
    let part = cold;
    let axis_unit = along(*axis)?;
    let push = part.all_loads(&[spins[0].clone()], &mut notes)?;
    let net = part.net(Extra::default());
    let answer = part.solve(&net, &push, cancel, progress)?;
    let mut withheld = part.withheld.clone();
    if !answer.settled {
        withheld.push("all: the solver did not get there.".into());
    }
    // Evened out over the section: each bit of volume counts as the bit of
    // section it stands for, its volume over the way round.
    let (mut pull, mut section, mut weak) = (0.0, 0.0, 0.0);
    let grid = &part.cells.grid;
    for (c, local) in part.locals(&answer.x).iter().enumerate() {
        let l = part.joints.cells[c] as usize;
        let (mid, heart) = (grid.centre(l), part.cells.heart(l));
        let r = [0, 1, 2].map(|k| mid[k] + heart[k] * grid.h / 2.0 - centre[k] as f64);
        let round = super::cross(axis_unit, r);
        let far = super::length(round);
        if far < 0.25 * grid.h {
            continue;
        }
        let n = round.map(|v| v / far);
        let s = local.middle;
        let hoop = s[0] * n[0] * n[0]
            + s[1] * n[1] * n[1]
            + s[2] * n[2] * n[2]
            + 2.0 * (s[3] * n[0] * n[1] + s[4] * n[1] * n[2] + s[5] * n[2] * n[0]);
        let bit = part.cells.share(l) / far;
        pull += hoop * bit;
        section += bit;
        weak += part.weak.get(c).copied().unwrap_or(1.0) * bit;
    }
    let mean = pull / section;
    if mean <= 0.0 {
        return Err("Nothing pulls round the axis when this part spins, so it has no burst speed of this kind.".into());
    }
    let worked = part.survey(&[&answer.x], &push.pressed, &|c, s| {
        (
            von_mises(s[0]) / part.weak.get(c).copied().unwrap_or(1.0),
            (),
        )
    });
    let [clear, quirk] = part.worst(&push.pushed, |c| worked[c].0);
    let peak = clear.or(quirk).map_or(0.0, |v| v.0);
    let weakest = s.material.strength_mpa * s.material.across_layers;
    let ultimate = ultimate_mpa * s.material.across_layers * weak / section;
    let margin = (BURST * ultimate / mean).sqrt();
    notes.push(format!(
        "Taken to burst when the mean stress round the axis reaches {BURST} of the tensile strength. That is for tough metal: something brittle goes when its hardest worked spot does. Parts that do not run all the way round, such as blades, are counted in the mean and make it read low: check them by their stress."
    ));
    progress(1.0);
    Ok(Burst {
        rpm: *rpm,
        yield_rpm: rpm.abs() * (weakest / peak.max(1e-300)).sqrt(),
        burst_rpm: rpm.abs() * margin,
        margin,
        mean_hoop_mpa: mean,
        notes,
        withheld,
    })
}

/// What a material takes of a load that comes and goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Endurance {
    /// The stress, to and fro about nothing, that it takes `cycles` times.
    pub mpa: f64,
    pub cycles: f64,
    /// Tensile strength.
    pub ultimate_mpa: f64,
}

/// The figures from the app's list, or an error where it has none.
pub fn endurance(name: &str) -> Result<Endurance, String> {
    let m = crate::engineering::material(name)
        .ok_or_else(|| format!("There is no material called \"{name}\"."))?;
    match (m.fatigue, m.ultimate_mpa) {
        (Some(f), Some(ultimate_mpa)) => Ok(Endurance {
            mpa: f.mpa,
            cycles: f.cycles,
            ultimate_mpa,
        }),
        _ => Err(format!(
            "There is no figure for how {} stands up to repeated loads.",
            m.name
        )),
    }
}

impl Endurance {
    fn check(&self) -> Result<(), String> {
        let fine = self.mpa > 0.0
            && self.cycles.is_finite()
            && self.cycles > 1e3
            && self.ultimate_mpa.is_finite()
            && self.mpa < 0.9 * self.ultimate_mpa;
        fine.then_some(()).ok_or_else(|| {
            "The fatigue figures need more than 1000 cycles, and a stress above zero and below nine tenths of the tensile strength.".into()
        })
    }

    /// The stress to and fro about nothing that is as bad as `amplitude`
    /// about `mean` (Goodman). A mean that presses is given no credit.
    fn even(&self, amplitude: f64, mean: f64) -> f64 {
        let left = 1.0 - mean.max(0.0) / self.ultimate_mpa;
        if amplitude <= 0.0 && left > 0.0 {
            0.0
        } else if left <= 0.0 {
            f64::INFINITY
        } else {
            amplitude / left
        }
    }
}

/// How many times a stress of `amplitude` either way about `mean` is taken.
/// None: more often than the material's figures go. The line is straight in
/// the logarithms, from nine tenths of the tensile strength at a thousand
/// cycles to the endurance (Shigley), so below a thousand it is a guess.
pub fn lasts(e: &Endurance, amplitude: f64, mean: f64) -> Option<f64> {
    let even = e.even(amplitude, mean);
    if even <= e.mpa {
        return None;
    }
    let top = 0.9 * e.ultimate_mpa;
    let slope = (e.mpa / top).ln() / (e.cycles / 1e3).ln();
    Some(1e3 * (even / top).powf(1.0 / slope))
}

#[derive(Clone, Serialize)]
pub struct Life {
    /// How often it takes going from one load to the other and back. None:
    /// more often than the material's figures go.
    pub cycles: Option<f64>,
    /// At the worst spot, half of how far the stress swings and the mean it
    /// swings about (pulling above zero).
    pub amplitude_mpa: f64,
    pub mean_mpa: f64,
    pub at: [f32; 3],
    /// How many times larger both could be and still be taken as often as the
    /// material's figures go.
    pub safety: f64,
    pub notes: Vec<String>,
    pub withheld: Vec<String>,
}

/// How often a part takes its loads changing from those in the settings to
/// `other` and back. Wind and heat stay on in both; with neither, no `other`
/// is a load that comes and goes. The field's fourth number is the stress to
/// and fro about nothing that would be as bad.
pub fn fatigue(
    mesh: &Mesh,
    s: &Settings,
    other: &[Load],
    options: &Options,
    endurance: &Endurance,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Life, Field), String> {
    endurance.check()?;
    let part = Part::new(mesh, s, options, true)?;
    let mut notes = part.notes.clone();
    let mut withheld = part.withheld.clone();
    let one = part.all_loads(&s.loads, &mut notes)?;
    let two = part.all_loads(other, &mut notes)?;
    if one.f == two.f {
        return Err("The two loads are the same, so nothing comes and goes.".into());
    }
    let net = part.net(Extra::default());
    let first = part.solve(&net, &one, cancel, &|p| progress(0.5 * p))?;
    let last = part.solve(&net, &two, cancel, &|p| progress(0.5 + 0.5 * p))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(STOPPED.into());
    }
    if !first.settled || !last.settled {
        withheld.push("all: the solver did not get there.".into());
    }
    let join =
        |a: &[bool], b: &[bool]| -> Vec<bool> { a.iter().zip(b).map(|(a, b)| a | b).collect() };
    let pressed = join(&one.pressed, &two.pressed);
    // The swing as von Mises has it, the mean as the sum of the three
    // pulls (Sines): for a plain bar both are what one would write down.
    let share = s.material.across_layers;
    let found = part.survey(&[&first.x, &last.x], &pressed, &|_, s| {
        let half = std::array::from_fn(|i| (s[0][i] - s[1][i]) / 2.0);
        let mean = (0..3).map(|i| (s[0][i] + s[1][i]) / 2.0).sum::<f64>();
        let amplitude = von_mises(half);
        (
            endurance.even(amplitude / share, mean / share).min(1e9),
            (amplitude, mean),
        )
    });
    let pushed = join(&one.pushed, &two.pushed);
    let [clear, quirk] = part.worst(&pushed, |c| found[c].0);
    let (_, at) = clear.or(quirk).unwrap_or((0.0, 0));
    let (amplitude, mean) = found[at].1;
    if clear.is_none() {
        notes.push("Every cell touches a hold or a push, where the stress is not to be trusted. Use more cells.".into());
    }
    notes.push(format!(
        "The material's figures are for smooth, polished bars: {} MPa to and fro for {:.0e} cycles. A rough, large or welded part takes less, often half.",
        figures(endurance.mpa),
        endurance.cycles
    ));
    if options.heat.is_some() {
        notes.push("The fatigue figures are those at room temperature.".into());
    }
    let cycles = lasts(endurance, amplitude / share, mean / share);
    if cycles.is_some_and(|c| c < 1e3) {
        withheld.push("cycles: below a thousand the part gives a little each time, which this does not follow.".into());
    }
    let used = amplitude / endurance.mpa + mean.max(0.0) / endurance.ultimate_mpa;
    let mut whole = vec![0.0; first.x.len()];
    for (w, (a, b)) in whole.iter_mut().zip(first.x.iter().zip(&last.x)) {
        *w = a - b;
    }
    let field = part.field(&whole, |c| found[c].0);
    progress(1.0);
    Ok((
        Life {
            cycles,
            amplitude_mpa: amplitude,
            mean_mpa: mean,
            at: part.middle(at),
            safety: share / used.max(1e-6),
            notes,
            withheld,
        },
        field,
    ))
}
