//! Opening models made in other programs: STL, 3MF, OBJ, PLY, OFF, AMF and
//! glTF meshes, SVG outlines, and STEP when the app is built with the `exact`
//! feature.
//!
//! A file is shown as it is. What is wrong with it (holes, flipped faces) is
//! counted and said, never quietly mended, and a unit the file doesn't state
//! is said to be a guess. A part is a solid to model with only when its mesh
//! closes.
use crate::mesh::{Mesh, V3, cross, dot, sub};
use crate::script::{DEFAULT_COLOR, Part};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{Error, MeshGL64};
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

mod gltf;
mod mend;
mod meshes;
pub mod refuse;
mod svg;

/// Past these the app would run out of memory rather than open the file.
const MOST_BYTES: u64 = 1 << 30;
const MOST_TRIANGLES: usize = 20_000_000;
const MOST_PARTS: usize = 20_000;
/// How deep parts may sit inside each other; a loop in a file never ends.
const DEEPEST: usize = 64;
/// What an import returns when it was stopped on purpose.
pub const CANCELLED: &str = "The import was cancelled";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Micron,
    Millimeter,
    Centimeter,
    Meter,
    Inch,
    Foot,
}

impl Unit {
    pub fn mm(self) -> f64 {
        match self {
            Unit::Micron => 0.001,
            Unit::Millimeter => 1.0,
            Unit::Centimeter => 10.0,
            Unit::Meter => 1000.0,
            Unit::Inch => 25.4,
            Unit::Foot => 304.8,
        }
    }

    pub fn named(s: &str) -> Option<Unit> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "micron" | "um" => Unit::Micron,
            "millimeter" | "mm" => Unit::Millimeter,
            "centimeter" | "cm" => Unit::Centimeter,
            "meter" | "m" => Unit::Meter,
            "inch" | "in" => Unit::Inch,
            "foot" | "ft" => Unit::Foot,
            _ => return None,
        })
    }

    pub fn plural(self) -> &'static str {
        match self {
            Unit::Micron => "microns",
            Unit::Millimeter => "millimetres",
            Unit::Centimeter => "centimetres",
            Unit::Meter => "metres",
            Unit::Inch => "inches",
            Unit::Foot => "feet",
        }
    }
}

/// Where the unit came from, so a guess is never taken for a fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitFrom {
    /// Written in the file.
    File,
    /// Given by whoever opened it.
    Given,
    /// Nobody said; millimetres.
    Assumed,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// For files that don't say, as STL never does. A unit in the file wins.
    pub unit: Option<Unit>,
    /// How far the triangles of a curved surface may be from it, in mm.
    pub tolerance_mm: Option<f64>,
}

/// What is wrong with a mesh, counted on it as the file has it.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize)]
pub struct Faults {
    /// Openings in the surface, and the edges around them.
    pub holes: usize,
    pub open_edges: usize,
    /// Triangles facing the other way from the surface around them.
    pub flipped: usize,
    /// Triangles of whole bodies that face inwards.
    pub inside_out: usize,
    /// Edges where more than two triangles meet.
    pub crowded_edges: usize,
    /// Triangles without any area. They do no harm and are left out of solids.
    pub empty: usize,
    /// It closes, but the modeller still would not take it.
    pub refused: bool,
}

impl Faults {
    /// Whether the mesh is a closed solid, facing outwards.
    pub fn sound(&self) -> bool {
        Faults {
            empty: 0,
            ..self.clone()
        } == Faults::default()
    }

    /// Each fault in words.
    pub fn list(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut say = |n: usize, one: &str, many: &str| {
            if n > 0 {
                out.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        };
        say(self.holes, "hole", "holes");
        say(self.open_edges, "open edge", "open edges");
        say(self.flipped, "flipped triangle", "flipped triangles");
        say(
            self.inside_out,
            "triangle in a body that is inside out",
            "triangles in bodies that are inside out",
        );
        say(
            self.crowded_edges,
            "edge shared by more than two triangles",
            "edges shared by more than two triangles",
        );
        say(
            self.empty,
            "triangle without area",
            "triangles without area",
        );
        if self.refused {
            out.push("a surface the modeller could not make a solid of".into());
        }
        out
    }
}

/// One part of a file, in mm and where the file puts it.
#[derive(Clone)]
pub struct Imported {
    pub name: String,
    /// The assemblies it sits in, outermost first.
    pub within: Vec<String>,
    /// None when the file gives no colour.
    pub color: Option<[u8; 3]>,
    /// The triangles as the file has them, faults and all.
    pub mesh: Mesh,
    pub faults: Faults,
    /// The solid to model with; None when the mesh doesn't close.
    pub solid: Option<Arc<Manifold>>,
    /// The true curved solid, from STEP only.
    #[cfg(feature = "exact")]
    pub exact: Option<crate::brep::Stored>,
}

impl Imported {
    pub(crate) fn new(
        name: String,
        within: Vec<String>,
        color: Option<[u8; 3]>,
        mesh: Mesh,
    ) -> Imported {
        Imported {
            name,
            within,
            color,
            mesh,
            faults: Faults::default(),
            solid: None,
            #[cfg(feature = "exact")]
            exact: None,
        }
    }

    /// The same part as the rest of the app knows parts.
    pub fn part(&self) -> Part {
        Part {
            name: self.name.clone(),
            color: self.color.unwrap_or(DEFAULT_COLOR),
            aid: false,
            material: String::new(),
            mesh: self.mesh.clone(),
        }
    }
}

/// An opened file.
#[derive(Clone)]
pub struct Import {
    /// "STL", "3MF", "STEP" and so on, as people write it.
    pub format: &'static str,
    /// The unit the numbers were read in; everything here is already in mm.
    pub unit: Unit,
    pub unit_from: UnitFrom,
    pub parts: Vec<Imported>,
    /// What the person should know: a guessed unit, faults, what was left out.
    pub notes: Vec<String>,
}

type Progress<'a> = &'a (dyn Fn(f32) + Sync);

pub(crate) fn go_on(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Relaxed) {
        Err(CANCELLED.into())
    } else {
        Ok(())
    }
}

