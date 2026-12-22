//! The body's skin: the pressure on it, and the friction a boundary layer
//! would put on it.
//!
//! The grid's cells are far thicker than a boundary layer at the Reynolds
//! numbers of interest, so the friction the grid itself gives is that of its
//! cells, not of the air: measured, about three times too much on a smooth
//! slender body. What the grid does get right is the speed of the air just
//! outside the boundary layer. So friction is worked out from that, the way
//! it is done by hand: the flat-plate laws of Blasius (smooth layer) and
//! Prandtl (turbulent layer) with the local outer speed and the distance the
//! air has run along the body.

use super::Nest;

/// The Reynolds number, on the distance run, at which a boundary layer
/// turns turbulent on a smooth body in clean air.
pub(super) const TRANSITION: f64 = 5e5;

pub(super) struct Skin<'a> {
    pub nest: &'a Nest,
    /// The averaged flow of a cell of a grid: velocity, change of density.
    pub get: &'a (dyn Fn(usize, usize) -> [f32; 4] + Sync),
    /// Cell size of the finest grid, mm.
    pub h: f64,
    /// Wind speed and the air's true viscosity, in the finest grid's units.
    pub speed: f64,
    pub viscosity: f64,
    /// The Reynolds number on the run at which the layer turns turbulent.
    pub transition: f64,
}

/// What the wind does at one point of the skin.
#[derive(Clone, Copy, Default)]
pub(super) struct Touch {
    /// Pressure coefficient.
    pub cp: f32,
    /// Friction over the wind's dynamic pressure, as a vector along the skin.
    pub cf: [f32; 3],
    /// The first cell's height in wall units, from that friction.
    pub y_plus: f32,
}

impl Skin<'_> {
    /// The flow `far` cells off the surface at `p` along the outward normal
    /// `n`, or a little further if that is still in the body.
    fn off(&self, p: [f64; 3], n: [f64; 3], far: f64) -> Option<[f32; 4]> {
        [far, far + 0.5, far + 1.0, far + 2.0].iter().find_map(|d| {
            let at = [0, 1, 2].map(|k| p[k] + n[k] * d * self.h);
            self.nest.probe(self.get, at)
        })
    }

    /// Pressure and friction at `p`, with the outward normal `n` and the
    /// distance `run` (mm) the air has come along the body.
    pub fn touch(&self, p: [f64; 3], n: [f64; 3], run: f64) -> Option<Touch> {
        let near = self.off(p, n, 0.75)?;
        let cp = near[3] as f64 * 2.0 / (3.0 * self.speed * self.speed);
        // The speed outside the boundary layer, along the skin.
        let mut touch = Touch {
            cp: cp as f32,
            ..Touch::default()
        };
        let Some(outer) = self.off(p, n, 2.5) else {
            return Some(touch);
        };
        let u = [outer[0] as f64, outer[1] as f64, outer[2] as f64];
        let through = u[0] * n[0] + u[1] * n[1] + u[2] * n[2];
        let along = [0, 1, 2].map(|k| u[k] - through * n[k]);
        let edge = (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).sqrt();
        if edge < 1e-6 * self.speed {
            return Some(touch);
        }
        // Not less than a cell: the laws have no end at the very front.
        let run = (run / self.h).max(1.0);
        let re = (edge * run / self.viscosity).max(1.0);
        let local = if re < self.transition {
            0.664 / re.sqrt()
        } else {
            0.0592 / re.powf(0.2)
        };
        // On the wind's dynamic pressure, not the local one.
        let cf = local * (edge / self.speed).powi(2);
        touch.cf = [0, 1, 2].map(|k| (cf * along[k] / edge) as f32);
        let grip = self.speed * (cf / 2.0).sqrt();
        touch.y_plus = (0.5 * grip / self.viscosity) as f32;
        Some(touch)
    }
}

/// Sums over the skin, in mm2: divide by the reference area for coefficients.
#[derive(Default, Clone, Copy)]
pub(super) struct Sums {
    /// Minus pressure coefficient times area times normal.
    pub pressure: [f64; 3],
    pub friction: [f64; 3],
    /// Wetted area, and the area for which the flow could be read.
    pub area: f64,
    pub read: f64,
    /// Area-weighted mean and the largest y+.
    pub y_plus: f64,
    pub y_plus_top: f64,
}

