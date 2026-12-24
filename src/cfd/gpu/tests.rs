//! The shaders against the CPU's own steps, cell by cell, on small nests.
//! What a whole run gives is compared in `tests/cfd_gpu.rs`.

use super::super::{C, LATTICE_SPEED, Level, Link, Nest, P, Q, SMAGORINSKY, populations, rim};
use super::*;

/// The chip, or None with a printed word where there is none. The tests
/// share it, and it does one run at a time.
fn chip() -> Option<Arc<Chip>> {
    match open() {
        Ok(chip) => Some(chip),
        Err(why) => {
            println!("skipped: {why}");
            None
        }
    }
}

#[derive(Clone, Copy)]
struct Setting {
    ground: bool,
    turbulent: bool,
    body: bool,
    speed: f32,
}

/// Three grids inside each other, with a block in the finest whose links
/// have walls at all distances, facing all ways.
fn nest(s: Setting) -> Nest {
    let floor = |lo: i64| if s.ground { 0 } else { lo };
    // First and one past the last cell of each grid, in its own cells.
    let boxes = [
        [[-16, -10, floor(-10)], [16, 10, 10]],
        [[-16, -10, floor(-10)], [16, 10, 10]],
        [[-16, -10, floor(-10)], [16, 10, 10]],
    ];
    let mut seed = 1u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    let slippery = s.ground && s.turbulent;
    let mut levels = Vec::new();
    for l in 0..3 {
        let b: [[i64; 3]; 2] = boxes[l];
        let edge = rim(l == 0, s.ground);
        let n = [0, 1, 2].map(|k| (b[1][k] - b[0][k]) as usize + edge[k][0] + edge[k][1]);
        let lo = [0, 1, 2].map(|k| edge[k][0]);
        let hi = [0, 1, 2].map(|k| n[k] - edge[k][1]);
        let scale = (4 >> l) as f64;
        let mut solid = Vec::new();
        let mut links = vec![Vec::new(); n[2]];
        let mut rows = vec![vec![0u32; n[1] + 1]; n[2]];
        let mut runs = vec![Vec::new(); n[2]];
        if l == 2 && s.body {
            // On the floor, or two cells above it, there is a gap to flow in.
            let inside = |p: [i64; 3]| {
                (12..20).contains(&p[0])
                    && (9..15).contains(&p[1])
                    && (if s.ground { 3..9 } else { 9..15 }).contains(&p[2])
            };
            let at = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
            solid = vec![false; n.iter().product()];
            for z in 0..n[2] {
                for y in 0..n[1] {
                    rows[z][y] = links[z].len() as u32;
                    for x in 0..n[0] {
                        let p = [x as i64, y as i64, z as i64];
                        solid[at(x, y, z)] = inside(p);
                        if inside(p) {
                            continue;
                        }
                        for (i, c) in C.iter().enumerate().skip(1) {
                            let c = c.map(|v| v as i64);
                            if !inside(std::array::from_fn(|k| p[k] - c[k])) {
                                continue;
                            }
                            let far: [i64; 3] = std::array::from_fn(|k| p[k] + c[k]);
                            let n = [random() - 0.5, random() - 0.5, random() - 0.5];
                            links[z].push(Link {
                                x: x as u32,
                                dir: i as u8,
                                far: !(s.ground && far[2] == 0) && !inside(far),
                                q: random().max(0.02),
                                n: crate::mesh::norm(n),
                            });
                        }
                    }
                    if inside([12, y as i64, z as i64]) {
                        runs[z].push([y as u32, 12, 20]);
                    }
                }
                rows[z][n[1]] = links[z].len() as u32;
            }
        }
        let nu = 0.002 / scale;
        levels.push(Level {
            n,
            h: scale,
            origin: [0, 1, 2].map(|k| (b[0][k] as f64 - lo[k] as f64 + 0.5) * scale),
            lo,
            hi,
            at: if l == 0 {
                [0; 3]
            } else {
                let around = rim(l == 1, s.ground);
                [0, 1, 2].map(|k| (b[0][k] / 2 - boxes[l - 1][0][k]) as usize + around[k][0])
            },
            kids: if l < 2 { vec![l + 1] } else { Vec::new() },
            holes: boxes
                .get(l + 1)
                .into_iter()
                .map(|finer| {
                    [0, 1].map(|e| {
                        [0, 1, 2].map(|k| (finer[e][k] / 2 - b[0][k]) as usize + edge[k][0])
                    })
                })
                .collect(),
            ratio: scale,
            cut: None,
            wall: None,
            solid,
            links,
            rows,
            runs,
            ground: s.ground,
            slippery,
            outer: l == 0,
            pivot: [15.5, 11.5, 11.5],
            speed: s.speed,
            tau: (0..n[0])
                .map(|x| (0.5 + 3.0 * nu) as f32 + if l == 0 && x > 28 { 0.05 } else { 0.0 })
                .collect(),
            les: if s.turbulent {
                (18.0 * 2f64.sqrt() * SMAGORINSKY * SMAGORINSKY) as f32
            } else {
                0.0
            },
        });
    }
    let now: Vec<Vec<f32>> = levels.iter().map(|l| l.start()).collect();
    Nest {
        old: now.clone(),
        now,
        trunk: levels.len() - 1,
        swings: levels.iter().map(|_| None).collect(),
        levels,
        force: [0.0; 9],
        datum: [0.0; 3],
        view: [[[-8.0; 3], [8.0; 3]]; 2],
    }
}

