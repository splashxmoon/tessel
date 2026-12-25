//! Builds recipes when someone asks: in helper processes, so that a build can
//! be stopped at once and a crash in the engine costs one part. What was built
//! is kept, so a part that didn't change is not built again.
use super::{Body, Step, V};
use crate::brep::{Stored, read};
use crate::import::{CANCELLED, Place};
use crate::mesh::{Mesh, welded};
use crate::script::Model;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{Error, MeshGL64};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long one part may take.
const MOST: Duration = Duration::from_secs(120);
/// How many built parts are kept.
const KEPT: usize = 80;

/// What a helper is asked to build. The bodies of imported parts follow it.
#[derive(Serialize, Deserialize)]
pub(crate) struct Task {
    pub steps: Vec<Step<usize>>,
    /// How far from the mesh it may lie, in mm.
    pub off: f64,
    /// How fine its own triangles are.
    pub fine: f64,
    /// The mesh it has to be the same as. None makes the mesh.
    pub mesh: Option<(Vec<V>, Vec<[u32; 3]>)>,
    pub places: Vec<([[f64; 3]; 3], V)>,
}

/// A face as the engine has it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Face {
    /// flat, cylinder, cone, sphere, torus or free.
    pub kind: String,
    /// A place on its axis or plane, or its middle.
    pub at: V,
    /// Along the axis, or the way a flat face looks.
    pub axis: V,
    pub r: Option<f64>,
    /// A cone's half angle in degrees, or the radius of a torus's ring.
    pub other: Option<f64>,
    pub area: f64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Edge {
    /// line, circle (or a part of one) or free.
    pub kind: String,
    /// The middle of a circle, or the start of a line.
    pub at: V,
    pub axis: V,
    pub r: Option<f64>,
    pub length: f64,
    /// Goes all the way round.
    pub whole: bool,
    pub pts: Vec<V>,
}

/// An exact part, looked over and held against its mesh.
#[derive(Serialize, Deserialize)]
pub struct Made {
    pub volume: f64,
    pub area: f64,
    pub centre: V,
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
    pub verts: Vec<V>,
    pub tris: Vec<[u32; 3]>,
    /// The face of each triangle.
    pub of: Vec<u32>,
    /// Corners where rounded or bevelled edges meet and are blended a little
    /// differently than in the mesh.
    pub blends: Vec<V>,
    #[serde(skip, default = "empty")]
    pub shape: Stored,
}
fn empty() -> Stored {
    Stored::new(Arc::default(), Place::HERE)
}

pub type Built = Result<Arc<Made>, String>;

static DONE: Mutex<VecDeque<((u64, usize), Built)>> = Mutex::new(VecDeque::new());

thread_local! {
    /// Stops what a running script asks for.
    static STOP: RefCell<Arc<AtomicBool>> = RefCell::default();
}
pub(crate) fn stop_with(s: &Arc<AtomicBool>) {
    STOP.set(s.clone());
}

fn task(b: &Body, mesh: Option<&Manifold>, off: f64, fine: f64) -> Result<Vec<u8>, String> {
    let (steps, kept) = b.laid()?;
    // Hollowing goes round corners with a coarse ball in the mesh.
    let walls = steps.iter().filter_map(|s| match s {
        Step::Shell(_, w, _) => Some(0.05 * w),
        _ => None,
    });
    let t = Task {
        off: off + walls.sum::<f64>(),
        fine,
        mesh: mesh.map(|m| {
            let (v, t) = welded(m);
            let v = v.iter().map(|p| [p.x, p.y, p.z]).collect();
            (v, t.iter().map(|t| t.map(|i| i as u32)).collect())
        }),
        places: kept
            .iter()
            .map(|k| (k.parts().1.lin, k.parts().1.at))
            .collect(),
        steps,
    };
    let head = serde_json::to_vec(&t).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for d in std::iter::once(&head[..]).chain(kept.iter().map(|k| k.parts().0)) {
        out.extend((d.len() as u64).to_le_bytes());
        out.extend(d);
    }
    Ok(out)
}

fn opened(d: &[u8]) -> Option<Made> {
    let part = |d: &'_ [u8]| -> Option<(usize, usize)> {
        let n = u64::from_le_bytes(d.get(..8)?.try_into().ok()?) as usize;
        (d.len() >= 8 + n).then_some((8, 8 + n))
    };
    let (a, b) = part(d)?;
    let mut m: Made = serde_json::from_slice(&d[a..b]).ok()?;
    let (c, e) = part(&d[b..])?;
    m.shape = Stored::new(Arc::new(d[b + c..b + e].to_vec()), Place::HERE);
    Some(m)
}

