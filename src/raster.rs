//! Draws a model to a picture without a screen, so agents can look at their
//! own work and the command line can make previews.
use crate::mesh::Mesh;
use crate::mesh::{V3, dot, norm};
use crate::script::Part;

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl Image {
    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .and_then(|mut w| w.write_image_data(&self.rgb))
            .expect("write to memory");
        out
    }
}

/// One picture: what is in it, how it is turned, and what it is centred on.
pub struct Shot {
    pub parts: Vec<Part>,
    pub right: V3,
    pub up: V3,
    /// The middle of the picture; the middle of the parts when left out.
    pub at: Option<V3>,
    /// Millimetres across; everything when left out.
    pub size: Option<f32>,
    /// The axis and place it was cut open at: that face is striped.
    pub cut: Option<(usize, f32)>,
}

impl Shot {
    fn bounds(&self) -> (V3, V3) {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &self.parts {
            let (a, b) = p.mesh.bounds();
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        if lo[0] > hi[0] {
            ([0.0; 3], [0.0; 3])
        } else {
            (lo, hi)
        }
    }
    pub(crate) fn span(&self) -> f32 {
        let (lo, hi) = self.bounds();
        let reach = |axis: V3| -> f32 { (0..3).map(|k| (axis[k] * (hi[k] - lo[k])).abs()).sum() };
        self.size
            .unwrap_or_else(|| reach(self.right).max(reach(self.up)) / 0.86)
            .max(1e-3)
    }
    /// Millimetres in one square of the grid behind it: 1, 2 or 5 and tens of those.
    pub fn grid(&self) -> f32 {
        let rough = self.span() / 12.0;
        let ten = 10f32.powf(rough.log10().floor());
        [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .map(|k| k * ten)
            .find(|s| *s >= rough)
            .unwrap_or(ten * 10.0)
    }
}

/// Four views on one sheet: three-quarter, front, right and top.
pub fn sheet(parts: &[Part], _mesh: &Mesh, cell: usize) -> Image {
    let views: [(V3, V3); 4] = [
        // (screen right, screen up); the eye looks along right x up
        (norm([0.78, 0.62, 0.0]), norm([-0.32, 0.40, 0.86])),
        ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let all: Vec<Shot> = views
        .into_iter()
        .map(|(right, up)| Shot {
            parts: parts.to_vec(),
            right,
            up,
            at: None,
            size: None,
            cut: None,
        })
        .collect();
    paint(&all, cell, false)
}

/// Up to four pictures on one sheet, each on a grid that tells its scale.
pub fn shots(all: &[Shot], cell: usize) -> Image {
    paint(all, cell, true)
}

fn paint(all: &[Shot], cell: usize, grid: bool) -> Image {
    let (across, down) = (all.len().min(2), all.len().div_ceil(2));
    let (w, h) = (cell * across, cell * down);
    let mut img = Image {
        w,
        h,
        rgb: vec![250; w * h * 3],
    };
    for (i, s) in all.iter().enumerate() {
        draw(s, &mut img, (i % 2 * cell, i / 2 * cell), cell, grid);
    }
    for (x, y) in (0..w)
        .filter(|_| down > 1)
        .map(|x| (x, cell))
        .chain((0..h).filter(|_| across > 1).map(|y| (cell, y)))
    {
        let at = (y * w + x) * 3;
        img.rgb[at..at + 3].fill(205);
    }
    img
}

fn draw(shot: &Shot, img: &mut Image, at: (usize, usize), cell: usize, grid: bool) {
    let (right, up) = (shot.right, shot.up);
    let eye = crate::mesh::cross(right, up); // towards the viewer
    let (lo, hi) = shot.bounds();
    let mid = shot.at.unwrap_or([0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0));
    let span = shot.span();
    let k = cell as f32 / span;
    let half = cell as f32 / 2.0;
    let project = |p: V3| {
        let d = [p[0] - mid[0], p[1] - mid[1], p[2] - mid[2]];
        [half + dot(d, right) * k, half - dot(d, up) * k, dot(d, eye)]
    };
    if grid {
        // Lines on whole steps of the model's own sizes, darker through zero.
        let step = shot.grid();
        for (axis, sideways) in [(right, true), (up, false)] {
            let from = dot(mid, axis);
            let mut n = ((from - span / 2.0) / step).ceil();
            while n * step <= from + span / 2.0 {
                let d = (n * step - from) * k;
                let i = (if sideways { half + d } else { half - d }) as usize;
                if i < cell {
                    for j in 0..cell {
                        let (x, y) = if sideways { (i, j) } else { (j, i) };
                        let o = ((at.1 + y) * img.w + at.0 + x) * 3;
                        img.rgb[o..o + 3].fill(if n == 0.0 { 190 } else { 230 });
                    }
                }
                n += 1.0;
            }
        }
    }
    let light = norm([
        eye[0] + 0.4 * up[0] - 0.4 * right[0],
        eye[1] + 0.4 * up[1] - 0.4 * right[1],
        eye[2] + 0.4 * up[2] - 0.4 * right[2],
    ]);
    let mut depth = vec![f32::MIN; cell * cell];
    for part in &shot.parts {
        let corners = part.mesh.draw_data().corners;
        for t in corners.chunks_exact(3) {
            let p = [project(t[0].pos), project(t[1].pos), project(t[2].pos)];
            let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1])
                - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
            if area >= 0.0 {
                continue; // facing away (screen y points down)
            }
            let range = |a: usize| {
                let lo = p
                    .iter()
                    .map(|q| q[a])
                    .fold(f32::MAX, f32::min)
                    .floor()
                    .max(0.0) as usize;
                let hi = p
                    .iter()
                    .map(|q| q[a])
                    .fold(f32::MIN, f32::max)
                    .ceil()
                    .min(cell as f32) as usize;
                lo..hi
            };
            let capped = shot
                .cut
                .is_some_and(|(k, v)| t.iter().all(|c| (c.pos[k] - v).abs() < 1e-3));
            for y in range(1) {
                for x in range(0) {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = |a: usize, b: usize| {
                        ((p[b][0] - p[a][0]) * (fy - p[a][1])
                            - (fx - p[a][0]) * (p[b][1] - p[a][1]))
                            / area
                    };
                    let (u, v, w) = (e(1, 2), e(2, 0), e(0, 1));
                    if u < 0.0 || v < 0.0 || w < 0.0 {
                        continue;
                    }
                    let z = u * p[0][2] + v * p[1][2] + w * p[2][2];
                    if z <= depth[y * cell + x] {
                        continue;
                    }
                    depth[y * cell + x] = z;
                    let n: V3 = [0, 1, 2]
                        .map(|k| u * t[0].normal[k] + v * t[1].normal[k] + w * t[2].normal[k]);
                    let mut shade = 0.38 + 0.66 * dot(norm(n), light).max(0.0);
                    if capped {
                        shade = if (x + y) % 9 < 3 { 0.62 } else { 1.0 };
                    }
                    let o = ((at.1 + y) * img.w + at.0 + x) * 3;
                    for k in 0..3 {
                        img.rgb[o + k] = (part.color[k] as f32 * shade).min(255.0) as u8;
                    }
                }
            }
        }
    }
    // Outline where depth jumps, so shapes read clearly.
    for y in 1..cell - 1 {
        for x in 1..cell - 1 {
            let i = y * cell + x;
            let d = depth[i];
            if d == f32::MIN {
                continue;
            }
            let jump = [i - 1, i + 1, i - cell, i + cell]
                .iter()
                .any(|j| depth[*j] == f32::MIN || d - depth[*j] > span * 0.026)
                // A small step shows as a break in an even slope.
                || [(i - 1, i + 1), (i - cell, i + cell)]
                    .iter()
                    .any(|(a, b)| depth[*a] + depth[*b] - 2.0 * d < -span * 0.005);
            if jump {
                let o = ((at.1 + y) * img.w + at.0 + x) * 3;
                img.rgb[o..o + 3].fill(40);
            }
        }
    }
}
