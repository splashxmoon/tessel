//! Engineering data: materials with their properties, and ISO 286 fits.
//!
//! Values are typical handbook figures (room temperature, as supplied). They
//! are for choosing and checking a design, not a substitute for the supplier's
//! data sheet.

/// A material a part can be made of.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub name: &'static str,
    /// Other names it is asked for by, lower case.
    pub also: &'static [&'static str],
    /// g/cm3.
    pub density: f64,
    /// Young's modulus, GPa.
    pub e_gpa: f64,
    /// Yield strength (0.2 % proof), MPa; for plastics the tensile strength.
    pub yield_mpa: f64,
    /// How it is usually made into parts.
    pub made: &'static str,
}

const fn m(
    name: &'static str,
    also: &'static [&'static str],
    density: f64,
    e_gpa: f64,
    yield_mpa: f64,
    made: &'static str,
) -> Material {
    Material {
        name,
        also,
        density,
        e_gpa,
        yield_mpa,
        made,
    }
}

pub const MATERIALS: &[Material] = &[
    m(
        "6061-T6 aluminium",
        &["6061", "6061-t6", "aluminium", "aluminum", "al"],
        2.70,
        68.9,
        276.0,
        "CNC machining, sheet, extrusion",
    ),
    m(
        "7075-T6 aluminium",
        &["7075", "7075-t6"],
        2.81,
        71.7,
        503.0,
        "CNC machining",
    ),
    m(
        "5052-H32 aluminium",
        &["5052", "5052-h32"],
        2.68,
        70.3,
        193.0,
        "sheet metal",
    ),
    m(
        "304 stainless steel",
        &["304", "stainless", "ss304", "a2"],
        8.00,
        193.0,
        215.0,
        "CNC machining, sheet",
    ),
    m(
        "316 stainless steel",
        &["316", "ss316", "a4"],
        8.00,
        193.0,
        205.0,
        "CNC machining, sheet",
    ),
    m(
        "1018 steel",
        &["1018", "mild steel", "steel", "s235"],
        7.87,
        205.0,
        370.0,
        "CNC machining, sheet, welding",
    ),
    m(
        "4140 steel",
        &["4140", "42crmo4"],
        7.85,
        205.0,
        655.0,
        "CNC machining, heat treated",
    ),
    m(
        "Grey cast iron",
        &["cast iron", "gg25"],
        7.20,
        110.0,
        250.0,
        "casting",
    ),
    m(
        "C360 brass",
        &["brass", "c360"],
        8.50,
        97.0,
        310.0,
        "CNC turning",
    ),
    m(
        "Ti-6Al-4V titanium",
        &["titanium", "ti64", "ti-6al-4v"],
        4.43,
        114.0,
        880.0,
        "CNC machining, metal printing",
    ),
    m(
        "POM (Delrin)",
        &["pom", "delrin", "acetal"],
        1.41,
        3.1,
        65.0,
        "CNC machining, injection moulding",
    ),
    m(
        "Nylon PA6",
        &["pa6", "nylon"],
        1.14,
        2.8,
        70.0,
        "injection moulding, CNC machining",
    ),
    m(
        "Nylon PA12",
        &["pa12", "sls nylon"],
        1.01,
        1.7,
        48.0,
        "SLS / MJF printing",
    ),
    m(
        "Polycarbonate",
        &["pc"],
        1.20,
        2.4,
        62.0,
        "injection moulding",
    ),
    m(
        "ABS",
        &["abs"],
        1.05,
        2.2,
        40.0,
        "injection moulding, FDM printing",
    ),
    m(
        "PEEK",
        &["peek"],
        1.30,
        3.6,
        95.0,
        "CNC machining, injection moulding",
    ),
    m("PLA", &["pla"], 1.24, 3.5, 50.0, "FDM printing"),
    m("PETG", &["petg"], 1.27, 2.1, 50.0, "FDM printing"),
    m("ASA", &["asa"], 1.07, 2.0, 40.0, "FDM printing"),
];

