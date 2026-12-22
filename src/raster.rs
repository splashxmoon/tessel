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

/// Four views on one sheet: three-quarter, front, right and top.
pub fn sheet(parts: &[Part], mesh: &Mesh, cell: usize) -> Image {
    let (w, h) = (cell * 2, cell * 2);
    let mut img = Image {
        w,
        h,
        rgb: vec![250; w * h * 3],
    };
    let views: [(V3, V3); 4] = [
        // (screen right, screen up); the eye looks along right x up
        (norm([0.78, 0.62, 0.0]), norm([-0.32, 0.40, 0.86])),
        ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    for (i, v) in views.iter().enumerate() {
        draw(
            parts,
            mesh,
            *v,
            &mut img,
            (i % 2 * cell, i / 2 * cell),
            cell,
        );
    }
    for i in 0..w {
        for p in [(i, cell), (cell, i)] {
            let at = (p.1 * w + p.0) * 3;
            img.rgb[at..at + 3].fill(205);
        }
    }
    img
}

fn draw(
    parts: &[Part],
    mesh: &Mesh,
    (right, up): (V3, V3),
    img: &mut Image,
    at: (usize, usize),
    cell: usize,
) {
    let eye = crate::mesh::cross(right, up); // towards the viewer
    let (lo, hi) = mesh.bounds();
    let mid = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let span = {
        let reach = |axis: V3| -> f32 { (0..3).map(|k| (axis[k] * (hi[k] - lo[k])).abs()).sum() };
        reach(right).max(reach(up)).max(1e-3)
    };
    let k = cell as f32 * 0.86 / span;
    let half = cell as f32 / 2.0;
    let project = |p: V3| {
        let d = [p[0] - mid[0], p[1] - mid[1], p[2] - mid[2]];
        [half + dot(d, right) * k, half - dot(d, up) * k, dot(d, eye)]
    };
    let light = norm([
        eye[0] + 0.4 * up[0] - 0.4 * right[0],
        eye[1] + 0.4 * up[1] - 0.4 * right[1],
        eye[2] + 0.4 * up[2] - 0.4 * right[2],
    ]);
    let mut depth = vec![f32::MIN; cell * cell];
    for part in parts {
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
                    let shade = 0.38 + 0.66 * dot(norm(n), light).max(0.0);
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
                .any(|j| depth[*j] == f32::MIN || d - depth[*j] > span * 0.03);
            if jump {
                let o = ((at.1 + y) * img.w + at.0 + x) * 3;
                img.rgb[o..o + 3].fill(40);
            }
        }
    }
}