impl Runner {
    /// A grid's populations, slab by slab as the CPU keeps them.
    fn populations(&mut self, l: usize, level: &Level, half: bool) -> Vec<Vec<f32>> {
        self.settle().unwrap();
        let plane = level.n[0] * level.n[1];
        let g = &self.grids[l];
        let total = plane * (level.n[2] + g.spare);
        let up = if l == 0 && self.side == 1 { 0 } else { g.spare };
        let stage = self.chip.stage(1 << 22);
        (0..Q)
            .map(|i| {
                let part = &g.parts[i / shader::SHARE];
                let mut words = vec![0u32; part.size() as usize / 4];
                self.chip
                    .read(part, &stage, as_bytes_mut(&mut words))
                    .unwrap();
                let from = (i % shader::SHARE) * total + up * plane;
                (from..from + level.cells())
                    .map(|k| {
                        if half {
                            small((words[k / 2] >> (16 * (k % 2))) as u16) / 32768.0
                        } else {
                            f32::from_bits(words[k])
                        }
                    })
                    .collect()
            })
            .collect()
    }
}

/// A 16-bit number.
fn small(bits: u16) -> f32 {
    let (sign, power, rest) = (bits >> 15, bits >> 10 & 31, (bits & 1023) as f32);
    let size = if power == 0 {
        rest / 1024.0 * 2f32.powi(-14)
    } else {
        (1.0 + rest / 1024.0) * 2f32.powi(power as i32 - 15)
    };
    if sign == 1 { -size } else { size }
}

/// The cells that hold something: not those a finer grid has taken over,
/// nor those under the floor.
fn live(level: &Level) -> Vec<usize> {
    let [nx, ny, _] = level.n;
    (0..level.cells())
        .filter(|i| {
            let (x, y, z) = (i % nx, i / nx % ny, i / nx / ny);
            !level.in_hole(x, y, z) && !(level.ground && z == 0)
        })
        .collect()
}

/// Run both, and return the largest difference between any two populations
/// and between the forces, over the largest force.
fn compare(s: Setting, rounds: usize, storage: Storage) -> Option<(f32, f64)> {
    let chip = chip()?;
    let mut nest = nest(s);
    let mut run = Runner::with(&chip, &nest.levels, storage).unwrap();
    let mut force = [0.0; 9];
    for round in 0..rounds {
        nest.advance(0);
        run.round(&mut force, true, &AtomicBool::new(false))
            .unwrap();
        if round % 2 == 1 {
            let centre = [16.5, 10.5, 5.0];
            let (levels, now, old) = (&nest.levels, &mut nest.now, &mut nest.old);
            levels[0].far_field(&mut now[0], centre, 20.0, 9.0);
            levels[0].far_field(&mut old[0], centre, 20.0, 9.0);
            run.far_field(s.ground, centre, 20.0, 9.0).unwrap();
        }
    }
    let mut worst = 0.0f32;
    for (l, level) in nest.levels.iter().enumerate() {
        let theirs = run.populations(l, level, storage.half);
        let plane = level.n[0] * level.n[1];
        for at in live(level) {
            for i in 0..Q {
                let ours = nest.now[l][(at / plane * P + i) * plane + at % plane];
                let off = (ours - theirs[i][at]).abs();
                assert!(off.is_finite());
                worst = worst.max(off);
            }
        }
    }
    let fastest = nest
        .levels
        .iter()
        .zip(&nest.now)
        .map(|(l, f)| l.fastest(f))
        .fold(0.0, f32::max);
    assert!((run.fastest().unwrap() / fastest - 1.0).abs() < 1e-3);
    let size = nest.force.iter().fold(0.0f64, |a, f| a.max(f.abs()));
    let off = (0..9)
        .map(|k| (nest.force[k] - force[k]).abs())
        .fold(0.0, f64::max);
    Some((worst, off / size.max(1e-30)))
}

