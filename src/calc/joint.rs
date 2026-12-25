//! Things that hold: a beam, a bolted joint and a press fit.
use super::{Answer, In, Sum, num, pick, stuff};
use crate::engineering;
use std::f64::consts::PI;

// ---------------------------------------------------------------- beam

pub const BEAM: Sum = Sum {
    id: "beam",
    title: "Beam",
    about: "How far a straight bar bends and how hard it is worked.",
    fields: &[
        pick(
            "held",
            "Held and pushed",
            "cantilever",
            &[
                ("cantilever", "Held at one end, pushed at the other"),
                ("cantilever spread", "Held at one end, load spread evenly"),
                ("supported", "Resting on both ends, pushed in the middle"),
                (
                    "supported spread",
                    "Resting on both ends, load spread evenly",
                ),
                ("fixed", "Held firmly at both ends, pushed in the middle"),
                (
                    "fixed spread",
                    "Held firmly at both ends, load spread evenly",
                ),
            ],
        ),
        num("load", "Load, all of it", "N", 100.0, 0.0, 1e8),
        num("length", "Length", "mm", 200.0, 0.1, 1e5),
        pick(
            "section",
            "Section",
            "rectangle",
            &[
                ("rectangle", "Rectangle"),
                ("round", "Round bar"),
                ("tube", "Round tube"),
            ],
        ),
        num("width", "Width", "mm", 20.0, 0.01, 1e4).when("section", &["rectangle"]),
        num("height", "Height, along the load", "mm", 10.0, 0.01, 1e4)
            .when("section", &["rectangle"]),
        num("diameter", "Diameter", "mm", 20.0, 0.01, 1e4).when("section", &["round", "tube"]),
        num("wall", "Wall", "mm", 2.0, 0.01, 1e4).when("section", &["tube"]),
        stuff("material", "Material", "6061-T6 aluminium"),
    ],
    formulas: &[
        "Stress = M c / I",
        "Bend = k F L³ / (E I), with k = 1/3, 1/8, 1/48, 5/384, 1/192 or 1/384",
        "Largest moment M = F L, F L / 2, F L / 4, F L / 8, F L / 8 or F L / 12",
    ],
    sources: &["Shigley, Table A-9, Shear, Moment, and Deflection of Beams"],
    run: beam,
};

fn beam(a: &In) -> Result<Answer, String> {
    let m = a.solid("material")?;
    let (f, l) = (a.n("load"), a.n("length"));
    let (i, c, area) = match a.w("section") {
        "rectangle" => {
            let (b, h) = (a.n("width"), a.n("height"));
            (b * h.powi(3) / 12.0, h / 2.0, b * h)
        }
        w => {
            let d = a.n("diameter");
            let hole = if w == "tube" {
                d - 2.0 * a.n("wall")
            } else {
                0.0
            };
            if hole < 0.0 {
                return Err("The wall is thicker than half the tube.".into());
            }
            (
                PI / 64.0 * (d.powi(4) - hole.powi(4)),
                d / 2.0,
                PI / 4.0 * (d * d - hole * hole),
            )
        }
    };
    let (km, kd) = match a.w("held") {
        "cantilever" => (1.0, 1.0 / 3.0),
        "cantilever spread" => (0.5, 1.0 / 8.0),
        "supported" => (0.25, 1.0 / 48.0),
        "supported spread" => (0.125, 5.0 / 384.0),
        "fixed" => (0.125, 1.0 / 192.0),
        _ => (1.0 / 12.0, 1.0 / 384.0),
    };
    let moment = km * f * l;
    let stress = moment * c / i;
    let bend = kd * f * l.powi(3) / (m.e_gpa * 1000.0 * i);
    let mut r = Answer::default();
    // Past this the bar is a curve, and the straight-line formula is off.
    if bend > 0.1 * l {
        let why =
            "it would bend by more than a tenth of its length, where the formula no longer holds";
        r.hold("bend", "Bend", "mm", why);
        r.hold("stress", "Highest stress", "MPa", why);
        r.hold("safety", "Safety factor", "", why);
    } else {
        r.put("bend", "Bend", "mm", bend);
        r.put("stress", "Highest stress", "MPa", stress);
        r.safety("safety", "Safety factor", m.yield_mpa / stress);
    }
    r.put("moment", "Largest moment", "N m", moment / 1000.0);
    r.put("inertia", "Second moment of area", "mm⁴", i);
    r.put(
        "weight",
        "Weight of the bar",
        "g",
        area * l / 1000.0 * m.density,
    );
    if l < 10.0 * 2.0 * c {
        r.note("It is short for its height, and short bars also shear, so it bends more than this. Check it in the Stress tab.");
    }
    if a.w("section") == "tube" && a.n("wall") < 0.05 * a.n("diameter") {
        r.note("A wall this thin can buckle before the metal gives.");
    }
    r.note("Its own weight is not in the load. Holes, notches and welds are not in the stress.");
    Ok(r)
}

