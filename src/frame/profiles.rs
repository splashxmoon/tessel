//! Standard bars: the outline you see on the end of one, and what a metre of
//! it weighs.
//!
//! Sizes and weights as published, read on 24 December 2026:
//! - IPE, HEA, UPE: ArcelorMittal "Sections and merchant bars",
//!   sections.arcelormittal.com
//! - equal and unequal angles, EN 10056-1: steel.ie data sheets,
//!   eicac.co.uk/steel-rsa-dimensions
//! - square, rectangular and round hollow sections, EN 10219-2: steel.ie data
//!   sheets, eurocodeapplied.com/design/en1993
//! - T-slot bars: Bosch Rexroth, "Basic mechanic elements" MGE 14.0. Each maker
//!   has slots of its own.
use crate::mesh::facets;
use crate::script::short;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;
use serde::Serialize;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Square,
    Rect,
    Round,
    Angle,
    Channel,
    Beam,
    Slot,
    Flat,
    Rod,
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub family: Family,
    /// Seen from the end of the bar, y up, the middle of its box at 0, 0.
    pub outline: CrossSection,
    pub w: f64,
    pub h: f64,
    /// As published; worked out from the outline for sizes in no table.
    pub kg_m: f64,
    /// It is a size its standard lists.
    pub listed: bool,
}

const STEEL: f64 = 7.85e-3;
const ALUMINIUM: f64 = 2.7e-3;

