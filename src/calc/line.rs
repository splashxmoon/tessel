//! What a fast signal meets on a board: the impedance of a track over a
//! plane or between two, on its own or as one of a pair.
use super::{Answer, In, Sum, maybe, num, pick};
use std::f64::consts::PI;

/// Of empty space, Ω.
const SPACE: f64 = 376.730;
/// Light, mm/ps.
const LIGHT: f64 = 0.299_792;

pub const IMPEDANCE: Sum = Sum {
    id: "impedance",
    title: "Track impedance",
    about: "The impedance of a track or a pair of tracks for fast signals.",
    fields: &[
        pick(
            "kind",
            "Track",
            "microstrip",
            &[
                ("microstrip", "One, outside over a plane"),
                ("stripline", "One, inside between two planes"),
                ("pair", "A pair, outside over a plane"),
                ("inner pair", "A pair, inside between two planes"),
            ],
        ),
        num("width", "Width", "mm", 0.3, 0.02, 50.0),
        num("gap", "Gap in the pair", "mm", 0.2, 0.02, 50.0).when("kind", &["pair", "inner pair"]),
        num(
            "height",
            "Board between track and plane",
            "mm",
            0.2,
            0.02,
            10.0,
        )
        .when("kind", &["microstrip", "pair"]),
        num("between", "Board between the planes", "mm", 0.5, 0.04, 20.0)
            .when("kind", &["stripline", "inner pair"])
            .hint("The track lies in the middle."),
        num("copper", "Copper thickness", "mm", 0.035, 0.0, 0.2),
        num("er", "Dielectric constant", "", 4.3, 1.0, 20.0)
            .hint("FR-4 is 3.9 to 4.7. Ask the shop for that of its own stack."),
        maybe(
            "ohms",
            "Wanted",
            "Ω",
            5.0,
            300.0,
            "Given, the width for it is worked out too. Usual: 50, and 90 or 100 for a pair.",
        ),
    ],
    formulas: &[
        "Outside: Z = Z01(u) / √εe, u = width / height, with εe and Z01 after Hammerstad and Jensen",
        "Outside, a pair: Z = 2 Zodd after Kirschning and Jansen, without the part for high frequencies",
        "Inside: Z = 30/√εr ln{1 + 4/(π m) [8/(π m) + √((8/(π m))² + 6.27)]}, m from width and thickness",
        "Inside, a pair: Zodd = 30π/√εr K(k′)/K(k), k = tanh(π w/2b) coth(π (w+s)/2b), corrected for thickness",
    ],
    sources: &[
        "Hammerstad and Jensen, IEEE MTT-S Digest, 1980",
        "Kirschning and Jansen, IEEE Trans. MTT-32, 1984",
        "Wheeler, IEEE Trans. MTT-26, 1978",
        "Cohn, IRE Trans. MTT-3, 1955",
    ],
    run: impedance,
};

/// Dimensions in any one unit.
#[derive(Clone, Copy)]
pub(super) struct Line {
    pub width: f64,
    pub gap: f64,
    /// To the plane outside, from plane to plane inside.
    pub height: f64,
    pub thick: f64,
    pub er: f64,
}

