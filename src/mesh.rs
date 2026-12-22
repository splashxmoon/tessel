//! Triangle meshes and the small amount of vector maths the app needs.
use crate::faces::Skin;
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use std::f64::consts::PI;

pub type V3 = [f32; 3];
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-20 { mul(a, 1.0 / l) } else { [0.0; 3] }
}

/// An indexed triangle mesh in millimetres, counter-clockwise from outside.
#[derive(Clone, Default)]
pub struct Mesh {
    pub verts: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
}

/// One corner of a triangle, ready to draw.
pub struct DrawVert {
    pub pos: V3,
    pub normal: V3,
}

impl Mesh {
    pub fn from_solid(m: &Manifold) -> Mesh {
        let (verts, tris) = welded(m);
        Mesh {
            verts: verts
                .iter()
                .map(|p| [p.x as f32, p.y as f32, p.z as f32])
                .collect(),
            tris: tris.iter().map(|t| t.map(|i| i as u32)).collect(),
        }
    }

    pub fn corners(&self, t: usize) -> [V3; 3] {
        self.tris[t].map(|i| self.verts[i as usize])
    }

    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for v in &self.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        if self.verts.is_empty() {
            ([0.0; 3], [0.0; 3])
        } else {
            (lo, hi)
        }
    }

    /// Unnormalised face normal: its length is twice the triangle's area.
    pub fn face_normal(&self, t: usize) -> V3 {
        let [a, b, c] = self.corners(t);
        cross(sub(b, a), sub(c, a))
    }

    pub fn volume(&self) -> f64 {
        (0..self.tris.len())
            .map(|t| {
                let [a, b, c] = self.corners(t);
                dot(a, cross(b, c)) as f64 / 6.0
            })
            .sum()
    }

    /// Triangle corners with normals smoothed across gentle angles only, the
    /// sharp edges worth outlining, and which face or edge each belongs to.
    pub fn draw_data(&self) -> Draw {
        const CREASE: f32 = 0.82; // cos 35°
        let skin = Skin::of_mesh(self);
        let raw: Vec<V3> = (0..self.tris.len()).map(|t| self.face_normal(t)).collect();
        let unit: Vec<V3> = raw.iter().map(|n| norm(*n)).collect();
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); self.verts.len()];
        for (t, tri) in self.tris.iter().enumerate() {
            for v in tri {
                around[*v as usize].push(t as u32);
            }
        }
        let mut corners = Vec::with_capacity(self.tris.len() * 3);
        for (t, tri) in self.tris.iter().enumerate() {
            for v in tri {
                let mut n = [0.0; 3];
                for o in &around[*v as usize] {
                    if dot(unit[t], unit[*o as usize]) >= CREASE {
                        n = add(n, raw[*o as usize]);
                    }
                }
                corners.push(DrawVert {
                    pos: self.verts[*v as usize],
                    normal: norm(n),
                });
            }
        }
        Draw {
            corners,
            edges: skin
                .edges
                .iter()
                .map(|e| [self.verts[e.a], self.verts[e.b]])
                .collect(),
            chains: skin.edges.iter().map(|e| e.chain).collect(),
            faces: skin.face,
        }
    }
}

/// What the view needs to draw a mesh and to know what was clicked.
pub struct Draw {
    pub corners: Vec<DrawVert>,
    pub edges: Vec<[V3; 2]>,
    /// The face each triangle is on, and the run each edge is part of.
    pub faces: Vec<u32>,
    pub chains: Vec<u32>,
}

/// Enough facets that a circle stays within 0.02 mm of round.
pub fn facets(r: f64) -> i32 {
    let n = PI / (1.0 - (0.02 / r.abs().max(0.05)).min(0.5)).acos();
    ((n / 4.0).ceil() as i32 * 4).clamp(24, 200)
}

/// A solid's points and triangles. The kernel splits points along seams; here
/// they are one again.
pub fn welded(m: &Manifold) -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let g = m.get_mesh_gl64(-1);
    let stride = g.num_prop as usize;
    let (mut verts, mut tris) = (Vec::new(), Vec::new());
    if stride < 3 {
        return (verts, tris);
    }
    let mut remap: Vec<usize> = (0..g.vert_properties.len() / stride).collect();
    for (from, to) in g.merge_from_vert.iter().zip(&g.merge_to_vert) {
        remap[*from as usize] = *to as usize;
    }
    let mut new_id = vec![usize::MAX; remap.len()];
    for t in g.tri_verts.chunks_exact(3) {
        let mut tri = [0; 3];
        for (k, v) in t.iter().enumerate() {
            let r = remap[*v as usize];
            if new_id[r] == usize::MAX {
                new_id[r] = verts.len();
                let p = &g.vert_properties[r * stride..];
                verts.push(Vec3::new(p[0], p[1], p[2]));
            }
            tri[k] = new_id[r];
        }
        tris.push(tri);
    }
    (verts, tris)
}
