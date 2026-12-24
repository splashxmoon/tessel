//! Fast and hot gas: a solver for compressible flow around or inside a mesh.
//!
//! Finite volumes on a nested Cartesian grid. The cells at a wall are cut by
//! the mesh itself, so walls are as smooth as the mesh and no gas is lost
//! through them. Second order with Venkatakrishnan's limiter, HLLC fluxes
//! mixed with HLLE at shocks, and implicit steps solved by GMRES. Friction is
//! laminar, or turbulent by Spalart and Allmaras with a law of the wall. The
//! heat capacity of air grows with temperature.
//!
//! What `tests/gas.rs` measured, against exact answers unless named:
//!
//! | Case | Figure | Off by |
//! |---|---|---|
//! | Shock tube (Sod) | pressure, speed, densities | 0.01% |
//! | | place of the shock | 0.8% |
//! | | mass made or lost | 6e-14 |
//! | Nozzle to Mach 2.2 | mass flow, thrust | 0.2% |
//! | | exit Mach number | 0.02% |
//! | Shock inside the nozzle | exit Mach number, total pressure | 0.01% |
//! | | place of the shock | 0.5% |
//! | Ramp of 15 degrees, Mach 2 | pressure; Mach number | 0.01%; 0.7% |
//! | | angle of the shock | 0.8% |
//! | Heated duct (Rayleigh) | exit Mach number, pressures | 0.01% |
//! | Compressor and turbine disc | temperature; pressure ratio | 0.05%; 0.2% |
//! | Propeller disc in the open | slipstream; power | 0.7%; 2.6% |
//! | Cone of 15 degrees, Mach 2 | pressure; angle of the shock | -1.6%; +1.1% |
//! | Sphere, 64 cells, Mach 2 and 3 | bow shock's distance (Billig's fit) | +6.9%, +3.8% |
//! | | pressure where the air stops | -0.1%, -0.9% |
//! | Laminar pipe | friction | -4.2% |
//! | Turbulent pipe, Reynolds 280,000 | friction (Prandtl's law) | -4.8% |
//! | Turbulent wall at Mach 2 | friction (Prandtl and Schlichting) | +8.2% |
//! | Sphere's drag (Loth's fit), Mach 2 | drag | +7% |
//! | the same, Mach 1.5, 1.2, 1 and 0.8 | drag | +14, +21, +34, -39% |
//!
//! How far to trust it: flows in ducts and nozzles without friction to
//! 1%, wall friction to 10%, and pressures on bodies in supersonic air to a
//! few percent. The only drag checked is a sphere's. Below 64 cells across a
//! blunt body the pressure where the air stops was up to 4% low.
//!
//! What it cannot do:
//! - Drag that comes from the wake. The place where air leaves a round back
//!   is not found, and finer cells did not help (tried at Mach 1.2). Such
//!   drag is withheld: where the suction behind makes up more than 30% of
//!   it, or 10% below Mach 1.75.
//! - Subsonic flow around blunt ends often does not come to rest. An open
//!   engine shell with a disc and heat inside, at Mach 0.3, did not converge
//!   in 1500 steps; every figure was withheld.
//! - Nothing burns. Heat is put into a region and the gas stays air. From
//!   2500 K air breaks up, which this does not know.
//! - No flow that changes in time, but for the shock tube, and no blades: a
//!   disc stands in for them.
//!
//! `Report::withheld` names every figure a run cannot stand behind or has no
//! use for. Do not show those.
use crate::cfd;
use crate::mesh::{Mesh, V3, add, mul, norm};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub mod air;
mod cut;
mod flux;
mod grid;
mod solve;
mod turb;
use air::{Air, State, speed2};
use cut::Kind;
use flux::Feed;
use grid::{Grid, Plan};
use solve::{Actuator, Burner, Case, Share, Solver, Tally};
use turb::Skin;

type P = [f64; 3];

/// What to run. Lengths are in mm and model axes, all else in SI units.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "tunnel": air blows past the mesh. "duct": the mesh is the gas itself,
    /// the room inside a pipe or nozzle, and its two flat ends across
    /// `direction` are the inlet and the outlet.
    pub kind: String,
    /// Where the gas goes: "+x", "-x", "+y", "-y", "+z" or "-z".
    pub direction: String,
    /// Cells along the longest side.
    pub cells: u32,
    /// Wind speed in m/s, for a tunnel.
    pub speed: f64,
    /// Pressure and temperature of the still air outside.
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub inlet: Inlet,
    /// Pressure at a duct's outlet. A stream leaving at the speed of sound or
    /// above does not feel it.
    pub outlet_pressure_pa: f64,
    /// "none": the gas slides along walls. "laminar" or "turbulent": it
    /// sticks to them.
    pub friction: String,
    /// A constant ratio of heat capacities. Left out, that of air, which
    /// falls as it gets hot.
    pub gamma: Option<f64>,
    pub heat: Vec<Heat>,
    pub discs: Vec<Disc>,
    /// The area and length coefficients are made with; left out, the frontal
    /// area and the length along the wind.
    pub ref_area_mm2: Option<f64>,
    pub ref_length_mm: Option<f64>,
    pub moment_about_mm: Option<P>,
    /// How many times the tunnel's grid is made finer where the flow turned
    /// out to change most, such as in shock waves.
    pub adapt: u32,
    /// Most steps to take; 0 leaves it to the solver.
    pub steps: u32,
    /// Most points in the picture; 0 leaves it to the solver. They never lie
    /// closer than the finest cells.
    pub picture: u32,
    /// Runs a duct with closed ends in time, from two gases at rest.
    pub tube: Option<Tube>,
}

/// The gas a duct is fed with: at rest in a large vessel, brought to the
/// inlet without loss.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Inlet {
    pub total_pressure_pa: f64,
    pub total_temperature_k: f64,
    /// Given, the total pressure becomes what this mass flow needs.
    pub mass_flow_kg_s: Option<f64>,
    /// For gas that comes in at or above the speed of sound.
    pub mach: Option<f64>,
}

/// A round region: a cylinder about an axis, with a hub left out.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Zone {
    pub centre_mm: P,
    pub axis: P,
    pub radius_mm: f64,
    pub hub_mm: f64,
    /// Along the axis.
    pub length_mm: f64,
}

/// Heat put into a region evenly, in place of a combustor. Nothing burns: no
/// fuel is added and the gas stays air.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Heat {
    pub zone: Zone,
    pub power_w: f64,
}

/// A fan, compressor or turbine without its blades: a disc that pushes the
/// gas along its axis, turns it and does work on it. Give one of
/// `pressure_ratio`, `pressure_pa` and `work_j_kg`; below 1 or below zero it
/// is a turbine.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Disc {
    pub zone: Zone,
    /// Total pressure behind over that ahead.
    pub pressure_ratio: Option<f64>,
    /// Push per area of the disc.
    pub pressure_pa: Option<f64>,
    /// Rise of the total enthalpy.
    pub work_j_kg: Option<f64>,
    /// Polytropic: the share of the work that is not lost to heat.
    pub efficiency: f64,
    /// Speed added around the axis, right-handed.
    pub swirl_m_s: f64,
}

/// A shock tube: gas at rest at one pressure and temperature on the inlet's
/// side of `at_mm`, at another beyond it, and no openings.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tube {
    /// Place along the direction of flow, in model axes.
    pub at_mm: f64,
    pub first: [f64; 2],
    pub second: [f64; 2],
    pub seconds: f64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            kind: "tunnel".into(),
            direction: "+x".into(),
            cells: 64,
            speed: 680.0,
            pressure_pa: 101_325.0,
            temperature_k: 288.15,
            inlet: Inlet::default(),
            outlet_pressure_pa: 101_325.0,
            friction: "none".into(),
            gamma: None,
            heat: Vec::new(),
            discs: Vec::new(),
            ref_area_mm2: None,
            ref_length_mm: None,
            moment_about_mm: None,
            adapt: 2,
            steps: 0,
            picture: 0,
            tube: None,
        }
    }
}

