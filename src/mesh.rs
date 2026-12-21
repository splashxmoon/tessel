//! Triangle meshes and the small amount of vector maths the app needs.
use manifold_rust::manifold::Manifold;
use std::collections::HashMap;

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
        let g = m.get_mesh_gl64(-1);
        let stride = g.num_prop as usize;
        if stride < 3 {
            return Mesh::default();
        }
        // The kernel splits vertices along seams; weld them again.
        let mut remap: Vec<u32> = (0..(g.vert_properties.len() / stride) as u32).collect();
        for (from, to) in g.merge_from_vert.iter().zip(&g.merge_to_vert) {
            remap[*from as usize] = *to as u32;
        }
        let mut new_id = vec![u32::MAX; remap.len()];
        let mut mesh = Mesh::default();
        for t in g.tri_verts.chunks_exact(3) {
            let mut tri = [0u32; 3];
            for (k, v) in t.iter().enumerate() {
                let r = remap[*v as usize] as usize;
                if new_id[r] == u32::MAX {
                    new_id[r] = mesh.verts.len() as u32;
                    let p = &g.vert_properties[r * stride..];
                    mesh.verts.push([p[0] as f32, p[1] as f32, p[2] as f32]);
                }
                tri[k] = new_id[r];
            }
            mesh.tris.push(tri);
        }
        mesh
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

    /// Triangle corners with normals smoothed across gentle angles only, plus
    /// the sharp edges worth outlining.
    pub fn draw_data(&self) -> (Vec<DrawVert>, Vec<[V3; 2]>) {
        const CREASE: f32 = 0.82; // cos 35°
        let raw: Vec<V3> = (0..self.tris.len()).map(|t| self.face_normal(t)).collect();
        let unit: Vec<V3> = raw.iter().map(|n| norm(*n)).collect();
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); self.verts.len()];
        let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
        let mut sharp = Vec::new();
        for (t, tri) in self.tris.iter().enumerate() {
            for k in 0..3 {
                around[tri[k] as usize].push(t as u32);
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                if let Some(other) = edges.remove(&(b, a)) {
                    if dot(unit[t], unit[other as usize]) < CREASE {
                        sharp.push([self.verts[a as usize], self.verts[b as usize]]);
                    }
                } else {
                    edges.insert((a, b), t as u32);
                }
            }
        }
        let mut out = Vec::with_capacity(self.tris.len() * 3);
        for (t, tri) in self.tris.iter().enumerate() {
            for v in tri {
                let mut n = [0.0; 3];
                for o in &around[*v as usize] {
                    if dot(unit[t], unit[*o as usize]) >= CREASE {
                        n = add(n, raw[*o as usize]);
                    }
                }
                out.push(DrawVert {
                    pos: self.verts[*v as usize],
                    normal: norm(n),
                });
            }
        }
        (out, sharp)
    }
}
