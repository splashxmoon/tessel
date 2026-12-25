//! Small prints that find the right setting, cut from the person's own model
//! so that they have its corners, walls and holes.
use crate::mesh::Mesh;
use crate::plate::files::{Part, Thing};
use crate::plate::flat::{P, circle, dist, grow, nothing, open, rect};
use crate::print::{Machine, Material};
use crate::slicer::{Item, Job, ring_area};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct Pick {
    /// What to say in the window: "215°".
    pub label: String,
    pub value: f64,
}

pub struct Tune {
    pub items: Vec<Item>,
    pub heats: Vec<(f64, u32)>,
    pub picks: Vec<Pick>,
    /// How to read the print.
    pub how: String,
}

/// The outline of the model where it has the most going on, in the middle of
/// itself and at most `most` mm across: whole if it is small, else a corner.
fn outline(solid: &Manifold, most: f64) -> CrossSection {
    let b = solid.bounding_box();
    let high = b.max.z - b.min.z;
    let edge = |c: &CrossSection| -> f64 {
        (c.to_polygons().iter())
            .map(|p| {
                (0..p.len())
                    .map(|i| {
                        let (a, b) = (p[i], p[(i + 1) % p.len()]);
                        dist([a.x, a.y], [b.x, b.y])
                    })
                    .sum::<f64>()
            })
            .sum()
    };
    let slices = (0..9).map(|i| solid.slice(b.min.z + high * (0.1 + 0.1 * i as f64)));
    let mut best = nothing();
    for c in slices {
        if c.area() > 20.0 && edge(&c) > edge(&best) * 1.01 {
            best = c;
        }
    }
    let r = best.bounds();
    let (w, d) = (r.max.x - r.min.x, r.max.y - r.min.y);
    if best.is_empty() {
        return rect([-most / 4.0; 2], [most / 4.0; 2]);
    }
    if w.max(d) > most {
        // The window with the most outline in it.
        let n = 6;
        let mut found = (0.0, nothing());
        for x in 0..=n {
            for y in 0..=n {
                let at = |lo: f64, hi: f64, k: usize| {
                    lo + (hi - lo - most).max(0.0) * k as f64 / n as f64
                };
                let lo: P = [at(r.min.x, r.max.x, x), at(r.min.y, r.max.y, y)];
                let c = best.intersection(&rect(lo, [lo[0] + most, lo[1] + most]));
                let c = largest(&open(&c, 0.9));
                let e = edge(&c);
                if c.area() > 40.0 && e > found.0 {
                    found = (e, c);
                }
            }
        }
        best = found.1;
    } else {
        best = largest(&best);
    }
    if best.is_empty() {
        return rect([-most / 4.0; 2], [most / 4.0; 2]);
    }
    let r = best.bounds();
    best.translate(Vec2::new(
        -(r.min.x + r.max.x) / 2.0,
        -(r.min.y + r.max.y) / 2.0,
    ))
}
fn largest(c: &CrossSection) -> CrossSection {
    (c.decompose().into_iter())
        .max_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or_else(nothing)
}
fn raise(c: &CrossSection, h: f64, z: f64) -> Manifold {
    Manifold::extrude(&c.to_polygons(), h, 0, 0.0, Vec2::new(1.0, 1.0))
        .translate(Vec3::new(0.0, 0.0, z))
}

