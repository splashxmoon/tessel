//! A printed part: weaker where the layers meet, and hollow behind its walls.
//!
//! The figures it rests on. Strength across the layers over that along them:
//! - PLA 0.55 to 0.72: UltiMaker's data sheet gives 33 of 59 MPa, CNC Kitchen's
//!   hooks 0.55, Rodriguez-Panes and others 2018 (PMC 6119930) 0.72.
//! - PETG 0.38 to 0.46: UltiMaker's data sheet 19 of 50 MPa, CNC Kitchen 0.46.
//! - ABS 0.12 to 0.50: Rodriguez-Panes 0.12, UltiMaker 19 of 38 MPa.
//! - ASA 0.29 to 0.86: CNC Kitchen 0.29, Stratasys' data sheet 28 of 33 MPa.
//! - Any other plastic 0.3 to 0.7, a guess, and said to be one.
//!
//! Across the layers it is 0.87 to 0.94 as stiff, by the same data sheets; 0.9
//! is used.
//!
//! Sparse infill of density d: strength d^1.1, a fit to Guessasma and others
//! 2022 (PMC 9572302, gyroid and zigzag of PLA), and stiffness halfway
//! between that and Bean and others 2022 (Applied Sciences 12, 2180, eq. 12,
//! gyroid), who found it much softer.
//!
//! Layers part when (pull across / strength)2 + (rub along / its strength)2
//! passes 1. The strength against rubbing is next to unmeasured, so it is
//! taken as the one against pulling over the square root of 3, as in the
//! plastic itself; the one test there is (ABS, 34 MPa) found more.
use super::cells::P;
use super::setup::Print;
use super::solid::{Six, Solid};
use super::{cross, dot, length, von_mises};

/// How stiff across the layers against along them.
pub(crate) const STIFF: f64 = 0.9;

pub(crate) struct Layers {
    pub up: P,
    pub across: [f64; 2],
    pub source: &'static str,
    /// Whether the figures are for this very plastic.
    pub known: bool,
    /// For each cell of the part, the stress in its lines over the mean.
    lines: Vec<f64>,
    first: usize,
}

pub(crate) fn up(print: &Print) -> Result<P, String> {
    let size = length(print.up);
    if !(size.is_finite() && size > 0.0) {
        return Err("The way the layers are stacked needs a direction.".into());
    }
    Ok(print.up.map(|v| v / size))
}

/// Low and high of the strength across over along, and where from.
fn across(name: &str) -> ([f64; 2], &'static str, bool) {
    let name = name.to_lowercase();
    let list = [
        ("petg", [0.38, 0.46], "UltiMaker data sheet, CNC Kitchen"),
        (
            "pla",
            [0.55, 0.72],
            "UltiMaker data sheet, CNC Kitchen, Rodriguez-Panes and others 2018",
        ),
        (
            "abs",
            [0.12, 0.50],
            "Rodriguez-Panes and others 2018, UltiMaker data sheet",
        ),
        ("asa", [0.29, 0.86], "CNC Kitchen, Stratasys data sheet"),
    ];
    list.iter().find(|l| name.contains(l.0)).map_or(
        ([0.3, 0.7], "No tests of this plastic: a guess", false),
        |l| (l.1, l.2, true),
    )
}

fn stiff(d: f64) -> f64 {
    let bean = d - (1.0 - d).powf(0.77) * d.powf(1.2);
    (bean.max(0.0) + d.powf(1.1)) / 2.0
}

impl Layers {
    /// Hollow the part out and make ready to judge its layers.
    pub fn lay(solid: &mut Solid, piece: usize, print: &Print) -> Result<Layers, String> {
        let up = up(print)?;
        let fine = (0.0..=1.0).contains(&print.infill)
            && print.line_mm.is_finite()
            && print.line_mm > 0.0
            && print.walls > 0;
        if !fine {
            return Err("A print needs at least one wall, a line width above zero and an infill from 0 to 1.".into());
        }
        let p = &solid.pieces[piece];
        let (first, count) = (p.first, p.count);
        let infill = print.infill.max(0.05);
        let thick = print.walls as f64 * print.line_mm;
        let wall = if infill >= 0.999 {
            vec![1.0; count]
        } else {
            solid.shell(piece, thick)
        };
        let ease = stiff(infill);
        let left: Vec<f64> = wall.iter().map(|w| w + (1.0 - w) * ease).collect();
        for (c, left) in left.iter().enumerate() {
            solid.soft[first + c] *= left;
        }
        // What the lines themselves carry, and not the mean over the holes.
        let lines = wall.iter().zip(left).map(|(w, left)| {
            if *w > 0.05 {
                1.0 / left
            } else {
                1.0 / infill.powf(1.1)
            }
        });
        let lines = lines.collect();
        let (mut across, source, known) = across(&solid.pieces[piece].stuff.name);
        // The list's one figure is for a usual print. Tests spread wider, and
        // the spread is the point here, but it never leaves that figure out.
        across[0] = across[0].min(solid.pieces[piece].stuff.across_layers);
        Ok(Layers {
            up,
            across,
            source,
            known,
            lines,
            first,
        })
    }

    /// The stress in the lines of plastic in a cell over the mean in it.
    pub fn carry(&self, c: usize) -> f64 {
        self.lines[c - self.first]
    }

    /// How near the plastic is to giving at a place with stress `s`, 1 when it
    /// does, along the layers and between them, for a strength along them.
    pub fn used(&self, c: usize, s: Six, strength: f64, up: P, across: f64) -> [f64; 2] {
        let by = self.carry(c) / strength;
        let pull = [
            s[0] * up[0] + s[3] * up[1] + s[5] * up[2],
            s[3] * up[0] + s[1] * up[1] + s[4] * up[2],
            s[5] * up[0] + s[4] * up[1] + s[2] * up[2],
        ];
        let out = dot(&pull, &up);
        let along = length(cross(pull, up));
        let apart = (out.max(0.0).powi(2) + 3.0 * along * along).sqrt() / across;
        [by * von_mises(s), by * apart]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infill_is_as_stiff_as_was_measured() {
        // Guessasma: 90, 203 and 282 of 399 MPa for gyroid at 25, 50 and 75%.
        // Bean: 0.078 at 20% and 0.245 at 50%. In between, and rising.
        for (d, low, high) in [(0.2, 0.078, 0.18), (0.5, 0.24, 0.51)] {
            assert!(stiff(d) > low && stiff(d) < high, "{d}: {}", stiff(d));
        }
        assert!((stiff(1.0) - 1.0).abs() < 1e-12);
        assert!((0.25f64.powf(1.1) / (6.0 / 27.0) - 1.0).abs() < 0.1);
        assert!((0.5f64.powf(1.1) / (14.0 / 27.0) - 1.0).abs() < 0.12);
    }
}
