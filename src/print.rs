//! Will it print? Checks a model against a printer and a material.
use crate::arrange::{self, Body, Placed, Plan, Plate};
use crate::mesh::{Mesh, V3, add, cross, dot, len, mul, norm, sub};
use crate::script::Model;
use crate::slicer::{Settings, grow, needs_props, open};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Serialize)]
pub struct Machine {
    pub name: &'static str,
    pub bed: [f64; 3],
    /// Bambu machines take a file sliced with Bambu's own profile, not ours.
    pub bambu: bool,
    /// The front left corner the printer needs for itself, or nothing.
    pub avoid: [f64; 2],
    /// Walls and a door around the print keep it warm.
    pub closed: bool,
    /// The hottest its bed gets.
    pub bed_heat: u32,
}

pub const MACHINES: &[Machine] = &[
    Machine {
        name: "Bambu Lab A1",
        bed: [256.0, 256.0, 256.0],
        bambu: true,
        avoid: [0.0, 0.0],
        closed: false,
        bed_heat: 100,
    },
    Machine {
        name: "Bambu Lab A1 mini",
        bed: [180.0, 180.0, 180.0],
        bambu: true,
        avoid: [0.0, 0.0],
        closed: false,
        bed_heat: 80,
    },
    Machine {
        name: "Bambu Lab P1S",
        bed: [256.0, 256.0, 256.0],
        bambu: true,
        avoid: [18.0, 28.0],
        closed: true,
        bed_heat: 100,
    },
    Machine {
        name: "Bambu Lab X1 Carbon",
        bed: [256.0, 256.0, 256.0],
        bambu: true,
        avoid: [18.0, 28.0],
        closed: true,
        bed_heat: 120,
    },
    Machine {
        name: "Prusa MK4",
        bed: [250.0, 210.0, 220.0],
        bambu: false,
        avoid: [0.0, 0.0],
        closed: false,
        bed_heat: 120,
    },
    Machine {
        name: "Creality Ender 3",
        bed: [220.0, 220.0, 250.0],
        bambu: false,
        avoid: [0.0, 0.0],
        closed: false,
        bed_heat: 110,
    },
];

pub fn machine(name: &str) -> &'static Machine {
    MACHINES
        .iter()
        .find(|m| m.name == name)
        .unwrap_or(&MACHINES[0])
}

/// The bed of a Bambu printer by its model name. Ones not listed are taken as
/// the closest: the P and X printers all keep a corner free, the others not.
pub fn bambu(model: &str) -> &'static Machine {
    let full = format!("Bambu Lab {}", model.trim_start_matches("Bambu Lab "));
    let like = if model.starts_with(['P', 'X']) {
        "Bambu Lab X1 Carbon"
    } else {
        "Bambu Lab A1"
    };
    MACHINES
        .iter()
        .find(|m| m.name == full)
        .unwrap_or_else(|| machine(like))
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

/// Something the window can do about an issue with one press.
#[derive(Clone, Serialize)]
pub struct Fix {
    pub label: String,
    /// "lay", "spin", "supports", "brim", "scale", "copies", "apart",
    /// "petg" or "ask".
    pub act: &'static str,
    pub value: f64,
}

#[derive(Clone, Serialize)]
pub struct Issue {
    /// "stop" (it will fail), "warn" (likely trouble), "info" (good to know)
    /// or "ok".
    pub level: &'static str,
    pub title: String,
    pub detail: String,
    /// The piece it is about, counted in `Plate::bodies`.
    pub piece: Option<usize>,
    /// What to light up on the model: "overhang" or "thin".
    pub mark: Option<&'static str>,
    pub fixes: Vec<Fix>,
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
    /// It cannot be sliced as it lies.
    pub blocked: bool,
    /// Triangles to light up: of which body, for what, and where on it.
    #[serde(skip)]
    pub marks: Vec<Mark>,
}

