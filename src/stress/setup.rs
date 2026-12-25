//! What is checked and what is told of it, past one solid part: several parts
//! and how they meet, screws, how a part is printed, and a load that comes
//! and goes.
use super::Material;
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};

/// One part of what is checked.
#[derive(Clone)]
pub struct Body {
    pub name: String,
    pub mesh: Mesh,
    pub material: Material,
}

/// How two faces that meet hold on to each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Glued or welded: they never part.
    #[default]
    Bonded,
    /// They press on each other, may part and slide, and rub.
    Touch,
    /// They pass through each other as if the other were not there.
    Apart,
}

/// How two parts meet, by name.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joint {
    pub a: String,
    pub b: String,
    pub fit: Fit,
    /// How much they rub: the push along over the push together at which they
    /// slide. None: smooth.
    #[serde(default)]
    pub friction: f64,
}

/// A screw from under its head to its tip. The first part it meets is pulled
/// against the last.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screw {
    /// "M5".
    pub size: String,
    /// The middle of the head's underside, and the tip, mm.
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// How hard it is tightened: the pull in it, N, or the torque on it, N m.
    #[serde(default)]
    pub preload_n: Option<f64>,
    #[serde(default)]
    pub torque_nm: Option<f64>,
    /// "8.8", "10.9", "12.9", "A2-70" or "A4-80". Empty: 8.8.
    #[serde(default)]
    pub class: String,
}

/// How a part is printed.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Print {
    /// The way the layers are stacked.
    pub up: [f64; 3],
    pub walls: u32,
    pub line_mm: f64,
    /// 0 to 1.
    pub infill: f64,
}

impl Default for Print {
    fn default() -> Print {
        Print {
            up: [0.0, 0.0, 1.0],
            walls: 3,
            line_mm: 0.42,
            infill: 0.2,
        }
    }
}

/// The loads come and go.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Repeat {
    /// What is left of the loads in between: 0 when they come off, -1 when
    /// they turn round.
    pub low: f64,
    /// How often it must take them.
    pub times: f64,
    /// "polished", "ground", "machined", "rolled" or "cast".
    pub finish: String,
}

impl Default for Repeat {
    fn default() -> Repeat {
        Repeat {
            low: 0.0,
            times: 1e6,
            finish: "machined".into(),
        }
    }
}

/// All of what is asked beside the holds and the loads.
#[derive(Clone, Default)]
pub struct Setup {
    pub bodies: Vec<Body>,
    /// How parts meet that no joint names.
    pub usual: Fit,
    pub friction: f64,
    pub joints: Vec<Joint>,
    pub screws: Vec<Screw>,
    pub print: Option<Print>,
    pub repeat: Option<Repeat>,
}

/// One of the grids of a study, coarsest first.
#[derive(Clone, Debug, Serialize)]
pub struct Grid {
    pub cell_mm: f64,
    pub cells: usize,
    pub max_move_mm: f64,
    pub max_stress_mpa: f64,
    /// The highest stress clear of sharp inside corners and of holds.
    pub clear_mpa: Option<f64>,
}

/// The highest stress a little way off sharp inside corners, holds, pushes
/// and the rims of joints: there it does settle.
#[derive(Clone, Debug, Serialize)]
pub struct Clear {
    pub stress_mpa: f64,
    pub at: [f32; 3],
    pub safety: f64,
    /// How far off, mm.
    pub off_mm: f64,
    /// Percent, by the three grids.
    pub error: Option<f64>,
}

/// The sharp inside corner that is worked hardest.
#[derive(Clone, Debug, Serialize)]
pub struct Corner {
    pub at: [f32; 3],
    /// The highest stress read beside it, which means little.
    pub stress_mpa: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartSays {
    pub name: String,
    pub material: String,
    pub max_stress_mpa: f64,
    pub max_stress_at: [f32; 3],
    pub safety: f64,
    pub max_move_mm: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct JointSays {
    pub a: String,
    pub b: String,
    pub fit: Fit,
    pub friction: f64,
    /// Of the faces that meet, mm2, and how much of it still presses.
    pub area_mm2: f64,
    pub closed: f64,
    /// Passed from a to b, N: pressing together above zero, and along.
    pub press_n: f64,
    pub along_n: f64,
    /// How far they slide on each other at most, and the share of the pressed
    /// area that slides.
    pub slip_mm: f64,
    pub sliding: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScrewSays {
    pub size: String,
    pub class: String,
    pub preload_n: f64,
    /// With the loads on.
    pub pull_n: f64,
    pub shear_n: f64,
    pub stress_mpa: f64,
    pub proof_mpa: f64,
    pub safety: f64,
}

/// What one way of laying it down gives.
#[derive(Clone, Debug, Serialize)]
pub struct Way {
    pub up: [f64; 3],
    /// Safety with the low and the high of the published figures.
    pub safety: [f64; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct PrintSays {
    /// As asked.
    pub safety: [f64; 2],
    /// The strength across the layers over that along them, low and high.
    pub across: [f64; 2],
    /// Whether the layers part before the plastic gives.
    pub layers_first: bool,
    /// The same stress with the part laid down along x, y and z, best first.
    pub ways: Vec<Way>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LifeSays {
    /// How often it takes the loads: the low and the high end of the scatter.
    /// None: more often than the figures go.
    pub times: [Option<f64>; 2],
    /// "yes", "maybe" or "no".
    pub enough: String,
    pub wanted: f64,
    pub amplitude_mpa: f64,
    pub mean_mpa: f64,
    pub at: [f32; 3],
    /// Everything taken off the smooth bar's figure, each "why: factor".
    pub factors: Vec<(String, f64)>,
    pub source: String,
}

/// What yielding does to the answer.
#[derive(Clone, Debug, Serialize)]
pub struct Past {
    /// The share of the material that is worked past its strength.
    pub share: f64,
    /// How far the worst spot stretches, percent, by Neuber's rule.
    pub strain: f64,
    pub says: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct More {
    pub grids: Vec<Grid>,
    pub clear: Option<Clear>,
    pub corner: Option<Corner>,
    pub parts: Vec<PartSays>,
    pub joints: Vec<JointSays>,
    pub screws: Vec<ScrewSays>,
    /// What each hold pushes back with, N.
    pub holds: Vec<[f64; 3]>,
    pub print: Option<PrintSays>,
    pub life: Option<LifeSays>,
    pub past: Option<Past>,
}