/// Must be the first thing a program's `main` does. STEP files are read by the
/// program itself started a second time, so that a damaged one can't take the
/// window down with it. Without this they are read in the program.
pub fn worker() {
    #[cfg(feature = "exact")]
    crate::brep::read::worker();
}

/// Opens a file. `cancel` stops it; `progress` gets 0 to 1.
pub fn read(
    path: &Path,
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    let bad = |e: std::io::Error| format!("{shown}: {e}");
    let file = std::fs::File::open(path).map_err(bad)?;
    let meta = file.metadata().map_err(bad)?;
    fair(&meta, &shown)?;
    // In pieces, so a slow disk can be interrupted, and capped in case it grows.
    let mut file = file.take(MOST_BYTES + 1);
    let mut data = Vec::with_capacity(meta.len() as usize);
    while (&mut file)
        .take(1 << 24)
        .read_to_end(&mut data)
        .map_err(bad)?
        > 0
    {
        go_on(cancel)?;
    }
    if data.len() as u64 > MOST_BYTES {
        return Err(too_big(&shown));
    }
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    read_bytes(&name, &data, options, cancel, progress).map_err(|e| {
        if e == CANCELLED {
            e
        } else {
            format!("{shown}: {e}")
        }
    })
}

fn fair(meta: &std::fs::Metadata, shown: &str) -> Result<(), String> {
    if !meta.is_file() {
        return Err(format!("{shown} is not a file"));
    }
    if meta.len() > MOST_BYTES {
        return Err(too_big(shown));
    }
    Ok(())
}
/// Whether a path is a file this could open at all, before it is read.
pub(crate) fn small_enough(path: &Path) -> Result<(), String> {
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("Could not open {shown}: {}", crate::project::disk::why(&e)))?;
    fair(&meta, &shown)
}

fn too_big(name: &str) -> String {
    format!(
        "{name} is larger than {} GB, too large to open",
        MOST_BYTES >> 30
    )
}

/// Opens what was in a file; `name` names parts the file leaves unnamed. The
/// format is told from the contents, as endings are often wrong.
pub fn read_bytes(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    go_on(cancel)?;
    if data.is_empty() {
        return Err("the file is empty".into());
    }
    if options
        .tolerance_mm
        .is_some_and(|t| !t.is_finite() || t <= 0.0)
    {
        return Err("the tolerance must be more than 0 mm".into());
    }
    let start = String::from_utf8_lossy(&data[..data.len().min(1024)]).into_owned();
    let start = start.trim_start_matches('\u{feff}').trim_start();
    let mut out = if start.starts_with("ISO-10303-21") {
        step(name, data, options, cancel, progress)?
    } else if data.starts_with(b"PK") {
        threemf(name, data, options, cancel, progress)?
    } else if data.starts_with(b"glTF") || (start.starts_with('{') && is_gltf(data)) {
        gltf::read(name, data, options, cancel, progress)?
    } else if start.starts_with("ply\n") || start.starts_with("ply\r") {
        meshes::ply(name, data, options, cancel, progress)?
    } else if meshes::is_off(start) {
        meshes::off(name, data, options, cancel, progress)?
    } else if let ("<", Some(root)) = (start.get(..1).unwrap_or(""), root(data)) {
        match root.as_str() {
            "amf" => meshes::amf(name, data, options, cancel, progress)?,
            "svg" => svg::read(name, data, cancel, progress)?,
            r => {
                return Err(format!(
                    "it holds \"{r}\", which is not a model or a drawing"
                ));
            }
        }
    } else if let Some(why) = refuse::by_content(data) {
        return Err(why);
    } else if !start.starts_with("solid") && meshes::is_obj(data) {
        meshes::obj(name, data, options, cancel, progress)?
    } else {
        stl(name, data, options, cancel, progress)?
    };
    let mut seen = HashMap::new();
    for p in &mut out.parts {
        p.name = unlike(&mut seen, &p.name);
    }
    inspect(&mut out, cancel)?;
    progress(1.0);
    Ok(out)
}

/// The first element of an XML file, past comments and the like.
fn root(data: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(&data[..data.len().min(1 << 20)]);
    let mut r = quick_xml::Reader::from_str(&text);
    for _ in 0..1000 {
        match r.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) => return Some(e.local_name().as_ref().to_string()),
            Event::Eof => return None,
            _ => {}
        }
    }
    None
}
fn is_gltf(data: &[u8]) -> bool {
    // "asset" is the one thing every glTF must have.
    data.windows(7).take(1 << 26).any(|w| w == b"\"asset\"")
}

