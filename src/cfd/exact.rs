//! Flows without friction that are known exactly, to check the cells beside
//! a wall with: the border is held at the exact flow, the wall slides, and
//! the body must feel no drag and the air must lose none of its push.

use super::*;

const SPEED: f64 = 0.08;

/// Exact velocity over the wind's at a point, None inside the body.
type Exact<'a> = dyn Fn([f64; 3]) -> Option<[f64; 3]> + Sync + 'a;

struct Outcome {
    drag: f64,
    lift: f64,
    /// Total pressure lost in the cells that touch the body, of the wind's.
    loss: f64,
    /// Root mean square error of velocity there, of the wind's.
    off: f64,
}

/// `half` cells of room from the middle; `area` in cells for coefficients.
fn hold(
    tris: &[[[f64; 3]; 3]],
    half: [usize; 3],
    area: f64,
    exact: &Exact,
    les: f32,
    steps: usize,
) -> Outcome {
    let n = [
        (2 * half[0]).next_multiple_of(B) + 4,
        2 * half[1] + 4,
        2 * half[2] + 4,
    ];
    let origin = n.map(|n| -(n as f64) / 2.0 + 0.5);
    let place = body::Place {
        n,
        h: 1.0,
        origin,
        first: [2; 3],
        end: n.map(|n| n - 2),
        ground: false,
        slippery: false,
    };
    let (solid, leaks) = body::fill(tris, &place);
    assert_eq!(leaks, 0);
    let held = body::embed(tris, &place, solid);
    let level = Level {
        n,
        h: 1.0,
        origin,
        lo: [2; 3],
        hi: n.map(|n| n - 2),
        at: [0; 3],
        kids: Vec::new(),
        holes: Vec::new(),
        ratio: 1.0,
        cut: None,
        solid: held.solid,
        links: held.links,
        rows: held.rows,
        runs: held.runs,
        ground: false,
        slippery: false,
        outer: false,
        pivot: [0.0; 3],
        speed: SPEED as f32,
        tau: vec![0.5 + 3.0 * MIN_VISCOSITY as f32; n[0]],
        les,
        wall: None,
    };
    let mut levels = [level];
    let mut skin = wallmodel::Skin::new(&mut levels, 0, tris, 1e-6, 5e5, 100.0, true)
        .frictionless(&mut levels);
    let level = &levels[0];
    let plane = n[0] * n[1];
    let slab = level.slab();
    let fill = |level: &Level, f: &mut Vec<f32>, all: bool| {
        f.par_chunks_mut(slab).enumerate().for_each(|(z, out)| {
            for j in 0..plane {
                let c = [j % n[0], j / n[0], z];
                if level.solid[z * plane + j]
                    || !all && (0..3).all(|k| (2..n[k] - 2).contains(&c[k]))
                {
                    continue;
                }
                let p: [f64; 3] = std::array::from_fn(|k| origin[k] + c[k] as f64);
                let Some(u) = exact(p) else { continue };
                let mut g = [[0.0; 3]; 3];
                for b in 0..3 {
                    let e = 0.05;
                    let (mut q, mut r) = (p, p);
                    q[b] += e;
                    r[b] -= e;
                    if let (Some(q), Some(r)) = (exact(q), exact(r)) {
                        for a in 0..3 {
                            g[a][b] = SPEED * (q[a] - r[a]) / (2.0 * e);
                        }
                    }
                }
                let s = [
                    g[0][0],
                    g[1][1],
                    g[2][2],
                    0.5 * (g[0][1] + g[1][0]),
                    0.5 * (g[0][2] + g[2][0]),
                    0.5 * (g[1][2] + g[2][1]),
                ]
                .map(|v| v as f32);
                let u2: f64 = u.iter().map(|v| v * v).sum();
                let dr = 1.5 * SPEED * SPEED * (1.0 - u2);
                let u = u.map(|v| (v * SPEED) as f32);
                let p = populations(dr as f32, u, s, level.tau[0]);
                for i in 0..Q {
                    out[i * plane + j] = p[i];
                }
                for a in 0..3 {
                    out[(VEL + a) * plane + j] = u[a];
                }
            }
        });
    };
    let mut now = vec![0.0f32; slab * n[2]];
    fill(level, &mut now, true);
    let mut old = now.clone();
    let mut force = [0.0f64; 9];
    let late = steps / 2;
    for t in 0..steps {
        if t % 20 == 0 {
            let flow = [std::mem::take(&mut now)];
            skin.refresh(&mut levels, &flow, 0.1);
            [now] = flow;
        }
        let f = levels[0].step(&now, &mut old, None);
        std::mem::swap(&mut now, &mut old);
        // The border is streamed by the step; put the exact flow back.
        fill(&levels[0], &mut now, false);
        if t >= late {
            for k in 0..9 {
                force[k] += f[k] / (steps - late) as f64;
            }
        }
    }
    let level = &levels[0];
    let (mut loss, mut off, mut count) = (0.0, 0.0, 0.0);
    for z in 2..n[2] - 2 {
        for l in &level.links[z] {
            // Counted once per link: cells with more wall count more.
            let y = level.rows[z].partition_point(|s| {
                *s as usize
                    <= (l as *const Link as usize - level.links[z].as_ptr() as usize)
                        / size_of::<Link>()
            }) - 1;
            let c = [l.x as usize, y, z];
            let p: [f64; 3] = std::array::from_fn(|k| origin[k] + c[k] as f64);
            let (m, Some(e)) = (level.flow(&now, c[0], c[1], c[2]), exact(p)) else {
                continue;
            };
            let u = [0, 1, 2].map(|k| m[k] as f64 / SPEED);
            let head = m[3] as f64 / 1.5 / SPEED / SPEED + u.iter().map(|v| v * v).sum::<f64>();
            loss += 1.0 - head;
            off += (0..3).map(|k| (u[k] - e[k]).powi(2)).sum::<f64>();
            count += 1.0;
        }
    }
    let to = 1.0 / (0.5 * SPEED * SPEED * area);
    Outcome {
        drag: force[0] * to,
        lift: force[2] * to,
        loss: loss / count,
        off: (off / count).sqrt(),
    }
}

