//! OBJ, PLY, OFF and AMF: meshes from modellers, scanners and older printers.
use super::*;

/// Triangles by group on their way in. Files often cut one closed surface into
/// groups by face or by colour, and only sometimes by part.
#[derive(Default)]
pub(super) struct Pile {
    /// The names a triangle sits under, the widest first, and its colour.
    pub groups: Vec<(Vec<String>, Option<[u8; 3]>, Loose)>,
    pub count: usize,
}
impl Pile {
    pub fn group(&mut self, names: Vec<String>, color: Option<[u8; 3]>) -> usize {
        let known = |g: &(Vec<String>, Option<[u8; 3]>, Loose)| g.0 == names && g.1 == color;
        // The last ones are the likely ones; a long search helps nobody.
        if let Some(i) = self.groups.iter().rev().take(64).position(known) {
            return self.groups.len() - 1 - i;
        }
        self.groups.push((names, color, Loose::default()));
        self.groups.len() - 1
    }
    /// A face with any number of corners.
    pub fn face(&mut self, group: usize, corners: &[[f64; 3]], scale: f64) -> Result<(), String> {
        for t in cut_up(corners) {
            self.count += 1;
            if self.count > MOST_TRIANGLES {
                return Err(too_many());
            }
            let c = t.map(|i| corners[i as usize].map(|x| x as f32));
            self.groups[group].2.add([0.0; 3], c, scale)?;
        }
        Ok(())
    }
    /// The finest split at which every piece is closed; when none is, by the
    /// widest names, as a file with faults in it should still show its parts.
    pub fn parts(self, name: &str) -> Result<Vec<Imported>, String> {
        let deepest = self.groups.iter().map(|g| g.0.len()).max().unwrap_or(0);
        let split = |deep: usize, color: bool| {
            let mut out: Vec<(Vec<String>, Option<[u8; 3]>, usize, Mesh)> = Vec::new();
            let mut at: HashMap<(Vec<String>, Option<[u8; 3]>), usize> = HashMap::new();
            for (names, c, l) in &self.groups {
                if l.mesh.tris.is_empty() {
                    continue;
                }
                let names: Vec<String> = names.iter().take(deep).cloned().collect();
                let key = (names.clone(), if color { *c } else { None });
                let i = *at.entry(key).or_insert_with(|| {
                    out.push((names, *c, 0, Mesh::default()));
                    out.len() - 1
                });
                // The colour most of it has.
                if l.mesh.tris.len() > out[i].2 {
                    (out[i].1, out[i].2) = (*c, l.mesh.tris.len());
                }
                let m = &mut out[i].3;
                let from = m.verts.len() as u32;
                m.verts.extend(&l.mesh.verts);
                m.tris
                    .extend(l.mesh.tris.iter().map(|t| t.map(|v| v + from)));
            }
            out.into_iter()
                .map(|(names, c, _, m)| (names, c, welded(m)))
                .collect::<Vec<_>>()
        };
        let closed = |l: &[(Vec<String>, Option<[u8; 3]>, Mesh)]| {
            l.par_iter().all(|p| faults(&p.2).open_edges == 0)
        };
        let mut chosen = None;
        let ways = (0..=deepest).rev().flat_map(|d| [(d, true), (d, false)]);
        for (deep, color) in ways {
            let l = split(deep, color);
            if l.len() <= MOST_PARTS && closed(&l) {
                chosen = Some(l);
                break;
            }
        }
        let l = chosen.unwrap_or_else(|| split(1, false));
        if l.len() > MOST_PARTS {
            return Err(format!("it has more than {MOST_PARTS} parts"));
        }
        Ok(l.into_iter()
            .map(|(mut names, c, m)| {
                let own = names.pop().filter(|n| !n.trim().is_empty());
                names.retain(|n| !n.trim().is_empty());
                Imported::new(own.unwrap_or_else(|| name.into()), names, c, m)
            })
            .collect())
    }
}