// ---------------------------------------------------------------- bolted joint

/// Size, diameter and coarse pitch, mm: ISO 724 and ISO 262.
pub(super) const COARSE: [(&str, f64, f64); 11] = [
    ("M3", 3.0, 0.5),
    ("M4", 4.0, 0.7),
    ("M5", 5.0, 0.8),
    ("M6", 6.0, 1.0),
    ("M8", 8.0, 1.25),
    ("M10", 10.0, 1.5),
    ("M12", 12.0, 1.75),
    ("M14", 14.0, 2.0),
    ("M16", 16.0, 2.0),
    ("M20", 20.0, 2.5),
    ("M24", 24.0, 3.0),
];

pub const BOLT: Sum = Sum {
    id: "bolt",
    title: "Bolted joint",
    about: "How tight to do up a bolt, and what it then holds without opening.",
    fields: &[
        pick(
            "size",
            "Bolt",
            "M6",
            &[
                ("M3", "M3"),
                ("M4", "M4"),
                ("M5", "M5"),
                ("M6", "M6"),
                ("M8", "M8"),
                ("M10", "M10"),
                ("M12", "M12"),
                ("M14", "M14"),
                ("M16", "M16"),
                ("M20", "M20"),
                ("M24", "M24"),
            ],
        ),
        pick(
            "class",
            "Strength class",
            "8.8",
            &[
                ("4.6", "4.6"),
                ("5.8", "5.8"),
                ("8.8", "8.8"),
                ("10.9", "10.9"),
                ("12.9", "12.9"),
            ],
        ),
        num("grip", "Thickness it clamps", "mm", 20.0, 0.5, 500.0),
        stuff("material", "Clamped material", "6061-T6 aluminium"),
        num("load", "Pull on each bolt", "N", 1000.0, 0.0, 1e7),
        num(
            "share",
            "Preload, share of proof load",
            "%",
            75.0,
            5.0,
            90.0,
        )
        .hint("75 % is usual for a joint that is taken apart again."),
        num("k", "Torque coefficient", "", 0.2, 0.05, 0.5)
            .hint("0.2 dry, 0.15 oiled. It moves the preload by a quarter either way."),
    ],
    formulas: &[
        "Stress area At = π/4 (d − 0.9382 p)²",
        "Bolt kb = Ad At E / (Ad lt + At ld)",
        "Parts km = 0.5774 π E d / (2 ln(5 (0.5774 l + 0.5 d) / (0.5774 l + 2.5 d)))",
        "Share of the load the bolt takes C = kb / (kb + km)",
        "Torque T = K Fi d",
        "Before it yields n = (Sp At − Fi) / (C P), before it opens n = Fi / (P (1 − C))",
    ],
    sources: &[
        "Shigley, sections 8-3 to 8-9",
        "ISO 898-1, proof strength of bolts",
        "ISO 724, coarse threads",
    ],
    run: bolt,
};