fn ball(r: f64) -> Vec<[[f64; 3]; 3]> {
    let (a, b) = (192, 96);
    let p = |i: usize, j: usize| {
        let (t, q) = (
            std::f64::consts::TAU * (i % a) as f64 / a as f64,
            std::f64::consts::PI * j as f64 / b as f64,
        );
        [r * q.sin() * t.cos(), r * q.sin() * t.sin(), r * q.cos()]
    };
    let mut out = Vec::new();
    for j in 0..b {
        for i in 0..a {
            if j > 0 {
                out.push([p(i, j), p(i, j + 1), p(i + 1, j)]);
            }
            if j + 1 < b {
                out.push([p(i + 1, j), p(i, j + 1), p(i + 1, j + 1)]);
            }
        }
    }
    out
}

/// An elliptic cylinder along y, half axes a and b, longer than any grid.
fn tube(a: f64, b: f64, long: f64) -> Vec<[[f64; 3]; 3]> {
    let n = 512;
    let p = |i: usize, y: f64| {
        let t = std::f64::consts::TAU * (i % n) as f64 / n as f64;
        [a * t.cos(), y, b * t.sin()]
    };
    let mut out = Vec::new();
    for i in 0..n {
        out.push([p(i, -long), p(i + 1, long), p(i + 1, -long)]);
        out.push([p(i, -long), p(i, long), p(i + 1, long)]);
        out.push([[0.0, -long, 0.0], p(i, -long), p(i + 1, -long)]);
        out.push([[0.0, long, 0.0], p(i + 1, long), p(i, long)]);
    }
    out
}

/// Turned about y by `t` radians.
fn turn(p: [f64; 3], t: f64) -> [f64; 3] {
    let (s, c) = t.sin_cos();
    [c * p[0] + s * p[2], p[1], -s * p[0] + c * p[2]]
}

/// Wind along x past an elliptic cylinder: Milne-Thomson's map to a circle.
fn past_ellipse(a: f64, b: f64, p: [f64; 3]) -> Option<[f64; 3]> {
    let (x, z) = (p[0], p[2]);
    if (x / a).powi(2) + (z / b).powi(2) < 1.0 {
        return None;
    }
    // Elliptic coordinates: w = c cosh(m + i n), exact for wind along x.
    let mul = |p: [f64; 2], q: [f64; 2]| [p[0] * q[0] - p[1] * q[1], p[0] * q[1] + p[1] * q[0]];
    let c2 = a * a - b * b;
    let mut r = mul([x, z], [x, z]);
    r[0] -= c2;
    let size = (r[0] * r[0] + r[1] * r[1]).sqrt();
    let mut root = [
        ((size + r[0]) / 2.0).max(0.0).sqrt(),
        ((size - r[0]) / 2.0).max(0.0).sqrt(),
    ];
    if r[1] < 0.0 {
        root[1] = -root[1];
    }
    if root[0] * x + root[1] * z < 0.0 {
        root = root.map(|v| -v);
    }
    // Circle of radius (a+b)/2 in the plane Z = (w + root)/2.
    let zeta = [(x + root[0]) / 2.0, (z + root[1]) / 2.0];
    let ring = ((a + b) / 2.0).powi(2);
    let z2 = mul(zeta, zeta);
    let d = z2[0] * z2[0] + z2[1] * z2[1];
    let one = [1.0 - ring * z2[0] / d, ring * z2[1] / d];
    // dZ/dw = Z / root.
    let q = root[0] * root[0] + root[1] * root[1];
    let g = [
        (zeta[0] * root[0] + zeta[1] * root[1]) / q,
        (zeta[1] * root[0] - zeta[0] * root[1]) / q,
    ];
    let v = mul(one, g);
    Some([v[0], 0.0, -v[1]])
}