/// A part, and what was done to it in words, or why nothing could be.
pub type Mended = (String, Result<Vec<String>, String>);
/// Mends the parts that are no closed solids, when a person asked for it: a
/// new file, and what was done to each part in words.
pub fn mended(
    file: &Import,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<(Import, Vec<Mended>), String> {
    let (mut out, mut told) = (file.clone(), Vec::new());
    let n = out.parts.iter().filter(|p| p.solid.is_none()).count();
    for p in out.parts.iter_mut().filter(|p| p.solid.is_none()) {
        go_on(cancel)?;
        progress(told.len() as f32 / n as f32);
        let r = std::panic::catch_unwind(|| mend::mend(&p.mesh, cancel));
        let r = r.unwrap_or_else(|_| Err("it is too damaged to mend".into()));
        if cancel.load(Relaxed) {
            return Err(CANCELLED.into());
        }
        let r = r.and_then(|m| {
            let mesh = welded(m.mesh);
            let mut faults = faults(&mesh);
            let solid = faults.sound().then(|| solid(&mesh)).flatten();
            faults.refused = faults.sound() && solid.is_none();
            let Some(s) = solid else {
                let left = faults.list().join(", ");
                return Err(format!("it still has {left} after mending"));
            };
            (p.mesh, p.faults, p.solid) = (mesh, faults, Some(Arc::new(s)));
            Ok(m.did)
        });
        told.push((p.name.clone(), r));
    }
    out.notes.retain(|n| !n.contains("is not a closed solid"));
    progress(1.0);
    Ok((out, told))
}

#[cfg(feature = "exact")]
use crate::brep::read::step;

#[cfg(not(feature = "exact"))]
fn step(_: &str, _: &[u8], _: &Options, _: &AtomicBool, _: Progress) -> Result<Import, String> {
    Err(
        "this version of Tessel can't open STEP files. Save it as 3MF or STL to open it here"
            .into(),
    )
}

/// The name, or the name with a number when it is taken. `seen` holds the last
/// number tried for each name.
fn unlike(seen: &mut HashMap<String, usize>, name: &str) -> String {
    let name = match name.trim() {
        "" => "part",
        n => n,
    };
    let Some(&last) = seen.get(name) else {
        seen.insert(name.into(), 1);
        return name.into();
    };
    let mut n = last + 1;
    while seen.contains_key(&format!("{name} {n}")) {
        n += 1;
    }
    seen.insert(name.into(), n);
    let new = format!("{name} {n}");
    seen.insert(new.clone(), 1);
    new
}

/// Counts every part's faults, makes solids of the sound ones, says the rest.
fn inspect(file: &mut Import, cancel: &AtomicBool) -> Result<(), String> {
    file.parts.par_iter_mut().try_for_each(|p| {
        go_on(cancel)?;
        p.faults = faults(&p.mesh);
        if p.faults.sound() {
            p.solid = solid(&p.mesh).map(Arc::new);
            p.faults.refused = p.solid.is_none();
        }
        Ok::<_, String>(())
    })?;
    go_on(cancel)?;
    for p in &file.parts {
        let list = p.faults.list();
        if !p.faults.sound() {
            file.notes.push(format!(
                "\"{}\" is not a closed solid: {}. Nothing was repaired.",
                p.name,
                list.join(", ")
            ));
        } else if !list.is_empty() {
            file.notes
                .push(format!("\"{}\" has {}.", p.name, list.join(", ")));
        }
    }
    Ok(())
}

/// Triangles that aren't squeezed to a line by sharing a corner.
fn whole(t: &[u32; 3]) -> bool {
    t[0] != t[1] && t[1] != t[2] && t[2] != t[0]
}

fn solid(mesh: &Mesh) -> Option<Manifold> {
    let g = MeshGL64 {
        num_prop: 3,
        vert_properties: mesh.verts.iter().flatten().map(|x| *x as f64).collect(),
        tri_verts: mesh
            .tris
            .iter()
            .filter(|t| whole(t))
            .flatten()
            .map(|i| *i as u64)
            .collect(),
        ..Default::default()
    };
    let m = std::panic::catch_unwind(|| Manifold::from_mesh_gl64(&g)).ok()?;
    (m.status() == Error::NoError && !m.is_empty()).then_some(m)
}

/// Looks a mesh over. Corners must already be shared between triangles.
pub fn faults(mesh: &Mesh) -> Faults {
    let mut out = Faults::default();
    let tris: Vec<[u32; 3]> = mesh.tris.iter().copied().filter(whole).collect();
    out.empty = (0..mesh.tris.len())
        .filter(|&t| mesh.face_normal(t) == [0.0; 3])
        .count();
    // Every side of every triangle, with the sides on one edge next to each other.
    let mut sides: Vec<(u32, u32, u32, bool)> = tris
        .iter()
        .enumerate()
        .flat_map(|(n, t)| {
            (0..3).map(move |k| {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                (a.min(b), a.max(b), n as u32, a < b)
            })
        })
        .collect();
    sides.sort_unstable();
    let mut rim = Joined::new(mesh.verts.len());
    let mut open = HashSet::new();
    let mut next: Vec<Vec<(u32, bool)>> = vec![Vec::new(); tris.len()];
    for edge in sides.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        match edge {
            [(a, b, ..)] => {
                out.open_edges += 1;
                rim.join(*a, *b);
                open.insert(*a);
                open.insert(*b);
            }
            [p, q] => {
                // Neighbours that agree run along their edge opposite ways.
                next[p.2 as usize].push((q.2, p.3 == q.3));
                next[q.2 as usize].push((p.2, p.3 == q.3));
            }
            _ => out.crowded_edges += 1,
        }
    }
    out.holes = open
        .iter()
        .map(|v| rim.of(*v))
        .collect::<HashSet<_>>()
        .len();

    // Each body: which triangles agree with its first one, and its volume.
    let mut way: Vec<Option<bool>> = vec![None; tris.len()];
    let mut bodies = Vec::new();
    for seed in 0..tris.len() {
        if way[seed].is_some() {
            continue;
        }
        way[seed] = Some(false);
        let mut todo = vec![seed];
        let mut body = Body::new(mesh.verts[tris[seed][0] as usize]);
        while let Some(t) = todo.pop() {
            let mine = way[t] == Some(true);
            body.take(tris[t].map(|i| mesh.verts[i as usize]), mine);
            for &(o, against) in &next[t] {
                if way[o as usize].is_none() {
                    way[o as usize] = Some(mine != against);
                    todo.push(o as usize);
                }
            }
            body.closed &= next[t].len() == 3;
        }
        bodies.push(body);
    }
    for (i, b) in bodies.iter().enumerate() {
        let [with, against] = b.count;
        if against > 0 {
            // A closed body's volume says which side is out; otherwise most win.
            let flipped = if b.closed && b.volume != 0.0 {
                b.count[usize::from(b.volume > 0.0)]
            } else {
                with.min(against)
            };
            out.flipped += flipped;
        } else if b.closed && b.volume < 0.0 {
            // Facing inwards is right for a hollow, which is inside a body.
            let hollow = bodies.iter().enumerate().any(|(j, o)| {
                j != i
                    && o.closed
                    && o.volume > -b.volume
                    && (0..3).all(|k| o.lo[k] <= b.lo[k] && b.hi[k] <= o.hi[k])
            });
            if !hollow {
                out.inside_out += with;
            }
        }
    }
    out
}