/// The material asked for by any of its names.
pub fn material(name: &str) -> Option<&'static Material> {
    let n = name.trim().to_lowercase();
    MATERIALS
        .iter()
        .find(|m| m.name.to_lowercase() == n || m.also.contains(&n.as_str()))
}

// ---------------------------------------------------------------- ISO 286

/// Upper ends of the ISO 286 size ranges, mm.
const SIZES: [f64; 13] = [
    3.0, 6.0, 10.0, 18.0, 30.0, 50.0, 80.0, 120.0, 180.0, 250.0, 315.0, 400.0, 500.0,
];

/// Standard tolerance grades IT5 to IT11, µm, per size range.
const IT: [[f64; 13]; 7] = [
    [4., 5., 6., 8., 9., 11., 13., 15., 18., 20., 23., 25., 27.],
    [6., 8., 9., 11., 13., 16., 19., 22., 25., 29., 32., 36., 40.],
    [
        10., 12., 15., 18., 21., 25., 30., 35., 40., 46., 52., 57., 63.,
    ],
    [
        14., 18., 22., 27., 33., 39., 46., 54., 63., 72., 81., 89., 97.,
    ],
    [
        25., 30., 36., 43., 52., 62., 74., 87., 100., 115., 130., 140., 155.,
    ],
    [
        40., 48., 58., 70., 84., 100., 120., 140., 160., 185., 210., 230., 250.,
    ],
    [
        60., 75., 90., 110., 130., 160., 190., 220., 250., 290., 320., 360., 400.,
    ],
];

/// Shaft fundamental deviations, µm: the upper one (es) for d to h, the lower
/// one (ei) for k to p.
const SHAFT: [(char, [f64; 13]); 9] = [
    (
        'd',
        [
            -20., -30., -40., -50., -65., -80., -100., -120., -145., -170., -190., -210., -230.,
        ],
    ),
    (
        'e',
        [
            -14., -20., -25., -32., -40., -50., -60., -72., -85., -100., -110., -125., -135.,
        ],
    ),
    (
        'f',
        [
            -6., -10., -13., -16., -20., -25., -30., -36., -43., -50., -56., -62., -68.,
        ],
    ),
    (
        'g',
        [
            -2., -4., -5., -6., -7., -9., -10., -12., -14., -15., -17., -18., -20.,
        ],
    ),
    ('h', [0.; 13]),
    ('k', [0., 1., 1., 1., 2., 2., 2., 3., 3., 4., 4., 4., 5.]),
    (
        'm',
        [2., 4., 6., 7., 8., 9., 11., 13., 15., 17., 20., 21., 23.],
    ),
    (
        'n',
        [
            4., 8., 10., 12., 15., 17., 20., 23., 27., 31., 34., 37., 40.,
        ],
    ),
    (
        'p',
        [
            6., 12., 15., 18., 22., 26., 32., 37., 43., 50., 56., 62., 68.,
        ],
    ),
];