/// Coolest at the bottom would be weakest where it bears the most: so hottest
/// first, five degrees a step.
pub fn heat(solid: &Manifold, m: &Machine, mat: &Material) -> Result<Tune, String> {
    let hi = mat.range[1].min(m.nozzle_heat);
    let lo = mat.range[0].min(hi);
    let step = if hi - lo > 40 { 10 } else { 5 };
    let steps: Vec<u32> = (0..9)
        .map(|i| hi.saturating_sub(i * step))
        .filter(|t| *t >= lo)
        .collect();
    if steps.len() < 2 {
        return Err(format!(
            "{} is printed at one temperature only, so there is nothing to try. Give it a wider range first.",
            mat.name
        ));
    }
    const TALL: f64 = 8.0;
    let c = outline(solid, 26.0);
    let waist = grow(&c, -0.4);
    let mut parts = Vec::new();
    for i in 0..steps.len() {
        let z = i as f64 * TALL;
        // A groove between two steps, to count by.
        parts.push(raise(&waist, 0.8, z));
        parts.push(raise(&c, TALL - 0.8, z + 0.8));
    }
    let tower = Manifold::batch_boolean(&parts, OpType::Add);
    Ok(Tune {
        items: middle(vec![(tower, 1.0, 0.0)], m)?,
        heats: steps
            .iter()
            .enumerate()
            .map(|(i, t)| (i as f64 * TALL, *t))
            .collect(),
        picks: (steps.iter())
            .map(|t| Pick {
                label: format!("{t}°"),
                value: *t as f64,
            })
            .collect(),
        how: format!(
            "A tower with your model's outline, a groove every {TALL} mm. The bottom step is {}° and each one above is {step}° cooler. Pick the cleanest step that you cannot snap by hand.",
            steps[0]
        ),
    })
}

/// A sample with as many holes in its tab as its place in the row.
fn counted(c: &CrossSection, h: f64, n: usize) -> Manifold {
    let low = (c.to_polygons().into_iter().flatten())
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .map_or([0.0, 0.0], |p| [p.x, p.y]);
    let w = 4.0 + 3.0 * n as f64;
    let mut tab = rect(
        [low[0] - w / 2.0, low[1] - 5.0],
        [low[0] + w / 2.0, low[1] + 0.8],
    );
    for k in 0..n {
        let x = low[0] - w / 2.0 + 3.5 + 3.0 * k as f64;
        tab = tab.difference(&circle([x, low[1] - 2.5], 0.9));
    }
    raise(c, h, 0.0).union(&raise(&tab, 1.2, 0.0))
}

pub fn flow(solid: &Manifold, m: &Machine) -> Result<Tune, String> {
    let c = outline(solid, 24.0);
    let c = if open(&c, 6.0).area() < 0.3 * c.area() {
        // Too thin all over to judge a flat top by.
        grow(&grow(&c, 3.0), -0.5)
    } else {
        c
    };
    let shares = [0.92, 0.95, 0.98, 1.0, 1.02, 1.05, 1.08];
    let all = (shares.iter().enumerate())
        .map(|(i, f)| (counted(&c, 3.0, i + 1), *f, 0.0))
        .collect();
    Ok(Tune {
        items: middle(all, m)?,
        heats: vec![],
        picks: (shares.iter())
            .map(|f| Pick {
                label: format!("{:.0}%", f * 100.0),
                value: *f,
            })
            .collect(),
        how: "Seven flat pieces with your model's outline. The holes in the tab count them: 1 is 92% plastic, 7 is 108%. Run a nail over the tops and pick the smoothest, with no gaps and no ridges.".into(),
    })
}

/// Gaps between a plug and its hole, mm.
const GAPS: [f64; 5] = [0.05, 0.1, 0.2, 0.3, 0.4];