impl Default for Inlet {
    fn default() -> Inlet {
        Inlet {
            total_pressure_pa: 200_000.0,
            total_temperature_k: 288.15,
            mass_flow_kg_s: None,
            mach: None,
        }
    }
}

impl Default for Zone {
    fn default() -> Zone {
        Zone {
            centre_mm: [0.0; 3],
            axis: [1.0, 0.0, 0.0],
            radius_mm: 10.0,
            hub_mm: 0.0,
            length_mm: 5.0,
        }
    }
}

impl Default for Disc {
    fn default() -> Disc {
        Disc {
            zone: Zone::default(),
            pressure_ratio: None,
            pressure_pa: None,
            work_j_kg: None,
            efficiency: 1.0,
            swirl_m_s: 0.0,
        }
    }
}

/// A slice across a duct: averages by mass flow, but pressure by area.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Station {
    /// Place along the model axis of the flow.
    pub at_mm: f64,
    pub area_mm2: f64,
    pub mass_flow_kg_s: f64,
    pub mach: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub total_pressure_pa: f64,
    pub total_temperature_k: f64,
    pub velocity_m_s: f64,
}

/// What came out. Names shared with `cfd::Report` mean what they mean there.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub drag_n: f64,
    pub lift_n: f64,
    pub side_n: f64,
    pub cd: f64,
    pub cl: f64,
    pub cs: f64,
    pub cm: P,
    pub ld: f64,
    pub cd_pressure: f64,
    pub cd_friction: f64,
    /// The part of `cd_pressure` that comes from the suction on skin facing
    /// away from the wind.
    pub cd_rear: f64,
    /// Force of the gas on the walls, along the model's x, y and z. In a duct
    /// it counts the pressure above that of the air outside.
    pub force_n: P,
    pub moment_nmm: P,
    pub moment_about_mm: P,
    pub frontal_area_mm2: f64,
    pub ref_area_mm2: f64,
    pub ref_length_mm: f64,
    pub mach: f64,
    pub reynolds: f64,
    pub grid: [usize; 3],
    pub cell_mm: f64,
    pub cells: usize,
    pub steps: u32,
    pub seconds: f64,
    pub notes: Vec<String>,
    /// Step, and the drag coefficient, or in a duct the mass flow in kg/s.
    pub history: Vec<[f32; 2]>,
    /// The flow stopped changing. If not, every figure is withheld.
    pub converged: bool,
    /// The same as `converged`, under the wind tunnel's name.
    pub settled: bool,
    /// How far the drag, or the push of the stream leaving a duct, still
    /// moved over the last 100 steps, over its mean.
    pub unsteadiness: f64,
    /// By how many powers of ten the imbalance in the cells fell.
    pub residual_drop: f64,
    pub mass_in_kg_s: f64,
    pub mass_out_kg_s: f64,
    /// Their difference over the inflow.
    pub mass_error: f64,
    pub mach_max: f64,
    /// At a duct's outlet, averaged by mass flow (pressure by area).
    pub exit_mach: f64,
    pub exit_velocity_m_s: f64,
    pub exit_pressure_pa: f64,
    pub exit_temperature_k: f64,
    pub total_pressure_in_pa: f64,
    pub total_pressure_out_pa: f64,
    /// Share of the total pressure lost between inlet and outlet.
    pub total_pressure_loss: f64,
    pub total_temperature_in_k: f64,
    pub total_temperature_out_k: f64,
    /// A duct's gross thrust: the momentum leaving, and the pressure at the
    /// outlet above that outside times its area. In a tunnel, what the discs
    /// push the gas with less the drag of the walls: the net thrust of a body
    /// that carries them.
    pub thrust_n: f64,
    pub heat_w: f64,
    /// Work the discs do on the gas.
    pub disc_power_w: f64,
    /// Force of the discs on the gas along the flow. The shaft that carries
    /// them feels it the other way; `drag_n` and `force_n` leave it out.
    pub disc_force_n: f64,
    pub stations: Vec<Station>,
    pub cp_vertex: Vec<f32>,
    /// Height of the point the law of the wall is fed from, in wall units.
    pub y_plus: f64,
    /// Figures not to be quoted, each as "name: why".
    pub withheld: Vec<String>,
}

/// The flow on a regular grid, as `cfd::Field` holds it, and the gas's own
/// state at the same points. In a duct speeds are divided by the speed at the
/// outlet, and the pressure coefficient is made with the state there.
#[derive(Clone)]
pub struct Field {
    pub flow: cfd::Field,
    pub temperature_k: Vec<f32>,
    pub pressure_pa: Vec<f32>,
    pub mach: Vec<f32>,
}

pub type Progress<'a> = dyn Fn(f32, Option<Field>, &[[f32; 2]]) + Sync + 'a;

/// The grid's corner in mm and its cells.
struct Room {
    corner: P,
    cell: f64,
    plan: Plan,
    cuts: cut::Cuts,
}

fn axis_of(direction: &str) -> Result<(usize, f64), String> {
    let mut c = direction.chars();
    let sign = match c.next() {
        Some('+') => 1.0,
        Some('-') => -1.0,
        _ => 0.0,
    };
    let axis = match c.next() {
        Some('x') => 0,
        Some('y') => 1,
        Some('z') => 2,
        _ => 3,
    };
    if sign == 0.0 || axis == 3 || c.next().is_some() {
        return Err(format!(
            "The direction must be +x, -x, +y, -y, +z or -z, not \"{direction}\"."
        ));
    }
    Ok((axis, sign))
}

fn check(s: &Settings) -> Result<(), String> {
    let positive = |v: f64, what: &str| {
        if v.is_finite() && v > 0.0 {
            Ok(())
        } else {
            Err(format!("The {what} must be above zero."))
        }
    };
    positive(s.pressure_pa, "pressure outside")?;
    positive(s.temperature_k, "temperature outside")?;
    if !["tunnel", "duct"].contains(&s.kind.as_str()) {
        return Err(format!(
            "The kind must be tunnel or duct, not \"{}\".",
            s.kind
        ));
    }
    if !["none", "laminar", "turbulent"].contains(&s.friction.as_str()) {
        return Err(format!(
            "The friction must be none, laminar or turbulent, not \"{}\".",
            s.friction
        ));
    }
    if s.gamma.is_some_and(|g| !(1.01..=3.0).contains(&g)) {
        return Err("The ratio of heat capacities must be between 1.01 and 3.".into());
    }
    if s.kind == "tunnel" {
        positive(s.speed, "wind speed")?;
        if s.tube.is_some() {
            return Err("A shock tube needs the kind to be duct.".into());
        }
    } else {
        positive(s.inlet.total_pressure_pa, "inlet's total pressure")?;
        positive(s.inlet.total_temperature_k, "inlet's total temperature")?;
        positive(s.outlet_pressure_pa, "outlet's pressure")?;
        if let Some(m) = s.inlet.mass_flow_kg_s {
            positive(m, "mass flow")?;
        }
        let fed = s.inlet.mass_flow_kg_s.is_some() || s.inlet.mach.is_some();
        let lower = s.inlet.total_pressure_pa <= s.outlet_pressure_pa;
        if s.tube.is_none() && !fed && s.discs.is_empty() && lower {
            return Err(
                "The inlet's total pressure must be above the outlet's pressure, or nothing flows."
                    .into(),
            );
        }
        if s.inlet.mach.is_some_and(|m| !(1.0..20.0).contains(&m)) {
            return Err("The inlet's Mach number is only for gas at Mach 1 to 20; slower gas finds its own.".into());
        }
    }
    if let Some(t) = &s.tube {
        if s.friction != "none" {
            return Err("A shock tube runs without friction.".into());
        }
        for v in [t.first[0], t.first[1], t.second[0], t.second[1], t.seconds] {
            positive(v, "tube's pressures, temperatures and time")?;
        }
    }
    let zones = s
        .heat
        .iter()
        .map(|h| &h.zone)
        .chain(s.discs.iter().map(|d| &d.zone));
    for z in zones {
        positive(
            z.radius_mm - z.hub_mm.max(0.0),
            "zone's radius outside its hub",
        )?;
        positive(z.length_mm, "zone's length")?;
        positive(speed2(z.axis), "zone's axis")?;
    }
    for d in &s.discs {
        let given = [d.pressure_ratio, d.pressure_pa, d.work_j_kg];
        if given.iter().flatten().count() != 1 {
            return Err("Give a disc one of pressure ratio, pressure and work.".into());
        }
        if !(d.efficiency > 0.0 && d.efficiency <= 1.0) {
            return Err("A disc's efficiency must be above 0 and at most 1.".into());
        }
        if let Some(r) = d.pressure_ratio {
            positive(r, "disc's pressure ratio")?;
        }
    }
    Ok(())
}

