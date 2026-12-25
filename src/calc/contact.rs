//! A pair of spur gears and a coil spring.
use super::{Answer, In, Sum, num, pick, stuff};
use std::f64::consts::PI;

// ---------------------------------------------------------------- gears

pub const GEARS: Sum = Sum {
    id: "gears",
    title: "Gear pair",
    about: "Whether the teeth of two spur gears hold, and how the pair fits together.",
    fields: &[
        num("module", "Module", "mm", 2.0, 0.1, 50.0),
        num("teeth1", "Teeth of the small gear", "", 18.0, 12.0, 400.0),
        num("teeth2", "Teeth of the large gear", "", 36.0, 12.0, 400.0),
        num("face", "Width of the teeth", "mm", 15.0, 0.1, 1000.0),
        num("torque", "Torque on the small gear", "N m", 5.0, 0.0, 1e7),
        num("rpm", "Speed of the small gear", "rpm", 1000.0, 0.0, 1e6),
        stuff("material1", "Small gear", "1018 steel"),
        stuff("material2", "Large gear", "1018 steel"),
        pick(
            "made",
            "How the teeth are made",
            "cut",
            &[
                ("cast", "Cast or printed"),
                ("cut", "Milled"),
                ("hobbed", "Hobbed or shaped"),
                ("ground", "Shaved or ground"),
            ],
        ),
    ],
    formulas: &[
        "Push on the teeth Wt = 2 T / (m z)",
        "Bending at the root = Kv Wt / (b m Y)",
        "Pressure where they touch = Cp √(Kv Wt / (b cos 20°) (1/r1 + 1/r2)), r = d sin 20° / 2",
        "Kv = (6.1 + V)/6.1 for milled teeth, V in m/s",
    ],
    sources: &[
        "Shigley, section 14-1, The Lewis Bending Equation, and Table 14-2",
        "Shigley, section 14-2, Surface Durability",
    ],
    run: gears,
};

/// Teeth and Lewis form factor Y, 20 degree full depth teeth.
const LEWIS: [(f64, f64); 27] = [
    (12.0, 0.245),
    (13.0, 0.261),
    (14.0, 0.277),
    (15.0, 0.290),
    (16.0, 0.296),
    (17.0, 0.303),
    (18.0, 0.309),
    (19.0, 0.314),
    (20.0, 0.322),
    (21.0, 0.328),
    (22.0, 0.331),
    (24.0, 0.337),
    (26.0, 0.346),
    (28.0, 0.353),
    (30.0, 0.359),
    (34.0, 0.371),
    (38.0, 0.384),
    (43.0, 0.397),
    (50.0, 0.409),
    (60.0, 0.422),
    (75.0, 0.435),
    (100.0, 0.447),
    (150.0, 0.460),
    (300.0, 0.472),
    (400.0, 0.480),
    (1e9, 0.485),
    (2e9, 0.485),
];
pub(super) fn lewis(teeth: f64) -> f64 {
    let k = LEWIS.partition_point(|l| l.0 < teeth).clamp(1, 26);
    let (a, b) = (LEWIS[k - 1], LEWIS[k]);
    a.1 + (teeth - a.0).max(0.0) / (b.0 - a.0) * (b.1 - a.1)
}