/// A flat face as triangles. Faces that bend inwards are cut ear by ear.
pub(super) fn cut_up(p: &[[f64; 3]]) -> Vec<[u32; 3]> {
    let n = p.len();
    if n < 3 {
        return Vec::new();
    }
    let fan = || (1..n as u32 - 1).map(|i| [0, i, i + 1]).collect();
    if n == 3 {
        return fan();
    }
    // Newell's normal, which holds for faces that are a little bent.
    let mut nn = [0.0f64; 3];
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        for k in 0..3 {
            let (u, v) = ((k + 1) % 3, (k + 2) % 3);
            nn[k] += (a[u] - b[u]) * (a[v] + b[v]);
        }
    }
    let k = (0..3).max_by(|a, b| nn[*a].abs().total_cmp(&nn[*b].abs()));
    let k = k.unwrap_or(2);
    let (u, v) = if nn[k] >= 0.0 {
        ((k + 1) % 3, (k + 2) % 3)
    } else {
        ((k + 2) % 3, (k + 1) % 3)
    };
    let q: Vec<[f64; 2]> = p.iter().map(|c| [c[u], c[v]]).collect();
    ears(&q).unwrap_or_else(fan)
}
fn area(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
/// Triangles of an outline that runs anticlockwise; None when it crosses
/// itself or is too long to do this way.
pub(super) fn ears(q: &[[f64; 2]]) -> Option<Vec<[u32; 3]>> {
    let n = q.len();
    let bend = |i: usize| area(q[(i + n - 1) % n], q[i], q[(i + 1) % n]);
    if (0..n).all(|i| bend(i) > 0.0) && n < 64 {
        // Turning left all the way is only convex when it goes round once.
        let once: f64 = (1..n - 1)
            .map(|i| area(q[0], q[i], q[i + 1]).min(0.0))
            .sum();
        if once == 0.0 {
            return Some((1..n as u32 - 1).map(|i| [0, i, i + 1]).collect());
        }
    }
    if n > 5000 {
        return None;
    }
    let mut left: Vec<u32> = (0..n as u32).collect();
    let mut out = Vec::with_capacity(n - 2);
    let (mut i, mut missed) = (0, 0);
    while left.len() > 3 {
        let m = left.len();
        let at = |j: usize| q[left[j % m] as usize];
        let (a, b, c) = (at(i + m - 1), at(i), at(i + 1));
        let inside = |p: [f64; 2]| {
            p != a
                && p != b
                && p != c
                && area(a, b, p) >= 0.0
                && area(b, c, p) >= 0.0
                && area(c, a, p) >= 0.0
        };
        let s = area(a, b, c);
        let ear = s > 0.0 && !left.iter().any(|j| inside(q[*j as usize]));
        // A corner on a straight side goes as well, once nothing better is left.
        if ear || (missed >= m && s == 0.0) {
            out.push([left[(i + m - 1) % m], left[i % m], left[(i + 1) % m]]);
            left.remove(i % m);
            (missed, i) = (0, i % (m - 1));
        } else {
            missed += 1;
            i = (i + 1) % m;
            if missed > 2 * m {
                return None;
            }
        }
    }
    out.push([left[0], left[1], left[2]]);
    Some(out)
}

pub(super) fn unstated(
    format: &'static str,
    options: &Options,
    parts: Vec<Imported>,
    mut notes: Vec<String>,
) -> Result<Import, String> {
    if parts.is_empty() {
        return Err("the file has no surfaces in it".into());
    }
    if options.unit.is_none() {
        notes.insert(0, guess(format, &parts));
    }
    Ok(Import {
        format,
        unit: options.unit.unwrap_or(Unit::Millimeter),
        unit_from: if options.unit.is_some() {
            UnitFrom::Given
        } else {
            UnitFrom::Assumed
        },
        parts,
        notes,
    })
}

// ---- OBJ ----

/// Nothing in an OBJ says that it is one, but its lines are not like others.
pub(super) fn is_obj(data: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&data[..data.len().min(1 << 16)]);
    if start.contains('\0') {
        return false;
    }
    let known = |l: &str| {
        let l = l.trim_start();
        [
            "v ", "vn ", "vt ", "f ", "o ", "g ", "s ", "usemtl ", "mtllib ",
        ]
        .iter()
        .any(|k| l.starts_with(k))
    };
    let lines = start
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let (mut yes, mut all) = (0, 0);
    for l in lines.take(200) {
        all += 1;
        yes += usize::from(known(l) || l.trim() == "g");
    }
    yes > 0 && yes * 10 >= all * 8
}

