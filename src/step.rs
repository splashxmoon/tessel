//! STEP (ISO 10303-21, AP214) for engineers' CAD programs: SolidWorks,
//! Fusion, Inventor, Creo, FreeCAD and Onshape all open it.
//!
//! With the `exact` feature each part goes in with its true cylinders and
//! curves, made from the steps of the script (see `exact`). A part with a step
//! that can't be followed, and every part without the feature, becomes a solid
//! of flat faces: triangles lying in one plane are joined into one face, so
//! boxes, plates and pockets come out as the plain faces they are, while curved
//! surfaces stay faceted, and a closed hollow becomes a void in its solid.
//!
//! Every part keeps its name and colour. Several parts are an assembly, each a
//! product of its own. The file says in its description which parts have true
//! curves and which have facets.
use crate::script::Part;
use std::collections::HashMap;
use std::fmt::Write;

type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: P) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: P) -> P {
    let l = len(a);
    if l > 0.0 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// A closed piece of a part: its corners and its triangles, outward-facing.
struct Shell {
    verts: Vec<P>,
    tris: Vec<[usize; 3]>,
}

impl Shell {
    fn volume(&self) -> f64 {
        let v = &self.verts;
        self.tris
            .iter()
            .map(|t| dot(v[t[0]], cross(v[t[1]], v[t[2]])) / 6.0)
            .sum()
    }

    fn bounds(&self) -> (P, P) {
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for t in &self.tris {
            for &i in t {
                for k in 0..3 {
                    lo[k] = lo[k].min(self.verts[i][k]);
                    hi[k] = hi[k].max(self.verts[i][k]);
                }
            }
        }
        (lo, hi)
    }

    /// The same shell facing the other way.
    fn flipped(mut self) -> Shell {
        for t in &mut self.tris {
            t.swap(1, 2);
        }
        self
    }
}

/// The separate closed pieces of a mesh, with corners at one place welded.
fn shells(part: &Part) -> Vec<Shell> {
    let m = &part.mesh;
    let mut at: HashMap<[u32; 3], usize> = HashMap::new();
    let mut verts = Vec::new();
    let index: Vec<usize> = m
        .verts
        .iter()
        .map(|v| {
            *at.entry(v.map(f32::to_bits)).or_insert_with(|| {
                verts.push(v.map(f64::from));
                verts.len() - 1
            })
        })
        .collect();
    let tris: Vec<[usize; 3]> = m
        .tris
        .iter()
        .map(|t| t.map(|i| index[i as usize]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .collect();
    // Triangles sharing an edge belong together.
    let mut root: Vec<usize> = (0..tris.len()).collect();
    fn find(r: &mut [usize], mut i: usize) -> usize {
        while r[i] != i {
            r[i] = r[r[i]];
            i = r[i];
        }
        i
    }
    let mut by_edge: HashMap<(usize, usize), usize> = HashMap::new();
    for (n, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if let Some(&o) = by_edge.get(&(a.min(b), a.max(b))) {
                let (x, y) = (find(&mut root, n), find(&mut root, o));
                root[x] = y;
            } else {
                by_edge.insert((a.min(b), a.max(b)), n);
            }
        }
    }
    let mut groups: HashMap<usize, Vec<[usize; 3]>> = HashMap::new();
    for (n, t) in tris.iter().enumerate() {
        groups.entry(find(&mut root, n)).or_default().push(*t);
    }
    let mut out: Vec<Shell> = groups
        .into_values()
        .map(|tris| Shell {
            verts: verts.clone(),
            tris,
        })
        .collect();
    out.sort_by(|a, b| b.volume().abs().total_cmp(&a.volume().abs()));
    out
}

/// A flat face: its plane, and its loops of corners, outer loop first.
struct Face {
    origin: P,
    normal: P,
    loops: Vec<Vec<usize>>,
}

/// Triangles that lie in one plane and touch, joined into faces.
fn faces(s: &Shell) -> Vec<Face> {
    let v = &s.verts;
    let normal = |t: &[usize; 3]| cross(sub(v[t[1]], v[t[0]]), sub(v[t[2]], v[t[0]]));
    let mut next_to: HashMap<(usize, usize), usize> = HashMap::new();
    for (n, t) in s.tris.iter().enumerate() {
        for k in 0..3 {
            next_to.insert((t[k], t[(k + 1) % 3]), n);
        }
    }
    let mut region = vec![usize::MAX; s.tris.len()];
    let mut out = Vec::new();
    for seed in 0..s.tris.len() {
        if region[seed] != usize::MAX {
            continue;
        }
        let id = out.len();
        let n = unit(normal(&s.tris[seed]));
        let origin = v[s.tris[seed][0]];
        // Measured against the first triangle, so a gentle curve never passes for flat.
        let flat = |t: &[usize; 3]| {
            let m = normal(t);
            let ok = len(m) < 1e-12 || dot(unit(m), n) > 1.0 - 1e-7;
            ok && t.iter().all(|&i| dot(sub(v[i], origin), n).abs() < 1e-4)
        };
        let mut todo = vec![seed];
        region[seed] = id;
        let mut mine = Vec::new();
        while let Some(t) = todo.pop() {
            mine.push(t);
            let tri = s.tris[t];
            for k in 0..3 {
                if let Some(&o) = next_to.get(&(tri[(k + 1) % 3], tri[k]))
                    && region[o] == usize::MAX
                    && flat(&s.tris[o])
                {
                    region[o] = id;
                    todo.push(o);
                }
            }
        }
        // Its outline: the edges it does not share with itself, end to end.
        let mut from: HashMap<usize, Vec<usize>> = HashMap::new();
        for &t in &mine {
            let tri = s.tris[t];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                if next_to.get(&(b, a)).is_none_or(|&o| region[o] != id) {
                    from.entry(a).or_default().push(b);
                }
            }
        }
        let mut loops = Vec::new();
        let mut starts: Vec<usize> = from.keys().copied().collect();
        starts.sort_unstable();
        for start in starts {
            while let Some(b) = from.get_mut(&start).and_then(Vec::pop) {
                let mut ring = vec![start];
                let mut at = b;
                while at != start {
                    ring.push(at);
                    match from.get_mut(&at).and_then(Vec::pop) {
                        Some(n) => at = n,
                        None => break,
                    }
                }
                if ring.len() >= 3 {
                    loops.push(ring);
                }
            }
        }
        // The outer loop goes round the face the way its normal turns.
        let area = |r: &Vec<usize>| {
            let mut a = [0.0; 3];
            for i in 0..r.len() {
                let c = cross(v[r[i]], v[r[(i + 1) % r.len()]]);
                a = [a[0] + c[0], a[1] + c[1], a[2] + c[2]];
            }
            dot(a, n)
        };
        loops.sort_by(|a, b| area(b).total_cmp(&area(a)));
        out.push(Face {
            origin,
            normal: n,
            loops,
        });
    }
    out.retain(|f| !f.loops.is_empty());
    out
}

/// Writes the entities, numbering them as they come.
struct Out {
    lines: String,
    n: usize,
}

impl Out {
    fn add(&mut self, e: impl AsRef<str>) -> usize {
        self.n += 1;
        let _ = writeln!(self.lines, "#{}={};", self.n, e.as_ref());
        self.n
    }
}

fn real(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0');
    if s == "-0." { "0.".into() } else { s.into() }
}

fn text(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii() && !c.is_control() {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .replace('\'', "''")
}

fn refs(l: &[usize]) -> String {
    l.iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// One closed shell as STEP faces; corners and edges are shared between faces.
fn shell(o: &mut Out, s: &Shell) -> usize {
    // Each corner: its point, and the vertex on it.
    let mut corner: HashMap<usize, usize> = HashMap::new();
    let mut point: HashMap<usize, usize> = HashMap::new();
    let mut edge: HashMap<(usize, usize), usize> = HashMap::new();
    let mut made = Vec::new();
    for f in faces(s) {
        let mut bounds = Vec::new();
        for (k, ring) in f.loops.iter().enumerate() {
            let mut sides = Vec::new();
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                for p in [a, b] {
                    if let std::collections::hash_map::Entry::Vacant(e) = corner.entry(p) {
                        let x = s.verts[p];
                        let c = o.add(format!(
                            "CARTESIAN_POINT('',({},{},{}))",
                            real(x[0]),
                            real(x[1]),
                            real(x[2])
                        ));
                        e.insert(o.add(format!("VERTEX_POINT('',#{c})")));
                        point.insert(p, c);
                    }
                }
                let key = (a.min(b), a.max(b));
                let e = match edge.get(&key) {
                    Some(&e) => e,
                    None => {
                        let (p, q) = (s.verts[key.0], s.verts[key.1]);
                        let d = sub(q, p);
                        let u = unit(d);
                        let pc = point[&key.0];
                        let dir = o.add(format!(
                            "DIRECTION('',({},{},{}))",
                            real(u[0]),
                            real(u[1]),
                            real(u[2])
                        ));
                        let vec = o.add(format!("VECTOR('',#{dir},{})", real(len(d))));
                        let line = o.add(format!("LINE('',#{pc},#{vec})"));
                        let e = o.add(format!(
                            "EDGE_CURVE('',#{},#{},#{line},.T.)",
                            corner[&key.0], corner[&key.1]
                        ));
                        edge.insert(key, e);
                        e
                    }
                };
                let along = if a < b { ".T." } else { ".F." };
                sides.push(o.add(format!("ORIENTED_EDGE('',*,*,#{e},{along})")));
            }
            let lp = o.add(format!("EDGE_LOOP('',({}))", refs(&sides)));
            let kind = if k == 0 {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            bounds.push(o.add(format!("{kind}('',#{lp},.T.)")));
        }
        let n = f.normal;
        // Any direction in the plane will do for its x axis.
        let x = unit(cross(
            n,
            if n[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            },
        ));
        let pc = o.add(format!(
            "CARTESIAN_POINT('',({},{},{}))",
            real(f.origin[0]),
            real(f.origin[1]),
            real(f.origin[2])
        ));
        let dz = o.add(format!(
            "DIRECTION('',({},{},{}))",
            real(n[0]),
            real(n[1]),
            real(n[2])
        ));
        let dx = o.add(format!(
            "DIRECTION('',({},{},{}))",
            real(x[0]),
            real(x[1]),
            real(x[2])
        ));
        let ax = o.add(format!("AXIS2_PLACEMENT_3D('',#{pc},#{dz},#{dx})"));
        let plane = o.add(format!("PLANE('',#{ax})"));
        made.push(o.add(format!(
            "ADVANCED_FACE('',({}),#{plane},.T.)",
            refs(&bounds)
        )));
    }
    o.add(format!("CLOSED_SHELL('',({}))", refs(&made)))
}

const FLAT: &str = "Faces are flat: curved surfaces are approximated by facets";
#[cfg(feature = "exact")]
const TRUE: &str = "Faces are exact: curved surfaces are true curves";

/// A part as written: its name and colour, and its solids.
struct Group {
    name: String,
    color: [u8; 3],
    solids: Vec<usize>,
}

/// The whole model as one STEP file, each part a named, coloured solid of flat
/// faces.
pub fn step(parts: &[Part], name: &str) -> Vec<u8> {
    let made = file(name, "1.E-04", |o| {
        let made = parts.iter().map(|p| flat(o, p)).collect();
        Ok((made, FLAT.into()))
    });
    // Nothing above can fail.
    made.unwrap_or_default()
}

/// A model as a STEP file, and for each part why it is flat facets in it, or
/// None where it has its true curves.
pub fn model(m: &crate::script::Model, name: &str) -> (Vec<u8>, Vec<Option<String>>) {
    #[cfg(feature = "exact")]
    if let Ok(made) = crate::exact::run::parts(m, &Default::default(), &|_| {}) {
        return with(m, name, &made);
    }
    let why = "this copy of Tessel has no exact shapes";
    let all = m.parts.iter().map(|_| Some(why.into())).collect();
    (step(&m.parts, name), all)
}

/// Which parts of a STEP file have true curves and which don't, and why.
pub fn told(m: &crate::script::Model, whys: &[Option<String>]) -> String {
    let flat = m.parts.iter().zip(whys);
    let flat: Vec<String> = flat
        .filter_map(|(p, w)| Some(format!("{} ({})", p.name, w.as_ref()?)))
        .collect();
    match (flat.len(), whys.len()) {
        (0, _) => "STEP: every part is exact, with true curves.".into(),
        (a, b) if a == b => format!(
            "STEP: curved surfaces are flat facets in {}.",
            flat.join(", ")
        ),
        _ => format!(
            "STEP: exact, except for flat facets in {}.",
            flat.join(", ")
        ),
    }
}

/// The same, from the exact parts as they were built.
#[cfg(feature = "exact")]
pub fn with(
    m: &crate::script::Model,
    name: &str,
    built: &[crate::exact::run::Built],
) -> (Vec<u8>, Vec<Option<String>>) {
    // Opened before anything is written: one that fails goes in as facets.
    let shapes: Vec<Result<Vec<Vec<u8>>, String>> = built
        .iter()
        .map(|b| {
            b.as_ref()
                .map_err(String::clone)?
                .shape
                .open()?
                .step_files()
        })
        .collect();
    let whys: Vec<Option<String>> = shapes.iter().map(|s| s.as_ref().err().cloned()).collect();
    let n = whys.iter().filter(|w| w.is_none()).count();
    if n == 0 {
        return (step(&m.parts, name), whys);
    }
    let whole = n == whys.len();
    let says = if whole {
        TRUE.to_string()
    } else {
        let flat = m.parts.iter().zip(&whys);
        let flat: Vec<_> = flat
            .filter_map(|(p, w)| Some(format!("{} ({})", text(&p.name), text(w.as_ref()?))))
            .collect();
        format!(
            "{n} of {} parts are exact, with true curves. Curved surfaces are approximated by facets in: {}",
            whys.len(),
            flat.join(", ")
        )
    };
    let made = file(name, if whole { "1.E-06" } else { "1.E-04" }, |o| {
        let mut made = Vec::new();
        for (part, files) in m.parts.iter().zip(&shapes) {
            made.push(match files {
                Ok(f) => curved(o, &part.name, part.color, f)?,
                Err(_) => flat(o, part),
            });
        }
        Ok((made, says))
    });
    match made {
        Ok(d) => (d, whys),
        Err(e) => {
            let all = whys.iter().map(|w| w.clone().or(Some(e.clone())));
            (step(&m.parts, name), all.collect())
        }
    }
}

fn flat(o: &mut Out, part: &Part) -> Group {
    let mut made = Vec::new();
    let all = shells(part);
    let (outer, voids): (Vec<Shell>, Vec<Shell>) = all.into_iter().partition(|s| s.volume() >= 0.0);
    // Each hollow goes in the smallest solid around it.
    let mut inside: Vec<Vec<Shell>> = outer.iter().map(|_| Vec::new()).collect();
    for h in voids {
        let (lo, hi) = h.bounds();
        let around = (0..outer.len())
            .filter(|&i| {
                let (a, b) = outer[i].bounds();
                (0..3).all(|k| a[k] <= lo[k] && hi[k] <= b[k])
            })
            .min_by(|&i, &j| outer[i].volume().total_cmp(&outer[j].volume()));
        if let Some(i) = around {
            inside[i].push(h.flipped());
        }
    }
    let many = outer.len() > 1;
    for (k, (s, holes)) in outer.iter().zip(inside).enumerate() {
        let label = if many {
            format!("{} {}", text(&part.name), k + 1)
        } else {
            text(&part.name)
        };
        let sh = shell(o, s);
        let solid = if holes.is_empty() {
            o.add(format!("MANIFOLD_SOLID_BREP('{label}',#{sh})"))
        } else {
            let hs: Vec<usize> = holes
                .iter()
                .map(|h| {
                    let c = shell(o, h);
                    o.add(format!("ORIENTED_CLOSED_SHELL('',*,#{c},.F.)"))
                })
                .collect();
            o.add(format!("BREP_WITH_VOIDS('{label}',#{sh},({}))", refs(&hs)))
        };
        made.push(solid);
    }
    Group {
        name: part.name.clone(),
        color: part.color,
        solids: made,
    }
}

/// An exact shape with the name and colour it goes into the file with.
#[cfg(feature = "exact")]
pub struct Exact<'a> {
    pub name: &'a str,
    pub color: [u8; 3],
    pub shape: &'a crate::brep::Shape,
}

/// The same file for exact shapes: cylinders stay cylinders and curves curves.
#[cfg(feature = "exact")]
pub fn exact(parts: &[Exact], name: &str) -> Result<Vec<u8>, String> {
    file(name, "1.E-06", |o| {
        let one = |p: &Exact| curved(o, p.name, p.color, &p.shape.step_files()?);
        let made: Result<_, String> = parts.iter().map(one).collect();
        Ok((made?, TRUE.into()))
    })
}

/// An exact shape as the engine wrote it, each solid in a file of its own.
#[cfg(feature = "exact")]
fn curved(o: &mut Out, name: &str, color: [u8; 3], files: &[Vec<u8>]) -> Result<Group, String> {
    use crate::brep::part21::File;
    let mut made = Vec::new();
    for (k, data) in files.iter().enumerate() {
        // The engine writes each solid as a file of its own. Only the
        // solid is taken from it, and numbered on from here.
        let f = File::parse(data, &std::sync::atomic::AtomicBool::new(false))?;
        let kinds = ["MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS"];
        let [solid] = kinds.map(|k| f.all(k)).concat()[..] else {
            return Err(format!("\"{}\" did not become one solid", name));
        };
        let all = f.closure(&[solid])?;
        let to = all.iter().zip(o.n as u64 + 1..).map(|(i, n)| (*i, n));
        let to: HashMap<u64, u64> = to.collect();
        for i in &all {
            let mut line = Vec::new();
            f.copy(*i, &to, &mut line);
            let mut line = String::from_utf8_lossy(&line).into_owned();
            if *i == solid {
                let label = if files.len() > 1 {
                    format!("{} {}", text(name), k + 1)
                } else {
                    text(name)
                };
                // The name is its first value; the engine leaves it empty.
                let (a, b) = (line.find('\''), line.find(','));
                let (Some(a), Some(b)) = (a, b) else {
                    return Err("the engine wrote a solid without a name".into());
                };
                line.replace_range(a..b, &format!("'{label}'"));
            }
            o.add(line.trim());
        }
        made.push(to[&solid] as usize);
    }
    Ok(Group {
        name: name.into(),
        color,
        solids: made,
    })
}

/// A product with nothing in it yet: its definition, and what its shape hangs on.
fn product(o: &mut Out, [pc, pdc]: [usize; 2], id: &str, name: &str) -> [usize; 2] {
    let product = o.add(format!("PRODUCT('{id}','{name}','',(#{pc}))"));
    o.add(format!(
        "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"
    ));
    let form = o.add(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let pd = o.add(format!("PRODUCT_DEFINITION('design','',#{form},#{pdc})"));
    [pd, o.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"))]
}

/// A file around the solids that `solids` writes, and what it says of them.
fn file(
    name: &str,
    fine: &str,
    solids: impl FnOnce(&mut Out) -> Result<(Vec<Group>, String), String>,
) -> Result<Vec<u8>, String> {
    let name = text(name);
    let mut o = Out {
        lines: String::new(),
        n: 0,
    };
    let app = o.add("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
    o.add(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"
    ));
    let about = [
        o.add(format!("PRODUCT_CONTEXT('',#{app},'mechanical')")),
        o.add(format!(
            "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
        )),
    ];
    let [pd, shape] = product(&mut o, about, &name, &name);
    let mm = o.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let rad = o.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let sr = o.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let close = o.add(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({fine}),#{mm},'distance_accuracy_value','')"
    ));
    let ctx = o.add(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{close}))\
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr}))REPRESENTATION_CONTEXT('',''))"
    ));
    let zero = o.add("CARTESIAN_POINT('',(0.,0.,0.))");
    let z = o.add("DIRECTION('',(0.,0.,1.))");
    let x = o.add("DIRECTION('',(1.,0.,0.))");
    let world = o.add(format!("AXIS2_PLACEMENT_3D('',#{zero},#{z},#{x})"));
    let mut styles = Vec::new();
    let (made, says) = solids(&mut o)?;
    let solids = made
        .iter()
        .flat_map(|g| g.solids.iter().map(|s| (s, g.color)));
    for (solid, color) in solids {
        let [r, g, b] = color.map(|c| real(c as f64 / 255.0));
        let c = o.add(format!("COLOUR_RGB('',{r},{g},{b})"));
        let fc = o.add(format!("FILL_AREA_STYLE_COLOUR('',#{c})"));
        let fs = o.add(format!("FILL_AREA_STYLE('',(#{fc}))"));
        let fa = o.add(format!("SURFACE_STYLE_FILL_AREA(#{fs})"));
        let side = o.add(format!("SURFACE_SIDE_STYLE('',(#{fa}))"));
        let usage = o.add(format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
        let psa = o.add(format!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"));
        styles.push(o.add(format!("STYLED_ITEM('color',(#{psa}),#{solid})")));
    }
    let mut items = vec![world];
    if let [one] = made.as_slice() {
        items.extend(&one.solids);
        let rep = o.add(format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('{name}',({}),#{ctx})",
            refs(&items)
        ));
        o.add(format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{rep})"));
    } else {
        // An assembly: every part a product, used once where it was drawn.
        let mut parts = Vec::new();
        for (k, g) in made.iter().enumerate() {
            let label = text(&g.name);
            let id = if made[..k].iter().any(|o| o.name == g.name) {
                format!("{label} ({})", k + 1)
            } else {
                label.clone()
            };
            let [pd, shape] = product(&mut o, about, &id, &label);
            let rep = o.add(format!(
                "ADVANCED_BREP_SHAPE_REPRESENTATION('{label}',({}),#{ctx})",
                refs(&[&[world], &g.solids[..]].concat())
            ));
            o.add(format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{rep})"));
            let spot = o.add(format!("AXIS2_PLACEMENT_3D('',#{zero},#{z},#{x})"));
            items.push(spot);
            parts.push((label, pd, rep, spot));
        }
        let whole = o.add(format!(
            "SHAPE_REPRESENTATION('{name}',({}),#{ctx})",
            refs(&items)
        ));
        o.add(format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{shape},#{whole})"
        ));
        for (k, (label, part, rep, spot)) in parts.into_iter().enumerate() {
            let used = o.add(format!(
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{}','{label}','',#{pd},#{part},$)",
                k + 1
            ));
            let is = o.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{used})"));
            let by = o.add(format!(
                "ITEM_DEFINED_TRANSFORMATION('','',#{world},#{spot})"
            ));
            let r = o.add(format!(
                "(REPRESENTATION_RELATIONSHIP('','',#{rep},#{whole})\
                 REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{by})\
                 SHAPE_REPRESENTATION_RELATIONSHIP())"
            ));
            o.add(format!(
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{r},#{is})"
            ));
        }
    }
    if !styles.is_empty() {
        o.add(format!(
            "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),#{ctx})",
            refs(&styles)
        ));
    }
    let mut f = String::new();
    let _ = write!(
        f,
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('{name}','{says}'),'2;1');\n\
         FILE_NAME('{name}.step','',(''),(''),'Tessel','Tessel','');\n\
         FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        o.lines
    );
    Ok(f.into_bytes())
}