fn gears(a: &In) -> Result<Answer, String> {
    let (m1, m2) = (a.solid("material1")?, a.solid("material2")?);
    let (z1, z2) = (a.n("teeth1"), a.n("teeth2"));
    if z1.fract() != 0.0 || z2.fract() != 0.0 {
        return Err("Teeth come in whole numbers.".into());
    }
    let (m, face) = (a.n("module"), a.n("face"));
    let (d1, d2) = (m * z1, m * z2);
    let push = 2000.0 * a.n("torque") / d1;
    let speed = PI * d1 * a.n("rpm") / 60_000.0;
    let kv = match a.w("made") {
        "cast" => (3.05 + speed) / 3.05,
        "cut" => (6.1 + speed) / 6.1,
        "hobbed" => (3.56 + speed.sqrt()) / 3.56,
        _ => ((5.56 + speed.sqrt()) / 5.56).sqrt(),
    };
    let mut r = Answer::default();
    let root = |z: f64| kv * push / (face * m * lewis(z));
    let (s1, s2) = (root(z1), root(z2));
    if push > 0.0 {
        r.safety(
            "safety1",
            "Safety of the small gear's teeth",
            m1.yield_mpa / s1,
        );
        r.safety(
            "safety2",
            "Safety of the large gear's teeth",
            m2.yield_mpa / s2,
        );
    }
    r.put("stress1", "Bending in the small gear's teeth", "MPa", s1);
    r.put("stress2", "Bending in the large gear's teeth", "MPa", s2);
    let angle = 20f64.to_radians();
    match (m1.poisson, m2.poisson) {
        (Some(v1), Some(v2)) => {
            let soft = |v: f64, e: f64| (1.0 - v * v) / (e * 1000.0);
            let cp = (1.0 / (PI * (soft(v1, m1.e_gpa) + soft(v2, m2.e_gpa)))).sqrt();
            let round = 2.0 / (d1 * angle.sin()) + 2.0 / (d2 * angle.sin());
            let touch = cp * (kv * push / (face * angle.cos()) * round).sqrt();
            r.put("contact", "Pressure where they touch", "MPa", touch);
        }
        _ => r.hold(
            "contact",
            "Pressure where they touch",
            "MPa",
            "the library has no Poisson's ratio for one of them",
        ),
    }
    r.put("push", "Push on the teeth", "N", push);
    r.put("speed", "Speed of the teeth", "m/s", speed);
    r.put(
        "centres",
        "Distance between the shafts",
        "mm",
        (d1 + d2) / 2.0,
    );
    r.put("ratio", "Ratio", "", z2 / z1);
    // How many teeth touch at once, on average.
    let reach = |d: f64| ((d / 2.0 + m).powi(2) - (d / 2.0 * angle.cos()).powi(2)).sqrt();
    let on = (reach(d1) + reach(d2) - (d1 + d2) / 2.0 * angle.sin()) / (PI * m * angle.cos());
    r.judge(
        "overlap",
        "Teeth in touch at once",
        "",
        on,
        if on < 1.2 { "warn" } else { "good" },
    );
    if z1.min(z2) < 17.0 {
        r.note("Under 17 teeth the roots are cut away as they are made, which weakens them.");
    }
    if face < 9.0 * m || face > 14.0 * m {
        r.note("Teeth are usually 9 to 14 modules wide. Wider ones do not touch along all of it.");
    }
    r.note("Safety is against yield at the root, for one tooth taking all the load. Wear is not judged: hold the touching pressure against the figure for your steel's hardness.");
    r.note(
        "Good for sizing. For a drive that must last, use the full ISO 6336 or AGMA 2001 method.",
    );
    Ok(r)
}

// ---------------------------------------------------------------- spring

pub const SPRING: Sum = Sum {
    id: "spring",
    title: "Compression spring",
    about: "How stiff a coil spring is, and whether it can be pushed flat.",
    fields: &[
        num("wire", "Wire", "mm", 1.0, 0.1, 12.0),
        num("coil", "Coil, outside", "mm", 10.0, 0.5, 500.0),
        num("turns", "Turns, all of them", "", 10.0, 2.5, 200.0),
        num("free", "Length with no load", "mm", 30.0, 0.5, 5000.0),
        num("load", "Load", "N", 10.0, 0.0, 1e6),
        pick(
            "ends",
            "Ends",
            "ground",
            &[
                ("ground", "Closed and ground flat"),
                ("closed", "Closed"),
                ("plain", "Plain"),
            ],
        ),
        pick(
            "metal",
            "Wire material",
            "music",
            &[
                ("music", "Music wire, ASTM A228"),
                ("hard", "Hard-drawn, ASTM A227"),
                ("tempered", "Oil-tempered, ASTM A229"),
                ("vanadium", "Chrome-vanadium, ASTM A232"),
                ("stainless", "302 stainless, ASTM A313"),
            ],
        ),
    ],
    formulas: &[
        "Rate k = d⁴ G / (8 D³ Na)",
        "Stress = KB 8 F D / (π d³), KB = (4C + 2)/(4C − 3), C = D/d",
        "Wire strength Su = A / d^m, and the share of it that may be used in shear",
        "It stays straight while L0 < 2.63 D / α, with α = 0.5 between flat plates",
    ],
    sources: &["Shigley, sections 10-1 to 10-6, Tables 10-1, 10-4, 10-5 and 10-6"],
    run: spring,
};