/// A connected run of triangles, all turned to agree with the first.
struct Body {
    from: V3,
    /// How many agree with the first one, and how many don't.
    count: [usize; 2],
    volume: f64,
    closed: bool,
    lo: V3,
    hi: V3,
}

impl Body {
    fn new(from: V3) -> Body {
        Body {
            from,
            count: [0; 2],
            volume: 0.0,
            closed: true,
            lo: from,
            hi: from,
        }
    }

    fn take(&mut self, c: [V3; 3], turned: bool) {
        self.count[usize::from(turned)] += 1;
        for v in c {
            for k in 0..3 {
                self.lo[k] = self.lo[k].min(v[k]);
                self.hi[k] = self.hi[k].max(v[k]);
            }
        }
        let [a, b, c] = c.map(|v| sub(v, self.from));
        let six = dot(a, cross(b, c)) as f64;
        self.volume += if turned { -six } else { six } / 6.0;
    }
}

/// Things joined into groups.
struct Joined(Vec<u32>);

impl Joined {
    fn new(n: usize) -> Joined {
        Joined((0..n as u32).collect())
    }
    fn of(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            self.0[i as usize] = self.0[self.0[i as usize] as usize];
            i = self.0[i as usize];
        }
        i
    }
    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a as usize] = b;
    }
}

// ---- STL ----

/// Builds a mesh from loose triangles: corners at the very same place are one.
#[derive(Default)]
struct Loose {
    mesh: Mesh,
    at: HashMap<[u32; 3], u32>,
    /// Triangles whose stored normal points against the way they are wound.
    against: usize,
}

impl Loose {
    fn add(&mut self, normal: V3, corners: [V3; 3], scale: f64) -> Result<(), String> {
        if self.mesh.tris.len() >= MOST_TRIANGLES {
            return Err(too_many());
        }
        let mut tri = [0; 3];
        for (k, c) in corners.iter().enumerate() {
            // Adding zero turns -0 into 0, which would be another place.
            let p = c.map(|x| (x as f64 * scale) as f32 + 0.0);
            if !p.iter().all(|x| x.is_finite()) {
                return Err(format!(
                    "triangle {} has a corner that isn't a number",
                    self.mesh.tris.len() + 1
                ));
            }
            tri[k] = *self.at.entry(p.map(f32::to_bits)).or_insert_with(|| {
                self.mesh.verts.push(p);
                self.mesh.verts.len() as u32 - 1
            });
        }
        let [a, b, c] = corners;
        if dot(cross(sub(b, a), sub(c, a)), normal) < 0.0 {
            self.against += 1;
        }
        self.mesh.tris.push(tri);
        Ok(())
    }
}

fn too_many() -> String {
    format!(
        "it has more than {} million triangles, too many to open",
        MOST_TRIANGLES / 1_000_000
    )
}

const NOT_ONE: &str = "this is not a kind of model Tessel knows. It opens STEP, 3MF, STL, OBJ, PLY, OFF, AMF, glTF, SVG and DXF";

fn stl(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let unit = options.unit.unwrap_or(Unit::Millimeter);
    let mut notes = Vec::new();
    // Binary files may start with "solid" too; their length gives them away.
    let says = data
        .get(80..84)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let text = data.trim_ascii_start().starts_with(b"solid");
    let fits = says.is_some_and(|n| data.len() - 84 == n.saturating_mul(50));
    let found = if fits || !text {
        let n = says.ok_or(NOT_ONE)?;
        let have = (data.len() - 84) / 50;
        if n > have {
            // Text, or anything else, read as a count comes out absurd.
            return Err(
                if data[..84]
                    .iter()
                    .all(|b| b.is_ascii_graphic() || b.is_ascii_whitespace())
                {
                    NOT_ONE.into()
                } else {
                    format!("the file is cut short: it says {n} triangles but holds {have}")
                },
            );
        }
        if data.len() - 84 > n * 50 {
            notes.push(format!(
                "The file has {} more bytes after its last triangle, which were not read.",
                data.len() - 84 - n * 50
            ));
        }
        let mut loose = Loose::default();
        for (i, r) in data[84..].chunks_exact(50).take(n).enumerate() {
            if i % 65536 == 0 {
                go_on(cancel)?;
                progress(0.8 * i as f32 / n as f32);
            }
            let v = |k: usize| {
                [0, 4, 8].map(|o| {
                    let b = &r[k * 12 + o..][..4];
                    f32::from_le_bytes([b[0], b[1], b[2], b[3]])
                })
            };
            loose.add(v(0), [v(1), v(2), v(3)], unit.mm())?;
        }
        vec![(name.to_string(), loose)]
    } else {
        stl_text(name, data, unit.mm(), cancel, progress)?
    };
    let against: usize = found.iter().map(|f| f.1.against).sum();
    if against > 0 {
        notes.push(format!(
            "{against} triangles are wound against the direction the file stores for them. The winding was followed."
        ));
    }
    let parts: Vec<Imported> = found
        .into_iter()
        .filter(|(_, l)| !l.mesh.tris.is_empty())
        .map(|(name, l)| Imported::new(name, Vec::new(), None, l.mesh))
        .collect();
    if parts.is_empty() {
        return Err("the file has no triangles in it".into());
    }
    if options.unit.is_none() {
        notes.insert(0, guess("STL", &parts));
    }
    Ok(Import {
        format: "STL",
        unit,
        unit_from: if options.unit.is_some() {
            UnitFrom::Given
        } else {
            UnitFrom::Assumed
        },
        parts,
        notes,
    })
}

