//! Will it print? Checks a model against a printer and a material.
use crate::mesh::{Mesh, V3, add, cross, dot, len, mul, norm, sub};
use crate::script::Model;
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
pub struct Machine {
    pub name: &'static str,
    pub bed: [f64; 3],
    /// Bambu machines take a file sliced with Bambu's own profile, not ours.
    pub bambu: bool,
}

pub const MACHINES: &[Machine] = &[
    Machine {
        name: "Bambu Lab A1",
        bed: [256.0, 256.0, 256.0],
        bambu: true,
    },
    Machine {
        name: "Bambu Lab A1 mini",
        bed: [180.0, 180.0, 180.0],
        bambu: true,
    },
    Machine {
        name: "Bambu Lab P1S",
        bed: [256.0, 256.0, 256.0],
        bambu: true,
    },
    Machine {
        name: "Bambu Lab X1 Carbon",
        bed: [256.0, 256.0, 256.0],
        bambu: true,
    },
    Machine {
        name: "Prusa MK4",
        bed: [250.0, 210.0, 220.0],
        bambu: false,
    },
    Machine {
        name: "Creality Ender 3",
        bed: [220.0, 220.0, 250.0],
        bambu: false,
    },
];

pub fn machine(name: &str) -> &'static Machine {
    MACHINES
        .iter()
        .find(|m| m.name == name)
        .unwrap_or(&MACHINES[0])
}

#[derive(Clone, Copy, Serialize)]
pub struct Material {
    pub name: &'static str,
    /// g/cm3
    pub density: f64,
    pub nozzle: u32,
    pub bed: u32,
}

pub const MATERIALS: &[Material] = &[
    Material {
        name: "PLA",
        density: 1.24,
        nozzle: 215,
        bed: 60,
    },
    Material {
        name: "PETG",
        density: 1.27,
        nozzle: 240,
        bed: 80,
    },
    Material {
        name: "ABS",
        density: 1.04,
        nozzle: 250,
        bed: 100,
    },
    Material {
        name: "TPU",
        density: 1.21,
        nozzle: 228,
        bed: 50,
    },
];

pub fn material(name: &str) -> &'static Material {
    MATERIALS
        .iter()
        .find(|m| m.name == name)
        .unwrap_or(&MATERIALS[0])
}

