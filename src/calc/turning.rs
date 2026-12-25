//! Things that turn: a shaft, and the bearing it runs in.
use super::{Answer, In, Sum, maybe, num, pick, stuff};
use std::f64::consts::PI;

// ---------------------------------------------------------------- shaft

pub const SHAFT: Sum = Sum {
    id: "shaft",
    title: "Shaft",
    about: "Whether a turning shaft lasts under a steady torque and a bending push.",
    fields: &[
        num(
            "diameter",
            "Diameter at the weak spot",
            "mm",
            20.0,
            0.5,
            1000.0,
        ),
        num("moment", "Bending moment there", "N m", 20.0, 0.0, 1e7)
            .hint("The push times its distance to the bearing."),
        num("torque", "Torque", "N m", 20.0, 0.0, 1e7),
        stuff("material", "Material", "4140 steel"),
        num("kf", "Stress raiser in bending", "", 1.7, 1.0, 6.0).hint(
            "1 for a plain bar, 1.7 for a rounded step, 2.7 for a sharp one, 2.1 for a keyway.",
        ),
        num("kfs", "Stress raiser in twisting", "", 1.5, 1.0, 6.0).hint(
            "1 for a plain bar, 1.5 for a rounded step, 2.2 for a sharp one, 3 for a keyway.",
        ),
        maybe(
            "endurance",
            "Endurance limit of the part",
            "MPa",
            1.0,
            2000.0,
            "Left out, it is worked out for machined steel at 99 % reliability.",
        ),
        num("length", "Length that twists", "mm", 100.0, 0.1, 1e5),
    ],
    formulas: &[
        "1/n = 16/(π d³) (2 Kf M / Se + √3 Kfs T / Su)",
        "Before it yields n = Sy / √((32 Kf M / (π d³))² + 3 (16 Kfs T / (π d³))²)",
        "Endurance Se = ka kb ke Su / 2, with ka = 4.51 Su^−0.265, kb = 1.24 d^−0.107 (over 51 mm 1.51 d^−0.157), ke = 0.814",
        "Twist = 32 T L / (π d⁴ G)",
    ],
    sources: &[
        "Shigley, section 7-4, Shaft Design for Stress (DE-Goodman)",
        "Shigley, section 6-9, Endurance Limit Modifying Factors",
    ],
    run: shaft,
};

fn shaft(a: &In) -> Result<Answer, String> {
    let m = a.solid("material")?;
    let (d, bend, twist) = (
        a.n("diameter"),
        a.n("moment") * 1000.0,
        a.n("torque") * 1000.0,
    );
    let (kf, kfs) = (a.n("kf"), a.n("kfs"));
    let mut r = Answer::default();
    let steel = m.name.to_lowercase().contains("steel") && !m.name.contains("stainless");
    let ultimate = m.ultimate_mpa;
    let endurance = a.maybe("endurance").or_else(|| {
        let su = ultimate.filter(|_| steel)?;
        // Marin's factors for a machined, turning, round steel bar.
        let size = if d <= 51.0 {
            1.24 * d.max(2.79).powf(-0.107)
        } else {
            1.51 * d.powf(-0.157)
        };
        Some(4.51 * su.powf(-0.265) * size * 0.814 * (0.5 * su).min(700.0))
    });
    match (endurance, ultimate) {
        (Some(se), Some(su)) => {
            let n =
                16.0 / (PI * d.powi(3)) * (2.0 * kf * bend / se + 3f64.sqrt() * kfs * twist / su);
            r.safety("fatigue", "Safety against fatigue", 1.0 / n);
            r.put("endurance", "Endurance limit used", "MPa", se);
        }
        _ => r.hold(
            "fatigue",
            "Safety against fatigue",
            "",
            format!(
                "the rule for the endurance limit is for steel only. Give the limit for {}",
                m.name
            ),
        ),
    }
    let s = 32.0 * kf * bend / (PI * d.powi(3));
    let t = 16.0 * kfs * twist / (PI * d.powi(3));
    let worked = (s * s + 3.0 * t * t).sqrt();
    r.safety("yields", "Safety before it yields", m.yield_mpa / worked);
    r.put("stress", "Highest stress", "MPa", worked);
    match m.poisson {
        Some(v) => {
            let g = m.e_gpa * 1000.0 / (2.0 * (1.0 + v));
            let turn = 32.0 * twist * a.n("length") / (PI * d.powi(4) * g);
            r.put("twist", "Twist", "°", turn.to_degrees());
        }
        None => r.hold(
            "twist",
            "Twist",
            "°",
            "the library has no Poisson's ratio for it",
        ),
    }
    if d > 254.0 {
        r.note("The size factor is only known up to 254 mm.");
    }
    r.note("The torque is taken as steady and the bending as turning with the shaft. A torque that comes and goes is worse.");
    r.note("How far it whirls or sags between its bearings is not checked.");
    Ok(r)
}

// ---------------------------------------------------------------- bearing

