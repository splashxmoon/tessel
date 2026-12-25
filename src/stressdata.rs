//! The stress check as the app and the agents use it: what is asked, which
//! part and material that means, what may be said of the answer, and how it is
//! packed for the 3D view. The sums themselves are in `stress`.
use crate::engineering;
use crate::mesh::Mesh;
use crate::script::Model;
use crate::simulate;
use crate::stress::setup::{Body, Fit, Joint, Print, Repeat, Screw, Setup};
use crate::stress::{self, Field, Hold, Load, Material, Options, Report, Settings};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::sync::atomic::AtomicBool;

/// What to check. The window and the agents send the same thing.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ask {
    /// The part to check, by name. Empty: the only part, or all the parts
    /// that are made taken as one solid piece.
    pub part: String,
    /// Empty: what the part is made of, or else the printing material.
    pub material: String,
    pub holds: Vec<Hold>,
    pub loads: Vec<Load>,
    /// Add the pressure of the last wind tunnel run.
    pub wind: bool,
    /// Seconds into the last motion run: add what the part bears then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moment: Option<f32>,
    /// Add what the last heat run does to the part: it swells, softens and
    /// weakens where it is warm.
    pub heat: bool,
    /// "quick", "normal" or "fine".
    pub detail: String,
    /// How the parts meet when all of them are checked at once: "" takes them
    /// as one solid piece, "bonded" keeps each part's own material and glues
    /// them, "touch" lets them part and slide.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub between: String,
    /// For "touch", from 0 for smooth.
    #[serde(skip_serializing_if = "nought")]
    pub friction: f64,
    /// Pairs of parts that meet in another way than the rest.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<Joint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub screws: Vec<Screw>,
    /// How it is printed: which way is up, walls and infill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print: Option<Print>,
    /// The loads come and go: how often it takes that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn nought(v: &f64) -> bool {
    *v == 0.0
}

/// A check ready to run.
#[derive(Clone)]
pub struct Job {
    /// What is checked, in words.
    pub what: String,
    /// The parts of the model it covers.
    pub parts: Vec<usize>,
    /// Whether that is everything the wind tunnel sees being made.
    pub whole: bool,
    pub mesh: Mesh,
    pub settings: Settings,
    /// Everything beside the holds and the loads: the parts one by one and
    /// how they meet, the print, the load that comes and goes.
    pub setup: Setup,
    /// The cells vibration, folding and heat want: theirs are simpler, so
    /// they need more of them.
    pub plain_cells: u32,
    /// What to say about the choice, beside the solver's own notes.
    pub notes: Vec<String>,
    /// What to say right beside the answer, as it leans on a guess.
    pub careful: Vec<String>,
    /// Figures the loads cannot support, each "name: why".
    pub withheld: Vec<String>,
}

impl Job {
    /// The stress check, on three grids.
    pub fn run(
        &self,
        options: &Options,
        cancel: &AtomicBool,
        progress: &(dyn Fn(f32) + Sync),
    ) -> Result<(Report, Field), String> {
        stress::deep(
            &self.mesh,
            &self.settings,
            &self.setup,
            options,
            cancel,
            progress,
        )
    }

    /// The same job for a sum that takes the parts as one solid piece.
    pub fn plain(mut self) -> Result<Job, String> {
        if !self.setup.bodies.is_empty() {
            return Err("Vibration, folding and heat take one solid piece at a time. Choose one part, or take the parts as one piece.".into());
        }
        self.settings.cells = self.plain_cells;
        Ok(self)
    }
}

/// The names of the materials that can be checked.
pub fn materials() -> Vec<&'static str> {
    engineering::names()
        .into_iter()
        .filter(|n| stress::material(n).is_some())
        .collect()
}