#[derive(Clone)]
pub struct Mark {
    pub body: usize,
    pub kind: &'static str,
    pub tris: Vec<[V3; 3]>,
}

/// What there is to know about a piece whichever way it lies, at full size.
pub(crate) struct Survey {
    thin: f64,
    /// Triangles where the wall behind is thin, and how thin.
    spots: Vec<(usize, f32)>,
    closed: bool,
    lumps: usize,
}

// Faces leaning out more than 50 degrees, where the slicer starts to prop
// them up: slicer::LEAN / hypot(1, LEAN).
const STEEP: f32 = -0.768_22;
/// Lines narrower than this are left out by slicers.
const FINEST: f64 = 0.4;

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
pub(crate) fn thinnest(mesh: &Mesh) -> (f64, Vec<(usize, f32)>) {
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
        return (0.0, Vec::new());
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
    let found: Vec<(usize, f32)> = picks
        .par_iter()
        .map(|&(t, u, v)| {
            let (a, e1, e2) = tris[t];
            let p = add(a, add(mul(e1, u), mul(e2, v)));
            let inward = mul(norm(mesh.face_normal(t)), -1.0);
            (t, ray(&tris, add(p, mul(inward, 1e-3)), inward))
        })
        .filter(|t| t.1 < f32::MAX)
        .collect();
    let mut t: Vec<f32> = found.iter().map(|f| f.1).collect();
    if t.is_empty() {
        return (0.0, Vec::new());
    }
    t.sort_by(f32::total_cmp);
    (t[t.len() * 3 / 100] as f64, found)
}

/// Whether every edge has a triangle on both sides.
fn watertight(mesh: &Mesh) -> bool {
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &mesh.tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    !mesh.tris.is_empty() && edges.values().all(|n| *n == 0)
}

fn survey(b: &Body) -> &Survey {
    b.survey.get_or_init(|| {
        let (thin, spots) = thinnest(&b.mesh);
        Survey {
            thin,
            spots,
            closed: watertight(&b.mesh),
            lumps: lumps(&b.solid),
        }
    })
}

/// "18 mm up, at the front left", for a piece centred on the bed.
fn whereabouts(p: V3, size: [f64; 3]) -> String {
    let side = |v: f32, size: f64, low: &'static str, high: &'static str| {
        let k = v as f64 / size.max(1e-6);
        if k < -0.17 {
            low
        } else if k > 0.17 {
            high
        } else {
            ""
        }
    };
    let (y, x) = (
        side(p[1], size[1], "front", "back"),
        side(p[0], size[0], "left", "right"),
    );
    let at = match (y, x) {
        ("", "") => "in the middle".into(),
        ("", s) => format!("on the {s}"),
        (s, "") => format!("at the {s}"),
        (a, b) => format!("at the {a} {b}"),
    };
    if p[2] < 1.0 {
        // "0 mm up" says nothing.
        format!("at the very bottom, {at}")
    } else {
        format!("{:.0} mm up, {at}", p[2])
    }
}

/// How many separate pieces a solid is. The skin of a closed pocket comes
/// apart too, turned inside out: it lies inside an odd number of others.
fn lumps(solid: &Manifold) -> usize {
    let all = solid.decompose();
    let sum: f64 = all.iter().map(|d| d.volume()).sum();
    if all.len() < 2 || sum <= solid.volume() * (1.0 + 1e-6) + 1e-3 {
        return all.len();
    }
    let inside = |d: &Manifold, e: &Manifold| {
        e.volume() > d.volume() && d.difference(e).volume() < d.volume() * 1e-6
    };
    all.iter()
        .filter(|d| all.iter().filter(|e| inside(d, e)).count() % 2 == 0)
        .count()
}