/// Wind along x past a Joukowski section with a sharp tail: `chord` long,
/// its middle at the datum.
struct Sharp {
    c: f64,
    ring: f64,
    off: f64,
    mid: f64,
}

impl Sharp {
    fn new(chord: f64, thick: f64) -> Sharp {
        // Circle about -e c through c: thickness about 1.3 e.
        let e = thick / 1.299;
        let nose = -(1.0 + 2.0 * e) - 1.0 / (1.0 + 2.0 * e);
        let c = chord / (2.0 - nose);
        Sharp {
            c,
            ring: c * (1.0 + e),
            off: -c * e,
            mid: c * (2.0 + nose) / 2.0,
        }
    }
    fn skin(&self, t: f64) -> [f64; 2] {
        let (x, y) = (self.off + self.ring * t.cos(), self.ring * t.sin());
        let d = x * x + y * y;
        [
            x + self.c * self.c * x / d - self.mid,
            y - self.c * self.c * y / d,
        ]
    }
    fn past(&self, p: [f64; 3]) -> Option<[f64; 3]> {
        let mul = |p: [f64; 2], q: [f64; 2]| [p[0] * q[0] - p[1] * q[1], p[0] * q[1] + p[1] * q[0]];
        let over = |p: [f64; 2], q: [f64; 2]| {
            let d = q[0] * q[0] + q[1] * q[1];
            [
                (p[0] * q[0] + p[1] * q[1]) / d,
                (p[1] * q[0] - p[0] * q[1]) / d,
            ]
        };
        let w = [p[0] + self.mid, p[2]];
        let mut r = mul(w, w);
        r[0] -= 4.0 * self.c * self.c;
        let size = (r[0] * r[0] + r[1] * r[1]).sqrt();
        let mut root = [
            ((size + r[0]) / 2.0).max(0.0).sqrt(),
            ((size - r[0]) / 2.0).max(0.0).sqrt(),
        ];
        if r[1] < 0.0 {
            root[1] = -root[1];
        }
        let far = |s: f64| {
            let z = [(w[0] + s * root[0]) / 2.0, (w[1] + s * root[1]) / 2.0];
            (z, (z[0] - self.off).hypot(z[1]))
        };
        let (z, d) = if far(1.0).1 > far(-1.0).1 {
            far(1.0)
        } else {
            far(-1.0)
        };
        if d < self.ring {
            return None;
        }
        let q = [z[0] - self.off, z[1]];
        let k = over([self.ring * self.ring, 0.0], mul(q, q));
        let dz = over([self.c * self.c, 0.0], mul(z, z));
        let v = over([1.0 - k[0], -k[1]], [1.0 - dz[0], -dz[1]]);
        Some([v[0], 0.0, -v[1]])
    }
    fn tris(&self, long: f64) -> Vec<[[f64; 3]; 3]> {
        let n = 1024;
        let p = |i: usize, y: f64| {
            let [x, z] = self.skin(std::f64::consts::TAU * (i % n) as f64 / n as f64);
            [x, y, z]
        };
        let mut out = Vec::new();
        for i in 0..n {
            out.push([p(i, -long), p(i + 1, long), p(i + 1, -long)]);
            out.push([p(i, -long), p(i, long), p(i + 1, long)]);
            out.push([[-10.0, -long, 0.0], p(i, -long), p(i + 1, -long)]);
            out.push([[-10.0, long, 0.0], p(i + 1, long), p(i, long)]);
        }
        out
    }
}

fn les() -> f32 {
    (18.0 * 2f64.sqrt() * SMAGORINSKY * SMAGORINSKY) as f32
}

fn check(name: &str, o: Outcome, drag: f64, loss: f64) {
    println!(
        "{name}: drag {:+.4} lift {:+.4} loss {:+.4} off {:.4}",
        o.drag, o.lift, o.loss, o.off
    );
    assert!(o.drag.abs() < drag, "{name}: drag {}", o.drag);
    assert!(o.loss.abs() < loss, "{name}: loss {}", o.loss);
}