/// Says that millimetres are a guess, and what the size would be otherwise.
fn guess(format: &str, parts: &[Imported]) -> String {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in parts {
        let (a, b) = p.mesh.bounds();
        for k in 0..3 {
            lo[k] = lo[k].min(a[k]);
            hi[k] = hi[k].max(b[k]);
        }
    }
    let d = sub(hi, lo).map(f64::from);
    let size = |f: f64| d.map(|x| short(x * f)).join(" x ");
    let longest = d[0].max(d[1]).max(d[2]);
    let mut s = format!(
        "{format} files don't say their unit. It was read as millimetres, which makes it {} mm.",
        size(1.0)
    );
    if longest < 5.0 {
        s += &format!(
            " That is small: in inches it would be {} mm, in metres {} mm.",
            size(25.4),
            size(1000.0)
        );
    } else if longest > 5000.0 {
        s += &format!(" That is large: in microns it would be {} mm.", size(0.001));
    }
    s
}

/// Three digits that matter, without needless zeros.
fn short(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let places = (2 - x.abs().log10().floor() as i32).clamp(0, 6) as usize;
    let s = format!("{x:.places$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        s
    }
}

fn stl_text(
    name: &str,
    data: &[u8],
    scale: f64,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Vec<(String, Loose)>, String> {
    let text = String::from_utf8_lossy(data);
    let mut out: Vec<(String, Loose)> = Vec::new();
    let (mut normal, mut corners) = ([0.0; 3], Vec::new());
    let (mut in_solid, mut in_facet) = (false, false);
    let mut read = 0;
    for (n, line) in text.lines().enumerate() {
        if n % 65536 == 0 {
            go_on(cancel)?;
            progress(0.8 * read as f32 / text.len() as f32);
        }
        read += line.len() + 1;
        let mut w = line.split_whitespace();
        let Some(first) = w.next() else { continue };
        let wrong = |what: &str| format!("line {}: {what}", n + 1);
        let three = |w: &mut dyn Iterator<Item = &str>| -> Result<V3, String> {
            let mut v = [0.0; 3];
            for x in &mut v {
                *x = w
                    .next()
                    .and_then(|t| t.parse().ok())
                    .ok_or_else(|| wrong("expected three numbers"))?;
            }
            Ok(v)
        };
        match first.to_ascii_lowercase().as_str() {
            "solid" => {
                let own = w.collect::<Vec<_>>().join(" ");
                let own = if own.is_empty() { name.into() } else { own };
                out.push((own, Loose::default()));
                in_solid = true;
            }
            "facet" => {
                if !in_solid || in_facet {
                    return Err(wrong("a facet starts in the wrong place"));
                }
                in_facet = true;
                corners.clear();
                normal = three(&mut w.skip(1))?;
            }
            "vertex" if in_facet => corners.push(three(&mut w)?),
            "endfacet" if in_facet => {
                let c: [V3; 3] = corners
                    .as_slice()
                    .try_into()
                    .map_err(|_| wrong("a facet needs three corners"))?;
                let solid = out.last_mut().ok_or_else(|| wrong("no solid"))?;
                solid.1.add(normal, c, scale).map_err(|e| wrong(&e))?;
                in_facet = false;
            }
            "outer" | "endloop" if in_facet => {}
            "endsolid" if !in_facet => in_solid = false,
            _ => return Err(wrong("this is not STL")),
        }
    }
    if in_solid || in_facet {
        return Err("the file is cut short: it ends in the middle of a solid".into());
    }
    Ok(out)
}

// ---- 3MF ----

/// The files in a zip archive, unpacked one at a time.
pub(crate) struct Zip<'a> {
    data: &'a [u8],
    /// Their names as they are written, in order.
    names: Vec<String>,
    /// Name, method, checksum, packed size, full size, where it starts.
    list: HashMap<String, (u16, u32, usize, usize, usize)>,
    /// How many bytes may still be unpacked, so a small file can't fill memory.
    left: usize,
}

fn small(d: &[u8], at: usize) -> Option<usize> {
    let b = d.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]) as usize)
}
fn long(d: &[u8], at: usize) -> Option<usize> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