/// Details and gaps too fine for the nozzle: where the largest of each is.
fn fine_print(p: &Placed, b: &Body, scale: f64) -> [Option<V3>; 2] {
    let solid = p.solid(b, scale);
    let n = 24;
    let found: Vec<[Option<(f64, V3)>; 2]> = (0..n)
        .into_par_iter()
        .map(|i| {
            let z = p.size[2] * (i as f64 + 0.5) / n as f64;
            let c = solid.slice(z);
            let largest = |lost: CrossSection, least: f64| {
                // Rounding leaves a hair's breadth all along slanted outlines.
                grow(&lost, -0.01)
                    .to_polygons()
                    .into_iter()
                    .map(|r| {
                        let k = r.len() as f64;
                        let area: f64 = (0..r.len())
                            .map(|i| {
                                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                                a.x * b.y - b.x * a.y
                            })
                            .sum::<f64>()
                            / 2.0;
                        let (x, y) = r.iter().fold((0.0, 0.0), |s, q| (s.0 + q.x, s.1 + q.y));
                        (area, [(x / k) as f32, (y / k) as f32, z as f32])
                    })
                    .filter(|r| r.0 > least)
                    .max_by(|a, b| a.0.total_cmp(&b.0))
            };
            let closed = grow(&grow(&c, 0.15), -0.15);
            [
                largest(c.difference(&open(&c, FINEST)), 0.2),
                // Only when it joins two islands: the narrow end of a corner
                // fills in too, and that is harmless.
                (closed.decompose().len() < c.decompose().len())
                    .then(|| largest(closed.difference(&c), 0.4))
                    .flatten(),
            ]
        })
        .collect();
    [0, 1].map(|k| {
        found
            .iter()
            .filter_map(|f| f[k])
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|f| f.1)
    })
}

/// Checks a model the way it would be printed if nothing were changed.
pub fn check(model: &Model, m: &Machine, mat: &Material) -> Check {
    let model = &*model.printed();
    let (lo, hi) = model.mesh.bounds();
    let mut c = match arrange::bodies(model, false) {
        Ok(b) => {
            let plate = Plate::new(Arc::new(b), &Plan::default(), m);
            check_plate(&plate, mat, &Settings::default())
        }
        Err(e) => Check {
            size: [0.0; 3],
            volume_cm3: 0.0,
            solid_grams: 0.0,
            bed_contact_mm2: 0.0,
            overhang_mm2: 0.0,
            thinnest_mm: 0.0,
            bodies: 0,
            issues: vec![Issue {
                level: "stop",
                title: "Not a closed solid".into(),
                detail: e,
                piece: None,
                mark: None,
                fixes: Vec::new(),
            }],
            blocked: true,
            marks: Vec::new(),
        },
    };
    c.size = [0, 1, 2].map(|k| (hi[k] - lo[k]) as f64);
    c.volume_cm3 = model.solid.volume() / 1000.0;
    c.solid_grams = c.volume_cm3 * mat.density;
    c
}