/// Lays out the cells around or inside the mesh.
fn lay_out(mesh: &Mesh, s: &Settings, axis: usize, sign: f64, mach: f64) -> Result<Room, String> {
    let (lo, hi) = mesh.bounds();
    let (lo, hi) = (lo.map(f64::from), hi.map(f64::from));
    let size: P = std::array::from_fn(|k| hi[k] - lo[k]);
    let long = size.iter().copied().fold(0.0, f64::max);
    if mesh.tris.is_empty() || !long.is_finite() || size.iter().any(|v| *v <= 0.0) {
        return Err("There is no solid to run the gas past.".into());
    }
    let cells = s.cells.clamp(8, 1024);
    let cell = long / cells as f64;
    let duct = s.kind == "duct";
    let mut kind = vec![Kind::Wall; mesh.tris.len()];
    if duct {
        if s.tube.is_none() {
            let (mut inlets, mut outlets) = (0, 0);
            for t in 0..mesh.tris.len() {
                let n = norm(mesh.face_normal(t))[axis] as f64 * sign;
                let flat = |end: f64| {
                    mesh.corners(t)
                        .iter()
                        .all(|p| (p[axis] as f64 - end).abs() < 1e-4 * long)
                };
                let (first, last) = if sign > 0.0 {
                    (lo[axis], hi[axis])
                } else {
                    (hi[axis], lo[axis])
                };
                if n < -0.999 && flat(first) {
                    kind[t] = Kind::Inlet;
                    inlets += 1;
                } else if n > 0.999 && flat(last) {
                    kind[t] = Kind::Outlet;
                    outlets += 1;
                }
            }
            if inlets == 0 || outlets == 0 {
                return Err(format!(
                    "A duct needs a flat end across {} on both sides: the mesh is the gas itself, not the walls around it.",
                    s.direction
                ));
            }
        }
        // The first plane of cells lies on one end, and what does not divide
        // evenly across is shared between both sides.
        let roots: [i32; 3] =
            std::array::from_fn(|k| (size[k] / cell - 1e-4).ceil().max(1.0) as i32);
        let corner = std::array::from_fn(|k| {
            if k == axis {
                lo[k]
            } else {
                0.5 * (lo[k] + hi[k] - roots[k] as f64 * cell)
            }
        });
        let count = roots.iter().map(|v| *v as f64).product::<f64>();
        if count > 6e7 {
            return Err("That is more cells than fit in memory. Use fewer.".into());
        }
        let cuts = cut::cut(mesh, corner, cell, true, &kind);
        return Ok(Room {
            corner,
            cell,
            plan: Plan {
                roots,
                finest: 0,
                margin: 1,
                boxes: Vec::new(),
                divide: Default::default(),
            },
            cuts,
        });
    }
    // The coarsest cells are about as large as the body.
    let finest = (cells as f64).log2().round().max(1.0) as usize;
    let root = cell * (1 << finest) as f64;
    // Fast air carries no news upstream, slow air carries it far.
    let (ahead, beside, behind) = if mach > 1.2 {
        (2.0, 4.0, 4.0)
    } else {
        (14.0, 14.0, 18.0)
    };
    let count = |lengths: f64| (lengths * long / root).ceil().max(2.0) as i32;
    let mut roots = [2 * count(beside); 3];
    roots[axis] = count(ahead) + count(behind);
    let before: [i32; 3] = std::array::from_fn(|k| {
        if k != axis {
            count(beside)
        } else if sign > 0.0 {
            count(ahead)
        } else {
            count(behind)
        }
    });
    let corner: P = std::array::from_fn(|k| 0.5 * (lo[k] + hi[k]) - before[k] as f64 * root);
    let cuts = cut::cut(mesh, corner, cell, false, &kind);
    let around = |by: f64| -> (P, P) {
        (
            std::array::from_fn(|k| (lo[k] - by * long - corner[k]) / cell),
            std::array::from_fn(|k| (hi[k] + by * long - corner[k]) / cell),
        )
    };
    let mut boxes = Vec::new();
    for (level, by) in [(2, 0.25), (3, 1.0)] {
        if finest > level {
            let (a, b) = around(by);
            boxes.push((finest - level, a, b));
        }
    }
    // Discs and burners are met by cells small enough to know their shape.
    for z in s
        .heat
        .iter()
        .map(|h| &h.zone)
        .chain(s.discs.iter().map(|d| &d.zone))
    {
        let a = unit(z.axis);
        let reach: P = std::array::from_fn(|k| {
            0.5 * z.length_mm * a[k].abs()
                + z.radius_mm * (1.0 - a[k] * a[k]).max(0.0).sqrt()
                + 2.0 * cell
        });
        boxes.push((
            finest,
            std::array::from_fn(|k| (z.centre_mm[k] - reach[k] - corner[k]) / cell),
            std::array::from_fn(|k| (z.centre_mm[k] + reach[k] - corner[k]) / cell),
        ));
    }
    Ok(Room {
        corner,
        cell,
        plan: Plan {
            roots,
            finest,
            margin: 2,
            boxes,
            divide: Default::default(),
        },
        cuts,
    })
}

fn unit(a: P) -> P {
    let l = speed2(a).sqrt();
    a.map(|v| v / l)
}

/// The cells of a zone, each with the part of it that lies inside.
fn shares(g: &Grid, corner: P, z: &Zone) -> Vec<Share> {
    let a = unit(z.axis);
    // From the zone's centre to a point of the grid, in m: along the axis,
    // and the rest.
    let place = |x: P| -> (f64, P) {
        let d: P = std::array::from_fn(|k| x[k] + (corner[k] - z.centre_mm[k]) * 1e-3);
        let along = d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
        (along, std::array::from_fn(|k| d[k] - along * a[k]))
    };
    let (half, radius, hub) = (
        z.length_mm * 5e-4,
        z.radius_mm * 1e-3,
        z.hub_mm.max(0.0) * 1e-3,
    );
    (0..g.len())
        .into_par_iter()
        .filter_map(|i| {
            let size = g.size[i];
            let (along, off) = place(g.centre[i]);
            let part = ((along + 0.5 * size).min(half) - (along - 0.5 * size).max(-half)) / size;
            let r = speed2(off).sqrt();
            if part <= 0.0 || r > radius + size || r < hub - size {
                return None;
            }
            const N: i32 = 6;
            let mut hits = 0;
            for n in 0..N * N * N {
                let c = [n % N, n / N % N, n / N / N];
                let x = std::array::from_fn(|k| {
                    g.centre[i][k] + ((c[k] as f64 + 0.5) / N as f64 - 0.5) * size
                });
                let r = speed2(place(x).1).sqrt();
                hits += (r <= radius && r >= hub) as i32;
            }
            if hits == 0 {
                return None;
            }
            let turn = [
                a[1] * off[2] - a[2] * off[1],
                a[2] * off[0] - a[0] * off[2],
                a[0] * off[1] - a[1] * off[0],
            ];
            Some(Share {
                cell: i as u32,
                volume: g.volume[i] * part * hits as f64 / (N * N * N) as f64,
                turn: if r > 1e-9 { unit(turn) } else { [0.0; 3] },
                swirl: (r / (0.1 * radius)).min(1.0),
            })
        })
        .collect()
}