pub(super) fn obj(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let scale = options.unit.unwrap_or(Unit::Millimeter).mm();
    let text = String::from_utf8_lossy(data);
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut pile = Pile::default();
    let (mut o, mut g) = (String::new(), String::new());
    let mut group = None;
    let (mut read, mut curved, mut painted) = (0usize, 0usize, false);
    let mut corners = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((n, line)) = lines.next() {
        if n % 65536 == 0 {
            go_on(cancel)?;
            progress(0.7 * read as f32 / text.len() as f32);
        }
        read += line.len() + 1;
        // A backslash carries a line on.
        let mut line = std::borrow::Cow::Borrowed(line);
        while line.ends_with('\\') {
            let Some((_, next)) = lines.next() else { break };
            read += next.len() + 1;
            let l = line.to_mut();
            l.pop();
            l.push(' ');
            l.push_str(next);
        }
        let wrong = |what: &str| format!("line {}: {what}", n + 1);
        let mut w = line.split_whitespace();
        match w.next().unwrap_or("#") {
            "v" => {
                let mut v = [0.0; 3];
                for x in &mut v {
                    let t = w.next().and_then(|t| t.parse::<f64>().ok());
                    *x = t
                        .filter(|x| x.is_finite())
                        .ok_or_else(|| wrong("expected three numbers"))?;
                }
                verts.push(v);
            }
            "f" => {
                corners.clear();
                for t in w {
                    let i = t.split('/').next().and_then(|i| i.parse::<i64>().ok());
                    let i = i.ok_or_else(|| wrong("a face needs the numbers of its corners"))?;
                    // Below zero counts back from the last one.
                    let i = if i < 0 { verts.len() as i64 + i } else { i - 1 };
                    let v = usize::try_from(i).ok().and_then(|i| verts.get(i));
                    corners
                        .push(*v.ok_or_else(|| wrong("a face has a corner that doesn't exist"))?);
                }
                if corners.len() < 3 {
                    return Err(wrong("a face needs three corners"));
                }
                let at = *group.get_or_insert_with(|| pile.group(vec![o.clone(), g.clone()], None));
                pile.face(at, &corners, scale).map_err(|e| wrong(&e))?;
            }
            "o" => (o, group) = (w.collect::<Vec<_>>().join(" "), None),
            "g" => (g, group) = (w.collect::<Vec<_>>().join(" "), None),
            "usemtl" => painted = true,
            "curv" | "surf" | "cstype" => curved += 1,
            _ => {}
        }
    }
    let mut notes = Vec::new();
    if painted {
        notes.push("Colours of an OBJ are in another file beside it, and were not read.".into());
    }
    if curved > 0 {
        notes.push("The file has curved surfaces written as formulas, which were left out.".into());
    }
    progress(0.75);
    unstated("OBJ", options, pile.parts(name)?, notes)
}

// ---- PLY ----