pub fn fit(solid: &Manifold, m: &Machine) -> Result<Tune, String> {
    // A hole of the model that a hand can hold, or the outline itself.
    let b = solid.bounding_box();
    let mut hole: Option<CrossSection> = None;
    for i in 1..10 {
        let c = solid.slice(b.min.z + (b.max.z - b.min.z) * i as f64 / 10.0);
        for ring in c.to_polygons() {
            if ring_area(&ring) >= 0.0 {
                continue;
            }
            let h = CrossSection::from_polygons_fill(vec![ring.into_iter().rev().collect()]);
            let r = h.bounds();
            let size = (r.max.x - r.min.x).max(r.max.y - r.min.y);
            let least = (r.max.x - r.min.x).min(r.max.y - r.min.y);
            if least >= 4.0 && size <= 24.0 && hole.as_ref().is_none_or(|o| h.area() > o.area()) {
                hole = Some(h);
            }
        }
    }
    let own = hole.is_some();
    let shape = match hole {
        Some(h) => {
            let r = h.bounds();
            h.translate(Vec2::new(
                -(r.min.x + r.max.x) / 2.0,
                -(r.min.y + r.max.y) / 2.0,
            ))
        }
        None => {
            let c = outline(solid, 16.0);
            // A plug has no holes of its own.
            let rim = c
                .to_polygons()
                .into_iter()
                .filter(|p| ring_area(p) > 0.0)
                .collect();
            CrossSection::from_polygons_fill(rim)
        }
    };
    if open(&shape, 3.0).area() < 0.5 * shape.area() {
        return Err("Nothing in this model is thick enough to make a plug from. Try it on a model with a hole of 4 to 24 mm.".into());
    }
    let block = grow(&shape, 4.0).difference(&shape);
    let mut all = vec![(raise(&block, 6.0, 0.0), 1.0, 0.0)];
    for (i, g) in GAPS.iter().enumerate() {
        all.push((counted(&grow(&shape, -g), 9.0, i + 1), 1.0, 0.0));
    }
    Ok(Tune {
        items: middle(all, m)?,
        heats: vec![],
        picks: (GAPS.iter())
            .map(|g| Pick {
                label: format!("{g} mm"),
                value: *g,
            })
            .collect(),
        how: format!(
            "One block with {} and five plugs for it. The holes in the tab count them: 1 is {} mm smaller all round, 5 is {} mm. The first that slides in by hand shows the gap to leave between parts.",
            if own {
                "a hole from your model"
            } else {
                "your model's outline as a hole"
            },
            GAPS[0],
            GAPS[4]
        ),
    })
}

/// In rows around the middle of the bed.
fn middle(all: Vec<(Manifold, f64, f64)>, m: &Machine) -> Result<Vec<Item>, String> {
    const GAP: f64 = 6.0;
    let n = all.len();
    let size = |s: &Manifold| {
        let b = s.bounding_box();
        [b.max.x - b.min.x, b.max.y - b.min.y]
    };
    let cell = all
        .iter()
        .map(|a| size(&a.0))
        .fold([0.0f64; 2], |a, b| [a[0].max(b[0]), a[1].max(b[1])]);
    let room = [m.bed[0] - 20.0, m.bed[1] - 20.0];
    let across = (((room[0] + GAP) / (cell[0] + GAP)) as usize).clamp(1, n);
    let wide = (1..=across)
        .find(|w| (n.div_ceil(*w)) as f64 * (cell[1] + GAP) - GAP <= room[1] && *w * *w >= n)
        .unwrap_or(across);
    let rows = n.div_ceil(wide);
    if rows as f64 * (cell[1] + GAP) - GAP > room[1] {
        return Err(format!("The samples do not fit the {}.", m.name));
    }
    Ok(all
        .into_iter()
        .enumerate()
        .map(|(i, (s, flow, xy))| {
            let (col, row) = (i % wide, i / wide);
            let b = s.bounding_box();
            // First at the back left, as one reads.
            let x = m.bed[0] / 2.0 + (col as f64 - (wide - 1) as f64 / 2.0) * (cell[0] + GAP);
            let y = m.bed[1] / 2.0 - (row as f64 - (rows - 1) as f64 / 2.0) * (cell[1] + GAP);
            Item {
                solid: s.translate(Vec3::new(
                    x - (b.min.x + b.max.x) / 2.0,
                    y - (b.min.y + b.max.y) / 2.0,
                    -b.min.z,
                )),
                tool: 0,
                flow,
                xy,
            }
        })
        .collect())
}

impl Tune {
    pub fn job<'a>(self, mat: &'a Material) -> Job<'a> {
        Job {
            items: self.items,
            heats: self.heats,
            ..Job::one(Manifold::empty(), mat)
        }
    }
    /// The samples for a 3MF, each with its own amount of plastic.
    pub fn things(&self) -> Vec<Thing> {
        (self.items.iter().enumerate())
            .map(|(i, it)| Thing {
                name: format!("Sample {}", i + 1),
                parts: vec![Part {
                    name: format!("Sample {}", i + 1),
                    color: [150, 150, 150],
                    mesh: Mesh::from_solid(&it.solid),
                    tool: 0,
                }],
                balls: vec![],
                flow: it.flow,
                xy: it.xy,
            })
            .collect()
    }
}