/// The limits of a tolerance zone such as "H7" (a hole) or "g6" (a shaft) on
/// a nominal size: (lowest, highest) deviation in mm.
pub fn zone(z: &str, size: f64) -> Result<(f64, f64), String> {
    let bad = || {
        format!(
            "\"{z}\" is not a tolerance zone Tessel knows: holes D E F G H JS with grades 5 to 11 (H7), shafts d e f g h js k m n p (g6)"
        )
    };
    if !(size > 0.0 && size <= 500.0) {
        return Err(format!(
            "ISO 286 fits here cover sizes up to 500 mm, not {size}"
        ));
    }
    let at = SIZES.iter().position(|&s| size <= s).unwrap_or(12);
    let split = z.find(|c: char| c.is_ascii_digit()).ok_or_else(bad)?;
    let (letters, grade) = z.split_at(split);
    let grade: usize = grade.parse().map_err(|_| bad())?;
    if !(5..=11).contains(&grade) {
        return Err(bad());
    }
    let it = IT[grade - 5][at];
    let hole = letters
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase());
    let um = match letters.to_lowercase().as_str() {
        "js" => (-it / 2.0, it / 2.0),
        l if l.len() == 1 => {
            let c = l.chars().next().unwrap_or(' ');
            let (_, dev) = SHAFT.iter().find(|(k, _)| *k == c).ok_or_else(bad)?;
            let d = dev[at];
            let k_out = c == 'k' && !(4..=7).contains(&grade);
            let shaft = if c <= 'h' {
                (d - it, d)
            } else if k_out {
                (0.0, it)
            } else {
                (d, d + it)
            };
            if hole {
                // Holes mirror shafts: only D to H are the simple rule.
                if c > 'h' {
                    return Err(bad());
                }
                (-shaft.1, -shaft.0)
            } else {
                shaft
            }
        }
        _ => return Err(bad()),
    };
    Ok((um.0 / 1000.0, um.1 / 1000.0))
}

/// A fit such as "H7/g6" on a nominal diameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// Smallest and largest hole, mm.
    pub hole: (f64, f64),
    /// Smallest and largest shaft, mm.
    pub shaft: (f64, f64),
    /// Least and most clearance, mm; below zero it is interference.
    pub clearance: (f64, f64),
}

impl Fit {
    pub fn kind(&self) -> &'static str {
        if self.clearance.0 >= 0.0 {
            "clearance"
        } else if self.clearance.1 <= 0.0 {
            "interference"
        } else {
            "transition"
        }
    }
}

pub fn fit(spec: &str, size: f64) -> Result<Fit, String> {
    let (h, s) = spec
        .split_once('/')
        .ok_or_else(|| format!("a fit is written hole/shaft, such as \"H7/g6\", not \"{spec}\""))?;
    let (hl, hh) = zone(h.trim(), size)?;
    let (sl, sh) = zone(s.trim(), size)?;
    if !h.trim().starts_with(|c: char| c.is_ascii_uppercase())
        || !s.trim().starts_with(|c: char| c.is_ascii_lowercase())
    {
        return Err(format!(
            "in \"{spec}\" the hole comes first in capitals and the shaft second in small letters, as in \"H7/g6\""
        ));
    }
    Ok(Fit {
        hole: (size + hl, size + hh),
        shaft: (size + sl, size + sh),
        clearance: (hl - sh, hh - sl),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn fits_match_the_iso_tables() {
        // 25 mm H7/g6: hole +0 / +21 µm, shaft -7 / -20 µm.
        let f = fit("H7/g6", 25.0).unwrap();
        near(f.hole.0, 25.0);
        near(f.hole.1, 25.021);
        near(f.shaft.0, 24.980);
        near(f.shaft.1, 24.993);
        near(f.clearance.0, 0.007);
        near(f.clearance.1, 0.041);
        assert_eq!(f.kind(), "clearance");
        // 10 mm H7/p6 presses: shaft +15 / +24 µm against a hole of +0 / +15.
        let p = fit("H7/p6", 10.0).unwrap();
        near(p.shaft.0, 10.015);
        near(p.shaft.1, 10.024);
        assert_eq!(p.kind(), "interference");
        assert_eq!(fit("H7/k6", 40.0).unwrap().kind(), "transition");
        assert_eq!(zone("js6", 20.0).unwrap(), (-0.0065, 0.0065));
        assert!(
            fit("H7g6", 10.0).is_err() && fit("H7/g6", 600.0).is_err() && zone("x7", 10.0).is_err()
        );
    }

    #[test]
    fn materials_are_found_by_any_name() {
        assert_eq!(material("6061").unwrap().name, "6061-T6 aluminium");
        assert_eq!(material("Aluminum").unwrap().density, 2.70);
        assert_eq!(material("delrin").unwrap().name, "POM (Delrin)");
        assert!(material("unobtainium").is_none());
    }
}