fn case(s: &Settings, g: &Grid, corner: P, far: State) -> Result<Case, String> {
    let inlet: f64 = g
        .edges
        .iter()
        .filter(|e| e.kind == Kind::Inlet)
        .map(|e| e.size)
        .sum();
    let mut discs = Vec::new();
    for d in &s.discs {
        let shares = shares(g, corner, &d.zone);
        if shares.is_empty() {
            return Err("One of the discs is not in the gas.".into());
        }
        let ahead = Zone {
            centre_mm: {
                let a = unit(d.zone.axis);
                let back = 0.5 * d.zone.length_mm + 1.5 * g.cell * 1e3;
                std::array::from_fn(|k| d.zone.centre_mm[k] - a[k] * back)
            },
            length_mm: g.cell * 1e3,
            ..d.zone.clone()
        };
        let axis = unit(d.zone.axis);
        discs.push(Actuator {
            ahead: self::shares(g, corner, &ahead)
                .iter()
                .map(|s| s.cell)
                .collect(),
            shares,
            axis,
            length: d.zone.length_mm * 1e-3,
            pressure_ratio: d.pressure_ratio,
            pressure: d.pressure_pa,
            work: d.work_j_kg.unwrap_or(0.0),
            efficiency: d.efficiency,
            swirl: d.swirl_m_s,
            power: 0.0,
            force: [0.0; 3],
        });
    }
    let mut burners = Vec::new();
    for h in &s.heat {
        let shares = shares(g, corner, &h.zone);
        if shares.is_empty() {
            return Err("One of the heated regions is not in the gas.".into());
        }
        burners.push(Burner {
            shares,
            power: h.power_w,
        });
    }
    Ok(Case {
        air: Air::new(s.gamma),
        far,
        feed: Feed {
            total_p: s.inlet.total_pressure_pa,
            total_t: s.inlet.total_temperature_k,
            flow: s.inlet.mass_flow_kg_s.map(|m| m / inlet.max(1e-30)),
            mach: s.inlet.mach,
        },
        outlet_p: s.outlet_pressure_pa,
        discs,
        burners,
    })
}

/// The area a body blocks, seen along an axis, in mm2.
fn shadow(mesh: &Mesh, axis: usize) -> f64 {
    const N: usize = 1024;
    let (lo, hi) = mesh.bounds();
    let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
    let step = ((hi[b] - lo[b]).max(hi[c] - lo[c]) as f64 / N as f64).max(1e-12);
    let mut dark = vec![false; N * N];
    for t in 0..mesh.tris.len() {
        let p = mesh.corners(t).map(|p| {
            [
                (p[b] - lo[b]) as f64 / step - 0.5,
                (p[c] - lo[c]) as f64 / step - 0.5,
            ]
        });
        let low = |k: usize| {
            p.iter()
                .map(|q| q[k])
                .fold(f64::MAX, f64::min)
                .ceil()
                .max(0.0) as usize
        };
        let high = |k: usize| {
            p.iter()
                .map(|q| q[k])
                .fold(f64::MIN, f64::max)
                .floor()
                .min(N as f64 - 1.0)
        };
        for y in low(1)..(high(1) + 1.0).max(0.0) as usize {
            for x in low(0)..(high(0) + 1.0).max(0.0) as usize {
                let side = |i: usize| {
                    let (a, b) = (p[i], p[(i + 1) % 3]);
                    (b[0] - a[0]) * (y as f64 - a[1]) - (b[1] - a[1]) * (x as f64 - a[0])
                };
                let s = [side(0), side(1), side(2)];
                if s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0) {
                    dark[y * N + x] = true;
                }
            }
        }
    }
    dark.iter().filter(|d| **d).count() as f64 * step * step
}