/// What a strength test needs to know of a material, by its name. An error
/// that says why where it can't be tested, not only where it isn't known.
pub(crate) fn stuff(name: &str) -> Result<Material, String> {
    if let Some((m, why)) = engineering::material(name).and_then(|m| Some((m, m.unfit?))) {
        return Err(format!(
            "There are no strength figures to test {} with: {why}.",
            m.name
        ));
    }
    stress::material(name).ok_or_else(|| {
        format!(
            "There are no strength figures for \"{name}\". {}",
            engineering::meant(name)
        )
    })
}

/// How many cells along the longest side, for about as many cells of solid as
/// the detail allows: thin parts get finer cells than blocks, and the time a
/// check takes does not hang on the shape. `many` is for quick, normal and
/// fine, `through` how many go through the thinnest side at least.
fn cells(mesh: &Mesh, detail: &str, many: [f64; 3], through: f64) -> Result<u32, String> {
    let solid = match detail {
        "quick" => many[0],
        "" | "normal" => many[1],
        "fine" => many[2],
        d => {
            return Err(format!(
                "\"{d}\" is not a detail. Use quick, normal or fine."
            ));
        }
    };
    let (lo, hi) = mesh.bounds();
    let size = [0, 1, 2].map(|k| f64::from(hi[k] - lo[k]));
    let longest = size.iter().copied().fold(0.0, f64::max);
    let thinnest = size.iter().copied().fold(f64::MAX, f64::min);
    let cell = (mesh.volume().abs() / solid).cbrt();
    if !(cell > 0.0 && thinnest > 0.0) {
        return Err("There is no solid to check.".into());
    }
    let most = (longest / cell).max(through * longest / thinnest);
    Ok(most.ceil().clamp(8.0, 2000.0) as u32)
}
/// Second order cells: one carries as much as a hundred plain ones do.
const CURVED: [f64; 3] = [2_500.0, 15_000.0, 80_000.0];
const PLAIN: [f64; 3] = [15_000.0, 120_000.0, 700_000.0];

/// Settle which part, which material and how fine. `printing` is the material
/// chosen for printing, used when nothing else says.
pub fn job(m: &Model, ask: &Ask, printing: &str) -> Result<Job, String> {
    let made: Vec<usize> = (0..m.parts.len()).filter(|i| !m.parts[*i].aid).collect();
    let made = if made.is_empty() {
        (0..m.parts.len()).collect()
    } else {
        made
    };
    let named = ask.part.trim().to_lowercase();
    let parts = if named.is_empty() {
        made.clone()
    } else {
        let at = m.parts.iter().position(|p| p.name.to_lowercase() == named);
        vec![at.ok_or_else(|| {
            let names: Vec<_> = m.parts.iter().map(|p| p.name.as_str()).collect();
            format!(
                "There is no part called \"{}\". The parts are: {}.",
                ask.part,
                names.join(", ")
            )
        })?]
    };
    let first = *parts.first().ok_or("There is no solid to check.")?;
    let mut notes = Vec::new();
    let apart = parts.len() > 1
        && !(ask.between.is_empty() && ask.joints.is_empty() && ask.screws.is_empty());
    let usual = match ask.between.as_str() {
        "" | "bonded" => Fit::Bonded,
        "touch" => Fit::Touch,
        b => {
            return Err(format!(
                "\"{b}\" is no way for parts to meet. Use bonded, touch, or leave it out to take them as one piece."
            ));
        }
    };
    if parts.len() == 1 && !(ask.joints.is_empty() && ask.screws.is_empty()) {
        return Err(
            "Joints and screws need more than one part. Check all the parts at once.".into(),
        );
    }
    let material = if !ask.material.is_empty() {
        stuff(&ask.material)?
    } else {
        let of = |i: usize| m.parts[i].material.as_str();
        if !apart && parts.iter().any(|i| of(*i) != of(first)) {
            return Err(
                "The parts are made of different materials, and one solid piece is of one material. Choose one part, one material for all of them, or keep the parts apart."
                    .into(),
            );
        }
        stuff(if of(first).is_empty() {
            printing
        } else {
            of(first)
        })?
    };
    let (what, mesh) = if let [one] = parts[..] {
        (m.parts[one].name.clone(), m.parts[one].mesh.clone())
    } else if apart {
        ("the parts together".into(), m.printed().mesh.clone())
    } else {
        notes.push(format!(
            "The {} parts were taken as one piece, joined firmly wherever they touch. Screws, glue and sliding fits are weaker than that: check a part on its own to see what it does.",
            parts.len()
        ));
        ("the whole model".into(), m.printed().mesh.clone())
    };
    let bodies: Vec<Body> = if apart {
        let one = |i: &usize| {
            let p = &m.parts[*i];
            let of = match (ask.material.as_str(), p.material.as_str()) {
                ("", "") => printing,
                ("", own) => own,
                (all, _) => all,
            };
            Ok(Body {
                name: p.name.clone(),
                mesh: p.mesh.clone(),
                material: stuff(of)?,
            })
        };
        parts.iter().map(one).collect::<Result<_, String>>()?
    } else {
        Vec::new()
    };
    Ok(Job {
        what,
        whole: parts == made,
        setup: Setup {
            bodies,
            usual,
            friction: ask.friction,
            joints: ask.joints.clone(),
            screws: ask.screws.clone(),
            print: ask.print.clone(),
            repeat: ask.repeat.clone(),
        },
        plain_cells: cells(&mesh, &ask.detail, PLAIN, 2.0)?,
        settings: Settings {
            cells: cells(&mesh, &ask.detail, CURVED, 1.0)?,
            material,
            holds: ask.holds.clone(),
            loads: ask.loads.clone(),
        },
        parts,
        mesh,
        notes,
        careful: Vec::new(),
        withheld: Vec::new(),
    })
}