impl<'a> Zip<'a> {
    /// `most` is how many bytes it may unpack to in all.
    pub(crate) fn open(data: &'a [u8], most: usize) -> Result<Zip<'a>, String> {
        let cut = || "the archive is damaged or cut short".to_string();
        // The list of contents is at the end, before a comment of up to 64 kB.
        let from = data.len().saturating_sub(65_557);
        let end = (from..data.len().saturating_sub(21))
            .rev()
            .find(|&i| data[i..].starts_with(b"PK\x05\x06"))
            .ok_or_else(cut)?;
        let count = small(data, end + 10).ok_or_else(cut)?;
        let mut at = long(data, end + 16).ok_or_else(cut)?;
        if count == 0xFFFF || at == 0xFFFF_FFFF {
            return Err("it is a zip64 archive, which Tessel can't open".into());
        }
        let (mut list, mut names) = (HashMap::new(), Vec::new());
        for _ in 0..count {
            let h = data.get(at..).ok_or_else(cut)?;
            if !h.starts_with(b"PK\x01\x02") {
                return Err(cut());
            }
            let s = |o| small(h, o).ok_or_else(cut);
            let l = |o| long(h, o).ok_or_else(cut);
            if s(8)? & 1 == 1 {
                return Err("the file is protected with a password".into());
            }
            let n = s(28)?;
            let name = String::from_utf8_lossy(h.get(46..46 + n).ok_or_else(cut)?);
            let it = (s(10)? as u16, l(16)? as u32, l(20)?, l(24)?, l(42)?);
            if list.insert(key(&name), it).is_none() {
                names.push(name.into_owned());
            }
            at += 46 + n + s(30)? + s(32)?;
        }
        Ok(Zip {
            data,
            names,
            list,
            left: most,
        })
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.names.clone()
    }

    pub(crate) fn get(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let &(method, sum, packed, full, at) = self
            .list
            .get(&key(name))
            .ok_or_else(|| format!("{name} is missing from the file"))?;
        let cut = || format!("{name} is damaged or cut short");
        let h = self.data.get(at..).ok_or_else(cut)?;
        if !h.starts_with(b"PK\x03\x04") {
            return Err(cut());
        }
        // Its own header has its own lengths for the name and extras.
        let from = 30 + small(h, 26).ok_or_else(cut)? + small(h, 28).ok_or_else(cut)?;
        let body = h.get(from..from + packed).ok_or_else(cut)?;
        if full > self.left {
            return Err("it unpacks to more than Tessel can open".into());
        }
        if !matches!(method, 0 | 8) {
            return Err(format!("{name} is packed in a way Tessel can't read"));
        }
        let out = inflate(method, body, full, sum).ok_or_else(cut)?;
        self.left -= full;
        Ok(out)
    }
}

/// One packed file, if it comes out whole.
pub(crate) fn inflate(method: u16, body: &[u8], full: usize, sum: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    match method {
        0 => out = body.to_vec(),
        8 => {
            let r = flate2::read::DeflateDecoder::new(body);
            r.take(full as u64 + 1).read_to_end(&mut out).ok()?;
        }
        _ => return None,
    }
    let mut c = flate2::Crc::new();
    c.update(&out);
    (out.len() == full && c.sum() == sum).then_some(out)
}

/// Names in the archive, compared without case or a leading slash.
fn key(name: &str) -> String {
    name.trim_start_matches('/').to_ascii_lowercase()
}

/// A place: three rows and a move, for column vectors, in mm.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub lin: [[f64; 3]; 3],
    pub at: [f64; 3],
}

impl Place {
    pub(crate) const HERE: Place = Place {
        lin: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        at: [0.0; 3],
    };
    pub(crate) fn of(&self, p: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|r| (0..3).map(|c| self.lin[r][c] * p[c]).sum::<f64>() + self.at[r])
    }
    /// This place, seen from inside `outer`.
    pub(crate) fn within(&self, outer: &Place) -> Place {
        Place {
            lin: [0, 1, 2]
                .map(|r| [0, 1, 2].map(|c| (0..3).map(|k| outer.lin[r][k] * self.lin[k][c]).sum())),
            at: outer.of(self.at),
        }
    }
    /// Turned, mirrored and sized alike in every direction, or not at all.
    pub(crate) fn even(&self) -> bool {
        let dot = |a: usize, b: usize| (0..3).map(|r| self.lin[r][a] * self.lin[r][b]).sum::<f64>();
        let k = dot(0, 0);
        k > 0.0
            && [dot(1, 1), dot(2, 2)]
                .iter()
                .all(|l| (l / k - 1.0).abs() < 2e-6)
            && [dot(0, 1), dot(1, 2), dot(2, 0)]
                .iter()
                .all(|d| d.abs() < 1e-6 * k)
    }
    pub(crate) fn mirrors(&self) -> bool {
        let [a, b, c] = self.lin;
        a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
            + a[2] * (b[0] * c[1] - b[1] * c[0])
            < 0.0
    }
    /// A mesh put there. A mirrored one is wound the other way, to face out.
    pub(crate) fn put(&self, verts: &[[f64; 3]], tris: &[[u32; 3]]) -> Result<Mesh, String> {
        let verts: Vec<V3> = verts
            .iter()
            .map(|v| self.of(*v).map(|x| x as f32))
            .collect();
        if !verts.iter().flatten().all(|x| x.is_finite()) {
            return Err("a corner is out of reach".into());
        }
        let turn = self.mirrors();
        Ok(Mesh {
            verts,
            tris: tris
                .iter()
                .map(|t| if turn { [t[0], t[2], t[1]] } else { *t })
                .collect(),
        })
    }
}

/// Corners at the very same place made one, as the count of holes needs.
fn welded(m: Mesh) -> Mesh {
    let mut at = HashMap::new();
    let mut out = Mesh::default();
    let to: Vec<u32> = m
        .verts
        .iter()
        .map(|v| {
            // Adding zero turns -0 into 0, which would be another place.
            let v = v.map(|x| x + 0.0);
            *at.entry(v.map(f32::to_bits)).or_insert_with(|| {
                out.verts.push(v);
                out.verts.len() as u32 - 1
            })
        })
        .collect();
    let tris = m.tris.iter();
    out.tris = tris.map(|t| t.map(|i| to[i as usize])).collect();
    out
}

/// An object in another file of the archive, or in the same one.
struct Inside {
    path: Option<String>,
    id: u32,
    place: Place,
}

#[derive(Default)]
struct Object {
    name: String,
    /// "model" is what is printed; supports and the like are not part of it.
    kind: String,
    color: Option<(u32, usize)>,
    /// In mm.
    verts: Vec<[f64; 3]>,
    tris: Vec<[u32; 3]>,
    /// Colours given to single triangles.
    painted: HashMap<(u32, usize), usize>,
    parts: Vec<Inside>,
}

struct Model {
    unit: Unit,
    objects: HashMap<u32, Object>,
    order: Vec<u32>,
    items: Vec<Inside>,
    colors: HashMap<u32, Vec<Option<[u8; 3]>>>,
    /// Extensions a reader must know to show the file as it is meant.
    needs: Vec<String>,
}

fn attr(e: &BytesStart, name: &str) -> Result<Option<String>, String> {
    for a in e.attributes() {
        let a = a.map_err(|x| x.to_string())?;
        if a.key.local_name().as_ref() == name {
            let v = a
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|x| x.to_string())?;
            return Ok(Some(v.into_owned()));
        }
    }
    Ok(None)
}

