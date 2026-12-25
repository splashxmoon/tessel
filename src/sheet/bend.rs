//! How much sheet a bend takes: K factor, bend allowance and bend deduction.
//!
//! - Allowance BA = angle x (r + K t), the length of the line in the sheet
//!   that neither stretches nor shrinks.
//! - Deduction BD = what to take off the sum of the two outside lengths. Those
//!   run to the sharp corner of the outside faces up to 90 degrees, and to the
//!   outermost line of the bend above, as DIN 6935 has it.
//!
//! Formulas as printed by SendCutSend (sendcutsend.com/bending-calculator),
//! Omni Calculator (omnicalculator.com/physics/bend-allowance) and, for DIN
//! 6935, "Blech biegen" (ww3.cad.de/foren/ubb/uploads/Lenzcad), read on 24
//! December 2026. DIN counts its k from the inside to the middle of the sheet,
//! so it is twice the K used here.
use std::f64::consts::FRAC_PI_2;

/// What a row of a shop's table gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gives {
    Allowance,
    Deduction,
    K,
}

/// How a part works out its bends. One rule for the whole part.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Rule {
    /// 0.33 for a radius up to the thickness, 0.40 to three times it, 0.50
    /// above: usual figures for air bending soft metal
    /// (hubs.com/guides/sheet-metal-fabrication).
    #[default]
    Usual,
    K(f64),
    /// DIN 6935: k = 0.65 + 0.5 log10(r / t), at most 1.
    Din,
    /// A shop's own figures: inside radius, angle in degrees, value.
    Table(Gives, Vec<[f64; 3]>),
}

/// K for a radius and a thickness where nobody has said better.
pub fn usual(r: f64, t: f64) -> f64 {
    match r / t {
        x if x <= 1.0 + 1e-9 => 0.33,
        x if x <= 3.0 + 1e-9 => 0.40,
        _ => 0.50,
    }
}

/// From where the bend starts to the corner its outside length is measured
/// to. The angle in radians is how far the sheet turns.
pub fn setback(angle: f64, r: f64, t: f64) -> f64 {
    (r + t) * (angle.abs().min(FRAC_PI_2) / 2.0).tan()
}

pub fn deduction(angle: f64, r: f64, t: f64, allowance: f64) -> f64 {
    2.0 * setback(angle, r, t) - allowance
}

impl Rule {
    /// How long the bend is laid flat, for an angle in radians.
    pub fn allowance(&self, angle: f64, r: f64, t: f64) -> Result<f64, String> {
        let a = angle.abs();
        let with = |k: f64| a * (r + k * t);
        Ok(match self {
            Rule::Usual => with(usual(r, t)),
            Rule::K(k) => with(*k),
            Rule::Din => {
                let k = (0.65 + 0.5 * (r / t).max(1e-6).log10()).clamp(0.0, 1.0);
                with(k / 2.0)
            }
            Rule::Table(gives, rows) => {
                let v = look_up(rows, r, a.to_degrees())?;
                let ba = match gives {
                    Gives::Allowance => v,
                    Gives::Deduction => 2.0 * setback(a, r, t) - v,
                    Gives::K => with(v),
                };
                // Longer than its outside or shorter than its inside is no bend.
                if ba < a * r * 0.8 || ba > a * (r + t) * 1.02 {
                    return Err(format!(
                        "the bend table gives {v} for a {:.0} degree bend with {r} mm radius in {t} mm sheet, which no bend can have. Check whether it lists deductions, allowances or K factors",
                        a.to_degrees()
                    ));
                }
                ba
            }
        })
    }

    pub fn told(&self) -> String {
        match self {
            Rule::Usual => "usual K factors: 0.33 up to a radius of one thickness, 0.40 up to three, 0.50 above".into(),
            Rule::K(k) => format!("K factor {k} for every bend"),
            Rule::Din => "K factors from DIN 6935".into(),
            Rule::Table(g, l) => format!(
                "a bend table of {} {}",
                l.len(),
                match g {
                    Gives::Allowance => "allowances",
                    Gives::Deduction => "deductions",
                    Gives::K => "K factors",
                }
            ),
        }
    }
}

