//! What fills the inside: patterns, each laid so that the asked share of the
//! space is plastic.
use super::flat::{Edges, P, dist, grow, long};
use crate::slicer::{Kind, Path};
use manifold_rust::cross_section::CrossSection;
use std::f64::consts::{PI, TAU};

/// The patterns by the name the window and the files use, and what for.
pub const PATTERNS: &[(&str, &str, &str)] = &[
    ("lines", "Lines", "Quick, for most things."),
    ("grid", "Grid", "Stiff in two directions, crosses itself."),
    (
        "triangles",
        "Triangles",
        "Stiff in the plane of the layers.",
    ),
    ("cubic", "Cubic", "Strong every way, no long gaps."),
    (
        "gyroid",
        "Gyroid",
        "Strong every way and quiet, never crosses.",
    ),
    (
        "concentric",
        "Concentric",
        "Follows the outline. Best for TPU.",
    ),
];

/// Straight lines at an angle (degrees), joined at their ends where the next
/// one is close by.
#[allow(clippy::too_many_arguments)]
pub fn lines(
    c: &CrossSection,
    spacing: f64,
    angle: f64,
    shift: f64,
    kind: Kind,
    width: f64,
    join: bool,
    out: &mut Vec<Path>,
) {
    if c.is_empty() || spacing <= 0.0 {
        return;
    }
    let turned = c.rotate(-angle).to_polygons();
    let (lo, hi) = turned
        .iter()
        .flatten()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let (s, co) = angle.to_radians().sin_cos();
    let back = |p: P| [p[0] * co - p[1] * s, p[0] * s + p[1] * co];
    let edges = join.then(|| Edges::new(&c.rotate(-angle)));
    let (first, end) = (
        ((lo - shift) / spacing).ceil() as i64,
        ((hi - shift) / spacing).floor() as i64,
    );
    // Edges by the rows they cross.
    let mut cross: Vec<Vec<f64>> = vec![Vec::new(); (end - first + 1).max(0) as usize];
    // A hair off the grid, so a line never runs exactly through a corner.
    let at = |row: i64| row as f64 * spacing + shift + 1.3e-5;
    for poly in &turned {
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let (l, h) = (a.y.min(b.y), a.y.max(b.y));
            let mut r = (((l - shift - 1.3e-5) / spacing).floor() as i64).max(first);
            while r <= end && at(r) <= h {
                let y = at(r);
                if (a.y > y) != (b.y > y) {
                    cross[(r - first) as usize].push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
                }
                r += 1;
            }
        }
    }
    // Lines still open to go on, by the row they ended in.
    let mut chains: Vec<Vec<P>> = Vec::new();
    let mut live: Vec<usize> = Vec::new();
    for (n, xs) in cross.iter_mut().enumerate() {
        let y = at(first + n as i64);
        xs.sort_by(f64::total_cmp);
        let mut fresh = Vec::new();
        for p in xs.chunks_exact(2).filter(|p| p[1] - p[0] > 0.3) {
            let (a, b) = ([p[0], y], [p[1], y]);
            let near = edges.as_ref().and_then(|e| {
                live.iter()
                    .enumerate()
                    .map(|(k, i)| {
                        let q = *chains[*i].last().unwrap();
                        (k, *i, q, dist(q, a).min(dist(q, b)))
                    })
                    .filter(|x| x.3 < 2.2 * spacing + 0.3)
                    .min_by(|x, y| x.3.total_cmp(&y.3))
                    .filter(|x| {
                        // The way across stays inside.
                        let to = if dist(x.2, a) < dist(x.2, b) { a } else { b };
                        [0.25, 0.5, 0.75].iter().all(|t| {
                            let m = super::flat::mix(x.2, to, *t);
                            e.holds(m) || e.nearest(m, 0.12).is_some()
                        })
                    })
            });
            match near {
                Some((k, i, q, _)) => {
                    let l = if dist(q, a) < dist(q, b) {
                        [a, b]
                    } else {
                        [b, a]
                    };
                    chains[i].extend(l);
                    live.remove(k);
                    fresh.push(i);
                }
                None => {
                    // Every other row the other way, for less travel.
                    chains.push(if n % 2 == 0 { vec![a, b] } else { vec![b, a] });
                    fresh.push(chains.len() - 1);
                }
            }
        }
        live = fresh;
    }
    for c in chains {
        out.push(Path::new(kind, c.into_iter().map(back).collect(), width));
    }
}