#[derive(Clone, Copy)]
enum Num {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}
impl Num {
    fn named(s: &str) -> Option<Num> {
        Some(match s {
            "char" | "int8" => Num::I8,
            "uchar" | "uint8" => Num::U8,
            "short" | "int16" => Num::I16,
            "ushort" | "uint16" => Num::U16,
            "int" | "int32" => Num::I32,
            "uint" | "uint32" => Num::U32,
            "float" | "float32" => Num::F32,
            "double" | "float64" => Num::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Num::I8 | Num::U8 => 1,
            Num::I16 | Num::U16 => 2,
            Num::I32 | Num::U32 | Num::F32 => 4,
            Num::F64 => 8,
        }
    }
}
enum Prop {
    One(String, Num),
    List(String, Num, Num),
}

/// The numbers of a PLY, one after another, whichever way they are written.
struct Numbers<'a> {
    data: &'a [u8],
    at: usize,
    /// None is text; true is the big end first.
    big: Option<bool>,
}
impl Numbers<'_> {
    fn next(&mut self, kind: Num) -> Option<f64> {
        let Some(big) = self.big else {
            let d = self.data.get(self.at..)?;
            let from = d.iter().position(|b| !b.is_ascii_whitespace())?;
            let d = &d[from..];
            let to = d.iter().position(|b| b.is_ascii_whitespace());
            let to = to.unwrap_or(d.len());
            self.at += from + to;
            return std::str::from_utf8(&d[..to]).ok()?.parse().ok();
        };
        let n = kind.size();
        let d = self.data.get(self.at..self.at + n)?;
        self.at += n;
        let mut b = [0u8; 8];
        b[..n].copy_from_slice(d);
        if big {
            b[..n].reverse();
        }
        let four = [b[0], b[1], b[2], b[3]];
        Some(match kind {
            Num::I8 => b[0] as i8 as f64,
            Num::U8 => b[0] as f64,
            Num::I16 => i16::from_le_bytes([b[0], b[1]]) as f64,
            Num::U16 => u16::from_le_bytes([b[0], b[1]]) as f64,
            Num::I32 => i32::from_le_bytes(four) as f64,
            Num::U32 => u32::from_le_bytes(four) as f64,
            Num::F32 => f32::from_le_bytes(four) as f64,
            Num::F64 => f64::from_le_bytes(b),
        })
    }
}

pub(super) fn ply(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let scale = options.unit.unwrap_or(Unit::Millimeter).mm();
    const END: &[u8] = b"end_header";
    let head = data[..data.len().min(1 << 20)]
        .windows(END.len())
        .position(|w| w == END)
        .ok_or("the file is cut short: its beginning never ends")?;
    let mut from = head + END.len();
    // One line end, of one or two bytes; the data may begin with either.
    from += match data.get(from..) {
        Some([b'\r', b'\n', ..]) => 2,
        Some([_, ..]) => 1,
        _ => 0,
    };
    let text = String::from_utf8_lossy(&data[..head]).into_owned();
    let mut big = None;
    let mut elements: Vec<(String, usize, Vec<Prop>)> = Vec::new();
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        let kind = |s: &str| Num::named(s).ok_or(format!("its number type \"{s}\" is unknown"));
        match w.as_slice() {
            ["format", how, ..] => {
                big = match *how {
                    "ascii" => None,
                    "binary_little_endian" => Some(false),
                    "binary_big_endian" => Some(true),
                    _ => return Err(format!("its format \"{how}\" is unknown")),
                }
            }
            ["element", what, n] => {
                let n = n.parse().map_err(|_| "its counts are damaged")?;
                elements.push((what.to_string(), n, Vec::new()));
            }
            ["property", "list", n, of, what] => {
                let e = elements.last_mut().ok_or("its beginning is damaged")?;
                e.2.push(Prop::List(what.to_string(), kind(n)?, kind(of)?));
            }
            ["property", of, what] => {
                let e = elements.last_mut().ok_or("its beginning is damaged")?;
                e.2.push(Prop::One(what.to_string(), kind(of)?));
            }
            _ => {}
        }
    }
    let mut r = Numbers {
        data,
        at: from,
        big,
    };
    let (mut verts, mut colors) = (Vec::<[f64; 3]>::new(), HashMap::<[u8; 3], usize>::new());
    let mut pile = Pile::default();
    let (mut corners, mut row, mut had_faces) = (Vec::new(), Vec::new(), false);
    for (what, count, props) in &elements {
        // Without anything in them there would be no end to reading them.
        if props.is_empty() {
            continue;
        }
        let find = |n: &str| {
            let is = |p: &Prop| matches!(p, Prop::One(m, _) if m == n);
            props.iter().position(is)
        };
        let xyz = [find("x"), find("y"), find("z")];
        let rgb = [find("red"), find("green"), find("blue")];
        had_faces |= what == "face" && *count > 0;
        for n in 0..*count {
            if n % 65536 == 0 {
                go_on(cancel)?;
                progress(0.7 * r.at as f32 / data.len() as f32);
            }
            let cut = || {
                let one = if what == "face" { "face" } else { "point" };
                format!(
                    "the file is cut short or damaged at {one} {} of {count}",
                    n + 1
                )
            };
            row.clear();
            corners.clear();
            for p in props {
                match p {
                    Prop::One(_, k) => row.push(r.next(*k).ok_or_else(cut)?),
                    Prop::List(called, n, k) => {
                        let n = r.next(*n).filter(|n| *n >= 0.0).ok_or_else(cut)? as usize;
                        let mine = what == "face" && called.starts_with("vertex_ind");
                        for _ in 0..n {
                            let i = r.next(*k).ok_or_else(cut)?;
                            if mine {
                                let v = (i >= 0.0).then(|| verts.get(i as usize)).flatten();
                                corners.push(*v.ok_or_else(|| {
                                    "a face has a corner that doesn't exist".to_string()
                                })?);
                            }
                        }
                        row.push(0.0);
                    }
                }
            }
            if what == "vertex" {
                let [Some(x), Some(y), Some(z)] = xyz else {
                    return Err("its points have no place".into());
                };
                let v = [row[x], row[y], row[z]];
                if !v.iter().all(|x| x.is_finite()) {
                    return Err(format!("point {} isn't a number", n + 1));
                }
                verts.push(v);
                if let [Some(r), Some(g), Some(b)] = rgb {
                    *colors
                        .entry([row[r] as u8, row[g] as u8, row[b] as u8])
                        .or_default() += 1;
                }
            } else if corners.len() >= 3 {
                let g = pile.group(Vec::new(), None);
                pile.face(g, &corners, scale)?;
            }
        }
    }
    if !had_faces && !verts.is_empty() {
        return Err(format!(
            "it is a cloud of {} points without any surface. Make a mesh of it first, in MeshLab or the program of the scanner",
            verts.len()
        ));
    }
    let mut notes = Vec::new();
    if colors.len() > 1 {
        notes.push(
            "The file has a colour at every point. A part here has one, so they were left out."
                .into(),
        );
    }
    progress(0.75);
    let mut parts = pile.parts(name)?;
    if let ([p], 1) = (parts.as_mut_slice(), colors.len()) {
        p.color = colors.keys().next().copied();
    }
    unstated("PLY", options, parts, notes)
}