fn need<T: std::str::FromStr>(e: &BytesStart, name: &str) -> Result<T, String> {
    attr(e, name)?
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| format!("<{}> has no usable {name}", e.local_name().as_ref()))
}

fn maybe<T: std::str::FromStr>(e: &BytesStart, name: &str) -> Result<Option<T>, String> {
    match attr(e, name)? {
        Some(v) => v
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("<{}> has a bad {name}", e.local_name().as_ref())),
        None => Ok(None),
    }
}

/// 3MF writes a transform for row vectors: x', y', z' are its columns.
fn transform(e: &BytesStart, scale: f64) -> Result<Place, String> {
    let Some(s) = attr(e, "transform")? else {
        return Ok(Place::HERE);
    };
    let n: Vec<f64> = s
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .filter(|x: &f64| x.is_finite())
        .collect();
    if n.len() != 12 {
        return Err("a transform doesn't have twelve numbers".into());
    }
    Ok(Place {
        lin: [0, 1, 2].map(|r| [n[r], n[3 + r], n[6 + r]]),
        at: [n[9] * scale, n[10] * scale, n[11] * scale],
    })
}

fn color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    let two = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some([two(0)?, two(2)?, two(4)?])
}

fn inside(e: &BytesStart, scale: f64) -> Result<Inside, String> {
    Ok(Inside {
        path: attr(e, "path")?,
        id: need(e, "objectid")?,
        place: transform(e, scale)?,
    })
}