/// Runs the gas until it stops changing. `progress` gets how far along it is
/// (0 to 1), now and then a coarse field, and the history so far.
pub fn run(
    mesh: &Mesh,
    s: &Settings,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<(Report, Field), String> {
    let began = Instant::now();
    check(s)?;
    let (axis, sign) = axis_of(&s.direction)?;
    let mut along = [0.0; 3];
    along[axis] = sign;
    let duct = s.kind == "duct";
    let air = Air::new(s.gamma);
    let speed = if duct { 0.0 } else { s.speed };
    let far = air.state(s.pressure_pa, s.temperature_k, along.map(|v| v * speed));
    let mach = air.mach(&far);
    if !duct && mach > 12.0 {
        return Err("Above Mach 12 air breaks up, which this solver does not know about.".into());
    }
    let mut room = lay_out(mesh, s, axis, sign, mach)?;
    let mut g = grid::build(&room.cuts, &room.plan, room.cell * 1e-3)?;

    let feed = |g: &Grid| -> Result<Case, String> { case(s, g, room.corner, far) };
    let ends = {
        let (lo, hi) = mesh.bounds();
        (lo[axis] as f64, hi[axis] as f64)
    };
    let first = feed(&g)?;
    let start: Vec<State> = g
        .centre
        .iter()
        .map(|c| {
            let at = room.corner[axis] + c[axis] * 1e3;
            if let Some(t) = &s.tube {
                let q = if (at - t.at_mm) * sign < 0.0 {
                    t.first
                } else {
                    t.second
                };
                return air.state(q[0], q[1], [0.0; 3]);
            }
            if !duct {
                return far;
            }
            if let Some(m) = s.inlet.mach {
                let (p, t, u) = first.feed.at_mach(&air, m);
                return air.state(p, t, along.map(|v| v * u));
            }
            // A guess: pressure falling evenly from one end to the other.
            let f = if sign > 0.0 {
                (at - ends.0) / (ends.1 - ends.0)
            } else {
                (ends.1 - at) / (ends.1 - ends.0)
            };
            let p0 = s.inlet.total_pressure_pa;
            let p = if s.inlet.mass_flow_kg_s.is_some() {
                s.outlet_pressure_pa
            } else {
                p0 * 0.95 + (s.outlet_pressure_pa.min(p0) - p0 * 0.95) * f
            };
            let u = 0.2 * air.sound(s.inlet.total_temperature_k);
            air.state(p, s.inlet.total_temperature_k, along.map(|v| v * u))
        })
        .collect();
    let skin = |g: &Grid| {
        let near = if duct {
            air.state(
                s.inlet.total_pressure_pa,
                s.inlet.total_temperature_k,
                [0.0; 3],
            )
        } else {
            far
        };
        (s.friction != "none").then(|| Skin::new(g, &near, s.friction == "turbulent"))
    };

    if let Some(t) = &s.tube {
        let mut solver = Solver::new(&g, first, start, skin(&g));
        let before = solver.mass();
        let (mut now, mut steps) = (0.0, 0);
        while now < t.seconds * (1.0 - 1e-9) {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled.".into());
            }
            now += solver.in_time(0.4, t.seconds - now);
            steps += 1;
            if steps % 20 == 0 {
                progress((now / t.seconds) as f32, None, &[]);
            }
            if steps > 200_000 {
                return Err("The time asked for takes too many steps.".into());
            }
        }
        solver.refresh();
        let mut r = Report {
            steps,
            converged: true,
            settled: true,
            mass_error: solver.mass() / before - 1.0,
            ..Report::default()
        };
        finish(mesh, s, &room, &solver, axis, sign, &mut r);
        let f = field(mesh, &room, &solver, axis, sign, &far, 700_000);
        r.seconds = began.elapsed().as_secs_f64();
        return Ok((r, f));
    }

    let area = shadow(mesh, axis) * 1e-6;
    let q = 0.5 * far.rho * speed * speed;
    let ref_area = s.ref_area_mm2.map_or(area, |a| a * 1e-6);
    let mut history: Vec<[f32; 2]> = Vec::new();
    let mut watched: Vec<[f32; 2]> = Vec::new();
    // A drag coefficient may well be zero; a stream is not.
    let least = if duct { 1e-30 } else { 0.02 };
    let most = if s.steps > 0 { s.steps } else { 1500 };
    // Rounds of finding the flow and dividing cells where it changes most.
    let rounds = if duct { 0 } else { s.adapt.min(6) };
    let mut state = start;
    let mut taken = 0;
    let mut report = Report::default();
    let mut the_case = Some(first);
    let mut worst: f64 = 0.0;
    for round in 0..=rounds {
        let last = round == rounds;
        let mut solver = Solver::new(&g, the_case.take().unwrap(), state, skin(&g));
        let limit = if last { most } else { (most / 4).min(150) };
        let mut cfl: f64 = if round == 0 { 1.0 } else { 5.0 };
        // The longest step allowed: shorter once the flow is seen to circle
        // round its steady state without getting there.
        let mut top = CFL;
        let mut earlier = f64::MAX;
        let mut at_freeze = 0.0;
        let (mut tally, mut before) = (Tally::default(), f64::MAX);
        let mut averaged = false;
        for step in 0..limit {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled.".into());
            }
            solver.sharp = round > 0 || step >= 40;
            let still = solver.towards_steady(cfl);
            if !still.is_finite() {
                return Err("The flow blew up. Use more cells, or a gentler case.".into());
            }
            if step > 5 {
                worst = worst.max(still);
            }
            if step >= 150 && step % 50 == 0 {
                if !solver.frozen && wander(&watched, 100, least) < 2e-3 {
                    solver.frozen = true;
                    at_freeze = still;
                } else if solver.frozen && still > 2.0 * at_freeze {
                    // Too early: the flow was still on the move.
                    solver.frozen = false;
                }
            }
            if step % 100 == 99 {
                if still > 0.8 * earlier && report.residual_drop < 3.0 {
                    top = (0.6 * top).max(10.0);
                }
                earlier = still;
            }
            let busy = solver.held as f64 / g.len() as f64;
            cfl = if busy > 1e-3 {
                (cfl * 0.8).max(1.0)
            } else {
                (cfl * 1.08).min(top)
            };
            taken += 1;
            let value = if duct {
                -solver.leaving(Kind::Inlet)[0]
            } else {
                push(&solver)
                    .0
                    .iter()
                    .zip(along)
                    .map(|(f, a)| f * a)
                    .sum::<f64>()
                    / (q * ref_area)
            };
            history.push([taken as f32, value as f32]);
            // The stream leaving a duct settles last.
            watched.push(if duct {
                [taken as f32, solver.leaving(Kind::Outlet)[1 + axis] as f32]
            } else {
                [taken as f32, value as f32]
            });
            report.residual_drop = (worst / still).log10();
            if taken % 10 == 0 {
                let share = taken as f32 / (limit + 150 * rounds) as f32;
                let f = (taken % 100 == 0)
                    .then(|| field(mesh, &room, &solver, axis, sign, &far, 100_000));
                progress(share.min(0.99), f, &history);
            }
            let drop = report.residual_drop;
            let still_enough = (drop > 3.0 && wander(&watched, 100, least) < 1e-3)
                || (drop > 2.2 && wander(&watched, 200, least) < 2e-4);
            if last && step > 120 && still_enough {
                report.converged = true;
                break;
            }
            // Behind a blunt end the air may never come to rest. Then the
            // mean over a hundred steps has to stop moving.
            solver.tally(&mut tally);
            if step % 100 == 99 {
                let mean = watched[watched.len() - 100..]
                    .iter()
                    .map(|v| v[1] as f64)
                    .sum::<f64>()
                    / 100.0;
                let moved = (mean - before).abs() / mean.abs().max(least);
                let swing = wander(&watched, 100, least);
                if last && step > 300 && drop > 1.0 && moved < 0.005 && swing < 0.05 {
                    solver.refresh();
                    solver.settle_for(&tally);
                    report.converged = true;
                    averaged = swing > 0.002;
                    break;
                }
                before = mean;
                tally = Tally::default();
            }
        }
        if last {
            if averaged {
                report.notes.push(format!(
                    "The flow does not come to rest: the {} swings by {:.1}%. Forces and flows through the ends are averages over the last 100 steps, the picture is of the last one.",
                    if duct { "stream leaving" } else { "drag" },
                    wander(&watched, 100, least) * 100.0
                ));
            } else {
                solver.refresh();
            }
            report.steps = taken;
            report.history = std::mem::take(&mut history);
            report.unsteadiness = wander(&watched, 100, least);
            finish(mesh, s, &room, &solver, axis, sign, &mut report);
            let points = match s.picture {
                0 => 700_000,
                n => n.min(20_000_000) as usize,
            };
            let f = field(mesh, &room, &solver, axis, sign, &far, points);
            report.seconds = began.elapsed().as_secs_f64();
            return Ok((report, f));
        }
        solver.refresh();
        let divide = busiest(&solver, &room, mesh);
        room.plan.divide.extend(divide);
        let finer = grid::build(&room.cuts, &room.plan, room.cell * 1e-3)?;
        let old = &solver;
        state = finer
            .centre
            .par_iter()
            .map(|c| {
                old.g
                    .at(c.map(|v| v / old.g.cell))
                    .map_or(far, |i| old.seen(i as usize, *c))
            })
            .collect();
        drop(solver);
        g = finer;
        the_case = Some(case(s, &g, room.corner, far)?);
    }
    unreachable!("the last round returns")
}

/// The largest step in time, over what the fastest wave needs to cross a cell.
const CFL: f64 = 50.0;

/// How far the last `n` values lie apart, over their mean or over `least` if
/// that is more.
fn wander(history: &[[f32; 2]], n: usize, least: f64) -> f64 {
    let tail = &history[history.len().saturating_sub(n)..];
    let (lo, hi) = tail
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v[1]), b.max(v[1])));
    let mean = tail.iter().map(|v| v[1] as f64).sum::<f64>() / tail.len().max(1) as f64;
    (hi - lo) as f64 / mean.abs().max(least)
}

/// The cells to divide next: those across which the pressure changes
/// most, near the body, until the grid would be twice as large. Pressure finds
/// shocks and expansions, and passes over the shear layers of a wake.
fn busiest(solver: &Solver, room: &Room, mesh: &Mesh) -> Vec<u64> {
    let g = solver.g;
    let (lo, hi) = mesh.bounds();
    let long = (0..3).map(|k| (hi[k] - lo[k]) as f64).fold(0.0, f64::max);
    let mut score: Vec<(f64, u64)> = g
        .whole()
        .filter_map(|(k, i)| {
            let i = i as usize;
            let off = (0..3)
                .map(|a| {
                    let x = room.corner[a] + g.centre[i][a] * 1e3;
                    (lo[a] as f64 - x).max(x - hi[a] as f64)
                })
                .fold(0.0, f64::max);
            if off > 1.5 * long {
                return None;
            }
            let s = &solver.now[i];
            let jump = solve::around(g, i)
                .map(|(j, _, _)| {
                    let o = solver.now[j].p;
                    (o - s.p).abs() / o.min(s.p)
                })
                .fold(0.0, f64::max);
            // Far off, a change matters less.
            let jump = jump / (1.0 + 2.0 * off / long);
            (jump > 0.04).then_some((jump, k))
        })
        .collect();
    score.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    score.truncate(g.len() / 7);
    score.into_iter().map(|s| s.1).collect()
}