/// The figures of a report that must not be read as numbers, each "name: why".
/// The names are the report's own fields.
pub fn withheld(r: &Report, job: &Job) -> Vec<String> {
    [&job.withheld[..], &r.withheld, &unfit(r, &job.mesh)].concat()
}

fn unfit(r: &Report, mesh: &Mesh) -> Vec<String> {
    let all = |why: &str| {
        ["max_move_mm", "max_stress_mpa", "safety"]
            .map(|n| format!("{n}: {why}"))
            .to_vec()
    };
    if !r.settled {
        return all("the calculation had not settled by the end");
    }
    let (lo, hi) = mesh.bounds();
    let longest = (0..3).map(|k| f64::from(hi[k] - lo[k])).fold(0.0, f64::max);
    if r.max_move_mm > 0.1 * longest {
        return all(
            "the part would move by more than a tenth of its own size, far past what this check can follow. It is much too weak for this, or the push is far too large",
        );
    }
    // The solver says so only in words.
    if r.notes.iter().any(|n| n.starts_with(NO_CLEAR_CELL)) {
        return all("every spot of the part touches a hold or a push")[1..].to_vec();
    }
    Vec::new()
}
const NO_CLEAR_CELL: &str = "Every cell touches a hold or a push";

/// What a safety factor means, in a few words.
pub fn verdict(safety: f64) -> &'static str {
    match safety {
        s if s < 1.0 => "It gives way: the material is worked past its strength.",
        s if s < 1.5 => "Too close: it holds on paper, with next to nothing to spare.",
        s if s < 3.0 => "It holds, with some to spare for a steady, well known load.",
        _ => "It holds with plenty to spare.",
    }
}