#[derive(Clone, Serialize)]
pub struct Issue {
    /// "stop" (it will fail), "warn" (likely trouble) or "ok".
    pub level: &'static str,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Serialize)]
pub struct Check {
    pub size: [f64; 3],
    pub volume_cm3: f64,
    pub solid_grams: f64,
    pub bed_contact_mm2: f64,
    pub overhang_mm2: f64,
    pub thinnest_mm: f64,
    pub bodies: usize,
    pub issues: Vec<Issue>,
}

const STEEP: f32 = -std::f32::consts::FRAC_1_SQRT_2; // faces leaning out more than 45°

/// Where a ray first leaves the mesh, for wall thickness.
fn ray(tris: &[(V3, V3, V3)], from: V3, dir: V3) -> f32 {
    let mut best = f32::MAX;
    for &(a, e1, e2) in tris {
        let p = cross(dir, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-9 {
            continue;
        }
        let s = sub(from, a);
        let u = dot(s, p) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross(s, e1);
        let v = dot(dir, q) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let t = dot(e2, q) / det;
        if t > 1e-3 && t < best {
            best = t;
        }
    }
    best
}

/// The thinnest wall that covers a meaningful share of the surface, so that
/// a knife edge or a corner does not count as a thin wall.
fn thinnest(mesh: &Mesh) -> f64 {
    let tris: Vec<_> = (0..mesh.tris.len())
        .map(|t| {
            let [a, b, c] = mesh.corners(t);
            (a, sub(b, a), sub(c, a))
        })
        .collect();
    let areas: Vec<f32> = (0..tris.len())
        .map(|t| len(mesh.face_normal(t)) / 2.0)
        .collect();
    let total: f32 = areas.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    // Spread a bounded number of samples evenly over the surface.
    let n = (60_000_000 / tris.len().max(1)).clamp(60, 1500);
    let step = total / n as f32;
    let (mut picks, mut acc, mut next) = (Vec::with_capacity(n), 0.0, step / 2.0);
    for (t, a) in areas.iter().enumerate() {
        while next < acc + a {
            // A low-discrepancy point inside the triangle.
            let k = picks.len() as f32;
            let (mut u, mut v) = ((k * 0.754_877_7).fract(), (k * 0.569_840_3).fract());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            picks.push((t, u, v));
            next += step;
        }
        acc += a;
    }
    let mut t: Vec<f32> = picks
        .par_iter()
        .map(|&(t, u, v)| {
            let (a, e1, e2) = tris[t];
            let p = add(a, add(mul(e1, u), mul(e2, v)));
            let inward = mul(norm(mesh.face_normal(t)), -1.0);
            ray(&tris, add(p, mul(inward, 1e-3)), inward)
        })
        .filter(|t| *t < f32::MAX)
        .collect();
    if t.is_empty() {
        return 0.0;
    }
    t.sort_by(f32::total_cmp);
    t[t.len() * 3 / 100] as f64
}

pub fn check(model: &Model, m: &Machine, mat: &Material) -> Check {
    let mesh = &model.mesh;
    let (lo, hi) = mesh.bounds();
    let size = [0, 1, 2].map(|k| (hi[k] - lo[k]) as f64);
    let (mut contact, mut overhang) = (0.0f64, 0.0f64);
    for t in 0..mesh.tris.len() {
        let n = mesh.face_normal(t);
        let area = len(n) as f64 / 2.0;
        let up = n[2] / len(n).max(1e-12);
        let c = mesh.corners(t);
        let high = c.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        if up < -0.99 && high < lo[2] + 0.05 {
            contact += area;
        } else if up < STEEP {
            overhang += area;
        }
    }
    let volume = model.solid.volume() / 1000.0;
    let bodies = model.solid.decompose().len();
    let thin = thinnest(mesh);
    let mut issues = Vec::new();
    let mut say = |level, title: &str, detail: String| {
        issues.push(Issue {
            level,
            title: title.into(),
            detail,
        })
    };
    let fits = size[2] <= m.bed[2]
        && ((size[0] <= m.bed[0] && size[1] <= m.bed[1])
            || (size[1] <= m.bed[0] && size[0] <= m.bed[1]));
    if !fits {
        say(
            "stop",
            "Too big for this printer",
            format!(
                "The model is {:.0} x {:.0} x {:.0} mm and the {} prints up to {:.0} x {:.0} x {:.0} mm.",
                size[0], size[1], size[2], m.name, m.bed[0], m.bed[1], m.bed[2]
            ),
        );
    }
    if thin < 0.4 {
        say(
            "stop",
            "Walls too thin to print",
            format!("Some walls are about {thin:.2} mm; a 0.4 mm nozzle needs 0.8 mm or more."),
        );
    } else if thin < 0.8 {
        say(
            "warn",
            "Thin walls",
            format!(
                "Some walls are about {thin:.2} mm. Make them 0.8 mm or more so they get two passes."
            ),
        );
    }
    if contact < 25.0 {
        say(
            "warn",
            "Little contact with the bed",
            format!("Only {contact:.0} mm² touches the bed. Turn the part or give it a flat base."),
        );
    } else if size[2] > 6.0 * contact.sqrt() {
        say(
            "warn",
            "Tall and narrow",
            "It could tip over while printing. Lay it down or add a brim.".into(),
        );
    }
    if (30.0..250.0).contains(&overhang) {
        say(
            "warn",
            "Small overhangs",
            format!(
                "{overhang:.0} mm² hangs over. Short bridges like slots and holes usually print without supports."
            ),
        );
    } else if overhang >= 250.0 {
        say(
            "warn",
            "Needs supports",
            format!(
                "{:.1} cm² leans out more than 45 degrees or hangs in the air.",
                overhang / 100.0
            ),
        );
    }
    if bodies > model.parts.len() {
        say(
            "warn",
            "Loose pieces",
            format!(
                "There are {bodies} separate pieces for {} named part(s).",
                model.parts.len()
            ),
        );
    }
    if issues.is_empty() {
        issues.push(Issue {
            level: "ok",
            title: "Ready to print".into(),
            detail: "It fits, stands well and needs no supports.".into(),
        });
    }
    Check {
        size,
        volume_cm3: volume,
        solid_grams: volume * mat.density,
        bed_contact_mm2: contact,
        overhang_mm2: overhang,
        thinnest_mm: thin,
        bodies,
        issues,
    }
}