/// Builds these, or finds them already built. An error for all of them only
/// when stopped.
fn build(
    tasks: Vec<Result<Vec<u8>, String>>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Vec<Built>, String> {
    let keys: Vec<Option<(u64, usize)>> = tasks
        .iter()
        .map(|t| {
            let t = t.as_ref().ok()?;
            let mut h = DefaultHasher::new();
            t.hash(&mut h);
            Some((h.finish(), t.len()))
        })
        .collect();
    let kept = |k: &(u64, usize)| {
        let d = DONE.lock().unwrap_or_else(|e| e.into_inner());
        d.iter().find(|x| x.0 == *k).map(|x| x.1.clone())
    };
    let mut out: Vec<Option<Built>> = tasks
        .iter()
        .zip(&keys)
        .map(|(t, k)| match (t, k) {
            (Err(e), _) => Some(Err(e.clone())),
            (_, Some(k)) => kept(k),
            _ => None,
        })
        .collect();
    let (mut todo, mut jobs): (Vec<usize>, Vec<Vec<u8>>) = (Vec::new(), Vec::new());
    for (i, t) in tasks.into_iter().enumerate() {
        // Two parts that are the same shape are built once.
        let first = todo.iter().any(|j| keys[*j] == keys[i]);
        if let (Ok(t), None, false) = (t, &out[i], first) {
            todo.push(i);
            jobs.push(t);
        }
    }
    let ready = out.iter().filter(|o| o.is_some()).count();
    let made = read::built(&jobs, MOST, cancel, &|n| progress(ready + n))?;
    for (i, m) in todo.iter().zip(made) {
        let m = m.and_then(|d| opened(&d).ok_or("its helper sent something odd".into()));
        let m = m.map(Arc::new);
        // What came of a busy computer may go well the next time.
        let passing = ["it took more", "its helper", "the engine crashed"];
        let once = matches!(&m, Err(e) if passing.iter().any(|p| e.starts_with(p)));
        if let Some(k) = keys[*i].filter(|_| !once) {
            let mut d = DONE.lock().unwrap_or_else(|e| e.into_inner());
            d.push_back((k, m.clone()));
            if d.len() > KEPT {
                d.pop_front();
            }
        }
        out[*i] = Some(m);
    }
    for i in 0..out.len() {
        if out[i].is_none() {
            out[i] = keys
                .iter()
                .position(|k| *k == keys[i])
                .and_then(|j| out[j].clone());
        }
    }
    Ok(out
        .into_iter()
        .map(|o| o.unwrap_or_else(|| Err(CANCELLED.into())))
        .collect())
}

/// The mesh follows circles this closely, so an exact part may differ from it
/// by this much: 0.02 mm, and more where `facets` stops at 200 to a circle.
fn off(m: &Manifold) -> f64 {
    let b = m.bounding_box();
    let d = [b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z];
    0.05 + 4e-4 * d.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Every part of a model as an exact body, or why it has none. An error for
/// all of them only when stopped.
pub fn parts(
    m: &Model,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Vec<Built>, String> {
    let tasks = (m.bodies.iter().zip(&m.solids))
        .map(|(b, s)| task(b, Some(s), off(s), off(s) / 3.0))
        .collect();
    build(tasks, cancel, progress)
}

/// A mesh of the exact shape, for a step the mesh tools could not do.
pub(crate) fn meshed(b: &Body) -> Option<Manifold> {
    let cancel = STOP.with_borrow(Clone::clone);
    let made = build(vec![task(b, None, 0.1, 0.02)], &cancel, &|_| {}).ok()?;
    let made = made.into_iter().next()?.ok()?;
    if cancel.load(Relaxed) {
        return None;
    }
    let mesh = MeshGL64 {
        num_prop: 3,
        vert_properties: made.verts.iter().flatten().copied().collect(),
        tri_verts: made.tris.iter().flatten().map(|i| u64::from(*i)).collect(),
        ..Default::default()
    };
    let m = Manifold::from_mesh_gl64(&mesh);
    (m.status() == Error::NoError && !m.is_empty()).then_some(m)
}

impl Made {
    pub fn mesh(&self) -> Mesh {
        Mesh {
            verts: self.verts.iter().map(|p| p.map(|x| x as f32)).collect(),
            tris: self.tris.clone(),
        }
    }
}