/// One height of the gyroid sin x cos y + sin y cos z + sin z cos x = 0, as
/// lines over a rectangle. Solved for y where |cos z| is the larger and for x
/// where it is the smaller, which always has an answer.
fn gyroid(lo: P, hi: P, period: f64, z: f64) -> Vec<Vec<P>> {
    let k = TAU / period;
    let (sz, cz) = (z * k).sin_cos();
    let mut out = Vec::new();
    // Along the way u, each wave gives v.
    let upright = cz.abs() < sz.abs();
    let (ulo, uhi, vlo, vhi) = if upright {
        (lo[1], hi[1], lo[0], hi[0])
    } else {
        (lo[0], hi[0], lo[1], hi[1])
    };
    let wave = |u: f64, other: bool| {
        // a sin v + b cos v = c
        let (su, cu) = u.sin_cos();
        let (a, b, c) = if upright {
            (cu, sz, -su * cz)
        } else {
            (cz, su, -sz * cu)
        };
        // The angle of (a, b), followed without a jump: one of them never
        // changes sign.
        let turn = if upright {
            PI / 2.0 * sz.signum() - (a / b).atan()
        } else {
            (b / a).atan() + if cz < 0.0 { PI } else { 0.0 }
        };
        let r = (c / a.hypot(b)).clamp(-1.0, 1.0).asin();
        (if other { PI - r } else { r }) - turn
    };
    let steps = (((uhi - ulo) / (period / 14.0)).ceil() as usize).max(1);
    for other in [false, true] {
        let n0 = ((vlo * k - 2.0 * TAU) / TAU).floor() as i64;
        let n1 = ((vhi * k + 2.0 * TAU) / TAU).ceil() as i64;
        let base: Vec<(f64, f64)> = (0..=steps)
            .map(|i| {
                let u = ulo + (uhi - ulo) * i as f64 / steps as f64;
                (u, wave(u * k, other))
            })
            .collect();
        for n in n0..=n1 {
            let l: Vec<P> = base
                .iter()
                .map(|(u, v)| {
                    let v = (v + n as f64 * TAU) / k;
                    if upright { [v, *u] } else { [*u, v] }
                })
                .collect();
            let (a, b) = l.iter().fold((f64::MAX, f64::MIN), |(a, b), p| {
                let v = if upright { p[0] } else { p[1] };
                (a.min(v), b.max(v))
            });
            if b >= vlo && a <= vhi {
                out.push(l);
            }
        }
    }
    out
}
/// Line per area of a gyroid with a period of one, on average over its
/// height: worked out from the lines themselves in the test below. (The whole
/// surface is 3.0915 per volume, A. H. Schoen, NASA TN D-5541, 1970; seen in
/// slices a surface facing every way alike would give pi/4 of that, 2.43.)
const GYROID: f64 = 2.43;

/// Fills an area with a pattern so that `share` (0 to 1) of it is plastic.
/// `close` is how far apart lines are that leave nothing open.
#[allow(clippy::too_many_arguments)]
pub fn sparse(
    c: &CrossSection,
    pattern: &str,
    share: f64,
    layer: usize,
    z: f64,
    kind: Kind,
    width: f64,
    close: f64,
    out: &mut Vec<Path>,
) {
    if c.is_empty() || share < 0.005 {
        return;
    }
    let step = close / share.min(1.0);
    let hatch = |spacing, angle, shift, out: &mut Vec<Path>| {
        lines(c, spacing, angle, shift, kind, width, true, out)
    };
    match pattern {
        "grid" => {
            hatch(2.0 * step, 45.0, 0.0, out);
            hatch(2.0 * step, -45.0, 0.0, out);
        }
        "triangles" => {
            for a in [0.0, 60.0, 120.0] {
                hatch(3.0 * step, a, 0.0, out);
            }
        }
        "cubic" => {
            // The three faces of a cube on its corner, cut at this height: each
            // set of lines slides sideways as it goes up.
            let slide = z * std::f64::consts::FRAC_1_SQRT_2;
            for a in [0.0, 120.0, 240.0] {
                hatch(3.0 * step, a, slide.rem_euclid(3.0 * step), out);
            }
        }
        "concentric" => {
            let mut at = grow(c, -step / 2.0);
            while !at.is_empty() {
                super::loops(&at, kind, width, out);
                at = grow(&at, -step);
            }
        }
        "gyroid" => {
            let e = Edges::new(c);
            for l in gyroid(e.min, e.max, GYROID * step, z) {
                for l in e.clip(&l, true) {
                    if long(&l) > 0.6 {
                        out.push(Path::new(kind, l, width));
                    }
                }
            }
        }
        _ => hatch(
            step,
            if layer.is_multiple_of(2) { 45.0 } else { -45.0 },
            0.0,
            out,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plate::flat::rect;

    #[test]
    fn every_pattern_fills_the_share_it_says() {
        let c = rect([0.0, 0.0], [120.0, 120.0]);
        for (name, ..) in PATTERNS {
            for share in [0.1, 0.25] {
                let n = 60;
                let total: f64 = (0..n)
                    .map(|i| {
                        let mut out = Vec::new();
                        sparse(
                            &c,
                            name,
                            share,
                            i,
                            i as f64 * 0.21,
                            Kind::Infill,
                            0.45,
                            0.45,
                            &mut out,
                        );
                        out.iter().map(|p| long(&p.pts)).sum::<f64>()
                    })
                    .sum();
                let got = total * 0.45 / (n as f64 * 120.0 * 120.0);
                // Joining line ends along the wall adds a little.
                assert!(
                    got > share * 0.95 && got < share * 1.2,
                    "{name} {share}: {got}"
                );
            }
        }
    }

    #[test]
    fn the_gyroid_lies_on_its_surface() {
        for z in 0..40 {
            let z = z as f64 * 0.27;
            for l in gyroid([0.0, 0.0], [30.0, 30.0], 8.0, z) {
                for w in l.windows(2) {
                    let k = TAU / 8.0;
                    let ([x, y], z) = ([w[0][0] * k, w[0][1] * k], z * k);
                    let f = x.sin() * y.cos() + y.sin() * z.cos() + z.sin() * x.cos();
                    assert!(f.abs() < 1e-6, "{f} at {z}");
                    // No jump from one wave to the next.
                    assert!(dist(w[0], w[1]) < 4.0, "{w:?}");
                }
            }
        }
    }
}