/// Force of the pressure and of friction on the walls, N.
fn push(solver: &Solver) -> (P, P) {
    let (mut p, mut f) = ([0.0; 3], [0.0; 3]);
    let still = solver.case.far.p;
    for (n, e) in solver.g.edges.iter().enumerate() {
        if e.kind == Kind::Wall {
            let rub = solver.skin.as_ref().map_or([0.0; 3], |s| s.drag[n]);
            for k in 0..3 {
                p[k] += solver.out[n][1 + k] - rub[k] - still * e.area[k];
                f[k] += rub[k];
            }
        }
    }
    (p, f)
}

/// Works out the figures of a finished run.
fn finish(
    mesh: &Mesh,
    s: &Settings,
    room: &Room,
    solver: &Solver,
    axis: usize,
    sign: f64,
    r: &mut Report,
) {
    let duct = s.kind == "duct";
    let g = solver.g;
    let air = &solver.case.air;
    let far = &solver.case.far;
    let (lo, hi) = mesh.bounds();
    let (up, side) = match axis {
        0 => (2, 1),
        1 => (2, 0),
        _ => (1, 0),
    };
    let (pressed, rubbed) = push(solver);
    let force: P = std::array::from_fn(|k| pressed[k] + rubbed[k]);
    r.force_n = force;
    r.drag_n = force[axis] * sign;
    r.lift_n = force[up];
    r.side_n = force[side];
    r.moment_about_mm = s
        .moment_about_mm
        .unwrap_or_else(|| std::array::from_fn(|k| 0.5 * (lo[k] + hi[k]) as f64));
    let still = far.p;
    for (n, e) in g.edges.iter().enumerate() {
        if e.kind == Kind::Wall {
            let a: P =
                std::array::from_fn(|k| room.corner[k] + e.centre[k] * 1e3 - r.moment_about_mm[k]);
            let f: P = std::array::from_fn(|k| solver.out[n][1 + k] - still * e.area[k]);
            r.moment_nmm[0] += a[1] * f[2] - a[2] * f[1];
            r.moment_nmm[1] += a[2] * f[0] - a[0] * f[2];
            r.moment_nmm[2] += a[0] * f[1] - a[1] * f[0];
        }
    }
    r.frontal_area_mm2 = shadow(mesh, axis);
    r.ref_area_mm2 = s.ref_area_mm2.unwrap_or(r.frontal_area_mm2);
    r.ref_length_mm = s.ref_length_mm.unwrap_or((hi[axis] - lo[axis]) as f64);
    r.cell_mm = room.cell;
    r.cells = g.len();
    r.grid = std::array::from_fn(|k| (room.plan.roots[k] << room.plan.finest) as usize);
    r.mach_max = solver.now.iter().map(|s| air.mach(s)).fold(0.0, f64::max);
    r.heat_w = solver.case.burners.iter().map(|b| b.power).sum();
    r.disc_force_n = solver.case.discs.iter().map(|d| d.force[axis] * sign).sum();
    r.disc_power_w = solver.case.discs.iter().map(|d| d.power).sum();
    r.cp_vertex = vec![0.0; mesh.verts.len()];
    if let Some(k) = &solver.skin {
        let (mut sum, mut area) = (0.0, 0.0);
        for (n, e) in g.edges.iter().enumerate() {
            if e.kind == Kind::Wall {
                sum += k.y_plus[n] * e.size;
                area += e.size;
            }
        }
        r.y_plus = sum / area.max(1e-30);
    }

    let mut reference = *far;
    if duct {
        stations(s, room, solver, axis, sign, r);
        reference = ends(solver, axis, sign, r);
        let length = 4.0
            * r.stations
                .iter()
                .map(|s| s.area_mm2)
                .fold(f64::MAX, f64::min)
            * 1e-6;
        let wide = (length / std::f64::consts::PI).sqrt();
        r.mach = r.stations.first().map_or(0.0, |s| s.mach);
        r.reynolds = r.mass_in_kg_s
            / (wide * std::f64::consts::FRAC_PI_4 * Air::viscosity(s.inlet.total_temperature_k));
    } else {
        let q = 0.5 * far.rho * speed2(far.u);
        let qa = q * r.ref_area_mm2 * 1e-6;
        r.cd = r.drag_n / qa;
        r.cl = r.lift_n / qa;
        r.cs = r.side_n / qa;
        r.cd_pressure = pressed[axis] * sign / qa;
        r.cd_friction = rubbed[axis] * sign / qa;
        r.cd_rear = g
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == Kind::Wall && e.area[axis] * sign < 0.0)
            .map(|(n, e)| {
                let rub = solver.skin.as_ref().map_or(0.0, |s| s.drag[n][axis]);
                (solver.out[n][1 + axis] - rub - still * e.area[axis]) * sign / qa
            })
            .sum();
        r.cm = r.moment_nmm.map(|m| m / (qa * r.ref_length_mm));
        r.ld = if r.drag_n != 0.0 {
            r.lift_n / r.drag_n
        } else {
            0.0
        };
        r.mach = air.mach(far);
        r.reynolds =
            far.rho * speed2(far.u).sqrt() * r.ref_length_mm * 1e-3 / Air::viscosity(far.t);
        r.thrust_n = r.disc_force_n - r.drag_n;
    }
    // Pressure at the mesh's corners, read a third of a cell off the wall.
    let q = 0.5 * reference.rho * speed2(reference.u);
    if q > 0.0 {
        let mut out: Vec<V3> = vec![[0.0; 3]; mesh.verts.len()];
        for t in 0..mesh.tris.len() {
            for v in mesh.tris[t] {
                out[v as usize] = add(out[v as usize], mesh.face_normal(t));
            }
        }
        let to = if duct { -0.4 } else { 0.4 } * room.cell as f32;
        r.cp_vertex = mesh
            .verts
            .par_iter()
            .zip(&out)
            .map(|(v, n)| {
                let x = add(*v, mul(norm(*n), to));
                let at: P = std::array::from_fn(|k| (x[k] as f64 - room.corner[k]) / room.cell);
                g.at(at).map_or(0.0, |i| {
                    ((solver.seen(i as usize, at.map(|v| v * g.cell)).p - reference.p) / q) as f32
                })
            })
            .collect();
    }
    judge(s, room, solver, r);
}

