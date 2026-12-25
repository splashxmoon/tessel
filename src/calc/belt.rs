//! A belt between two pulleys.
use super::{Answer, In, Sum, maybe, num, pick};
use std::f64::consts::PI;

pub const BELT: Sum = Sum {
    id: "belt",
    title: "Belt",
    about: "How long a belt is, and how tight it must be not to slip.",
    fields: &[
        pick(
            "kind",
            "Belt",
            "v",
            &[
                ("v", "V-belt"),
                ("flat", "Flat belt"),
                ("toothed", "Toothed belt"),
            ],
        ),
        num("small", "Pulley that drives", "mm", 60.0, 2.0, 5000.0),
        num("large", "Pulley that is driven", "mm", 120.0, 2.0, 5000.0),
        num(
            "centres",
            "Distance between the shafts",
            "mm",
            250.0,
            2.0,
            1e5,
        ),
        num(
            "rpm",
            "Speed of the driving pulley",
            "rpm",
            1500.0,
            0.1,
            1e5,
        ),
        num("watts", "Power", "W", 500.0, 0.0, 1e7),
        num("service", "Allowance for shocks", "", 1.2, 1.0, 3.0)
            .hint("1 for a fan, 1.2 for light shocks, 1.5 or more for a crusher."),
        num("friction", "Friction", "", 0.3, 0.05, 1.5).when("kind", &["v", "flat"]),
        num(
            "groove",
            "Groove, both sides together",
            "°",
            38.0,
            20.0,
            60.0,
        )
        .when("kind", &["v"]),
        num("mass", "Weight of a metre of belt", "g", 100.0, 0.0, 1e5)
            .hint("On the maker's sheet. It only matters above some 10 m/s."),
        maybe(
            "tight",
            "Most the belt may be pulled",
            "N",
            0.1,
            1e7,
            "On the maker's sheet. With it, the friction this drive needs is worked out too.",
        ),
    ],
    formulas: &[
        "Length = √(4 C² − (D − d)²) + (D θD + d θd) / 2",
        "Wrap θ = π ∓ 2 asin((D − d) / (2 C))",
        "Pull that drives F1 − F2 = 2 T / d",
        "Just before it slips (F1 − Fc) / (F2 − Fc) = e^(f θ), and in a groove f / sin(β / 2)",
        "Pull from its own speed Fc = m V²",
    ],
    sources: &["Shigley, sections 17-1 and 17-2, Flat and Round Belt Drives"],
    run: belt,
};

fn belt(a: &In) -> Result<Answer, String> {
    let (d1, d2, c) = (a.n("small"), a.n("large"), a.n("centres"));
    if c <= (d1 + d2) / 2.0 {
        return Err("The pulleys run into each other: put the shafts further apart.".into());
    }
    let lean = ((d2 - d1) / (2.0 * c)).asin();
    let (on1, on2) = (PI - 2.0 * lean, PI + 2.0 * lean);
    let long = (4.0 * c * c - (d2 - d1).powi(2)).sqrt() + (d2 * on2 + d1 * on1) / 2.0;
    let speed = PI * d1 * a.n("rpm") / 60_000.0;
    let torque = a.n("watts") * a.n("service") / (2.0 * PI * a.n("rpm") / 60.0);
    let pull = 2000.0 * torque / d1;
    let own = a.n("mass") / 1000.0 * speed * speed;
    let mut r = Answer::default();
    r.put("length", "Length of the belt", "mm", long);
    r.put("ratio", "Ratio", "", d2 / d1);
    r.put("speed", "Speed of the belt", "m/s", speed);
    let wrap = on1.min(on2);
    r.judge(
        "wrap",
        "Wrap on the smaller pulley",
        "°",
        wrap.to_degrees(),
        if wrap < 2.0 * PI / 3.0 {
            "warn"
        } else {
            "good"
        },
    );
    r.put("torque", "Torque it must carry", "N m", torque);
    r.put("pull", "Pull that drives", "N", pull);
    r.put("own", "Pull from its own speed", "N", own);
    if a.w("kind") == "toothed" {
        let why = "a toothed belt does not hold by friction. The maker's sheet gives its tension";
        r.hold("tight_side", "Pull in the tight side", "N", why);
        r.hold("start", "Tension to set it to, at least", "N", why);
    } else {
        let f = if a.w("kind") == "v" {
            a.n("friction") / (a.n("groove").to_radians() / 2.0).sin()
        } else {
            a.n("friction")
        };
        let grip = (f * wrap).exp();
        let slack = pull / (grip - 1.0);
        r.put(
            "tight_side",
            "Pull in the tight side",
            "N",
            slack + pull + own,
        );
        r.put("loose_side", "Pull in the loose side", "N", slack + own);
        r.put(
            "start",
            "Tension to set it to, at least",
            "N",
            slack + pull / 2.0,
        );
        // Both sides pull the shaft across, each at its own lean.
        r.put(
            "shaft",
            "Pull on the shaft, standing still",
            "N",
            2.0 * (slack + pull / 2.0) * lean.cos(),
        );
        if let Some(most) = a.maybe("tight") {
            let loose = most - pull;
            if loose <= own {
                let why = "that pull is too little for this power: the loose side would go slack";
                r.hold("friction_needed", "Friction it needs", "", why);
            } else {
                let need = ((most - own) / (loose - own)).ln() / wrap;
                r.judge(
                    "friction_needed",
                    "Friction it needs",
                    "",
                    need,
                    if need > f { "bad" } else { "good" },
                );
                r.put(
                    "start_most",
                    "Tension to set it to, at that pull",
                    "N",
                    (most + loose) / 2.0 - own,
                );
            }
        }
    }
    if speed > 30.0 {
        r.note("Over 30 m/s most belts need balanced pulleys and the maker's word.");
    }
    r.note("How long the belt lasts, and whether it is strong enough, are on the maker's sheet.");
    Ok(r)
}