/// Checks everything on the bed, piece by piece.
pub fn check_plate(plate: &Plate, mat: &Material, s: &Settings) -> Check {
    let m = &plate.machine;
    let scale = plate.plan.scale;
    let several = plate.bodies.len() > 1;
    let mut issues: Vec<Issue> = Vec::new();
    let mut marks = Vec::new();
    let mut say = |level, title: &str, detail: String, piece, mark, fixes| {
        issues.push(Issue {
            level,
            title: title.into(),
            detail,
            piece,
            mark,
            fixes,
        })
    };
    let fix = |label: &str, act, value| Fix {
        label: label.into(),
        act,
        value,
    };
    let [bw, bd, bh] = m.bed;
    let mut blocked = false;
    if plate.pieces.is_empty() {
        blocked = true;
        say(
            "stop",
            "Nothing to print",
            "Every piece is left out. Put at least one back on the bed.".into(),
            None,
            None,
            vec![],
        );
    }

    // Does it all fit?
    let too_big: Vec<&Placed> = plate
        .pieces
        .iter()
        .filter(|p| {
            let [w, d, h] = p.size;
            h > bh + 1e-3 || !((w <= bw && d <= bd) || (d <= bw && w <= bd))
        })
        .collect();
    if let Some(p) = too_big.first() {
        blocked = true;
        let down = (plate.fits_at * 100.0).floor() / 100.0;
        say(
            "stop",
            "Too big for this printer",
            format!(
                "{} is {:.0} × {:.0} × {:.0} mm and the {} prints up to {bw:.0} × {bd:.0} × {bh:.0} mm.",
                if several {
                    plate.bodies[p.body].name.as_str()
                } else {
                    "The model"
                },
                p.size[0],
                p.size[1],
                p.size[2],
                m.name
            ),
            Some(p.body),
            None,
            {
                let i = plate.pieces.iter().position(|q| q.body == p.body);
                let mut fixes = Vec::new();
                if let Some(deg) = i.and_then(|i| plate.slanted(i)) {
                    fixes.push(fix("Lay it diagonally", "spin", deg));
                }
                if down > 0.01 {
                    fixes.push(fix(
                        &format!("Scale to {:.0}%", down * 100.0),
                        "scale",
                        down,
                    ));
                }
                fixes
            },
        );
    } else if !plate.complete() && !plate.pieces.is_empty() {
        blocked = true;
        let (left, on) = (plate.left.iter().sum::<u32>(), plate.spots.len());
        say(
            "stop",
            "Not everything fits on the bed",
            format!(
                "{on} of {} pieces fit at once. Print the other {left} afterwards.",
                on as u32 + left
            ),
            None,
            None,
            if on > 0 {
                vec![fix("Keep what fits", "copies", 0.0)]
            } else {
                vec![]
            },
        );
    }

    let (mut contact, mut overhang, mut thin, mut lumps, mut volume) =
        (0.0f64, 0.0f64, f64::MAX, 0, 0.0f64);
    for p in &plate.pieces {
        let b = &plate.bodies[p.body];
        let (me, know) = (Some(p.body), survey(b));
        let tall = p.size[2];
        volume += b.solid.volume() * scale.powi(3) / 1000.0 * p.choice.copies as f64;
        lumps += know.lumps;
        let is = |what: &str| {
            if several {
                format!("{}: {what}", b.name)
            } else {
                let mut c = what.chars();
                c.next()
                    .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
            }
        };

        if !know.closed {
            blocked = true;
            say(
                "stop",
                "The shape has holes in its skin",
                is(
                    "the surface is open somewhere, so a printer cannot tell inside from outside. Rebuild this part in Design.",
                ),
                me,
                None,
                vec![fix("Ask the agent to fix it", "ask", 0.0)],
            );
        }

        let (mut foot, mut hang, mut worst) = (0.0f64, 0.0f64, (0.0f64, [0.0f32; 3]));
        let mut hanging = Vec::new();
        for t in 0..p.mesh.tris.len() {
            let n = p.mesh.face_normal(t);
            let area = len(n) as f64 / 2.0;
            let up = n[2] / len(n).max(1e-12);
            let c = p.mesh.corners(t);
            let high = c.iter().map(|q| q[2]).fold(f32::MIN, f32::max);
            if up < -0.99 && high < 0.05 {
                foot += area;
            } else if up < STEEP {
                hang += area;
                hanging.push(c);
                if area > worst.0 {
                    worst = (area, mul(add(add(c[0], c[1]), c[2]), 1.0 / 3.0));
                }
            }
        }
        contact += foot;
        overhang += hang;
        // Under small ones too, once supports are on: then the slicer decides.
        let props = (hang >= 250.0 || s.supports && hang >= 30.0) && {
            let faces: Vec<_> = hanging
                .iter()
                .map(|c| {
                    let high = c.iter().map(|q| q[2]).fold(f32::MIN, f32::max);
                    let n = cross(sub(c[1], c[0]), sub(c[2], c[0]));
                    (high as f64, len(n) as f64 / 2.0)
                })
                .collect();
            needs_props(&p.solid(b, scale), &faces, s.layer.clamp(0.08, 0.4))
        };
        let shaky = foot < 25.0 || tall > 6.0 * foot.sqrt();
        // Only worth looking for a better side when something is wrong.
        let lay = (props && hang >= 250.0 || shaky)
            .then(|| arrange::best(b, &p.choice.turn))
            .filter(|(_, new, now)| *new < now * 0.7)
            .map(|_| fix("Lay on its best side", "lay", p.body as f64));

        let wall = know.thin * scale;
        thin = thin.min(wall);
        if wall < 0.8 {
            let at: Vec<usize> = know
                .spots
                .iter()
                .filter(|q| (q.1 as f64) * scale < 0.8)
                .map(|q| q.0)
                .collect();
            let place = at.first().map_or(String::new(), |t| {
                let c = p.mesh.corners(*t);
                format!(
                    " One is {}.",
                    whereabouts(mul(add(add(c[0], c[1]), c[2]), 1.0 / 3.0), p.size)
                )
            });
            let mut seen: Vec<usize> = at;
            seen.sort_unstable();
            seen.dedup();
            marks.push(Mark {
                body: p.body,
                kind: "thin",
                tris: seen.iter().map(|t| p.mesh.corners(*t)).collect(),
            });
            let ask = vec![fix("Ask the agent to thicken them", "ask", 0.0)];
            if wall < 0.4 {
                say(
                    "stop",
                    "Walls too thin to print",
                    is(&format!(
                        "some walls are about {wall:.2} mm; a 0.4 mm nozzle needs 0.8 mm or more.{place}"
                    )),
                    me,
                    Some("thin"),
                    ask,
                );
            } else {
                say(
                    "warn",
                    "Thin walls",
                    is(&format!(
                        "some walls are about {wall:.2} mm. Make them 0.8 mm or more so they get two passes.{place}"
                    )),
                    me,
                    Some("thin"),
                    ask,
                );
            }
        }

        if shaky {
            let held = s.brim && foot > 0.0;
            let mut fixes: Vec<Fix> = lay.iter().cloned().collect();
            if !s.brim {
                fixes.push(fix("Add a brim", "brim", 1.0));
            }
            let (title, why) = if foot < 25.0 {
                (
                    "Little contact with the bed",
                    if foot < 1.0 {
                        "almost nothing touches the bed, so it can come loose.".into()
                    } else {
                        format!("only {foot:.0} mm² touches the bed, so it can come loose.")
                    },
                )
            } else {
                (
                    "Tall and narrow",
                    "it could tip over while printing.".to_string(),
                )
            };
            say(
                if held { "info" } else { "warn" },
                title,
                is(&format!(
                    "{why}{}",
                    if held { " The brim helps hold it." } else { "" }
                )),
                me,
                None,
                fixes,
            );
        }

        if hang >= 30.0 {
            marks.push(Mark {
                body: p.body,
                kind: "overhang",
                tris: hanging,
            });
            let place = format!(" The largest is {}.", whereabouts(worst.1, p.size));
            if hang >= 250.0 && !props {
                say(
                    "info",
                    "Leans out, but holds itself up",
                    is(&format!(
                        "{:.1} cm² leans out more than 50 degrees, all in stretches too short to need supports.",
                        hang / 100.0
                    )),
                    me,
                    Some("overhang"),
                    vec![],
                );
            } else if s.supports && props {
                say(
                    "info",
                    "Supports hold the overhangs",
                    is(&format!(
                        "{} gets props under it. Break them off after printing.",
                        if hang < 100.0 {
                            format!("{hang:.0} mm²")
                        } else {
                            format!("{:.1} cm²", hang / 100.0)
                        }
                    )),
                    me,
                    Some("overhang"),
                    lay.into_iter().collect(),
                );
            } else if hang < 250.0 {
                say(
                    "info",
                    "Small overhangs",
                    is(&format!(
                        "{hang:.0} mm² hangs over, the largest {}. Small ones usually print without supports.",
                        whereabouts(worst.1, p.size)
                    )),
                    me,
                    Some("overhang"),
                    vec![],
                );
            } else {
                let mut fixes: Vec<Fix> = lay.into_iter().collect();
                fixes.push(fix("Turn on supports", "supports", 1.0));
                say(
                    "warn",
                    "Needs supports",
                    is(&format!(
                        "{:.1} cm² leans out more than 50 degrees or hangs in the air.{place}",
                        hang / 100.0
                    )),
                    me,
                    Some("overhang"),
                    fixes,
                );
            }
        }

        let [lost, fused] = if know.closed {
            fine_print(p, b, scale)
        } else {
            [None, None]
        };
        if let Some(at) = lost.filter(|_| wall >= 0.4) {
            say(
                "warn",
                "Details too small to print",
                is(&format!(
                    "something thinner than {FINEST} mm will be missing, {}.",
                    whereabouts(at, p.size)
                )),
                me,
                None,
                vec![],
            );
        }
        // Within one solid it only fills a sliver in.
        if let Some(at) = fused.filter(|_| know.lumps > 1) {
            say(
                "info",
                "A gap may close up",
                is(&format!(
                    "it is narrower than 0.3 mm, {}. Moving parts would stick together there.",
                    whereabouts(at, p.size)
                )),
                me,
                None,
                vec![],
            );
        }
        if know.lumps > b.parts.len() {
            say(
                "warn",
                "Loose pieces",
                is(&format!(
                    "there are {} separate pieces for {} named part{}.",
                    know.lumps,
                    b.parts.len(),
                    if b.parts.len() == 1 { "" } else { "s" }
                )),
                me,
                None,
                vec![],
            );
        }
        if b.parts.len() > 1 {
            say(
                "info",
                "Printed as one piece",
                format!("{} touch, so they come out joined together.", b.name),
                me,
                None,
                vec![fix("Print them separately", "apart", 1.0)],
            );
        }
    }

    if mat.name == "ABS" && !m.closed {
        say(
            "warn",
            "ABS in an open printer",
            format!(
                "ABS shrinks as it cools and can crack or lift on the {}, which has no walls around the print. PETG is almost as tough and easier.",
                m.name
            ),
            None,
            None,
            vec![fix("Use PETG", "petg", 0.0)],
        );
    } else if mat.bed > m.bed_heat {
        say(
            "warn",
            "The bed does not get hot enough",
            format!(
                "{} wants {}° and the {} reaches {}°.",
                mat.name, mat.bed, m.name, m.bed_heat
            ),
            None,
            None,
            vec![],
        );
    }

    let rank = |l: &str| ["stop", "warn", "info", "ok"].iter().position(|k| *k == l);
    issues.sort_by_key(|i| rank(i.level));
    if issues.iter().all(|i| i.level == "info") {
        issues.insert(
            0,
            Issue {
                level: "ok",
                title: "Ready to print".into(),
                detail: if overhang < 30.0 {
                    "It fits, stands well and needs no supports."
                } else {
                    "It fits and stands well."
                }
                .into(),
                piece: None,
                mark: None,
                fixes: Vec::new(),
            },
        );
    }
    let r = plate
        .rects()
        .into_iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, r| {
            [
                a[0].min(r[0]),
                a[1].min(r[1]),
                a[2].max(r[2]),
                a[3].max(r[3]),
            ]
        });
    let high = plate.pieces.iter().map(|p| p.size[2]).fold(0.0, f64::max);
    Check {
        size: if plate.spots.is_empty() {
            [0.0; 3]
        } else {
            [r[2] - r[0], r[3] - r[1], high]
        },
        volume_cm3: volume,
        solid_grams: volume * mat.density,
        bed_contact_mm2: contact,
        overhang_mm2: overhang,
        thinnest_mm: if thin == f64::MAX { 0.0 } else { thin },
        bodies: lumps,
        issues,
        blocked,
        marks,
    }
}
