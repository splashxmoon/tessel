//! Areas as fine outlines, for what is on a layer and what a file draws. The
//! shapes themselves and the gaps between them are the shared ones in check.
use super::super::P;
use super::super::check::Shape;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;

pub fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}
/// Turned left by degrees; quarter turns come out exact.
pub fn turned(p: P, deg: f64) -> P {
    let d = deg.rem_euclid(360.0);
    let (s, c) = match d {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        _ => d.to_radians().sin_cos(),
    };
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}
/// The smallest box round the points: its low and high corner.
pub fn bounds<'a>(l: impl IntoIterator<Item = &'a P>) -> Option<(P, P)> {
    l.into_iter().fold(None, |b, p| {
        let (lo, hi) = b.unwrap_or((*p, *p));
        Some((
            [lo[0].min(p[0]), lo[1].min(p[1])],
            [hi[0].max(p[0]), hi[1].max(p[1])],
        ))
    })
}

/// How many straight sides stand for a circle: at most a micrometre off.
pub fn sides(r: f64) -> usize {
    let n = std::f64::consts::PI / (1.0 - (0.001 / r.max(0.002)).min(0.5)).acos();
    (n / 4.0).ceil().clamp(4.0, 64.0) as usize * 4
}

/// Everything within `r` of a line, going round to the left.
fn capsule(a: P, b: P, r: f64) -> Vec<P> {
    let n = sides(r);
    let d = sub(b, a);
    let from = if len(d) > 0.0 {
        d[1].atan2(d[0]).to_degrees() - 90.0
    } else {
        0.0
    };
    let half = |c: P, from: f64| {
        (0..=n / 2)
            .map(move |i| add(c, turned([r, 0.0], from + 360.0 * i as f64 / n as f64)))
            .collect::<Vec<P>>()
    };
    let mut l = half(b, from);
    l.extend(half(a, from + 180.0));
    l.dedup_by(|a, b| len(sub(*a, *b)) < 1e-9);
    if l.len() > 1 && len(sub(l[0], l[l.len() - 1])) < 1e-9 {
        l.pop();
    }
    l
}

/// The outlines a path of some width covers; they overlap at the corners.
pub fn stroke(path: &[P], width: f64) -> Vec<Vec<P>> {
    match path {
        [] => vec![],
        [a] => vec![capsule(*a, *a, width / 2.0)],
        l => (l.windows(2))
            .map(|w| capsule(w[0], w[1], width / 2.0))
            .collect(),
    }
}

/// The outlines a shape covers together, finer than `Shape::outline`.
pub fn outlines(s: &Shape) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    if s.core.len() > 2 {
        out.push(s.core.clone());
    }
    if s.r > 0.0 {
        out.extend(s.sides().map(|(a, b)| capsule(a, b, s.r)));
    }
    out
}

/// What a pile of outlines covers together. Outlines to the left are full and
/// outlines to the right take away.
pub fn cover(l: impl IntoIterator<Item = Vec<P>>) -> CrossSection {
    CrossSection::from_polygons_fill(
        l.into_iter()
            .map(|l| l.iter().map(|p| Vec2::new(p[0], p[1])).collect())
            .collect(),
    )
}

pub fn loops(c: &CrossSection) -> Vec<Vec<P>> {
    c.to_polygons()
        .iter()
        .map(|l| l.iter().map(|p| [p.x, p.y]).collect())
        .collect()
}