/// Averages over the outlet and inlet of a duct; returns the state leaving.
fn ends(solver: &Solver, axis: usize, sign: f64, r: &mut Report) -> State {
    let air = &solver.case.air;
    let still = solver.case.far.p;
    r.mass_in_kg_s = -solver.leaving(Kind::Inlet)[0];
    let out = solver.leaving(Kind::Outlet);
    r.mass_out_kg_s = out[0];
    if r.mass_in_kg_s > 0.0 {
        r.mass_error = (r.mass_out_kg_s - r.mass_in_kg_s) / r.mass_in_kg_s;
    }
    let mean = |kind: Kind| -> ([f64; 6], f64, f64) {
        // Mach, speed, temperature, total pressure and temperature by mass.
        let (mut sum, mut mass, mut area) = ([0.0; 6], 0.0, 0.0);
        for (e, f) in solver.g.edges.iter().zip(&solver.out) {
            if e.kind != kind {
                continue;
            }
            let i = e.cell as usize;
            let inner = solver.seen(i, e.centre);
            let n = e.area.map(|v| v / e.size.max(1e-300));
            let s = if kind == Kind::Inlet {
                solver.case.feed.state(air, &inner, n.map(|v| -v))
            } else {
                flux::outlet(air, &inner, n, solver.case.outlet_p)
            };
            let m = f[0].abs();
            let v = [
                air.mach(&s),
                speed2(s.u).sqrt(),
                s.t,
                air.total_p(&s),
                air.total_t(&s),
            ];
            for k in 0..5 {
                sum[k] += m * v[k];
            }
            sum[5] += s.p * e.size;
            mass += m;
            area += e.size;
        }
        for k in 0..5 {
            sum[k] /= mass.max(1e-300);
        }
        sum[5] /= area.max(1e-300);
        (sum, mass, area)
    };
    let (a, _, _) = mean(Kind::Inlet);
    let (b, _, area) = mean(Kind::Outlet);
    (r.total_pressure_in_pa, r.total_temperature_in_k) = (a[3], a[4]);
    (r.total_pressure_out_pa, r.total_temperature_out_k) = (b[3], b[4]);
    (
        r.exit_mach,
        r.exit_velocity_m_s,
        r.exit_temperature_k,
        r.exit_pressure_pa,
    ) = (b[0], b[1], b[2], b[5]);
    if a[3] > 0.0 {
        r.total_pressure_loss = 1.0 - b[3] / a[3];
    }
    r.thrust_n = out[1 + axis] * sign - still * area;
    let mut u = [0.0; 3];
    u[axis] = sign * b[1];
    if b[2] > 0.0 && b[5] > 0.0 {
        air.state(b[5], b[2], u)
    } else {
        solver.now[0]
    }
}

/// Averages over slices across a duct.
fn stations(s: &Settings, room: &Room, solver: &Solver, axis: usize, sign: f64, r: &mut Report) {
    let g = solver.g;
    let air = &solver.case.air;
    let layers = room.plan.roots[axis] as usize;
    let thick = layers.div_ceil(200);
    let count = layers.div_ceil(thick);
    let mut sums = vec![[0.0; 8]; count];
    for i in 0..g.len() {
        let w = &solver.now[i];
        let n = ((g.centre[i][axis] / g.cell) as usize / thick).min(count - 1);
        let v = g.volume[i];
        let m = w.rho * w.u[axis] * sign * v;
        let e = [
            v,
            m,
            m * air.mach(w),
            w.p * v,
            m * w.t,
            m * air.total_p(w),
            m * air.total_t(w),
            m * w.u[axis] * sign,
        ];
        for k in 0..8 {
            sums[n][k] += e[k];
        }
    }
    let wide = thick as f64 * g.cell;
    r.stations = sums
        .iter()
        .enumerate()
        .filter(|(_, e)| e[0] > 0.0)
        .map(|(n, e)| {
            let m = if e[1].abs() > 1e-30 { e[1] } else { 1e-30 };
            Station {
                at_mm: room.corner[axis] + (n as f64 + 0.5) * thick as f64 * room.cell,
                area_mm2: e[0] / wide * 1e6,
                mass_flow_kg_s: e[1] / wide,
                mach: e[2] / m,
                pressure_pa: e[3] / e[0],
                temperature_k: e[4] / m,
                total_pressure_pa: e[5] / m,
                total_temperature_k: e[6] / m,
                velocity_m_s: e[7] / m,
            }
        })
        .collect();
    if s.tube.is_some() {
        // Gas at rest carries no mass to average by.
        let mut t = vec![[0.0; 3]; count];
        for i in 0..g.len() {
            let w = &solver.now[i];
            let n = ((g.centre[i][axis] / g.cell) as usize / thick).min(count - 1);
            t[n][0] += g.volume[i];
            t[n][1] += g.volume[i] * w.t;
            t[n][2] += g.volume[i] * w.u[axis] * sign;
        }
        for (s, t) in r.stations.iter_mut().zip(&t) {
            s.temperature_k = t[1] / t[0];
            s.velocity_m_s = t[2] / t[0];
            s.mach = s.velocity_m_s / air.sound(s.temperature_k);
            s.total_pressure_pa = s.pressure_pa;
            s.total_temperature_k = s.temperature_k;
        }
    }
    if sign < 0.0 {
        r.stations.reverse();
    }
}

/// Says what the run did, and which figures it cannot stand behind or has no
/// use for.
fn judge(s: &Settings, room: &Room, solver: &Solver, r: &mut Report) {
    let duct = s.kind == "duct";
    let g = solver.g;
    let mut held: Vec<(&str, String)> = Vec::new();
    let mut hold = |names: &[&'static str], why: &str| {
        for n in names {
            if !held.iter().any(|h| h.0 == *n) {
                held.push((n, why.to_string()));
            }
        }
    };
    const FORCES: [&str; 15] = [
        "drag_n",
        "lift_n",
        "side_n",
        "cd",
        "cl",
        "cs",
        "cm",
        "ld",
        "cd_pressure",
        "cd_friction",
        "cd_rear",
        "force_n",
        "moment_nmm",
        "thrust_n",
        "cp_vertex",
    ];
    const STREAM: [&str; 15] = [
        "mass_in_kg_s",
        "mass_out_kg_s",
        "mass_error",
        "exit_mach",
        "exit_velocity_m_s",
        "exit_pressure_pa",
        "exit_temperature_k",
        "total_pressure_in_pa",
        "total_pressure_out_pa",
        "total_pressure_loss",
        "total_temperature_in_k",
        "total_temperature_out_k",
        "stations",
        "thrust_n",
        "force_n",
    ];
    // What this kind of run does not have at all.
    if duct {
        let none = "a duct has no wind to measure it by";
        hold(
            &["cd", "cl", "cs", "cm", "ld", "cd_pressure", "cd_friction"],
            none,
        );
    } else {
        hold(&STREAM[..13], "only a duct has an inlet and an outlet");
    }
    if s.friction == "none" {
        hold(&["cd_friction", "y_plus"], "the run is without friction");
    }
    if s.discs.is_empty() {
        hold(&["disc_power_w", "disc_force_n"], "there is no disc");
    }
    if s.heat.is_empty() {
        hold(&["heat_w"], "no heat is added");
    }

    if s.tube.is_some() {
        // Its mass error is real: how much gas the walls and the time steps
        // made or lost.
        for n in STREAM
            .iter()
            .filter(|n| !["mass_error", "stations", "force_n"].contains(n))
        {
            hold(&[n], "a shock tube has no openings");
        }
        hold(
            &["residual_drop", "unsteadiness"],
            "the run is in time, not towards a steady flow",
        );
    } else {
        let moved = if duct { "stream leaving" } else { "drag" };
        r.converged &= r.mass_error.abs() < 0.005;
        r.settled = r.converged;
        if !r.converged {
            let why = format!(
                "the run has not converged: over its last 100 steps the {moved} still moved by {:.1}%, the imbalance in the cells fell by {:.1} powers of ten{}",
                r.unsteadiness * 100.0,
                r.residual_drop,
                if duct {
                    format!(
                        ", and {:.1}% of the mass went missing",
                        r.mass_error.abs() * 100.0
                    )
                } else {
                    String::new()
                }
            );
            hold(if duct { &STREAM } else { &FORCES }, &why);
            hold(&["mach_max", "moment_nmm", "cp_vertex"], &why);
        }
    }

    let thin = room.cuts.thin();
    if thin > 0.03 {
        let why = format!(
            "in {:.0}% of the cells at the surface a wall is thinner than a cell of {:.2} mm, and gas leaks through it",
            thin * 100.0,
            room.cell
        );
        hold(if duct { &STREAM } else { &FORCES }, &why);
    }
    if duct && s.tube.is_none() {
        let narrow = r
            .stations
            .iter()
            .map(|s| s.area_mm2)
            .fold(f64::MAX, f64::min);
        let across = (narrow * 4.0 / std::f64::consts::PI).sqrt() / room.cell;
        r.notes.push(format!(
            "The narrowest place is {across:.0} cells across. Ten and more are needed for figures good to 1 or 2%."
        ));
        if across < 6.0 {
            let why = format!(
                "only {across:.1} cells lie across the narrowest place, and 6 are the least"
            );
            hold(&STREAM, &why);
        }
    }
    if !duct && s.friction == "none" && r.mach < 1.0 {
        let why = "below the speed of sound the drag of a body comes from friction and the wake it leaves, and this run has no friction";
        hold(&["drag_n", "cd", "cd_pressure", "ld", "thrust_n"], why);
    }
    let rear = r.cd_rear / r.cd.abs().max(1e-9);
    // Only a sphere has been measured, and only from Mach 2 did its drag fit.
    if !duct && rear > if r.mach < 1.75 { 0.1 } else { 0.3 } {
        let why = format!(
            "{:.0}% of it is suction behind the body, which this solver gets too strong or too weak because it does not see where the air comes off: on a sphere the drag was 14 to 34% high from Mach 1.5 to 1 and 39% low at Mach 0.8",
            rear * 100.0
        );
        hold(
            &["drag_n", "cd", "cd_pressure", "cd_rear", "ld", "thrust_n"],
            &why,
        );
    }
    let hottest = solver.now.iter().map(|s| s.t).fold(0.0, f64::max);
    if hottest > 2500.0 {
        r.notes.push(format!(
            "The gas reaches {hottest:.0} K. From about 2500 K air breaks up and takes in more heat than this solver knows, so the real gas is cooler."
        ));
        if r.total_temperature_out_k > 2500.0 {
            hold(
                &["exit_temperature_k", "total_temperature_out_k"],
                "above 2500 K air breaks up, which is not modelled",
            );
        }
    }
    if !s.heat.is_empty() {
        r.notes.push("Heat is put in evenly over its region. Nothing burns: no fuel is added and the gas stays air.".into());
    }
    if !s.discs.is_empty() {
        r.notes.push("Discs stand in for blades: they push, turn and work on the gas evenly over their area, without wakes, tip leaks or stall.".into());
    }
    if s.friction == "turbulent" {
        r.notes.push(format!(
            "Friction comes from a law of the wall fed {:.0} wall units off it (30 to 300 suit it best; at 5500 it was still within 10%), with the Spalart-Allmaras model of turbulence, turbulent from the start.",
            r.y_plus
        ));
        if r.y_plus > 10_000.0 {
            hold(
                &["cd_friction"],
                "the cells are too coarse for the law of the wall",
            );
        }
    }
    r.notes.push(format!(
        "{} cells, the finest {:.3} mm; {} slivers at the surface were joined to a neighbour{}.",
        g.len(),
        room.cell,
        g.joined,
        if g.pockets > 0 {
            format!(", and {} cells no air gets to were left out", g.pockets)
        } else {
            String::new()
        }
    ));
    r.withheld = held
        .into_iter()
        .map(|(n, why)| format!("{n}: {why}"))
        .collect();
}