/// Even wind with a trace of unevenness in it, in a column of cells that
/// closes on itself: it has to die away. Without the third-order terms of
/// `collide` it grew two hundredfold here, and in the tunnel until the wind
/// came at the body five degrees askew.
#[test]
fn unevenness_in_the_wind_dies_away() {
    const TALL: usize = 20;
    let tau = [0.5 + 3.0 * MIN_VISCOSITY as f32; B];
    // As askew as the tunnel starts.
    let wind = [1.0, 0.03, 0.02].map(|v| v * SPEED as f32);
    let mut now: Vec<[[f32; B]; Q]> = (0..TALL)
        .map(|z| {
            let turn = std::f32::consts::TAU * z as f32 / TALL as f32;
            let trace = 1e-4 * SPEED as f32 * turn.sin();
            let u = [wind[0] + trace, wind[1] - trace, wind[2]];
            populations(0.0, u, [0.0; 6], 1.0).map(|v| [v; B])
        })
        .collect();
    let mut u = vec![[[0.0f32; B]; 3]; TALL];
    for _ in 0..1500 {
        for (f, u) in now.iter_mut().zip(&mut u) {
            collide(f, &tau, u, &[0.0; B], 1.0);
        }
        let old = now.clone();
        for (z, f) in now.iter_mut().enumerate() {
            for (i, v) in f.iter_mut().enumerate() {
                let from = (z + TALL).wrapping_add_signed(-C[i][2] as isize) % TALL;
                *v = old[from][i];
            }
        }
    }
    let off = u
        .iter()
        .flat_map(|u| (0..3).map(|a| (u[a][0] - wind[a]).abs() / wind[0]))
        // What is no longer a number counts as the most.
        .map(|v| if v.is_finite() { v } else { f32::INFINITY })
        .fold(0.0f32, f32::max);
    println!("off by {off:.2e} of the wind");
    assert!(off < 2e-4, "{off}");
}

/// The bounds in these tests are where the wall stands, a little widened. The
/// wall before it, which took steps for friction, gave the plane a loss of
/// 0.72, the ball a drag of 0.26 and the sharp section one of 0.060.
#[test]
fn a_slanted_plane_takes_nothing_from_the_air() {
    // The top of a box much larger than the grid.
    let t = 0.3;
    let far = 200.0;
    let corner = |i: usize| {
        let side = |bit: usize| if i & bit > 0 { far } else { -far };
        let top = if i & 4 > 0 { -0.27 } else { -far };
        turn([side(1), side(2), top], t)
    };
    let tris = [
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ]
    .map(|f| f.map(corner));
    let along = turn([1.0, 0.0, 0.0], t);
    let exact = |p| (turn(p, -t)[2] > -0.27).then_some(along);
    let o = hold(&tris, [16; 3], 32.0 * 32.0, &exact, les(), 400);
    check("plane", o, 0.015, 0.06);
}

#[test]
fn a_ball_without_friction_has_little_drag() {
    let r = 12.3;
    let exact = |p: [f64; 3]| {
        let d2 = p.iter().map(|v| v * v).sum::<f64>();
        let d = d2.sqrt();
        let k = 0.5 * (r / d).powi(3);
        (d > r).then(|| {
            [
                1.0 + k - 3.0 * k * p[0] * p[0] / d2,
                -3.0 * k * p[0] * p[1] / d2,
                -3.0 * k * p[0] * p[2] / d2,
            ]
        })
    };
    let area = std::f64::consts::PI * r * r;
    let o = hold(&ball(r), [28; 3], area, &exact, les(), 600);
    check("ball", o, 0.06, 0.35);
}

#[test]
fn a_section_without_friction_has_hardly_any_drag() {
    // Set off from the middle, so that nothing is even.
    let w = Sharp::new(60.0, 0.12);
    let tris: Vec<_> = w
        .tris(60.0)
        .iter()
        .map(|t| t.map(|p| [p[0], p[1], p[2] - 0.21]))
        .collect();
    let exact = |p: [f64; 3]| w.past([p[0], p[1], p[2] + 0.21]);
    let o = hold(&tris, [46, 6, 24], 60.0 * 12.0, &exact, les(), 720);
    check("sharp tail", o, 0.005, 0.2);
    let (a, b) = (50.2, 6.1);
    let exact = |p| past_ellipse(a, b, p);
    let o = hold(
        &tube(a, b, 60.0),
        [68, 6, 24],
        2.0 * a * 12.0,
        &exact,
        les(),
        1000,
    );
    check("round tail", o, 0.015, 0.12);
}