/// What an agent is told about a check.
pub fn describe(r: &Report, job: &Job, held_back: &[String]) -> String {
    let m = &job.settings.material;
    let why = |name: &str| simulate::why(held_back, name);
    let at = |p: [f32; 3]| format!("({:.1}, {:.1}, {:.1})", p[0], p[1], p[2]);
    let mut s = match why("safety") {
        Some(w) => format!("Safety factor withheld: {w}."),
        None if r.safety >= 1000.0 => format!(
            "Safety factor against yield above 1000. {}",
            verdict(r.safety)
        ),
        None => format!(
            "Safety factor against yield {:.2}. {}",
            r.safety,
            verdict(r.safety)
        ),
    };
    if job.setup.bodies.is_empty() {
        let _ = write!(s, "\nChecked {} in {}.", job.what, m.name);
    } else {
        let _ = write!(
            s,
            "\nChecked {} parts, each in its own material.",
            job.setup.bodies.len()
        );
    }
    match why("max_stress_mpa") {
        Some(_) => s.push_str(" Highest stress withheld for the same reason."),
        None => {
            let _ = write!(
                s,
                " Highest stress {:.3} MPa at {}",
                r.max_stress_mpa,
                at(r.max_stress_at),
            );
            if job.setup.bodies.is_empty() && job.setup.print.is_none() {
                let _ = write!(
                    s,
                    ", against a strength of {:.1} MPa",
                    m.strength_mpa * m.across_layers
                );
            }
            s.push('.');
        }
    }
    match why("max_move_mm") {
        Some(_) => s.push_str(" Movement withheld for the same reason."),
        None => {
            let _ = write!(
                s,
                " It moves {:.4} mm at most, at {}.",
                r.max_move_mm,
                at(r.max_move_at)
            );
        }
    }
    let _ = write!(
        s,
        "\nThe pushes add up to ({:.3}, {:.3}, {:.3}) N. Cells of {:.2} mm, {} x {} x {}.",
        r.load_n[0], r.load_n[1], r.load_n[2], r.cell_mm, r.grid[0], r.grid[1], r.grid[2]
    );
    if let (Some(m), Some(p)) = (r.move_error, r.stress_error) {
        let _ = write!(
            s,
            "\nOn three finer and finer grids the movement settled to within {m:.1}% and the highest stress to within {p:.1}%."
        );
    }
    beyond(&mut s, r, &at);
    for n in &job.careful {
        let _ = write!(s, "\nCAREFUL: {n}");
    }
    for n in job.notes.iter().chain(&r.notes) {
        let _ = write!(s, "\n- {n}");
    }
    s
}

/// A safety factor as it is told: far past any use it is no figure.
fn factor(v: f64) -> String {
    if v >= 1000.0 {
        "above 1000".into()
    } else {
        format!("{v:.2}")
    }
}