/// Bolt and joint stiffness, N/mm. The threaded length is the standard one,
/// and the bolt the shortest whole 5 mm that takes a nut.
pub(super) fn stiffness(d: f64, at: f64, grip: f64, e_bolt: f64, e_parts: f64) -> (f64, f64) {
    let long = ((grip + 0.8 * d) / 5.0).ceil() * 5.0;
    let thread = match long {
        l if l <= 125.0 => 2.0 * d + 6.0,
        l if l <= 200.0 => 2.0 * d + 12.0,
        _ => 2.0 * d + 25.0,
    };
    let ld = (long - thread).clamp(0.0, grip);
    bolt_stiffness(d, at, ld, grip - ld, e_bolt, e_parts)
}
pub(super) fn bolt_stiffness(
    d: f64,
    at: f64,
    plain: f64,
    thread: f64,
    e_bolt: f64,
    e_parts: f64,
) -> (f64, f64) {
    let ad = PI / 4.0 * d * d;
    let kb = ad * at * e_bolt / (ad * thread + at * plain);
    let l = 0.5774 * (plain + thread);
    let km = 0.5774 * PI * e_parts * d / (2.0 * (5.0 * (l + 0.5 * d) / (l + 2.5 * d)).ln());
    (kb, km)
}

fn bolt(a: &In) -> Result<Answer, String> {
    let m = a.solid("material")?;
    let &(_, d, p) = COARSE
        .iter()
        .find(|c| c.0 == a.w("size"))
        .ok_or("That bolt is not in the list.")?;
    let at = PI / 4.0 * (d - 0.9382 * p).powi(2);
    let proof = match a.w("class") {
        "4.6" => 225.0,
        "5.8" => 380.0,
        "8.8" if d > 16.0 => 600.0,
        "8.8" => 580.0,
        "10.9" => 830.0,
        _ => 970.0,
    };
    let (kb, km) = stiffness(d, at, a.n("grip"), 205_000.0, m.e_gpa * 1000.0);
    let c = kb / (kb + km);
    let most = proof * at;
    let fi = a.n("share") / 100.0 * most;
    let pull = a.n("load");
    let mut r = Answer::default();
    r.put("torque", "Tighten to", "N m", a.n("k") * fi * d / 1000.0);
    r.put("preload", "Preload", "N", fi);
    if pull > 0.0 {
        r.safety(
            "opens",
            "Safety before the joint opens",
            fi / (pull * (1.0 - c)),
        );
        r.safety(
            "yields",
            "Safety before the bolt yields",
            (most - fi) / (c * pull),
        );
    }
    r.put("bolt_load", "Load in the bolt", "N", fi + c * pull);
    r.put("share", "Share of the pull the bolt feels", "%", c * 100.0);
    r.put("area", "Stress area", "mm²", at);
    r.put("proof", "Proof load", "N", most);
    // Under the head: the bearing face is about 1.5 d across, round a hole.
    let under = PI / 4.0 * ((1.5 * d).powi(2) - (1.1 * d).powi(2));
    let press = (fi + c * pull) / under;
    r.judge(
        "pressure",
        "Pressure under the head",
        "MPa",
        press,
        if press > m.yield_mpa { "bad" } else { "" },
    );
    if press > m.yield_mpa {
        r.note(format!(
            "The head would sink into the {}. Use a washer, a flanged head or less preload.",
            m.name
        ));
    }
    if m.kind == "filament" || m.kind == "plastic" {
        r.note("Plastic creeps under a bolt, so the preload fades. Clamp through a metal sleeve or insert if it must stay tight.");
    }
    r.note("For a steady pull along the bolt. A load that comes and goes, or slides the parts sideways, is not checked.");
    Ok(r)
}

// ---------------------------------------------------------------- press fit