fn model(data: &[u8], cancel: &AtomicBool) -> Result<Model, String> {
    let text = std::str::from_utf8(data).map_err(|_| "its model is not readable text")?;
    let mut r = quick_xml::Reader::from_str(text);
    let mut m = Model {
        unit: Unit::Millimeter,
        objects: HashMap::new(),
        order: Vec::new(),
        items: Vec::new(),
        colors: HashMap::new(),
        needs: Vec::new(),
    };
    let mut open = 0usize;
    let mut started = false;
    let mut now: Option<u32> = None;
    let mut group: Option<u32> = None;
    let mut n = 0usize;
    loop {
        n += 1;
        if n.is_multiple_of(65536) {
            go_on(cancel)?;
        }
        let ev = r
            .read_event()
            .map_err(|e| format!("its model is damaged at byte {}: {e}", r.error_position()))?;
        let e = match ev {
            Event::Start(e) => {
                open += 1;
                e
            }
            Event::Empty(e) => e,
            Event::End(e) => {
                open = open.saturating_sub(1);
                if e.local_name().as_ref() == "object" {
                    now = None;
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let scale = m.unit.mm();
        let object = now.and_then(|id| m.objects.get_mut(&id));
        match (e.local_name().as_ref(), object) {
            ("model", _) => {
                started = true;
                if let Some(u) = attr(&e, "unit")? {
                    m.unit = Unit::named(&u).ok_or(format!("its unit \"{u}\" is unknown"))?;
                }
                let must = attr(&e, "requiredextensions")?.unwrap_or_default();
                m.needs = must.split_whitespace().map(String::from).collect();
            }
            ("basematerials" | "colorgroup", _) => {
                let id = need(&e, "id")?;
                group = Some(id);
                m.colors.insert(id, Vec::new());
            }
            (tag @ ("base" | "color"), _) => {
                let key = if tag == "base" {
                    "displaycolor"
                } else {
                    "color"
                };
                let c = attr(&e, key)?.and_then(|c| color(&c));
                if let Some(l) = group.and_then(|g| m.colors.get_mut(&g)) {
                    l.push(c);
                }
            }
            ("object", _) => {
                let id = need(&e, "id")?;
                let pid: Option<u32> = maybe(&e, "pid")?;
                let o = Object {
                    name: attr(&e, "name")?.unwrap_or_default(),
                    kind: attr(&e, "type")?.unwrap_or("model".into()),
                    color: pid.zip(Some(maybe(&e, "pindex")?.unwrap_or(0))),
                    ..Default::default()
                };
                if m.objects.insert(id, o).is_some() {
                    return Err(format!("two objects have the number {id}"));
                }
                m.order.push(id);
                now = Some(id);
            }
            ("vertex", Some(o)) => {
                let v: [f64; 3] = [need(&e, "x")?, need(&e, "y")?, need(&e, "z")?];
                if !v.iter().all(|x| x.is_finite()) {
                    return Err("a corner isn't a number".into());
                }
                o.verts.push(v.map(|x| x * scale));
            }
            ("triangle", Some(o)) => {
                if o.tris.len() >= MOST_TRIANGLES {
                    return Err(too_many());
                }
                let t: [u32; 3] = [need(&e, "v1")?, need(&e, "v2")?, need(&e, "v3")?];
                o.tris.push(t);
                let own = o.color;
                let pid = maybe(&e, "pid")?.or(own.map(|c| c.0));
                let paint = pid.zip(maybe(&e, "p1")?).or(own);
                if let Some(c) = paint {
                    *o.painted.entry(c).or_default() += 1;
                }
            }
            ("component", Some(o)) => o.parts.push(inside(&e, scale)?),
            ("item", _) => m.items.push(inside(&e, scale)?),
            _ => {}
        }
    }
    if !started || open > 0 {
        return Err("its model is cut short".into());
    }
    for (id, o) in &m.objects {
        if o.tris
            .iter()
            .flatten()
            .any(|i| *i as usize >= o.verts.len())
        {
            return Err(format!(
                "object {id} has a triangle with a corner that doesn't exist"
            ));
        }
    }
    Ok(m)
}

/// Everything found on the way through a 3MF's objects.
struct Walk<'a> {
    zip: Zip<'a>,
    models: HashMap<String, Arc<Model>>,
    parts: Vec<Imported>,
    /// Triangles and corners made so far, and objects looked at.
    made: usize,
    visits: usize,
    supports: usize,
    mixed: usize,
    fallback: &'a str,
    cancel: &'a AtomicBool,
}

impl Walk<'_> {
    fn model(&mut self, path: &str) -> Result<Arc<Model>, String> {
        if let Some(m) = self.models.get(&key(path)) {
            return Ok(m.clone());
        }
        let data = self.zip.get(path)?;
        let m = Arc::new(model(&data, self.cancel)?);
        self.models.insert(key(path), m.clone());
        Ok(m)
    }

    fn visit(
        &mut self,
        path: &str,
        it: &Inside,
        outer: &Place,
        above: &[String],
    ) -> Result<(), String> {
        go_on(self.cancel)?;
        self.visits += 1;
        if above.len() > DEEPEST || self.visits > 50 * MOST_PARTS {
            return Err("its objects are inside each other without end".into());
        }
        let path = it.path.as_deref().unwrap_or(path);
        let m = self.model(path)?;
        let o = m
            .objects
            .get(&it.id)
            .ok_or_else(|| format!("object {} is used but missing", it.id))?;
        if matches!(o.kind.as_str(), "support" | "solidsupport") {
            self.supports += 1;
            return Ok(());
        }
        let place = it.place.within(outer);
        if !o.tris.is_empty() {
            self.made += o.tris.len().max(o.verts.len());
            if self.made > MOST_TRIANGLES {
                return Err(too_many());
            }
            if self.parts.len() >= MOST_PARTS {
                return Err(format!("it has more than {MOST_PARTS} parts"));
            }
            let shade = |c: &(u32, usize)| m.colors.get(&c.0)?.get(c.1).copied()?;
            let mut shades: HashMap<[u8; 3], usize> = HashMap::new();
            for (c, n) in &o.painted {
                if let Some(rgb) = shade(c) {
                    *shades.entry(rgb).or_default() += n;
                }
            }
            self.mixed += usize::from(shades.len() > 1);
            let most = shades.into_iter().max_by_key(|(c, n)| (*n, *c));
            let near = above.iter().rev().find(|n| !n.is_empty());
            let name = [Some(&o.name), near]
                .into_iter()
                .flatten()
                .find(|n| !n.is_empty())
                .map_or(self.fallback.to_string(), String::clone);
            self.parts.push(Imported::new(
                name,
                above.iter().filter(|n| !n.is_empty()).cloned().collect(),
                most.map(|m| m.0),
                welded(place.put(&o.verts, &o.tris)?),
            ));
        }
        let mut names = above.to_vec();
        names.push(o.name.clone());
        for c in &o.parts {
            self.visit(path, c, &place, &names)?;
        }
        Ok(())
    }
}

fn threemf(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let mut zip = Zip::open(data, MOST_BYTES as usize)?;
    // The package says which of its files is the model; it is nearly always this.
    let root = zip
        .get("_rels/.rels")
        .ok()
        .and_then(|d| start_part(&String::from_utf8_lossy(&d)))
        .unwrap_or("3D/3dmodel.model".into());
    if !zip.list.contains_key(&key(&root)) {
        // An AMF is often packed.
        let amf = zip.names().into_iter().find(|n| key(n).ends_with(".amf"));
        if let Some(n) = amf {
            return meshes::amf(name, &zip.get(&n)?, options, cancel, progress);
        }
        return Err(refuse::by_names(&zip.names)
            .unwrap_or("it is a zip archive without a 3D model in it".into()));
    }
    let mut w = Walk {
        zip,
        models: HashMap::new(),
        parts: Vec::new(),
        made: 0,
        visits: 0,
        supports: 0,
        mixed: 0,
        fallback: name,
        cancel,
    };
    let top = w.model(&root)?;
    progress(0.4);
    let mut notes = Vec::new();
    if top.items.is_empty() {
        // Then nothing is placed: show what no other object uses.
        let used: HashSet<u32> = top
            .objects
            .values()
            .flat_map(|o| o.parts.iter().filter(|p| p.path.is_none()).map(|p| p.id))
            .collect();
        for &id in top.order.iter().filter(|id| !used.contains(id)) {
            let it = Inside {
                path: None,
                id,
                place: Place::HERE,
            };
            w.visit(&root, &it, &Place::HERE, &[])?;
        }
        notes.push("The file places nothing on the bed, so every object in it is shown.".into());
    }
    for (i, it) in top.items.iter().enumerate() {
        w.visit(&root, it, &Place::HERE, &[])?;
        progress(0.4 + 0.4 * (i + 1) as f32 / top.items.len() as f32);
    }
    if w.parts.is_empty() {
        return Err("the file has no shapes in it".into());
    }
    if w.supports > 0 {
        notes.push(format!("{} support objects were left out.", w.supports));
    }
    if w.mixed > 0 {
        notes.push(format!(
            "{} parts have triangles in several colours. Each took the one most of them have.",
            w.mixed
        ));
    }
    // "p" only splits the model over several files, "m" is colours: both read.
    let mut lost: Vec<String> = w
        .models
        .values()
        .flat_map(|m| m.needs.iter())
        .filter(|n| !matches!(n.as_str(), "p" | "m"))
        .cloned()
        .collect();
    lost.sort();
    lost.dedup();
    if !lost.is_empty() {
        notes.push(format!(
            "The file needs 3MF extensions Tessel can't read ({}), so something may be missing.",
            lost.join(", ")
        ));
    }
    if options.unit.is_some_and(|u| u != top.unit) {
        notes.push(format!(
            "The file says it is in {}, and that was used.",
            top.unit.plural()
        ));
    }
    Ok(Import {
        format: "3MF",
        unit: top.unit,
        unit_from: UnitFrom::File,
        parts: w.parts,
        notes,
    })
}

fn start_part(rels: &str) -> Option<String> {
    let mut r = quick_xml::Reader::from_str(rels);
    loop {
        match r.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "Relationship" => {
                if attr(&e, "Type").ok()??.ends_with("/3dmodel") {
                    return attr(&e, "Target").ok()?;
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}