// ---- OFF ----

pub(super) fn is_off(start: &str) -> bool {
    let first = start.split_whitespace().next().unwrap_or("");
    matches!(first, "OFF" | "COFF" | "NOFF" | "CNOFF" | "STOFF")
}
pub(super) fn off(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let scale = options.unit.unwrap_or(Unit::Millimeter).mm();
    let text = String::from_utf8_lossy(data);
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(n, l)| (n, l.split('#').next().unwrap_or("").trim()))
        .filter(|l| !l.1.is_empty());
    let cut = || "the file is cut short".to_string();
    let first = lines.next().ok_or_else(cut)?.1;
    let rest = first.split_once(char::is_whitespace).map_or("", |f| f.1);
    // The counts are on the first line in some files and on the second in others.
    let counts = if rest.trim().is_empty() {
        lines.next().ok_or_else(cut)?.1
    } else {
        rest
    };
    let mut c = counts.split_whitespace().map(|n| n.parse::<usize>().ok());
    let (Some(Some(nv)), Some(Some(nf))) = (c.next(), c.next()) else {
        return Err("its counts are damaged".into());
    };
    let mut verts = Vec::new();
    for i in 0..nv {
        if i % 65536 == 0 {
            go_on(cancel)?;
        }
        let (n, l) = lines.next().ok_or_else(cut)?;
        let mut w = l.split_whitespace().map(|x| x.parse::<f64>().ok());
        let mut one = || w.next().flatten().filter(|x| x.is_finite());
        let v = [one(), one(), one()];
        let [Some(x), Some(y), Some(z)] = v else {
            return Err(format!("line {}: expected three numbers", n + 1));
        };
        verts.push([x, y, z]);
    }
    let mut pile = Pile::default();
    let group = pile.group(Vec::new(), None);
    let mut corners = Vec::new();
    for i in 0..nf {
        if i % 65536 == 0 {
            go_on(cancel)?;
            progress(0.7 * i as f32 / nf as f32);
        }
        let (n, l) = lines.next().ok_or_else(cut)?;
        let mut w = l.split_whitespace();
        let many: usize = w.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        corners.clear();
        for _ in 0..many {
            let v = w.next().and_then(|i| i.parse::<usize>().ok());
            let v = v.and_then(|i| verts.get(i));
            corners.push(*v.ok_or(format!(
                "line {}: a face has a corner that doesn't exist",
                n + 1
            ))?);
        }
        pile.face(group, &corners, scale)?;
    }
    unstated("OFF", options, pile.parts(name)?, Vec::new())
}