/// A thin strip over a plane with nothing round it, u = width / height.
fn bare(u: f64) -> f64 {
    let f = 6.0 + (2.0 * PI - 6.0) * (-(30.666 / u).powf(0.7528)).exp();
    SPACE / (2.0 * PI) * (f / u + (1.0 + 4.0 / (u * u)).sqrt()).ln()
}
fn spread(u: f64) -> f64 {
    let v = u.powi(4);
    1.0 + ((v + (u / 52.0).powi(2)) / (v + 0.432)).ln() / 49.0
        + (1.0 + (u / 18.1).powi(3)).ln() / 18.7
}
fn slow(er: f64) -> f64 {
    0.564 * ((er - 0.9) / (er + 3.0)).powf(0.053)
}
/// The share of the board in what the field sees: the effective constant.
fn felt(u: f64, er: f64) -> f64 {
    (er + 1.0) / 2.0 + (er - 1.0) / 2.0 * (1.0 + 10.0 / u).powf(-spread(u) * slow(er))
}
/// How much wider a strip of thickness `t` acts, all in heights.
fn wider(u: f64, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    let coth = 1.0 / (6.517 * u).sqrt().tanh();
    t / PI * (1.0 + 4.0 * std::f64::consts::E / (t * coth * coth)).ln()
}
/// Impedance and effective constant of one track over a plane.
pub(super) fn microstrip(l: Line) -> (f64, f64) {
    let (u, t) = (l.width / l.height, l.thick / l.height);
    let air = wider(u, t);
    let here = u + air * (1.0 + 1.0 / (l.er - 1.0).max(0.0).sqrt().cosh()) / 2.0;
    let e = felt(here, l.er);
    let z = bare(here) / e.sqrt();
    (z, e * (bare(u + air) / bare(here)).powi(2))
}
/// The odd and the even impedance of two alike over a plane, and the
/// effective constant of the odd one. Copper with some thickness acts as a
/// thin strip that is wider, by more where the two are opposite, since the
/// sides that face each other add their own.
pub(super) fn pair(l: Line) -> (f64, f64, f64) {
    let (u, g, t) = (l.width / l.height, l.gap / l.height, l.thick / l.height);
    if t <= 0.0 {
        return thin_pair(u, g, l.er);
    }
    let one = wider(u, t) * (1.0 + 1.0 / (l.er - 1.0).max(0.0).sqrt().cosh()) / 2.0;
    let side = 2.0 * t / (g * l.er);
    let even = one * (1.0 - 0.5 * (-0.69 * one / side).exp());
    let (odd, _, e) = thin_pair(u + even + side, g, l.er);
    (odd, thin_pair(u + even, g, l.er).1, e)
}
fn thin_pair(u: f64, g: f64, er: f64) -> (f64, f64, f64) {
    let e = felt(u, er);
    let z = bare(u) / e.sqrt();
    let v = u * (20.0 + g * g) / (10.0 + g * g) + g * (-g).exp();
    let e_even = (er + 1.0) / 2.0 + (er - 1.0) / 2.0 * (1.0 + 10.0 / v).powf(-spread(v) * slow(er));
    let a = 0.7287 * (e - (er + 1.0) / 2.0) * (1.0 - (-0.179 * u).exp());
    let b = 0.747 * er / (0.15 + er);
    let c = b - (b - 0.207) * (-0.414 * u).exp();
    let d = 0.593 + 0.694 * (-0.562 * u).exp();
    let e_odd = ((er + 1.0) / 2.0 + a - e) * (-c * g.powf(d)).exp() + e;

    let q1 = 0.8695 * u.powf(0.194);
    let q2 = 1.0 + 0.7519 * g + 0.189 * g.powf(2.31);
    let q3 = 0.1975
        + (16.6 + (8.4 / g).powi(6)).powf(-0.387)
        + (g.powi(10) / (1.0 + (g / 3.4).powi(10))).ln() / 241.0;
    let far = (-g).exp();
    let q4 = 2.0 * q1 / (q2 * (far * u.powf(q3) + (2.0 - far) * u.powf(-q3)));
    let q5 = 1.794 + 1.14 * (1.0 + 0.638 / (g + 0.517 * g.powf(2.43))).ln();
    let q6 = 0.2305
        + (g.powi(10) / (1.0 + (g / 5.8).powi(10))).ln() / 281.3
        + (1.0 + 0.598 * g.powf(1.154)).ln() / 5.1;
    let q7 = (10.0 + 190.0 * g * g) / (1.0 + 82.3 * g.powi(3));
    let q8 = (-6.5 - 0.95 * g.ln() - (g / 0.15).powi(5)).exp();
    let q9 = q7.ln() * (q8 + 1.0 / 16.5);
    let q10 = q4 - q5 / q2 * (u.ln() * q6 * u.powf(-q9)).exp();
    let of = |e_mode: f64, q: f64| z * (e / e_mode).sqrt() / (1.0 - z / SPACE * e.sqrt() * q);
    (of(e_odd, q10), of(e_even, q4), e_odd)
}

/// One track in the middle between two planes.
pub(super) fn stripline(l: Line) -> f64 {
    let x = l.thick / l.height;
    let m = l.width / (l.height - l.thick)
        + if x > 0.0 {
            let n = 2.0 / (1.0 + 2.0 / 3.0 * x / (1.0 - x));
            let s = (x / (2.0 - x)).powi(2) + (0.0796 * x / (l.width / l.height + 1.1 * x)).powf(n);
            x / (PI * (1.0 - x)) * (1.0 - 0.5 * s.ln())
        } else {
            0.0
        };
    let p = 8.0 / (PI * m);
    30.0 / l.er.sqrt() * (1.0 + p / 2.0 * (p + (p * p + 6.27).sqrt())).ln()
}
/// K(k') / K(k), by the arithmetic and geometric mean.
fn turns(k: f64) -> f64 {
    let agm = |mut a: f64, mut b: f64| {
        for _ in 0..40 {
            (a, b) = ((a + b) / 2.0, (a * b).sqrt());
        }
        a
    };
    // K(k) = π / (2 agm(1, k')), so the two swap places.
    agm(1.0, (1.0 - k * k).sqrt()) / agm(1.0, k)
}
/// The odd and the even impedance of two alike between two planes.
pub(super) fn inner_pair(l: Line) -> (f64, f64) {
    let own = (PI * l.width / (2.0 * l.height)).tanh();
    let both = (PI * (l.width + l.gap) / (2.0 * l.height)).tanh();
    let thin = |k: f64| 30.0 * PI / l.er.sqrt() * turns(k);
    let (odd, even) = (thin(own / both), thin(own * both));
    let x = l.thick / l.height;
    if x <= 0.0 {
        return (odd, even);
    }
    // Cohn: the thin pair's difference from a single one, grown as the field
    // at the edges grows with thickness.
    let edge = |x: f64| {
        let o = 1.0 / (1.0 - x);
        let near = if x > 0.0 {
            (o - 1.0) * (o * o - 1.0).ln()
        } else {
            0.0
        };
        2.0 * o * (o + 1.0).ln() - near
    };
    let grown = edge(x) / edge(0.0);
    let (one, flat) = (stripline(l), stripline(Line { thick: 0.0, ..l }));
    let of = |z: f64| 1.0 / (1.0 / one + grown * (1.0 / z - 1.0 / flat));
    (of(odd), of(even))
}

