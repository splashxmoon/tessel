//! The stress check as the app and the agents use it: what is asked, which
//! part and material that means, what may be said of the answer, and how it is
//! packed for the 3D view. The sums themselves are in `stress`.
use crate::engineering;
use crate::mesh::Mesh;
use crate::script::Model;
use crate::simulate;
use crate::stress::{self, Field, Hold, Load, Material, Report, Settings};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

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
    /// What to say about the choice, beside the solver's own notes.
    pub notes: Vec<String>,
    /// What to say right beside the answer, as it leans on a guess.
    pub careful: Vec<String>,
    /// Figures the loads cannot support, each "name: why".
    pub withheld: Vec<String>,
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
/// check takes does not hang on the shape.
fn cells(mesh: &Mesh, detail: &str) -> Result<u32, String> {
    let solid = match detail {
        "quick" => 15_000.0,
        "" | "normal" => 120_000.0,
        "fine" => 700_000.0,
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
    let most = (longest / cell).max(2.0 * longest / thinnest);
    Ok(most.ceil().clamp(8.0, 2000.0) as u32)
}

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
    let material = if !ask.material.is_empty() {
        stuff(&ask.material)?
    } else {
        let of = |i: usize| m.parts[i].material.as_str();
        if parts.iter().any(|i| of(*i) != of(first)) {
            return Err(
                "The parts are made of different materials, and a check takes one at a time. Choose one part, or one material for all of them."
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
    } else {
        notes.push(format!(
            "The {} parts were taken as one piece, joined firmly wherever they touch. Screws, glue and sliding fits are weaker than that: check a part on its own to see what it does.",
            parts.len()
        ));
        ("the whole model".into(), m.printed().mesh.clone())
    };
    Ok(Job {
        what,
        whole: parts == made,
        settings: Settings {
            cells: cells(&mesh, &ask.detail)?,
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
    let _ = write!(s, "\nChecked {} in {}.", job.what, m.name);
    match why("max_stress_mpa") {
        Some(_) => s.push_str(" Highest stress withheld for the same reason."),
        None => {
            let _ = write!(
                s,
                " Highest stress {:.3} MPa at {}, against a strength of {:.1} MPa.",
                r.max_stress_mpa,
                at(r.max_stress_at),
                m.strength_mpa * m.across_layers
            );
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
    for n in &job.careful {
        let _ = write!(s, "\nCAREFUL: {n}");
    }
    for n in job.notes.iter().chain(&r.notes) {
        let _ = write!(s, "\n- {n}");
    }
    s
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
    use std::sync::atomic::AtomicBool;

    fn asked(json: &str) -> Ask {
        serde_json::from_str(json).unwrap()
    }
    fn go(src: &str, ask: &str) -> (Report, Field, Job) {
        let j = job(&build_simple(src).unwrap(), &asked(ask), "PLA").unwrap();
        let (r, f) =
            stress::run(&j.mesh, &j.settings, None, &AtomicBool::new(false), &|_| {}).unwrap();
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
