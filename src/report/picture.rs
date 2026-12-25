//! Pictures of what a test found, painted on the part it was about.
use crate::mesh::{Mesh, V3, dot, norm};
use crate::raster::Image;
use crate::stressdata::Shown;

/// Dark blue over green and yellow to red, by the share of the way up.
pub fn colour(t: f32) -> [f32; 3] {
    const STOPS: [[f32; 3]; 5] = [
        [48.0, 72.0, 160.0],
        [52.0, 150.0, 178.0],
        [98.0, 182.0, 104.0],
        [240.0, 200.0, 74.0],
        [206.0, 54.0, 44.0],
    ];
    let t = t.clamp(0.0, 1.0) * 4.0;
    let i = (t as usize).min(3);
    let f = t - i as f32;
    [0, 1, 2].map(|k| STOPS[i][k] * (1.0 - f) + STOPS[i + 1][k] * f)
}

/// The field at a place on the surface: the nearest cell that is in the part.
fn near(f: &Shown, p: V3) -> Option<f32> {
    let c = [0, 1, 2].map(|k| ((p[k] - f.origin[k]) / f.cell).round() as i64);
    let mut best: Option<(f32, f32)> = None;
    for (dx, dy, dz) in (0..27).map(|i| (i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1)) {
        let at = [c[0] + dx, c[1] + dy, c[2] + dz];
        if (0..3).any(|k| at[k] < 0 || at[k] >= f.dims[k] as i64) {
            continue;
        }
        let at = at.map(|v| v as usize);
        let v = f.data[(at[2] * f.dims[1] + at[1]) * f.dims[0] + at[0]];
        if v == [0.0; 4] {
            continue;
        }
        let far: f32 = (0..3)
            .map(|k| (f.origin[k] + at[k] as f32 * f.cell - p[k]).powi(2))
            .sum();
        if best.is_none_or(|b| far < b.0) {
            best = Some((far, v[3]));
        }
    }
    best.map(|b| b.1)
}

/// The part from the front left above, each spot in the colour of its value
/// between `low` and `high`, with the scale down the right side.
pub fn paint(meshes: &[&Mesh], f: &Shown, (low, high): (f32, f32), size: usize) -> Image {
    let (w, h) = (size * 4 / 3, size);
    let mut img = Image {
        w,
        h,
        rgb: vec![255; w * h * 3],
    };
    let right = norm([0.78, 0.62, 0.0]);
    let up = norm([-0.32, 0.40, 0.86]);
    let eye = [
        right[1] * up[2] - right[2] * up[1],
        right[2] * up[0] - right[0] * up[2],
        right[0] * up[1] - right[1] * up[0],
    ];
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    let flat = |p: V3| [dot(p, right), dot(p, up)];
    for v in meshes.iter().flat_map(|m| &m.verts) {
        let q = flat(*v);
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let room = [w as f32 * 0.84, h as f32 * 0.92];
    let k = (room[0] / (hi[0] - lo[0]).max(1e-6)).min(room[1] / (hi[1] - lo[1]).max(1e-6));
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let place = |p: V3| {
        let q = flat(p);
        [
            w as f32 * 0.45 + (q[0] - mid[0]) * k,
            h as f32 / 2.0 - (q[1] - mid[1]) * k,
            dot(p, eye),
        ]
    };
    let light = norm([0, 1, 2].map(|i| eye[i] + 0.4 * up[i] - 0.4 * right[i]));
    let mut depth = vec![f32::MIN; w * h];
    let width = (high - low).max(1e-9);
    for m in meshes {
        for t in 0..m.tris.len() {
            let c = m.corners(t);
            let p = c.map(place);
            let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1])
                - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
            if area >= 0.0 {
                continue; // facing away (down the picture is positive)
            }
            let shade = 0.55 + 0.45 * dot(norm(m.face_normal(t)), light).max(0.0);
            let span = |a: usize, most: usize| {
                let of = p.map(|q| q[a]);
                let lo = of.iter().copied().fold(f32::MAX, f32::min).max(0.0) as usize;
                let hi = of.iter().copied().fold(0.0, f32::max).ceil() as usize;
                lo..hi.min(most)
            };
            for y in span(1, h) {
                for x in span(0, w) {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = |a: usize, b: usize| {
                        ((p[b][0] - p[a][0]) * (fy - p[a][1])
                            - (fx - p[a][0]) * (p[b][1] - p[a][1]))
                            / area
                    };
                    let s = [e(1, 2), e(2, 0), e(0, 1)];
                    if s.iter().any(|v| *v < 0.0) {
                        continue;
                    }
                    let mix = |g: &dyn Fn(usize) -> f32| (0..3).map(|i| s[i] * g(i)).sum::<f32>();
                    let z = mix(&|i| p[i][2]);
                    if z <= depth[y * w + x] {
                        continue;
                    }
                    depth[y * w + x] = z;
                    let at = [0, 1, 2].map(|a| mix(&|i| c[i][a]));
                    let tone = match near(f, at) {
                        Some(v) => colour((v - low) / width),
                        None => [180.0; 3],
                    };
                    let o = (y * w + x) * 3;
                    for a in 0..3 {
                        img.rgb[o + a] = (tone[a] * shade).min(255.0) as u8;
                    }
                }
            }
        }
    }
    // The scale: most at the top.
    let (top, tall) = (h / 10, h * 8 / 10);
    for y in 0..tall {
        let tone = colour(1.0 - y as f32 / tall as f32);
        for x in w * 93 / 100..w * 96 / 100 {
            let o = ((top + y) * w + x) * 3;
            for a in 0..3 {
                img.rgb[o + a] = tone[a] as u8;
            }
        }
    }
    img
}