const WIND: f32 = LATTICE_SPEED as f32;

/// Populations are up to 0.03 here and a 32-bit sum of nineteen of them is
/// good to about 1e-8. The two add in different orders, so after 24 steps of
/// the finest grid they may be a few of those apart, and no more.
#[test]
fn every_cell_is_as_the_cpu_has_it() {
    for ground in [false, true] {
        for turbulent in [false, true] {
            let s = Setting {
                ground,
                turbulent,
                body: true,
                speed: WIND,
            };
            for chunk in [None, Some(5)] {
                let Some((cells, force)) = compare(s, 6, Storage { chunk, ..PLAIN }) else {
                    return;
                };
                println!(
                    "ground {ground}, turbulent {turbulent}, chunk {chunk:?}: cells {cells:.1e}, force {force:.1e}"
                );
                assert!(cells < 1e-7, "{cells}");
                assert!(force < 1e-6, "{force}");
            }
        }
    }
}

/// Going through a grid a few slabs at a time, over its own old numbers,
/// gives the same bits as two whole copies, and a second run the same again.
#[test]
fn spare_slabs_change_nothing() {
    let Some(chip) = chip() else { return };
    let s = Setting {
        ground: true,
        turbulent: true,
        body: true,
        speed: WIND,
    };
    let nest = nest(s);
    let go = |chunk| {
        let mut run = Runner::with(&chip, &nest.levels, Storage { chunk, ..PLAIN }).unwrap();
        let mut force = [0.0; 9];
        for _ in 0..41 {
            run.round(&mut force, false, &AtomicBool::new(false))
                .unwrap();
        }
        nest.levels
            .iter()
            .enumerate()
            .map(|(l, level)| {
                let all = run.populations(l, level, false);
                live(level)
                    .iter()
                    .flat_map(|at| all.iter().map(|f| f[*at].to_bits()).collect::<Vec<_>>())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let whole = go(Some(usize::MAX));
    for chunk in [Some(1), Some(4), Some(7), Some(usize::MAX)] {
        assert!(whole == go(chunk), "{chunk:?}");
    }
}

/// Mass (last) and momentum in all cells grids work out themselves, in cells
/// of the coarsest. `get` gives population `i` of cell `at` of grid `l`.
fn totals(levels: &[Level], get: &dyn Fn(usize, usize, usize) -> f32) -> [f64; 4] {
    let mut t = [0.0; 4];
    for (l, level) in levels.iter().enumerate() {
        let [nx, ny, _] = level.n;
        for at in live(level) {
            let p = [at % nx, at / nx % ny, at / nx / ny];
            if (0..3).any(|k| p[k] < level.lo[k] || p[k] >= level.hi[k]) {
                continue;
            }
            for i in 0..Q {
                let f = get(l, i, at) as f64 * 0.125f64.powi(l as i32);
                t[3] += f;
                for k in 0..3 {
                    t[k] += C[i][k] as f64 * f;
                }
            }
        }
    }
    t
}

fn totals_of(nest: &Nest) -> [f64; 4] {
    totals(&nest.levels, &|l, i, at| {
        let plane = nest.levels[l].n[0] * nest.levels[l].n[1];
        nest.now[l][(at / plane * P + i) * plane + at % plane]
    })
}

const STILL: Setting = Setting {
    ground: false,
    turbulent: true,
    body: false,
    speed: 0.0,
};

/// A puff of moving, squeezed air in still air, on its way out through both
/// borders between grids. It keeps its mass and momentum through the sides
/// of the grids; at their edges the scheme itself, on the CPU as well, lets
/// a little go (`the_edges_of_a_grid_leak`). The chip is to keep as much as
/// the CPU does, to the last digits.
#[test]
fn mass_and_momentum_are_kept_between_grids() {
    let Some(chip) = chip() else { return };
    let mut nest = nest(STILL);
    let mut run = Runner::with(&chip, &nest.levels, PLAIN).unwrap();
    // The puff, about the middle of the finest grid.
    let level = &nest.levels[2];
    let [nx, ny, nz] = level.n;
    let plane = nx * ny;
    let spare = run.grids[2].spare;
    let mut planes = vec![vec![0.0f32; plane * (nz + spare)]; Q];
    for at in 0..level.cells() {
        let r = [at % nx, at / nx % ny, at / plane];
        let far: f32 = (0..3)
            .map(|k| (r[k] as f32 - (level.n[k] as f32 - 1.0) / 2.0 - 1.0).powi(2))
            .sum();
        if far < 25.0 {
            let k = (1.0 - far / 25.0).powi(2);
            let f = populations(0.05 * k, [0.1 * k, -0.06 * k, 0.03 * k], [0.0; 6], 1.0);
            for i in 0..Q {
                planes[i][spare * plane + at] = f[i];
                nest.now[2][(at / plane * P + i) * plane + at % plane] = f[i];
            }
        }
    }
    for (g, part) in run.grids[2].parts.iter().enumerate() {
        let held = &planes[g * shader::SHARE..((g + 1) * shader::SHARE).min(Q)];
        chip.queue.write_buffer(part, 0, as_bytes(&held.concat()));
    }
    let before = totals_of(&nest);
    assert!(before[3] > 0.05);
    for round in 1..=7 {
        nest.advance(0);
        run.round(&mut [0.0; 9], false, &AtomicBool::new(false))
            .unwrap();
        let all: Vec<Vec<Vec<f32>>> = (0..3)
            .map(|l| run.populations(l, &nest.levels[l], false))
            .collect();
        let chip = totals(&nest.levels, &|l, i, at| all[l][i][at]);
        let cpu = totals_of(&nest);
        println!("after {round}: chip {chip:?}, cpu {cpu:?}");
        for k in 0..4 {
            assert!((chip[k] - cpu[k]).abs() < 1e-6 * before[3], "{round}, {k}");
            // Twelve steps of the finest grid take the puff's front out of
            // it by its sides; after that it reaches the edges.
            let most = if round <= 3 { 1e-5 } else { 5e-3 };
            assert!(
                (chip[k] - before[k]).abs() < most * before[3],
                "{round}, {k}"
            );
        }
    }
}

/// Where the reference scheme itself does not keep mass: a population that
/// cuts the edge of a finer grid on the slant passes through some of its
/// cells in one of its two steps, without being handed over either way.
/// Through a side nothing is lost. Only that is held to here; the edge is
/// printed, so that whoever mends it can see it go.
#[test]
fn the_edges_of_a_grid_leak() {
    let change = |y: usize| {
        let mut nest = nest(STILL);
        let level = &nest.levels[0];
        let [a, _] = level.holes[0];
        let [nx, ny, _] = level.n;
        // Air on the slant towards +x and -y, just ahead of the hole.
        let i = C.iter().position(|c| *c == [1, -1, 0]).unwrap();
        let at = ((a[2] + 4) * P + i) * nx * ny + (a[1] + y) * nx + a[0] - 1;
        nest.now[0][at] = 1e-3;
        nest.advance(0);
        (totals_of(&nest)[3] / 1e-3 - 1.0).abs()
    };
    let (side, edge) = (change(4), change(0));
    println!("mass gained or lost: by the side {side:.1e}, at the edge {edge:.1e}");
    assert!(side < 1e-5, "{side}");
}

/// How far 16-bit numbers stray from the CPU, to weigh them by.
#[test]
#[ignore = "a measurement, not a check"]
fn how_far_sixteen_bits_stray() {
    let Some(c) = chip() else { return };
    if !c.half {
        return println!("skipped: no 16-bit numbers on this chip");
    }
    let s = Setting {
        ground: false,
        turbulent: true,
        body: true,
        speed: WIND,
    };
    for half in [false, true] {
        let got = compare(s, 6, Storage { half, ..PLAIN });
        println!("16 bits {half}: cells and force {got:?}");
    }
}
