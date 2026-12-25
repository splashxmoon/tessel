//! Printing, piece by piece: profiles, layout over plates, the best way up,
//! infill, supports, G-code and files for other slicers. `slicer.rs` puts the
//! layers together and `print.rs` checks a model before that.
pub mod desk;
pub mod files;
pub mod flat;
pub mod gcode;
pub mod import;
pub mod infill;
pub mod profile;
pub mod props;
pub mod tower;
pub mod tune;
pub mod way;

use crate::slicer::{Kind, Path};
use manifold_rust::cross_section::CrossSection;

/// The rings of an outline as closed lines.
pub fn loops(c: &CrossSection, kind: Kind, width: f64, out: &mut Vec<Path>) {
    for poly in c.to_polygons() {
        if poly.len() > 2 {
            let mut pts: Vec<_> = poly.iter().map(|p| [p.x, p.y]).collect();
            pts.push(pts[0]);
            out.push(Path::new(kind, pts, width));
        }
    }
}