// ---- AMF ----

#[derive(Default)]
struct AmfObject {
    name: String,
    color: Option<[u8; 3]>,
    verts: Vec<[f64; 3]>,
    volumes: Vec<(String, Option<[u8; 3]>, Vec<[u32; 3]>)>,
}

pub(super) fn amf(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let text = std::str::from_utf8(data).map_err(|_| "it is not readable text")?;
    let mut r = quick_xml::Reader::from_str(text);
    let mut unit = Unit::Millimeter;
    let mut stated = false;
    let mut objects: Vec<(String, AmfObject)> = Vec::new();
    // Object, then dx dy dz and rx ry rz in degrees.
    let mut places: Vec<(String, [f64; 6])> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let (mut color, mut meta, mut said) = ([0.0f64; 3], String::new(), String::new());
    let (mut count, mut n) = (0usize, 0usize);
    let bad = |what: &str| format!("the file is damaged: {what}");
    loop {
        n += 1;
        if n.is_multiple_of(65536) {
            go_on(cancel)?;
            progress(0.7 * r.buffer_position() as f32 / text.len() as f32);
        }
        let ev = r
            .read_event()
            .map_err(|e| format!("it is damaged at byte {}: {e}", r.error_position()))?;
        match ev {
            Event::Start(e) => {
                let tag = e.local_name().as_ref().to_string();
                said.clear();
                match tag.as_str() {
                    "amf" => {
                        if let Some(u) = attr(&e, "unit")? {
                            unit = Unit::named(&u).ok_or(format!("its unit \"{u}\" is unknown"))?;
                            stated = true;
                        }
                    }
                    "object" => {
                        let id = attr(&e, "id")?.unwrap_or_default();
                        objects.push((id, AmfObject::default()));
                    }
                    "volume" => {
                        let o = objects
                            .last_mut()
                            .ok_or_else(|| bad("a volume without an object"))?;
                        o.1.volumes.push(Default::default());
                    }
                    "vertex" => {
                        let o = objects
                            .last_mut()
                            .ok_or_else(|| bad("a corner without an object"))?;
                        o.1.verts.push([f64::NAN; 3]);
                    }
                    "triangle" => {
                        count += 1;
                        if count > MOST_TRIANGLES {
                            return Err(too_many());
                        }
                        let v = objects.last_mut().and_then(|o| o.1.volumes.last_mut());
                        v.ok_or_else(|| bad("a triangle without a volume"))?
                            .2
                            .push([u32::MAX; 3]);
                    }
                    "instance" => {
                        let id = attr(&e, "objectid")?.unwrap_or_default();
                        places.push((id, [0.0; 6]));
                    }
                    "metadata" => meta = attr(&e, "type")?.unwrap_or_default(),
                    "color" => color = [0.0; 3],
                    _ => {}
                }
                path.push(tag);
                if path.len() > DEEPEST {
                    return Err(bad("it is nested without end"));
                }
            }
            Event::Text(t) => said += t.xml10_content().trim(),
            Event::End(_) => {
                let tag = path.pop().unwrap_or_default();
                let above = path.last().map_or("", String::as_str);
                let axis = |s: &str| ["x", "y", "z"].iter().position(|k| *k == s);
                let number = || {
                    let x = said.trim().parse::<f64>().ok().filter(|x| x.is_finite());
                    x.ok_or_else(|| bad("a number can't be read"))
                };
                let last = objects.last_mut().map(|o| &mut o.1);
                match (above, tag.as_str(), last) {
                    ("coordinates", t, Some(o)) => {
                        if let (Some(k), Some(v)) = (axis(t), o.verts.last_mut()) {
                            v[k] = number()?;
                        }
                    }
                    ("triangle", t @ ("v1" | "v2" | "v3"), Some(o)) => {
                        let k = usize::from(t.as_bytes()[1] - b'1');
                        let tri = o.volumes.last_mut().and_then(|v| v.2.last_mut());
                        if let Some(tri) = tri {
                            tri[k] = said.trim().parse().map_err(|_| bad("a triangle"))?;
                        }
                    }
                    ("instance", t, _) => {
                        let k = ["deltax", "deltay", "deltaz", "rx", "ry", "rz"];
                        if let (Some(k), Some(p)) =
                            (k.iter().position(|k| *k == t), places.last_mut())
                        {
                            p.1[k] = number()?;
                        }
                    }
                    ("color", t, _) => {
                        if let Some(k) = ["r", "g", "b"].iter().position(|k| *k == t) {
                            color[k] = number()?;
                        }
                    }
                    ("volume", "color", Some(o)) => {
                        if let Some(v) = o.volumes.last_mut() {
                            v.1 = Some(color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
                        }
                    }
                    ("object", "color", Some(o)) => {
                        o.color = Some(color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
                    }
                    ("object", "metadata", Some(o)) if meta == "name" => o.name = said.clone(),
                    ("volume", "metadata", Some(o)) if meta == "name" => {
                        if let Some(v) = o.volumes.last_mut() {
                            v.0 = said.clone();
                        }
                    }
                    _ => {}
                }
                said.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !path.is_empty() {
        return Err("the file is cut short".into());
    }
    if places.is_empty() {
        places = objects.iter().map(|o| (o.0.clone(), [0.0; 6])).collect();
    }
    if !stated {
        unit = options.unit.unwrap_or(unit);
    }
    let (mut parts, mut made) = (Vec::new(), 0);
    for (id, [x, y, z, rx, ry, rz]) in places {
        go_on(cancel)?;
        let o = objects.iter().find(|o| o.0 == id);
        let o = &o.ok_or_else(|| bad("a place without an object"))?.1;
        // Turned about x, then y, then z, as the standard has it.
        let k = unit.mm();
        let [a, b, c] = [rx, ry, rz].map(|d| (d.to_radians().sin(), d.to_radians().cos()));
        let turn = |lin| Place { lin, at: [0.0; 3] };
        let mut at = turn([[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]])
            .within(&turn([[1.0, 0.0, 0.0], [0.0, a.1, -a.0], [0.0, a.0, a.1]]))
            .within(&turn([[b.1, 0.0, b.0], [0.0, 1.0, 0.0], [-b.0, 0.0, b.1]]))
            .within(&turn([[c.1, -c.0, 0.0], [c.0, c.1, 0.0], [0.0, 0.0, 1.0]]));
        at.at = [x * k, y * k, z * k];
        for (own, paint, tris) in o.volumes.iter().filter(|v| !v.2.is_empty()) {
            made += tris.len().max(o.verts.len());
            if made > MOST_TRIANGLES || parts.len() >= MOST_PARTS {
                return Err(too_many());
            }
            if tris.iter().flatten().any(|i| *i as usize >= o.verts.len()) {
                return Err(bad("a triangle has a corner that doesn't exist"));
            }
            let called = [own, &o.name].into_iter().find(|n| !n.is_empty());
            parts.push(Imported::new(
                called.map_or(name.into(), String::clone),
                Vec::new(),
                paint.or(o.color),
                used(welded(at.put(&o.verts, tris)?)),
            ));
        }
    }
    let mut out = unstated("AMF", options, parts, Vec::new())?;
    if stated {
        (out.unit, out.unit_from) = (unit, UnitFrom::File);
        out.notes.clear();
    }
    Ok(out)
}
/// Only the corners its triangles use: volumes share those of their object.
pub(super) fn used(m: Mesh) -> Mesh {
    let mut to = vec![u32::MAX; m.verts.len()];
    let mut out = Mesh::default();
    for t in &m.tris {
        out.tris.push(t.map(|i| {
            if to[i as usize] == u32::MAX {
                to[i as usize] = out.verts.len() as u32;
                out.verts.push(m.verts[i as usize]);
            }
            to[i as usize]
        }));
    }
    out
}