fn spring(a: &In) -> Result<Answer, String> {
    let (d, outside, turns, free) = (a.n("wire"), a.n("coil"), a.n("turns"), a.n("free"));
    let coil = outside - d;
    let c = coil / d;
    if c < 2.0 {
        return Err(
            "The coil is too tight for that wire: it should be at least 4 times as wide.".into(),
        );
    }
    // A (MPa mm^m), m, the share for shear, and the wires it was measured on.
    let (big, m, share, from, to) = match a.w("metal") {
        "music" => (2211.0, 0.145, 0.45, 0.10, 6.5),
        "hard" => (1783.0, 0.190, 0.45, 0.7, 12.7),
        "tempered" => (1855.0, 0.187, 0.50, 0.5, 12.7),
        "vanadium" => (2005.0, 0.168, 0.50, 0.8, 11.1),
        _ if d <= 2.5 => (1867.0, 0.146, 0.35, 0.3, 2.5),
        _ if d <= 5.0 => (2065.0, 0.263, 0.35, 2.5, 5.0),
        _ => (2911.0, 0.478, 0.35, 5.0, 10.0),
    };
    let by = |l: [f64; 4]| {
        l[match d {
            d if d < 0.8 => 0,
            d if d <= 1.6 => 1,
            d if d <= 3.0 => 2,
            _ => 3,
        }]
    };
    let g = match a.w("metal") {
        "music" => by([82.7, 81.7, 81.0, 80.0]),
        "hard" => by([80.7, 80.0, 79.3, 78.6]),
        "stainless" => 69.0,
        _ => 77.2,
    } * 1000.0;
    let (active, solid) = match a.w("ends") {
        "ground" => (turns - 2.0, turns * d),
        "closed" => (turns - 2.0, (turns + 1.0) * d),
        _ => (turns, (turns + 1.0) * d),
    };
    if active < 0.5 {
        return Err("Two of the turns are its ends, so it needs more than that.".into());
    }
    if free <= solid {
        return Err(format!(
            "It is {} mm long with its turns pushed together, so it must be longer than that with no load.",
            crate::script::short(solid)
        ));
    }
    let rate = d.powi(4) * g / (8.0 * coil.powi(3) * active);
    let kb = (4.0 * c + 2.0) / (4.0 * c - 3.0);
    let stress = |f: f64| kb * 8.0 * f * coil / (PI * d.powi(3));
    let load = a.n("load");
    let mut r = Answer::default();
    r.put("rate", "Rate", "N/mm", rate);
    let flat = rate * (free - solid);
    if load > flat {
        let why = format!(
            "it is pushed flat at {} N already",
            crate::simulate::few(flat)
        );
        r.hold("press", "It gives", "mm", why);
    } else {
        r.put("press", "It gives", "mm", load / rate);
    }
    r.put(
        "stress",
        "Stress in the wire",
        "MPa",
        stress(load.min(flat)),
    );
    r.put("flat", "Load that pushes it flat", "N", flat);
    r.put("solid", "Length pushed flat", "mm", solid);
    if d < from || d > to {
        let why = format!("the strength of this wire is only known from {from} to {to} mm");
        r.hold("safety", "Safety at this load", "", why.clone());
        r.hold("safety_flat", "Safety pushed flat", "", why);
    } else {
        let most = share * big / d.powf(m);
        r.put("strength", "Shear it can take", "MPa", most);
        if load > 0.0 {
            r.safety(
                "safety",
                "Safety at this load",
                most / stress(load.min(flat)),
            );
        }
        r.safety("safety_flat", "Safety pushed flat", most / stress(flat));
    }
    if !(4.0..=12.0).contains(&c) {
        r.note("The coil is usually 4 to 12 times as wide as the wire. Tighter is hard to wind, wider tangles.");
    }
    if free > 2.63 * coil / 0.5 {
        r.note("It is long enough to fold sideways. Run it over a rod or in a tube.");
    }
    if !(3.0..=15.0).contains(&active) {
        r.note("Springs usually have 3 to 15 turns that work.");
    }
    r.note("For a steady load. One that comes and goes a great many times breaks sooner.");
    Ok(r)
}