/// What came out beside the three main figures, in words.
fn beyond(s: &mut String, r: &Report, at: &dyn Fn([f32; 3]) -> String) {
    let more = &r.more;
    if simulate::why(&r.withheld, "all").is_some() || !r.settled {
        return;
    }
    if let Some(c) = &more.clear {
        let _ = write!(
            s,
            "\nMore than {:.2} mm off holds, pushes and sharp inside corners the highest stress is {:.3} MPa at {}, safety factor {}",
            c.off_mm,
            c.stress_mpa,
            at(c.at),
            factor(c.safety)
        );
        match c.error {
            Some(e) => {
                let _ = write!(s, ", settled to within {e:.1}%.");
            }
            None => s.push('.'),
        }
    }
    if let Some(c) = &more.corner {
        let _ = write!(
            s,
            "\nThere is a sharp inside corner at {}. Its true stress cannot be told: round it off.",
            at(c.at)
        );
    }
    let held = simulate::why(&r.withheld, "max_stress_mpa").is_some();
    for p in more.parts.iter().filter(|_| held) {
        let _ = write!(
            s,
            "\nPart {} ({}): stress withheld like the highest one, moves {:.4} mm.",
            p.name, p.material, p.max_move_mm
        );
    }
    for p in more.parts.iter().filter(|_| !held) {
        let _ = write!(
            s,
            "\nPart {} ({}): {:.3} MPa at {}, safety factor {}, moves {:.4} mm.",
            p.name,
            p.material,
            p.max_stress_mpa,
            at(p.max_stress_at),
            factor(p.safety),
            p.max_move_mm
        );
    }
    for j in &more.joints {
        let _ = write!(
            s,
            "\nJoint {} to {}: {:.2} N {}, {:.2} N along the face",
            j.a,
            j.b,
            j.press_n.abs(),
            if j.press_n >= 0.0 {
                "pressing"
            } else {
                "pulling"
            },
            j.along_n
        );
        if j.fit == Fit::Touch {
            let _ = write!(
                s,
                ", {:.0}% of the face still presses and {:.0}% of that slides",
                100.0 * j.closed,
                100.0 * j.sliding
            );
        }
        s.push('.');
    }
    for (i, w) in more.screws.iter().enumerate() {
        let _ = write!(
            s,
            "\nScrew {} ({} class {}): pull {:.0} N, across {:.0} N, safety factor {} against its proof stress.",
            i + 1,
            w.size,
            w.class,
            w.pull_n,
            w.shear_n,
            factor(w.safety)
        );
    }
    if let Some(p) = &more.print {
        let way = |up: [f64; 3]| ["x", "y", "z"][(0..3).find(|k| up[*k] > 0.5).unwrap_or(2)];
        let _ = write!(
            s,
            "\nAs printed: safety factor {} to {}, by {}.",
            factor(p.safety[0]),
            factor(p.safety[1]),
            p.source
        );
        if p.layers_first {
            s.push_str(" The layers part first.");
        }
        let ways: Vec<String> = p
            .ways
            .iter()
            .map(|w| format!("{} up {}", way(w.up), factor(w.safety[0])))
            .collect();
        let _ = write!(s, " By which way is up, at worst: {}.", ways.join(", "));
    }
    if let Some(l) = &more.life {
        let times = |t: Option<f64>| {
            t.map_or("more often than there are figures for".into(), |t| {
                format!("{t:.1e} times")
            })
        };
        let _ = write!(
            s,
            "\nLoads that come and go: it takes them {} to {}. For the {:.0e} wanted: {}. By {}.",
            times(l.times[0]),
            times(l.times[1]),
            l.wanted,
            l.enough,
            l.source
        );
    }
    if let Some(p) = &more.past {
        let _ = write!(
            s,
            "\nPast yield: {:.1}% of the material gives, and the worst spot stretches about {:.2}%. {}",
            100.0 * p.share,
            p.strain,
            p.says
        );
    }
}

/// The most cells sent to the window: past this neighbours are put together.
const MOST_SENT: usize = 2_500_000;
/// Cells round the part that repeat what the part does beside them, so its
/// real surface, which runs through the outermost cells, reads true.
const RIM: usize = 2;

/// The answer as the 3D view reads it: cells along x, y and z, the centre of
/// the first, the cell size, then movement (mm) and stress (MPa) per cell.
#[derive(Clone)]
pub struct Shown {
    pub dims: [usize; 3],
    pub origin: [f32; 3],
    pub cell: f32,
    pub data: Vec<[f32; 4]>,
}

impl Shown {
    /// As the window reads it, little-endian.
    pub fn bytes(&self) -> Vec<u8> {
        pack(self.dims, self.origin, self.cell, &self.data)
    }
}

/// Cells along x, y and z, the centre of the first, the cell size, then four
/// numbers for each cell, little-endian.
pub fn pack(dims: [usize; 3], origin: [f32; 3], cell: f32, data: &[[f32; 4]]) -> Vec<u8> {
    let head = dims.map(|d| (d as u32).to_le_bytes());
    let all = origin.iter().chain([&cell]).chain(data.iter().flatten());
    (head.into_iter())
        .chain(all.map(|v| v.to_le_bytes()))
        .flatten()
        .collect()
}

const EMPTY: [f32; 4] = [0.0; 4];