/// Go over the skin triangle by triangle, in pieces no larger than about
/// two cells. `run_at` gives the distance the air has come along the body
/// to a point; `outward` is -1 where the axes were mirrored.
pub(super) fn sums(
    skin: &Skin,
    tris: &[[[f64; 3]; 3]],
    outward: f64,
    run_at: &(dyn Fn([f64; 3]) -> f64 + Sync),
) -> Sums {
    use rayon::prelude::*;
    tris.par_iter()
        .map(|t| {
            let mut s = Sums::default();
            let (e1, e2) = (
                [0, 1, 2].map(|k| t[1][k] - t[0][k]),
                [0, 1, 2].map(|k| t[2][k] - t[0][k]),
            );
            let cross = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let twice = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            if twice <= 0.0 {
                return s;
            }
            let n = cross.map(|c| outward * c / twice);
            let longest = [e1, e2, [0, 1, 2].map(|k| e2[k] - e1[k])]
                .iter()
                .map(|e| (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt())
                .fold(0.0, f64::max);
            let parts = ((longest / (2.0 * skin.h)).ceil() as usize).clamp(1, 48);
            let piece = twice / 2.0 / (parts * parts) as f64;
            // The middles of the small triangles a triangle splits into.
            for i in 0..parts {
                for j in 0..(2 * (parts - i) - 1) {
                    let (a, b) = if j % 2 == 0 {
                        (i as f64 + 1.0 / 3.0, (j / 2) as f64 + 1.0 / 3.0)
                    } else {
                        (i as f64 + 2.0 / 3.0, (j / 2) as f64 + 2.0 / 3.0)
                    };
                    let (a, b) = (a / parts as f64, b / parts as f64);
                    let p = [0, 1, 2].map(|k| t[0][k] + a * e1[k] + b * e2[k]);
                    s.area += piece;
                    let Some(touch) = skin.touch(p, n, run_at(p)) else {
                        continue;
                    };
                    s.read += piece;
                    for k in 0..3 {
                        s.pressure[k] -= touch.cp as f64 * piece * n[k];
                        s.friction[k] += touch.cf[k] as f64 * piece;
                    }
                    s.y_plus += touch.y_plus as f64 * piece;
                    s.y_plus_top = s.y_plus_top.max(touch.y_plus as f64);
                }
            }
            s
        })
        .reduce(Sums::default, |a, b| Sums {
            pressure: std::array::from_fn(|k| a.pressure[k] + b.pressure[k]),
            friction: std::array::from_fn(|k| a.friction[k] + b.friction[k]),
            area: a.area + b.area,
            read: a.read + b.read,
            y_plus: a.y_plus + b.y_plus,
            y_plus_top: a.y_plus_top.max(b.y_plus_top),
        })
}

/// Pressure coefficient and size of the friction coefficient at each corner
/// of the mesh, along the average of the normals of the triangles around it.
/// Corners where the flow could not be read get zero.
pub(super) fn corners(
    skin: &Skin,
    points: &[[f64; 3]],
    tris: &[[u32; 3]],
    outward: f64,
    run_at: &(dyn Fn([f64; 3]) -> f64 + Sync),
) -> (Vec<f32>, Vec<f32>) {
    use rayon::prelude::*;
    let mut normals = vec![[0.0f64; 3]; points.len()];
    for t in tris {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let (e1, e2) = (
            [0, 1, 2].map(|k| b[k] - a[k]),
            [0, 1, 2].map(|k| c[k] - a[k]),
        );
        let cross = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        for i in t {
            for k in 0..3 {
                normals[*i as usize][k] += outward * cross[k];
            }
        }
    }
    points
        .par_iter()
        .zip(&normals)
        .map(|(p, n)| {
            let size = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if size <= 0.0 {
                return (0.0, 0.0);
            }
            let n = n.map(|v| v / size);
            match skin.touch(*p, n, run_at(*p)) {
                Some(t) => (
                    t.cp,
                    (t.cf[0] * t.cf[0] + t.cf[1] * t.cf[1] + t.cf[2] * t.cf[2]).sqrt(),
                ),
                None => (0.0, 0.0),
            }
        })
        .unzip()
}