fn impedance(a: &In) -> Result<Answer, String> {
    let kind = a.w("kind");
    let inside = matches!(kind, "stripline" | "inner pair");
    let two = matches!(kind, "pair" | "inner pair");
    let l = Line {
        width: a.n("width"),
        gap: a.n("gap"),
        height: a.n(if inside { "between" } else { "height" }),
        thick: a.n("copper"),
        er: a.n("er"),
    };
    if inside && l.thick > 0.25 * l.height {
        return Err("The copper takes up more than a quarter of the room between the planes, which the formula does not cover.".into());
    }
    let u = l.width / l.height;
    if !(0.05..=20.0).contains(&u) {
        return Err(format!(
            "The width is {} times the height; the formulas go from 0.05 to 20.",
            crate::script::short(u)
        ));
    }
    let g = l.gap / l.height;
    if two && !(0.1..=10.0).contains(&g) {
        return Err(format!(
            "The gap is {} times the height; the formulas go from 0.1 to 10. Further apart, they are two single tracks.",
            crate::script::short(g)
        ));
    }
    let of = |l: Line| match kind {
        "microstrip" => microstrip(l).0,
        "stripline" => stripline(l),
        "pair" => 2.0 * pair(l).0,
        _ => 2.0 * inner_pair(l).0,
    };
    let z = of(l);
    let mut r = Answer::default();
    let want = a.maybe("ohms");
    let level = want.map_or("", |w| {
        // Shops promise ten percent, so a design that is out by five is late.
        let out = (z / w - 1.0).abs();
        if out > 0.1 {
            "bad"
        } else if out > 0.05 {
            "warn"
        } else {
            "good"
        }
    });
    let label = if two {
        "Impedance of the pair"
    } else {
        "Impedance"
    };
    r.judge("impedance", label, "Ω", z, level);
    if let Some(w) = want {
        // Wider is always less.
        let wide = |x: f64| Line {
            width: x * l.height,
            ..l
        };
        let (mut lo, mut hi) = (0.05f64, 20.0f64);
        if of(wide(lo)) < w || of(wide(hi)) > w {
            r.hold(
                "wanted",
                "Width for what is wanted",
                "mm",
                "no width within the formulas gives it. Change the height or the gap",
            );
        } else {
            for _ in 0..60 {
                let mid = (lo * hi).sqrt();
                if of(wide(mid)) > w {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            r.put("wanted", "Width for what is wanted", "mm", lo * l.height);
        }
    }
    let e = match kind {
        "microstrip" => microstrip(l).1,
        "pair" => pair(l).2,
        _ => l.er,
    };
    if two {
        let (odd, even) = if inside {
            inner_pair(l)
        } else {
            let p = pair(l);
            (p.0, p.1)
        };
        r.put("odd", "Each, with the other opposite", "Ω", odd);
        r.put("common", "Both together", "Ω", even / 2.0);
    }
    r.put("felt", "Effective dielectric constant", "", e);
    r.put("delay", "Delay", "ps/mm", e.sqrt() / LIGHT);
    if two && inside && l.gap < 5.0 * l.thick {
        r.note("The gap is less than five times the copper's thickness. The correction for thickness is not made for that and reads up to a few percent high.");
    }
    if !inside {
        r.note("Without solder mask, which lowers it by 1 to 3 Ω, and more for a pair.");
    }
    r.note("Within about 2 % of the true field for the sizes given, and 3 % for a pair in thick copper with a narrow gap. The board is not: its dielectric constant, heights and etched widths vary, so shops promise 10 %. For less, have the shop work it out for its own stack.");
    r.note("The planes are taken to go on without a gap well past the track, and the track is taken to have straight sides. Losses are not counted.");
    Ok(r)
}