/// Height, width, web, flange, root radius, kg/m.
type Beam = (&'static str, [f64; 6]);
const IPE: [Beam; 9] = [
    ("80", [80.0, 46.0, 3.8, 5.2, 5.0, 6.0]),
    ("100", [100.0, 55.0, 4.1, 5.7, 7.0, 8.1]),
    ("120", [120.0, 64.0, 4.4, 6.3, 7.0, 10.4]),
    ("140", [140.0, 73.0, 4.7, 6.9, 7.0, 12.9]),
    ("160", [160.0, 82.0, 5.0, 7.4, 9.0, 15.8]),
    ("180", [180.0, 91.0, 5.3, 8.0, 9.0, 18.8]),
    ("200", [200.0, 100.0, 5.6, 8.5, 12.0, 22.4]),
    ("240", [240.0, 120.0, 6.2, 9.8, 15.0, 30.7]),
    ("300", [300.0, 150.0, 7.1, 10.7, 15.0, 42.2]),
];
const HEA: [Beam; 5] = [
    ("100", [96.0, 100.0, 5.0, 8.0, 12.0, 16.7]),
    ("120", [114.0, 120.0, 5.0, 8.0, 12.0, 19.9]),
    ("140", [133.0, 140.0, 5.5, 8.5, 12.0, 24.7]),
    ("160", [152.0, 160.0, 6.0, 9.0, 15.0, 30.4]),
    ("200", [190.0, 200.0, 6.5, 10.0, 18.0, 42.3]),
];
const UPE: [Beam; 7] = [
    ("80", [80.0, 50.0, 4.0, 7.0, 10.0, 7.9]),
    ("100", [100.0, 55.0, 4.5, 7.5, 10.0, 9.8]),
    ("120", [120.0, 60.0, 5.0, 8.0, 12.0, 12.1]),
    ("140", [140.0, 65.0, 5.0, 9.0, 12.0, 14.5]),
    ("160", [160.0, 70.0, 5.5, 9.5, 12.0, 17.0]),
    ("180", [180.0, 75.0, 5.5, 10.5, 12.0, 19.7]),
    ("200", [200.0, 80.0, 6.0, 11.0, 13.0, 22.8]),
];
/// Long leg, short leg, thickness, root radius, toe radius, kg/m.
const ANGLES: [[f64; 6]; 11] = [
    [20.0, 20.0, 3.0, 3.5, 1.75, 0.88],
    [25.0, 25.0, 3.0, 3.5, 1.75, 1.12],
    [30.0, 30.0, 3.0, 5.0, 2.5, 1.36],
    [40.0, 40.0, 4.0, 6.0, 3.0, 2.42],
    [50.0, 50.0, 5.0, 7.0, 3.5, 3.77],
    [60.0, 60.0, 6.0, 8.0, 4.0, 5.42],
    [80.0, 80.0, 8.0, 10.0, 5.0, 9.63],
    [100.0, 100.0, 10.0, 12.0, 6.0, 15.0],
    [60.0, 40.0, 5.0, 6.0, 3.0, 3.76],
    [80.0, 60.0, 7.0, 8.0, 4.0, 7.36],
    [100.0, 50.0, 8.0, 8.0, 4.0, 8.97],
];
/// Height, width, wall, kg/m.
const HOLLOW: [[f64; 4]; 13] = [
    [20.0, 20.0, 2.0, 1.05],
    [25.0, 25.0, 2.0, 1.36],
    [30.0, 30.0, 2.0, 1.68],
    [40.0, 40.0, 3.0, 3.30],
    [50.0, 50.0, 3.0, 4.25],
    [60.0, 60.0, 4.0, 6.71],
    [80.0, 80.0, 4.0, 9.22],
    [100.0, 100.0, 5.0, 14.4],
    [40.0, 20.0, 2.0, 1.68],
    [50.0, 30.0, 3.0, 3.30],
    [60.0, 40.0, 3.0, 4.25],
    [80.0, 40.0, 3.0, 5.19],
    [100.0, 50.0, 4.0, 8.59],
];
/// Diameter, wall, kg/m.
const ROUND: [[f64; 3]; 6] = [
    [21.3, 2.6, 1.20],
    [26.9, 2.6, 1.56],
    [33.7, 3.2, 2.41],
    [42.4, 3.2, 3.09],
    [48.3, 3.2, 3.56],
    [60.3, 3.2, 4.51],
];
/// Height, width, slot opening, slot depth, lip, inner width of the slot, core
/// bore, corner radius, kg/m.
const SLOTS: [[f64; 9]; 4] = [
    [20.0, 20.0, 6.0, 5.5, 1.5, 12.0, 5.5, 1.5, 0.4],
    [30.0, 30.0, 8.0, 9.0, 2.2, 16.5, 7.3, 2.0, 0.9],
    [40.0, 40.0, 10.0, 12.5, 6.0, 20.1, 10.0, 3.0, 1.5],
    [80.0, 40.0, 10.0, 12.5, 6.0, 20.1, 10.0, 3.0, 2.7],
];

/// Every size in the tables, for a list to choose from: name, kg/m.
pub fn all() -> Vec<(String, Family, f64)> {
    let mut l = Vec::new();
    for h in HOLLOW {
        let (n, f) = if h[0] == h[1] {
            ("SHS", Family::Square)
        } else {
            ("RHS", Family::Rect)
        };
        l.push((sized(n, &h[..3]), f, h[3]));
    }
    for r in ROUND {
        l.push((sized("CHS", &r[..2]), Family::Round, r[2]));
    }
    for a in ANGLES {
        l.push((sized("L", &a[..3]), Family::Angle, a[5]));
    }
    for (n, t, f) in [
        ("UPE", &UPE[..], Family::Channel),
        ("IPE", &IPE[..], Family::Beam),
        ("HEA", &HEA[..], Family::Beam),
    ] {
        l.extend(t.iter().map(|b| (format!("{n} {}", b.0), f, b.1[5])));
    }
    for s in SLOTS {
        l.push((sized("T-slot", &s[..2]), Family::Slot, s[8]));
    }
    l
}
fn sized(n: &str, l: &[f64]) -> String {
    let l: Vec<String> = l.iter().map(|v| short(*v)).collect();
    format!("{n} {}", l.join("x"))
}

/// An outline from corners, each rounded by its own radius.
fn path(l: &[[f64; 3]]) -> CrossSection {
    let n = l.len();
    let mut out = Vec::new();
    for i in 0..n {
        let ([ax, ay, _], [x, y, r], [bx, by, _]) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
        if r <= 0.0 {
            out.push(Vec2::new(x, y));
            continue;
        }
        let way = |x1: f64, y1: f64| {
            let s = (x1 - x).hypot(y1 - y);
            [(x1 - x) / s, (y1 - y) / s]
        };
        let (a, b) = (way(ax, ay), way(bx, by));
        // All corners here are square.
        let c = [x + (a[0] + b[0]) * r, y + (a[1] + b[1]) * r];
        let steps = (facets(r) / 4).max(2);
        for k in 0..=steps {
            let (s, e) = (PI / 2.0 * k as f64 / steps as f64).sin_cos();
            out.push(Vec2::new(
                c[0] - b[0] * r * e - a[0] * r * s,
                c[1] - b[1] * r * e - a[1] * r * s,
            ));
        }
    }
    CrossSection::new(vec![out])
}
fn block(w: f64, h: f64, r: f64) -> CrossSection {
    let (x, y) = (w / 2.0, h / 2.0);
    path(&[[-x, -y, r], [x, -y, r], [x, y, r], [-x, y, r]])
}
fn round(d: f64) -> CrossSection {
    CrossSection::circle(d / 2.0, facets(d / 2.0))
}

fn hollow(w: f64, h: f64, t: f64) -> CrossSection {
    // Cold formed, EN 10219-2: the outside corner is 2 to 3 walls round.
    let r = t * match t {
        t if t <= 6.0 => 2.0,
        t if t <= 10.0 => 2.5,
        _ => 3.0,
    };
    let r = r.min(w.min(h) / 2.0 - 1e-3);
    block(w, h, r).difference(&block(w - 2.0 * t, h - 2.0 * t, (r - t).max(0.0)))
}
fn beam([h, b, tw, tf, r, _]: [f64; 6]) -> CrossSection {
    let (x, y, w, i) = (b / 2.0, h / 2.0, tw / 2.0, h / 2.0 - tf);
    path(&[
        [-x, -y, 0.0],
        [x, -y, 0.0],
        [x, -i, 0.0],
        [w, -i, r],
        [w, i, r],
        [x, i, 0.0],
        [x, y, 0.0],
        [-x, y, 0.0],
        [-x, i, 0.0],
        [-w, i, r],
        [-w, -i, r],
        [-x, -i, 0.0],
    ])
}
fn channel([h, b, tw, tf, r, _]: [f64; 6]) -> CrossSection {
    let (x, y, i) = (b / 2.0, h / 2.0, h / 2.0 - tf);
    path(&[
        [-x, -y, 0.0],
        [x, -y, 0.0],
        [x, -i, 0.0],
        [-x + tw, -i, r],
        [-x + tw, i, r],
        [x, i, 0.0],
        [x, y, 0.0],
        [-x, y, 0.0],
    ])
}
fn angle(h: f64, w: f64, t: f64, r1: f64, r2: f64) -> CrossSection {
    let (x, y) = (w / 2.0, h / 2.0);
    path(&[
        [-x, -y, 0.0],
        [x, -y, 0.0],
        [x, -y + t, r2],
        [-x + t, -y + t, r1],
        [-x + t, y, r2],
        [-x, y, 0.0],
    ])
}
fn slotted([h, w, open, deep, lip, wide, bore, r, _]: [f64; 9]) -> CrossSection {
    let cell = w;
    let n = (h / cell).round() as i32;
    let mut out = block(w, h, r);
    let slot = {
        // From the face inwards, narrowing with 45 degree flanks at the foot.
        let foot = (wide / 2.0 - (deep - lip) / 2.0).max(bore / 2.0);
        let l = [
            [open / 2.0, 1.0],
            [open / 2.0, -lip],
            [wide / 2.0, -lip],
            [wide / 2.0, -(lip + deep) / 2.0],
            [foot, -deep],
        ];
        let mut p: Vec<Vec2> = l.iter().map(|p| Vec2::new(-p[0], p[1])).collect();
        p.extend(l.iter().rev().map(|p| Vec2::new(p[0], p[1])));
        CrossSection::new(vec![p])
    };
    for k in 0..n {
        let y = (f64::from(k) - f64::from(n - 1) / 2.0) * cell;
        out = out.difference(&round(bore).translate(Vec2::new(0.0, y)));
        for side in [90.0, -90.0] {
            let s = slot
                .translate(Vec2::new(0.0, w / 2.0))
                .rotate(side)
                .translate(Vec2::new(0.0, y));
            out = out.difference(&s);
        }
    }
    let end = slot.translate(Vec2::new(0.0, h / 2.0));
    out.difference(&end).difference(&end.rotate(180.0))
}

const KNOWN: &str = "Write it as \"SHS 40x40x3\", \"RHS 60x40x3\", \"CHS 48.3x3.2\", \"L 50x50x5\", \"UPE 100\", \"IPE 100\", \"HEA 100\", \"T-slot 40x40\", \"flat 40x5\" or \"rod 12\"";

/// A bar by its name. Tube, angle, flat and rod may have sizes of their own;
/// beams, channels and slotted bar only those of the tables.
pub fn find(name: &str) -> Result<Profile, String> {
    let low = name.trim().to_lowercase().replace(['×', '*'], "x");
    let (low, inch) = match low.strip_suffix(" in").or_else(|| low.strip_suffix('"')) {
        Some(l) => (l.trim().to_string(), 25.4),
        None => (
            low.strip_suffix(" mm").unwrap_or(&low).trim().to_string(),
            1.0,
        ),
    };
    let cut = low
        .find(|c: char| c.is_ascii_digit() || c == '.')
        .ok_or_else(|| format!("\"{name}\" has no size in it. {KNOWN}"))?;
    let (kind, rest) = low.split_at(cut);
    let l: Vec<f64> = (rest
        .split('x')
        .map(|v| v.trim().parse::<f64>().map(|v| v * inch)))
    .collect::<Result<_, _>>()
    .map_err(|_| format!("the size in \"{name}\" can't be read. {KNOWN}"))?;
    if l.iter().any(|v| !v.is_finite() || *v <= 0.0 || *v > 2000.0) {
        return Err(format!(
            "the sizes of a bar are above 0 and at most 2000 mm, not \"{name}\""
        ));
    }
    let same = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
    let done = |name: String, family, outline: CrossSection, w, h, kg: Option<f64>, d: f64| {
        let kg_m = kg.unwrap_or_else(|| outline.area() * d);
        Ok(Profile {
            name,
            family,
            outline,
            w,
            h,
            kg_m,
            listed: kg.is_some(),
        })
    };
    let thin = |t: f64, a: f64| {
        if 2.0 * t >= a {
            Err(format!(
                "a wall of {} mm leaves \"{name}\" no hollow",
                short(t)
            ))
        } else {
            Ok(())
        }
    };
    let table = |t: &[Beam], n: &str| {
        let key = rest.trim();
        (t.iter().find(|b| b.0 == key && inch == 1.0).copied()).ok_or_else(|| {
            let l: Vec<&str> = t.iter().map(|b| b.0).collect();
            format!("there is no {n} {key} here; there are {n} {}", l.join(", "))
        })
    };
    match (kind.trim(), &l[..]) {
        ("shs" | "rhs" | "square tube" | "rectangular tube" | "tube", _)
            if l.len() == 2 || l.len() == 3 =>
        {
            let (a, b, t) = if l.len() == 2 {
                (l[0], l[0], l[1])
            } else {
                (l[0].max(l[1]), l[0].min(l[1]), l[2])
            };
            thin(t, b)?;
            let (n, f) = if a == b {
                ("SHS", Family::Square)
            } else {
                ("RHS", Family::Rect)
            };
            let kg = HOLLOW
                .iter()
                .find(|h| same(&h[..], &[a, b, t]))
                .map(|h| h[3]);
            done(sized(n, &[a, b, t]), f, hollow(b, a, t), b, a, kg, STEEL)
        }
        ("chs" | "round tube" | "pipe", &[d, t]) => {
            thin(t, d)?;
            let c = round(d).difference(&round(d - 2.0 * t));
            let kg = ROUND.iter().find(|r| same(&r[..], &[d, t])).map(|r| r[2]);
            done(sized("CHS", &[d, t]), Family::Round, c, d, d, kg, STEEL)
        }
        ("l" | "angle", _) if l.len() == 2 || l.len() == 3 => {
            let (a, b, t) = if l.len() == 2 {
                (l[0], l[0], l[1])
            } else {
                (l[0].max(l[1]), l[0].min(l[1]), l[2])
            };
            if t * 2.0 >= b {
                return Err(format!(
                    "a thickness of {} mm is too much for \"{name}\"",
                    short(t)
                ));
            }
            let row = ANGLES.iter().find(|r| same(&r[..], &[a, b, t]));
            let (r1, r2) = row.map_or((t.min(b - t) * 0.99, t / 2.0), |r| (r[3], r[4]));
            let (r1, r2) = (r1.min(b - t - r2.min(t / 2.0)), r2.min(t * 0.99));
            let c = angle(a, b, t, r1, r2);
            done(
                sized("L", &[a, b, t]),
                Family::Angle,
                c,
                b,
                a,
                row.map(|r| r[5]),
                STEEL,
            )
        }
        ("flat", &[a, b]) => {
            let (h, w) = (a.max(b), a.min(b));
            done(
                sized("flat", &[h, w]),
                Family::Flat,
                block(w, h, 0.0),
                w,
                h,
                None,
                STEEL,
            )
        }
        ("rod" | "round bar", &[d]) => {
            done(sized("rod", &[d]), Family::Rod, round(d), d, d, None, STEEL)
        }
        ("ipe" | "i", _) => {
            let b = table(&IPE, "IPE")?;
            done(
                format!("IPE {}", b.0),
                Family::Beam,
                beam(b.1),
                b.1[1],
                b.1[0],
                Some(b.1[5]),
                STEEL,
            )
        }
        ("hea" | "he a", _) => {
            let b = table(&HEA, "HEA")?;
            done(
                format!("HEA {}", b.0),
                Family::Beam,
                beam(b.1),
                b.1[1],
                b.1[0],
                Some(b.1[5]),
                STEEL,
            )
        }
        ("upe" | "u" | "channel", _) => {
            let b = table(&UPE, "UPE")?;
            done(
                format!("UPE {}", b.0),
                Family::Channel,
                channel(b.1),
                b.1[1],
                b.1[0],
                Some(b.1[5]),
                STEEL,
            )
        }
        ("t-slot" | "tslot" | "t slot" | "extrusion", &[a, b]) => {
            let (h, w) = (a.max(b), a.min(b));
            let row = SLOTS
                .iter()
                .find(|r| same(&r[..], &[h, w]))
                .ok_or_else(|| {
                    let l: Vec<String> = SLOTS.iter().map(|s| sized("T-slot", &s[..2])).collect();
                    format!("slotted bar comes here as {}", l.join(", "))
                })?;
            done(
                sized("T-slot", &[h, w]),
                Family::Slot,
                slotted(*row),
                w,
                h,
                Some(row[8]),
                ALUMINIUM,
            )
        }
        _ => Err(format!("\"{name}\" is not a bar known here. {KNOWN}")),
    }
}

impl Profile {
    pub fn is_round(&self) -> bool {
        matches!(self.family, Family::Round | Family::Rod)
    }
    /// It has a hollow that a cap can close.
    pub fn is_tube(&self) -> bool {
        matches!(
            self.family,
            Family::Round | Family::Square | Family::Rect | Family::Slot
        )
    }
    /// What it is made of unless somebody says otherwise.
    pub fn stuff(&self) -> &'static str {
        if self.family == Family::Slot {
            "aluminium"
        } else {
            "steel"
        }
    }
    /// The outline with its hollows filled.
    pub fn filled(&self) -> CrossSection {
        let l = self.outline.to_polygons();
        let area = |r: &Vec<Vec2>| -> f64 {
            (0..r.len())
                .map(|i| {
                    let (a, b) = (r[i], r[(i + 1) % r.len()]);
                    a.x * b.y - b.x * a.y
                })
                .sum()
        };
        CrossSection::new(l.into_iter().filter(|r| area(r) > 0.0).collect())
    }
    /// Which turns and mirrors leave it looking the same.
    pub fn alike(&self) -> &'static [[i8; 4]] {
        const NONE: [[i8; 4]; 1] = [[1, 0, 0, 1]];
        const UP: [[i8; 4]; 2] = [[1, 0, 0, 1], [1, 0, 0, -1]];
        const TWO: [[i8; 4]; 4] = [[1, 0, 0, 1], [-1, 0, 0, -1], [1, 0, 0, -1], [-1, 0, 0, 1]];
        const EVEN: [[i8; 4]; 2] = [[1, 0, 0, 1], [0, 1, 1, 0]];
        const FOUR: [[i8; 4]; 8] = [
            [1, 0, 0, 1],
            [-1, 0, 0, -1],
            [1, 0, 0, -1],
            [-1, 0, 0, 1],
            [0, 1, 1, 0],
            [0, -1, -1, 0],
            [0, 1, -1, 0],
            [0, -1, 1, 0],
        ];
        let even = (self.w - self.h).abs() < 1e-6;
        match self.family {
            Family::Angle if even => &EVEN,
            Family::Angle => &NONE,
            Family::Channel => &UP,
            Family::Beam => &TWO,
            _ if even => &FOUR,
            _ => &TWO,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_bar_weighs_what_its_table_says() {
        for (name, family, kg) in all() {
            let p = find(&name).unwrap();
            assert!(p.listed && p.name == name && p.family == family, "{name}");
            let own = p.outline.area()
                * if family == Family::Slot {
                    ALUMINIUM
                } else {
                    STEEL
                };
            // Slotted bar is drawn from its main sizes only.
            let by = if family == Family::Slot { 0.15 } else { 0.015 };
            assert!(
                (own / kg - 1.0).abs() < by,
                "{name}: drawn {own:.3}, listed {kg}"
            );
            let b = p.outline.bounds();
            assert!(
                (b.max.x - p.w / 2.0).abs() < 1e-6 && (b.min.x + p.w / 2.0).abs() < 1e-6,
                "{name}"
            );
            assert!(
                (b.max.y - p.h / 2.0).abs() < 1e-6 && (b.min.y + p.h / 2.0).abs() < 1e-6,
                "{name}"
            );
        }
    }

    #[test]
    fn names_are_read_kindly_and_wrong_ones_explained() {
        assert_eq!(find("shs 40 x 3").unwrap().name, "SHS 40x40x3");
        assert_eq!(find("RHS 40x60x3").unwrap().name, "RHS 60x40x3");
        assert!((find("SHS 2x2x0.12 in").unwrap().w - 50.8).abs() < 1e-9);
        assert!(!find("SHS 35x35x3").unwrap().listed);
        for (n, say) in [
            ("IPE 90", "there are IPE 80"),
            ("tube", "no size"),
            ("SHS 40x40x20", "no hollow"),
            ("T-slot 45x45", "T-slot 40x40"),
            ("wood 40x40", "not a bar"),
        ] {
            let e = find(n).unwrap_err();
            assert!(e.contains(say), "{e}");
        }
    }
}