/// A table's value at an angle, between its rows for that radius. Never past
/// them: a figure outside a shop's table is not the shop's figure.
fn look_up(rows: &[[f64; 3]], r: f64, deg: f64) -> Result<f64, String> {
    let mut l: Vec<&[f64; 3]> = (rows.iter())
        .filter(|x| (x[0] - r).abs() < 0.02 + 0.01 * r)
        .collect();
    if l.is_empty() {
        let mut has: Vec<f64> = rows.iter().map(|x| x[0]).collect();
        has.sort_by(f64::total_cmp);
        has.dedup();
        return Err(format!(
            "the bend table has no row for an inside radius of {r} mm; it has {}",
            has.iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    l.sort_by(|a, b| a[1].total_cmp(&b[1]));
    if let Some(x) = l.iter().find(|x| (x[1] - deg).abs() < 0.01) {
        return Ok(x[2]);
    }
    (l.windows(2).find(|w| w[0][1] < deg && deg < w[1][1]))
        .map(|w| w[0][2] + (w[1][2] - w[0][2]) * (deg - w[0][1]) / (w[1][1] - w[0][1]))
        .ok_or_else(|| {
            format!("the bend table stops short of {deg:.0} degrees for a radius of {r} mm")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() < by, "{a} is not {b}");
    }

    #[test]
    fn published_examples_come_out_as_printed() {
        // Omni Calculator: 45 degrees, r 2, T 5, K 0.35 gives BA 2.945 mm.
        near(
            Rule::K(0.35)
                .allowance(45f64.to_radians(), 2.0, 5.0)
                .unwrap(),
            2.945,
            6e-4,
        );
        // and 30 degrees, r 5, T 15, K 0.43 gives BD 4.723 mm.
        let a = 30f64.to_radians();
        let ba = Rule::K(0.43).allowance(a, 5.0, 15.0).unwrap();
        near(deduction(a, 5.0, 15.0, ba), 4.723, 6e-4);
        // SendCutSend: 0.119 in mild steel, r 0.063, K 0.38, 90 degrees gives
        // a deduction of 0.194 in; 4 + 10 + 4 in becomes 17.612 in.
        let ba = Rule::K(0.38).allowance(FRAC_PI_2, 0.063, 0.119).unwrap();
        let bd = deduction(FRAC_PI_2, 0.063, 0.119, ba);
        near(bd, 0.194, 6e-4);
        near(18.0 - 2.0 * bd, 17.612, 1.2e-3);
    }

    #[test]
    fn din_6935_as_its_formula_is_printed() {
        // k = 0.65 + 0.5 log10(r / t); v = 2 (r + t) - pi/2 (r + t k / 2).
        let (r, t) = (3.0, 2.0);
        let k: f64 = 0.65 + 0.5 * (1.5f64).log10();
        let v = 2.0 * (r + t) - FRAC_PI_2 * (r + t * k / 2.0);
        let ba = Rule::Din.allowance(FRAC_PI_2, r, t).unwrap();
        near(deduction(FRAC_PI_2, r, t, ba), v, 1e-9);
        // Beyond a radius of five times the thickness the middle stays put.
        near(
            Rule::Din.allowance(1.0, 20.0, 2.0).unwrap(),
            20.0 + 0.5 * 2.0,
            1e-9,
        );
    }

    #[test]
    fn a_table_is_read_between_its_rows_and_never_past_them() {
        let t = Rule::Table(
            Gives::Deduction,
            vec![[1.0, 90.0, 1.7], [1.0, 45.0, 0.4], [2.0, 90.0, 2.4]],
        );
        let ba = t.allowance(FRAC_PI_2, 1.0, 1.0).unwrap();
        near(ba, 4.0 - 1.7, 1e-9);
        let a = 67.5f64.to_radians();
        let ba = t.allowance(a, 1.0, 1.0).unwrap();
        near(deduction(a, 1.0, 1.0, ba), 1.05, 1e-9);
        assert!(t.allowance(2.0, 1.0, 1.0).unwrap_err().contains("stops"));
        assert!(t.allowance(1.0, 3.0, 1.0).unwrap_err().contains("no row"));
        // Allowances given as deductions are caught.
        let wrong = Rule::Table(Gives::Deduction, vec![[1.0, 90.0, 3.9]]);
        assert!(wrong.allowance(FRAC_PI_2, 1.0, 1.0).is_err());
    }
}
