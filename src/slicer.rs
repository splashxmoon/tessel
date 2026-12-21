//! Turns a solid into toolpaths and Marlin-style G-code.
use crate::print::{Machine, Material};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub layer: f64,
    pub walls: usize,
    /// 0 to 100
    pub infill: f64,
    pub shells: usize,
    pub supports: bool,
    pub brim: bool,
    pub speed: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            layer: 0.2,
            walls: 3,
            infill: 15.0,
            shells: 4,
            supports: false,
            brim: false,
            speed: 100.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Outer = 0,
    Inner = 1,
    Solid = 2,
    Infill = 3,
    Support = 4,
    Skirt = 5,
}

#[derive(Clone)]
pub struct Path {
    pub kind: Kind,
    /// Closed loops repeat their first point at the end.
    pub pts: Vec<[f64; 2]>,
}
pub struct Layer {
    /// Top of the layer.
    pub z: f64,
    pub paths: Vec<Path>,
}

#[derive(Clone, Serialize)]
pub struct Summary {
    pub layers: usize,
    pub minutes: f64,
    pub grams: f64,
    pub metres: f64,
}
pub struct Print {
    pub layers: Vec<Layer>,
    pub gcode: String,
    pub summary: Summary,
    pub width: f64,
}

const NOZZLE: f64 = 0.4;
const WIDTH: f64 = 0.45;
const FILAMENT_AREA: f64 = std::f64::consts::PI * 1.75 * 1.75 / 4.0;

fn grow(c: &CrossSection, d: f64) -> CrossSection {
    if c.is_empty() {
        c.clone()
    } else {
        c.offset_with_params(d, 1, 2.0, 24)
    }
}
/// Drop slivers narrower than `w`.
fn open(c: &CrossSection, w: f64) -> CrossSection {
    grow(&grow(c, -w / 2.0), w / 2.0)
}