/// The flow on a regular grid of at most `most` points.
fn field(
    mesh: &Mesh,
    room: &Room,
    solver: &Solver,
    axis: usize,
    sign: f64,
    far: &State,
    most: usize,
) -> Field {
    let g = solver.g;
    let air = &solver.case.air;
    let duct = !g.edges.iter().any(|e| e.kind == Kind::Far);
    let (lo, hi) = mesh.bounds();
    let (mut lo, mut hi) = (lo.map(f64::from), hi.map(f64::from));
    let long = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
    if !duct {
        for k in 0..3 {
            lo[k] -= 0.6 * long;
            hi[k] += 0.6 * long;
        }
        if sign > 0.0 {
            hi[axis] += long;
        } else {
            lo[axis] -= long;
        }
    }
    let block: f64 = (0..3).map(|k| hi[k] - lo[k]).product();
    let step = (block / most as f64).cbrt();
    // Where they are few enough, the points are the middles of the solver's
    // own finest cells, and nothing is lost between two of them.
    let own = step <= room.cell;
    let step = if own { room.cell } else { step * 1.02 };
    let dims: [usize; 3] = std::array::from_fn(|k| {
        let n = (hi[k] - lo[k]) / step;
        (if own { n.round() } else { n.ceil() }).max(1.0) as usize
    });
    let origin: P = std::array::from_fn(|k| {
        let first = 0.5 * (lo[k] + hi[k] - (dims[k] as f64 - 1.0) * step);
        if own {
            let n = ((first - room.corner[k]) / step - 0.5).round();
            room.corner[k] + (n + 0.5) * step
        } else {
            first
        }
    });
    let reference = if duct {
        let mut r = Report::default();
        ends(solver, axis, sign, &mut r)
    } else {
        *far
    };
    let speed = speed2(reference.u).sqrt().max(1e-9);
    let q = 0.5 * reference.rho * speed * speed;
    let found: Vec<Option<State>> = (0..dims.iter().product::<usize>())
        .into_par_iter()
        .map(|n| {
            let c = [n % dims[0], n / dims[0] % dims[1], n / dims[0] / dims[1]];
            let at: P = std::array::from_fn(|k| {
                (origin[k] + c[k] as f64 * step - room.corner[k]) / room.cell
            });
            // A cut cell reaches into the wall: only the gas side counts.
            g.at(at).and_then(|i| {
                let i = i as usize;
                let x = at.map(|v| v * g.cell);
                let behind = (g.edge_first[i]..g.edge_first[i + 1]).any(|e| {
                    let e = &g.edges[e as usize];
                    let d: f64 = (0..3).map(|k| (x[k] - e.centre[k]) * e.area[k]).sum();
                    e.kind == Kind::Wall && d > 0.0
                });
                (!behind).then(|| solver.seen(i, x))
            })
        })
        .collect();
    // Pressure and temperature run a little way into the wall, so that a
    // picture's colours do not break off at it.
    let mut shown: Vec<Option<(f64, f64)>> = found.iter().map(|s| s.map(|s| (s.p, s.t))).collect();
    for _ in 0..2 {
        let old = &shown;
        shown = (0..old.len())
            .into_par_iter()
            .map(|n| {
                if old[n].is_some() {
                    return old[n];
                }
                let c = [n % dims[0], n / dims[0] % dims[1], n / dims[0] / dims[1]];
                let stride = [1, dims[0], dims[0] * dims[1]];
                let (mut p, mut t, mut m) = (0.0, 0.0, 0.0);
                for k in 0..3 {
                    let below = (c[k] > 0).then(|| n - stride[k]);
                    let above = (c[k] + 1 < dims[k]).then(|| n + stride[k]);
                    for j in [below, above].into_iter().flatten() {
                        if let Some(v) = old[j] {
                            p += v.0;
                            t += v.1;
                            m += 1.0;
                        }
                    }
                }
                (m > 0.0).then(|| (p / m, t / m))
            })
            .collect();
    }
    let shown: Vec<(f64, f64)> = shown
        .into_iter()
        .map(|s| s.unwrap_or((reference.p, reference.t)))
        .collect();
    Field {
        flow: cfd::Field {
            origin: origin.map(|v| v as f32),
            cell: step as f32,
            dims,
            data: found
                .iter()
                .zip(&shown)
                .map(|(s, w)| {
                    let u = s.map_or([0.0; 3], |s| s.u);
                    [
                        (u[0] / speed) as f32,
                        (u[1] / speed) as f32,
                        (u[2] / speed) as f32,
                        ((w.0 - reference.p) / q) as f32,
                    ]
                })
                .collect(),
        },
        temperature_k: shown.iter().map(|s| s.1 as f32).collect(),
        pressure_pa: shown.iter().map(|s| s.0 as f32).collect(),
        mach: found
            .iter()
            .map(|s| s.map_or(0.0, |s| air.mach(&s)) as f32)
            .collect(),
    }
}