pub fn shown(f: &Field) -> Shown {
    shown_within(f, MOST_SENT)
}

fn shown_within(f: &Field, most: usize) -> Shown {
    let count = |k: usize| {
        f.dims
            .map(|n| n.div_ceil(k) + 2 * RIM)
            .iter()
            .product::<usize>()
    };
    let by = (1..).find(|k| count(*k) <= most).unwrap_or(1);
    let dims = f.dims.map(|n| n.div_ceil(by) + 2 * RIM);
    let slab = dims[0] * dims[1];
    let mut data = vec![EMPTY; slab * dims[2]];
    // Movement is the average of the cells put together; the stress is the
    // highest, so that a worked spot does not fade from the picture.
    data.par_chunks_mut(slab).enumerate().for_each(|(k, out)| {
        for (i, cell) in out.iter_mut().enumerate() {
            let at = [i % dims[0], i / dims[0], k];
            if (0..3).any(|a| at[a] < RIM || at[a] >= dims[a] - RIM) {
                continue;
            }
            let from = at.map(|v| (v - RIM) * by);
            let to = [0, 1, 2].map(|a| (from[a] + by).min(f.dims[a]));
            let (mut sum, mut n) = (EMPTY, 0.0);
            for z in from[2]..to[2] {
                for y in from[1]..to[1] {
                    for x in from[0]..to[0] {
                        let v = f.data[(z * f.dims[1] + y) * f.dims[0] + x];
                        if v == EMPTY {
                            continue;
                        }
                        (0..3).for_each(|a| sum[a] += v[a]);
                        sum[3] = sum[3].max(v[3]);
                        n += 1.0;
                    }
                }
            }
            if n > 0.0 {
                *cell = [sum[0] / n, sum[1] / n, sum[2] / n, sum[3]];
            }
        }
    });
    for _ in 0..RIM {
        let was = data.clone();
        data.par_chunks_mut(slab).enumerate().for_each(|(k, out)| {
            for (i, cell) in out.iter_mut().enumerate().filter(|(_, c)| **c == EMPTY) {
                let (x, y) = (i % dims[0], i / dims[0]);
                let (mut sum, mut n) = (EMPTY, 0.0);
                for z in k.saturating_sub(1)..(k + 2).min(dims[2]) {
                    for y in y.saturating_sub(1)..(y + 2).min(dims[1]) {
                        for x in x.saturating_sub(1)..(x + 2).min(dims[0]) {
                            let v = was[z * slab + y * dims[0] + x];
                            if v != EMPTY {
                                (0..4).for_each(|a| sum[a] += v[a]);
                                n += 1.0;
                            }
                        }
                    }
                }
                if n > 0.0 {
                    *cell = sum.map(|v| v / n);
                }
            }
        });
    }
    let cell = f.cell * by as f32;
    Shown {
        dims,
        cell,
        origin: f
            .origin
            .map(|o| o + (by as f32 - 1.0) * f.cell / 2.0 - RIM as f32 * cell),
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::build_simple;

    fn asked(json: &str) -> Ask {
        serde_json::from_str(json).unwrap()
    }
    fn go(src: &str, ask: &str) -> (Report, Field, Job) {
        let j = job(&build_simple(src).unwrap(), &asked(ask), "PLA").unwrap();
        let (r, f) = j
            .run(&Options::default(), &AtomicBool::new(false), &|_| {})
            .unwrap();
        (r, f, j)
    }

    const TWO: &str = r#"part("arm", box(40, 10, 5)); part("post", box(10, 10, 30).move(0, 0, 15));
        made_of("arm", "6061"); box(1, 1, 1)"#;

    #[test]
    fn a_part_brings_its_own_material_and_a_wrong_name_is_told_what_is_near() {
        let m = build_simple(TWO).unwrap();
        let one = |ask: &str| job(&m, &asked(ask), "PETG");
        let arm = one(r#"{"part": "Arm"}"#).unwrap();
        assert_eq!(arm.settings.material.name, "6061-T6 aluminium");
        assert!(!arm.whole && arm.parts.len() == 1);
        let post = one(r#"{"part": "post"}"#).unwrap();
        assert_eq!(post.settings.material.name, "PETG");
        let said = |r: Result<Job, String>| r.err().unwrap();
        assert!(said(one("{}")).contains("different materials"));
        assert!(said(one(r#"{"part": "leg"}"#)).contains("arm, post"));
        let near = said(one(r#"{"part": "arm", "material": "PETG+"}"#));
        assert!(near.contains("Did you mean PETG"), "{near}");
        assert!(said(one(r#"{"part": "arm", "material": "cheese"}"#)).contains("\"cheese\""));
        assert!(said(one(r#"{"part": "arm", "detail": "best"}"#)).contains("quick"));
        let all = one(r#"{"material": "PLA"}"#).unwrap();
        assert!(all.whole && all.notes[0].contains("as one piece"));
    }

    #[test]
    fn parts_kept_apart_each_bring_their_material_and_say_how_they_do() {
        let m = build_simple(
            r#"part("arm", box(40, 10, 5).move(15, 0, 30)); part("post", box(10, 10, 30));
            made_of("arm", "6061");"#,
        )
        .unwrap();
        let ask = asked(
            r#"{"between": "bonded", "detail": "quick", "holds": ["Floor"],
                "loads": [{"Force": {"at": [30, 0, 35], "newtons": [0, 0, -5], "spread_mm": 3}}]}"#,
        );
        let j = job(&m, &ask, "PETG").unwrap();
        assert_eq!(j.setup.bodies[0].material.name, "6061-T6 aluminium");
        assert_eq!(j.setup.bodies[1].material.name, "PETG");
        assert!(j.clone().plain().err().unwrap().contains("one solid piece"));
        let (r, _) = j
            .run(&Options::default(), &AtomicBool::new(false), &|_| {})
            .unwrap();
        // All of the push goes down through the joint, though the arm is far
        // stiffer than what it stands on.
        let press = r.more.joints[0].press_n;
        assert!((press / 5.0 - 1.0).abs() < 0.01, "{press}");
        let s = describe(&r, &j, &withheld(&r, &j));
        assert!(s.contains("Part arm (6061") && s.contains("Joint "), "{s}");
        assert!(s.contains("finer and finer grids"), "{s}");
        let odd = asked(r#"{"between": "taped"}"#);
        assert!(job(&m, &odd, "PLA").err().unwrap().contains("taped"));
        let alone = asked(
            r#"{"part": "arm", "screws": [{"size": "M3", "from": [0, 0, 0], "to": [0, 0, 9]}]}"#,
        );
        assert!(
            job(&m, &alone, "PLA")
                .err()
                .unwrap()
                .contains("more than one part")
        );
    }

    #[test]
    fn a_misspelt_ask_is_an_error_not_a_check_without_a_push() {
        assert!(serde_json::from_str::<Ask>(r#"{"load": []}"#).is_err());
    }

    #[test]
    fn a_bar_held_at_one_end_reads_like_the_textbook() {
        // 100 x 10 x 10 mm, 10 N at the end: F L / (b h^2 / 6) = 6 MPa at the
        // hold, and F L^3 / (3 E I) in PLA of 3500 MPa.
        let (r, _, j) = go(
            "box(100, 10, 10)",
            r#"{"holds": [{"Box": {"lo": [-51, -6, -1], "hi": [-50, 6, 11]}}],
                "loads": [{"Force": {"at": [50, 0, 5], "newtons": [0, 0, -10], "spread_mm": 4}}]}"#,
        );
        let bend = 10.0 * 1e6 / (3.0 * 3500.0 * 1e4 / 12.0);
        assert!(
            (r.max_move_mm / bend - 1.0).abs() < 0.04,
            "{}",
            r.max_move_mm
        );
        // The hold also stops the bar from thinning, which eases the stress
        // right beside it: the highest is within a thickness of the hold, and
        // there it is what the bar's formula gives at that place.
        let x = r.max_stress_at[0] as f64;
        assert!((-50.0..-40.0).contains(&x), "{x}");
        let there = 6.0 * (50.0 - x) / 100.0;
        assert!(
            (r.max_stress_mpa / there - 1.0).abs() < 0.02,
            "{} against {there}",
            r.max_stress_mpa
        );
        assert!(withheld(&r, &j).is_empty());
        let s = describe(&r, &j, &[]);
        assert!(s.starts_with("Safety factor against yield 5."), "{s}");
        assert!(s.contains("in PLA") && s.contains("30.0 MPa"), "{s}");
    }

    #[test]
    fn figures_that_cannot_be_trusted_are_never_told_as_numbers() {
        let (r, _, j) = go(
            "box(100, 10, 2)",
            r#"{"detail": "quick", "holds": [{"Box": {"lo": [-51, -6, -1], "hi": [-50, 6, 3]}}],
                "loads": [{"Force": {"at": [50, 0, 1], "newtons": [0, 0, -40], "spread_mm": 4}}]}"#,
        );
        assert!(r.max_move_mm > 10.0);
        let w = withheld(&r, &j);
        assert_eq!(w.len(), 3);
        let s = describe(&r, &j, &w);
        assert!(s.starts_with("Safety factor withheld"), "{s}");
        assert!(!s.contains(&format!("{:.4}", r.max_move_mm)), "{s}");
        assert!(!s.contains(&format!("{:.3} MPa", r.max_stress_mpa)), "{s}");
        // The same when it did not settle.
        let mut r = r;
        (r.settled, r.max_move_mm) = (false, 0.1);
        assert!(withheld(&r, &j)[0].contains("not settled"));
    }

    #[test]
    fn the_solver_still_says_when_no_cell_is_clear_of_the_holds() {
        // `withheld` knows this case by the solver's own words.
        let j = job(
            &build_simple("box(10, 10, 3)").unwrap(),
            &asked(r#"{"holds": ["Floor"], "loads": [{"Force": {"at": [0, 0, 3], "newtons": [0, 0, -9], "spread_mm": 40}}]}"#),
            "PLA",
        )
        .unwrap();
        let s = Settings {
            cells: 4,
            ..j.settings.clone()
        };
        let (r, _) = stress::run(&j.mesh, &s, None, &AtomicBool::new(false), &|_| {}).unwrap();
        let w = withheld(&r, &j);
        assert_eq!(w.len(), 2, "{:?}", r.notes);
        assert!(w[1].starts_with("safety: "));
    }

    #[test]
    fn the_view_gets_a_rim_round_the_part_and_no_more_cells_than_it_can_hold() {
        let mut f = Field {
            origin: [0.5, 0.5, 0.5],
            cell: 1.0,
            dims: [4, 4, 4],
            data: vec![[1.0, 0.0, 0.0, 2.0]; 64],
        };
        f.data[63] = [3.0, 0.0, 0.0, 9.0];
        let s = shown_within(&f, 1000);
        assert_eq!((s.dims, s.origin, s.cell), ([8; 3], [-1.5; 3], 1.0));
        assert!(s.data.iter().all(|c| c[0] >= 1.0), "the rim is filled in");
        assert_eq!(s.data[(5 * 8 + 5) * 8 + 5][3], 9.0);
        // Halved: the average movement, the highest stress, the same place.
        let s = shown_within(&f, 300);
        assert_eq!((s.dims, s.origin, s.cell), ([6; 3], [-3.0; 3], 2.0));
        assert_eq!(s.data[(3 * 6 + 3) * 6 + 3], [1.25, 0.0, 0.0, 9.0]);
    }
}