pub const BEARING: Sum = Sum {
    id: "bearing",
    title: "Bearing life",
    about: "How long a ball or roller bearing runs before one in ten has failed.",
    fields: &[
        pick(
            "kind",
            "Bearing",
            "ball",
            &[
                ("ball", "Deep groove ball bearing"),
                ("roller", "Cylindrical roller bearing"),
            ],
        ),
        num("c", "Dynamic rating C", "kN", 10.0, 0.01, 1e5).hint("On the maker's sheet."),
        num("c0", "Static rating C0", "kN", 5.0, 0.01, 1e5).hint("On the maker's sheet."),
        num("radial", "Load across the shaft", "N", 500.0, 0.0, 1e8),
        num("axial", "Load along the shaft", "N", 0.0, 0.0, 1e8).when("kind", &["ball"]),
        num("rpm", "Speed", "rpm", 1500.0, 0.01, 1e6),
        num("hours", "Hours it should last", "h", 10000.0, 1.0, 1e7),
        pick(
            "sure",
            "How sure",
            "90",
            &[
                ("90", "90 %, the usual"),
                ("95", "95 %"),
                ("96", "96 %"),
                ("97", "97 %"),
                ("98", "98 %"),
                ("99", "99 %"),
            ],
        ),
    ],
    formulas: &[
        "P = X Fr + Y Fa",
        "Life L10 = (C / P)^3 million turns, to the power 10/3 for rollers",
        "Rating needed C = P (60 n h / (a1 10⁶))^(1/3)",
        "Static safety s0 = C0 / P0, with P0 the larger of Fr and 0.6 Fr + 0.5 Fa",
    ],
    sources: &[
        "ISO 281, dynamic load ratings and rating life",
        "ISO 76, static load ratings",
        "Shigley, Table 11-1, factors for ball bearings",
    ],
    run: bearing,
};

/// Fa/C0, e and Y of a deep groove ball bearing; X is 0.56 past e.
const THRUST: [[f64; 3]; 12] = [
    [0.014, 0.19, 2.30],
    [0.021, 0.21, 2.15],
    [0.028, 0.22, 1.99],
    [0.042, 0.24, 1.85],
    [0.056, 0.26, 1.71],
    [0.070, 0.27, 1.63],
    [0.084, 0.28, 1.55],
    [0.110, 0.30, 1.45],
    [0.17, 0.34, 1.31],
    [0.28, 0.38, 1.15],
    [0.42, 0.42, 1.04],
    [0.56, 0.44, 1.00],
];

fn bearing(a: &In) -> Result<Answer, String> {
    let (c, c0) = (a.n("c") * 1000.0, a.n("c0") * 1000.0);
    let ball = a.w("kind") == "ball";
    let (fr, fa) = (a.n("radial"), if ball { a.n("axial") } else { 0.0 });
    if fr + fa <= 0.0 {
        return Err("Give the load on the bearing.".into());
    }
    let mut r = Answer::default();
    // In between the lines of the table; beyond its ends the last line.
    let at = (fa / c0).clamp(THRUST[0][0], THRUST[11][0]);
    let k = THRUST.partition_point(|t| t[0] < at).clamp(1, 11);
    let (p, q) = (THRUST[k - 1], THRUST[k]);
    let t = (at - p[0]) / (q[0] - p[0]);
    let (e, y) = (p[1] + t * (q[1] - p[1]), p[2] + t * (q[2] - p[2]));
    let load = if fa > e * fr {
        (0.56 * fr + y * fa).max(fr)
    } else {
        fr
    };
    let power = if ball { 3.0 } else { 10.0 / 3.0 };
    let a1 = match a.w("sure") {
        "95" => 0.64,
        "96" => 0.55,
        "97" => 0.47,
        "98" => 0.37,
        "99" => 0.25,
        _ => 1.0,
    };
    let turns = a1 * (c / load).powf(power);
    let hours = turns * 1e6 / (60.0 * a.n("rpm"));
    let want = a.n("hours");
    if load > 0.5 * c {
        let why =
            "the load is more than half the rating C, where the rule for life no longer holds";
        r.hold("life", "Life", "h", why);
        r.hold("turns", "Life in turns", "million", why);
    } else {
        let level = if hours < want { "bad" } else { "good" };
        r.judge("life", "Life", "h", hours, level);
        r.put("turns", "Life in turns", "million", turns);
    }
    let need = load * (60.0 * a.n("rpm") * want / (a1 * 1e6)).powf(1.0 / power);
    r.put(
        "needed",
        "Rating C needed for those hours",
        "kN",
        need / 1000.0,
    );
    r.put("load", "Load it counts as", "N", load);
    r.safety("static", "Static safety", c0 / fr.max(0.6 * fr + 0.5 * fa));
    if fa > 0.5 * c0 {
        r.note("The load along the shaft is over half of C0, which is more than makers allow.");
    }
    r.note("With clean oil and good alignment. Dirt, poor grease or a bent shaft shorten it, often by a lot.");
    Ok(r)
}