/// Fill a region with parallel lines at an angle (degrees).
fn fill(c: &CrossSection, spacing: f64, angle: f64, kind: Kind, out: &mut Vec<Path>) {
    if c.is_empty() {
        return;
    }
    let turned = c.rotate(-angle).to_polygons();
    let (lo, hi) = turned
        .iter()
        .flatten()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let (s, co) = angle.to_radians().sin_cos();
    let back = |x: f64, y: f64| [x * co - y * s, x * s + y * co];
    let (mut row, end) = ((lo / spacing).ceil() as i64, (hi / spacing).floor() as i64);
    let mut flip = false;
    while row <= end {
        // A hair off the grid, so a line never runs exactly through a corner.
        let y = row as f64 * spacing + 1.3e-5;
        let mut xs: Vec<f64> = Vec::new();
        for poly in &turned {
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                if (a.y > y) != (b.y > y) {
                    xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        let mut lines: Vec<_> = xs
            .chunks_exact(2)
            .filter(|p| p[1] - p[0] > 0.3)
            .map(|p| if flip { [p[1], p[0]] } else { [p[0], p[1]] })
            .collect();
        if flip {
            lines.reverse();
        }
        for l in lines {
            out.push(Path {
                kind,
                pts: vec![back(l[0], y), back(l[1], y)],
            });
        }
        flip = !flip;
        row += 1;
    }
}

fn loops(c: &CrossSection, kind: Kind, out: &mut Vec<Path>) {
    for poly in c.to_polygons() {
        if poly.len() > 2 {
            let mut pts: Vec<_> = poly.iter().map(|p| [p.x, p.y]).collect();
            pts.push(pts[0]);
            out.push(Path { kind, pts });
        }
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Shorten the travel inside runs of the same kind: always go to the nearest
/// next path, starting loops at their closest point.
fn order(paths: Vec<Path>, at: &mut [f64; 2]) -> Vec<Path> {
    let mut out: Vec<Path> = Vec::with_capacity(paths.len());
    let mut i = 0;
    while i < paths.len() {
        let kind = paths[i].kind;
        let mut j = i;
        while j < paths.len() && paths[j].kind == kind {
            j += 1;
        }
        let mut left: Vec<Path> = paths[i..j].to_vec();
        while !left.is_empty() {
            let (mut best, mut bd, mut bk) = (0, f64::MAX, 0);
            for (n, p) in left.iter().enumerate() {
                let closed = p.pts.len() > 2;
                for (k, q) in p.pts.iter().enumerate() {
                    if (closed || k == 0 || k + 1 == p.pts.len()) && dist(*q, *at) < bd {
                        (best, bd, bk) = (n, dist(*q, *at), k);
                    }
                }
            }
            let mut p = left.swap_remove(best);
            if p.pts.len() > 2 {
                p.pts.pop();
                let n = p.pts.len();
                p.pts.rotate_left(bk % n);
                p.pts.push(p.pts[0]);
            } else if bk > 0 {
                p.pts.reverse();
            }
            *at = *p.pts.last().unwrap();
            out.push(p);
        }
        i = j;
    }
    out
}

/// Plastic per millimetre of line, in mm3: a flat bead with round sides.
fn bead(h: f64) -> f64 {
    (WIDTH - h) * h + std::f64::consts::PI * h * h / 4.0
}

pub fn slice(
    solid: &Manifold,
    s: &Settings,
    m: &Machine,
    mat: &Material,
    cancel: &AtomicBool,
) -> Result<Print, String> {
    let h = s.layer.clamp(0.08, 0.32);
    let b = solid.bounding_box();
    let size = Vec3::new(b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z);
    if size.x > m.bed[0] || size.y > m.bed[1] || size.z > m.bed[2] {
        return Err(format!(
            "The model does not fit the {} ({:.0} x {:.0} x {:.0} mm).",
            m.name, m.bed[0], m.bed[1], m.bed[2]
        ));
    }
    // Middle of the bed, standing on it.
    let placed = solid.translate(Vec3::new(
        m.bed[0] / 2.0 - (b.min.x + b.max.x) / 2.0,
        m.bed[1] / 2.0 - (b.min.y + b.max.y) / 2.0,
        -b.min.z,
    ));
    let n = ((size.z / h).round() as usize).max(1);
    if n > 6000 {
        return Err("That is more than 6000 layers; use a thicker layer.".into());
    }
    let stopped = || cancel.load(Ordering::Relaxed);
    let outline: Vec<CrossSection> = (0..n)
        .into_par_iter()
        .map(|i| {
            if stopped() {
                CrossSection::circle(1.0, 3)
            } else {
                placed.slice((i as f64 + 0.5) * h)
            }
        })
        .collect();

    // Supports: what sticks out past the layer below, carried down to the bed.
    let mut support: Vec<Option<CrossSection>> = vec![None; n];
    if s.supports {
        let mut carry: Option<CrossSection> = None;
        let mut waiting: Option<CrossSection> = None;
        for i in (1..n).rev() {
            if stopped() {
                break;
            }
            let hang = open(&outline[i].difference(&grow(&outline[i - 1], h * 1.2)), 0.6);
            if let Some(c) = &carry {
                let free = c.difference(&grow(&outline[i], 0.6));
                support[i] = (!free.is_empty()).then(|| free.clone());
                carry = Some(free);
            }
            // Each overhang waits one layer, which leaves a gap that snaps off.
            if let Some(w) = waiting.take() {
                carry = Some(carry.map_or(w.clone(), |c| c.union(&w)));
            }
            waiting = (!hang.is_empty()).then(|| grow(&hang, 0.8));
        }
        if let Some(c) = carry {
            support[0] = Some(c.difference(&grow(&outline[0], 0.6)));
        }
    }

    let step = WIDTH - h * (1.0 - std::f64::consts::FRAC_PI_4);
    let walls = s.walls.clamp(1, 10);
    let inside: Vec<CrossSection> = outline
        .par_iter()
        .map(|o| grow(o, -(step * walls as f64)))
        .collect();
    let mut layers: Vec<Layer> = (0..n)
        .into_par_iter()
        .map(|i| {
            let mut paths = Vec::new();
            if stopped() {
                return Layer { z: 0.0, paths };
            }
            if let Some(c) = &support[i] {
                fill(&grow(c, -WIDTH / 2.0), 2.4, 0.0, Kind::Support, &mut paths);
            }
            for w in (0..walls).rev() {
                let c = grow(&outline[i], -(WIDTH / 2.0 + step * w as f64));
                loops(
                    &c,
                    if w == 0 { Kind::Outer } else { Kind::Inner },
                    &mut paths,
                );
            }
            let area = &inside[i];
            if !area.is_empty() {
                // Sparse only where there is solid model above and below.
                let mut deep = area.clone();
                for k in 1..=s.shells {
                    if i < k || i + k >= n {
                        deep = CrossSection::from_polygons_fill(vec![]);
                        break;
                    }
                    deep = deep
                        .intersection(&outline[i - k])
                        .intersection(&outline[i + k]);
                }
                let sparse = if s.infill >= 99.0 {
                    CrossSection::from_polygons_fill(vec![])
                } else {
                    open(&deep, 1.6)
                };
                let skin = open(&area.difference(&sparse), 0.3);
                let turn = if i % 2 == 0 { 45.0 } else { -45.0 };
                fill(&grow(&skin, -0.05), step, turn, Kind::Solid, &mut paths);
                if s.infill > 0.5 {
                    fill(
                        &sparse,
                        WIDTH / (s.infill / 100.0),
                        turn,
                        Kind::Infill,
                        &mut paths,
                    );
                }
            }
            Layer {
                z: (i + 1) as f64 * h,
                paths,
            }
        })
        .collect();
    if stopped() {
        return Err("Stopped.".into());
    }
    // A brim holds the part down; a skirt primes the nozzle.
    let mut around = Vec::new();
    let foot = support[0]
        .as_ref()
        .map_or(outline[0].clone(), |c| c.union(&outline[0]));
    let rings: Vec<f64> = if s.brim {
        (0..10)
            .rev()
            .map(|k| 0.1 + WIDTH / 2.0 + k as f64 * step)
            .collect()
    } else {
        vec![4.0 + step, 4.0]
    };
    for d in rings {
        let filled: Vec<Vec<Vec2>> = grow(&foot, d)
            .to_polygons()
            .into_iter()
            .filter(|p| ring_area(p) > 0.0)
            .collect();
        loops(
            &CrossSection::from_polygons_fill(filled),
            Kind::Skirt,
            &mut around,
        );
    }
    around.append(&mut layers[0].paths);
    layers[0].paths = around;
    let mut at = [0.0, 0.0];
    for l in &mut layers {
        l.paths = order(std::mem::take(&mut l.paths), &mut at);
    }
    if layers
        .iter()
        .flat_map(|l| &l.paths)
        .flat_map(|p| &p.pts)
        .any(|p| p[0] < 0.0 || p[1] < 0.0 || p[0] > m.bed[0] || p[1] > m.bed[1])
    {
        return Err("The part fits, but its skirt or brim runs off the bed. Turn the brim off or make the part smaller.".into());
    }
    let (gcode, summary) = write(&layers, h, s, m, mat);
    Ok(Print {
        layers,
        gcode,
        summary,
        width: WIDTH,
    })
}

fn ring_area(p: &[Vec2]) -> f64 {
    (0..p.len())
        .map(|i| p[i].x * p[(i + 1) % p.len()].y - p[(i + 1) % p.len()].x * p[i].y)
        .sum()
}

fn write(layers: &[Layer], h: f64, s: &Settings, m: &Machine, mat: &Material) -> (String, Summary) {
    let mut g = String::with_capacity(1 << 20);
    let per_mm = bead(h) / FILAMENT_AREA;
    // A Bambu gets its real file from Bambu's own slicer; these are only for a
    // fair time estimate.
    let (speed, accel) = if m.bambu {
        (270.0, 8000.0)
    } else {
        (s.speed.clamp(20.0, 300.0), 2000.0)
    };
    let (mut filament, mut seconds) = (0.0, 0.0);
    let _ = write!(
        g,
        "; Tessel, {} / {}\n; layer {h} mm, nozzle {NOZZLE} mm, {} layers\nG21\nG90\nM83\nM140 S{b}\nM104 S{t}\nG28\nM190 S{b}\nM109 S{t}\nG92 E0\nM107\n",
        m.name,
        mat.name,
        layers.len(),
        b = mat.bed,
        t = mat.nozzle
    );
    let mut at = [0.0, 0.0];
    let mut pulled = false;
    let hop = |d: f64, v: f64| {
        if d > v * v / accel {
            d / v + v / accel
        } else {
            2.0 * (d / accel).sqrt()
        }
    };
    for (i, l) in layers.iter().enumerate() {
        let _ = write!(g, ";LAYER:{i}\nG1 Z{:.3} F600\n", l.z);
        if i == 2 && mat.name != "ABS" {
            g.push_str("M106 S255\n");
        }
        let mut last = None;
        for p in &l.paths {
            if last != Some(p.kind) {
                let _ = writeln!(g, ";TYPE:{:?}", p.kind);
                last = Some(p.kind);
            }
            let d = dist(at, p.pts[0]);
            if d > 0.01 {
                if d > 2.0 && !pulled {
                    g.push_str("G1 E-0.8 F2100\n");
                    pulled = true;
                    seconds += 0.05;
                }
                let _ = writeln!(g, "G0 X{:.3} Y{:.3} F9000", p.pts[0][0], p.pts[0][1]);
                seconds += hop(d, 150.0);
            }
            if pulled {
                g.push_str("G1 E0.8 F2100\n");
                pulled = false;
                seconds += 0.05;
            }
            let v = if i == 0 {
                speed.min(25.0)
            } else {
                speed
                    * match p.kind {
                        Kind::Outer => 0.5,
                        Kind::Inner | Kind::Solid => 0.8,
                        _ => 1.0,
                    }
            };
            let _ = writeln!(g, "G1 F{:.0}", v * 60.0);
            let mut run = 0.0;
            for w in p.pts.windows(2) {
                let d = dist(w[0], w[1]);
                let e = d * per_mm;
                filament += e;
                run += d;
                let _ = writeln!(g, "G1 X{:.3} Y{:.3} E{e:.5}", w[1][0], w[1][1]);
            }
            seconds += hop(run, v);
            at = *p.pts.last().unwrap();
        }
    }
    let top = (layers.last().map_or(0.0, |l| l.z) + 10.0).min(m.bed[2]);
    let _ = write!(
        g,
        "G1 E-2 F2100\nM107\nM104 S0\nM140 S0\nG1 Z{top:.2} F600\nG0 X5 Y{:.0} F6000\nM84\n",
        m.bed[1] - 5.0
    );
    let grams = filament * FILAMENT_AREA / 1000.0 * mat.density;
    let summary = Summary {
        layers: layers.len(),
        minutes: seconds / 60.0 + 4.0,
        grams,
        metres: filament / 1000.0,
    };
    (g, summary)
}