pub const PRESS: Sum = Sum {
    id: "press",
    title: "Press fit",
    about: "What a shaft pressed into a hub holds, and whether the hub bursts.",
    fields: &[
        num("diameter", "Shaft diameter", "mm", 20.0, 0.5, 500.0),
        num("hub", "Hub outside diameter", "mm", 40.0, 0.6, 5000.0),
        num("bore", "Hole through the shaft", "mm", 0.0, 0.0, 499.0),
        num("length", "Length of the seat", "mm", 20.0, 0.1, 5000.0),
        pick(
            "fit",
            "Fit",
            "H7/p6",
            &[
                ("H7/p6", "H7/p6, light press"),
                ("H7/n6", "H7/n6, tight locating"),
                ("own", "My own interference"),
            ],
        ),
        num(
            "tight_min",
            "Least interference, on the diameter",
            "mm",
            0.01,
            0.0,
            5.0,
        )
        .when("fit", &["own"]),
        num(
            "tight_max",
            "Most interference, on the diameter",
            "mm",
            0.03,
            0.0,
            5.0,
        )
        .when("fit", &["own"]),
        stuff("shaft_material", "Shaft", "1018 steel"),
        stuff("hub_material", "Hub", "6061-T6 aluminium"),
        num("friction", "Friction", "", 0.12, 0.01, 0.8),
    ],
    formulas: &[
        "p = δ / (d (((D² + d²)/(D² − d²) + νh)/Eh + ((d² + b²)/(d² − b²) − νs)/Es))",
        "Hub at the bore: hoop = p (D² + d²)/(D² − d²), across = −p",
        "Holds along the axis F = μ p π d L, and torque T = F d / 2",
    ],
    sources: &[
        "Shigley, section 3-16, Press and Shrink Fits (Lamé)",
        "ISO 286-2, limits of the fits",
    ],
    run: press,
};

/// Pressure in MPa of a press fit: interference on the diameter `tight`.
pub(super) fn pressure(tight: f64, [b, d, o]: [f64; 3], shaft: [f64; 2], hub: [f64; 2]) -> f64 {
    let ring = |out: f64, inn: f64| (out * out + inn * inn) / (out * out - inn * inn);
    tight / (d * ((ring(o, d) + hub[1]) / hub[0] + (ring(d, b) - shaft[1]) / shaft[0]))
}

fn press(a: &In) -> Result<Answer, String> {
    let (shaft, hub) = (a.solid("shaft_material")?, a.solid("hub_material")?);
    let (d, o, b, l) = (a.n("diameter"), a.n("hub"), a.n("bore"), a.n("length"));
    if o <= d || b >= d {
        return Err(
            "The hub must be wider than the shaft, and the hole in the shaft narrower.".into(),
        );
    }
    let (least, most) = match a.w("fit") {
        "own" => (a.n("tight_min"), a.n("tight_max")),
        f => {
            let f = engineering::fit(f, d)?;
            (-f.clearance.1, -f.clearance.0)
        }
    };
    if least > most {
        return Err("The least interference is larger than the most.".into());
    }
    let mut r = Answer::default();
    r.put("tight_least", "Least interference", "mm", least);
    r.put("tight_most", "Most interference", "mm", most);
    let stiff = |m: &engineering::Material| [m.e_gpa * 1000.0, m.poisson.unwrap_or(0.33)];
    let at = |t: f64| pressure(t, [b, d, o], stiff(shaft), stiff(hub));
    if least <= 0.0 {
        let why = "at the loose end of this fit nothing is pressed";
        r.hold("torque", "Torque it holds at least", "N m", why);
        r.hold("push", "Push along the shaft it holds at least", "N", why);
    } else {
        let push = a.n("friction") * at(least) * PI * d * l;
        r.put(
            "torque",
            "Torque it holds at least",
            "N m",
            push * d / 2000.0,
        );
        r.put("push", "Push along the shaft it holds at least", "N", push);
    }
    let p = at(most);
    let hoop = p * (o * o + d * d) / (o * o - d * d);
    // Von Mises of the hoop pull and the pressure across it.
    let worked = (hoop * hoop + hoop * p + p * p).sqrt();
    r.put("pressure", "Pressure at the tight end", "MPa", p);
    r.put("hoop", "Pull round the hub", "MPa", hoop);
    let s = hub.yield_mpa / worked;
    r.safety("safety", "Safety of the hub", s);
    if s < 1.0 {
        r.note("The hub gives way at the tight end, so the figures for that end are too high.");
    }
    if let Some(x) = hub.heat.expansion.filter(|_| most > 0.0) {
        // Room to slip on: as much again as a loose fit, a thousandth of d.
        r.put(
            "warm",
            "Warm the hub by, to slip it on",
            "°C",
            (most + d / 1000.0) / (d * x),
        );
    }
    if hub.kind == "filament" || hub.kind == "plastic" {
        r.note("Plastic relaxes, so a press fit in it lets go with time. Take these figures for the first day only.");
    }
    r.note("Rough surfaces flatten as they are pressed and take away some of the interference.");
    Ok(r)
}
