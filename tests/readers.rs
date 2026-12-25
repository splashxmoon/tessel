//! Models from other programs: each kind of file opened, mended when asked,
//! refused with a reason, and damaged in every way there is.
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use tessel::import::{self, Import, Options, UnitFrom};
use tessel::mesh::Mesh;
use tessel::script::build_simple;

fn open(data: &[u8]) -> Result<Import, String> {
    let no = AtomicBool::new(false);
    import::read_bytes("thing", data, &Options::default(), &no, &|_| {})
}
fn ok(data: &[u8]) -> Import {
    open(data).unwrap_or_else(|e| panic!("{e}"))
}
fn no(data: &[u8]) -> String {
    open(data).err().expect("this should not open")
}
fn volume(i: &Import) -> f64 {
    let v = i
        .parts
        .iter()
        .map(|p| p.solid.as_ref().map_or(f64::NAN, |s| s.volume()));
    v.sum()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-3 * b.abs().max(1e-6), "{a} for {b}");
}
/// For curves, which are drawn as short lines.
fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 3e-3 * b, "{a} for {b}");
}
fn cube() -> Mesh {
    build_simple("box(10, 20, 30)").unwrap().mesh
}

/// Six faces of four corners, which other programs write more than triangles.
const BOX: &str = "# made by hand
mtllib x.mtl
o Block
v 0 0 0\nv 10 0 0\nv 10 20 0\nv 0 20 0\nv 0 0 30\nv 10 0 30\nv 10 20 30\nv 0 20 30
g bottom\nf 4 3 2 1
g top\nf 5/1/1 6/2/1 7/3/1 8/4/1
g sides\nusemtl red\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf -5 -8 -4 -1
";
/// An L on its side: a face that bends inwards.
const ELL: &str = "v 0 0 0\nv 20 0 0\nv 20 5 0\nv 5 5 0\nv 5 20 0\nv 0 20 0
v 0 0 4\nv 20 0 4\nv 20 5 4\nv 5 5 4\nv 5 20 4\nv 0 20 4
f 6 5 4 3 2 1\nf 7 8 9 10 11 12
f 1 2 8 7\nf 2 3 9 8\nf 3 4 10 9\nf 4 5 11 10\nf 5 6 12 11\nf 6 1 7 12\n";

fn ply_text() -> Vec<u8> {
    let m = cube();
    let mut s = format!(
        "ply\nformat ascii 1.0\ncomment x\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n",
        m.verts.len(),
        m.tris.len()
    );
    m.verts
        .iter()
        .for_each(|v| s += &format!("{} {} {}\n", v[0], v[1], v[2]));
    m.tris
        .iter()
        .for_each(|t| s += &format!("3 {} {} {}\n", t[0], t[1], t[2]));
    s.into_bytes()
}
fn ply_binary(big: bool) -> Vec<u8> {
    let m = cube();
    let how = if big { "big" } else { "little" };
    let mut d = format!(
        "ply\r\nformat binary_{how}_endian 1.0\r\nelement vertex {}\r\nproperty double x\r\nproperty float y\r\nproperty float z\r\nproperty uchar red\r\nproperty uchar green\r\nproperty uchar blue\r\nelement face {}\r\nproperty list uchar uint vertex_index\r\nend_header\r\n",
        m.verts.len(),
        m.tris.len()
    )
    .into_bytes();
    let mut put = |mut b: Vec<u8>| {
        if big {
            b.reverse();
        }
        d.extend(b);
    };
    for v in &m.verts {
        put(f64::from(v[0]).to_le_bytes().to_vec());
        put(v[1].to_le_bytes().to_vec());
        put(v[2].to_le_bytes().to_vec());
        [200u8, 30, 40].iter().for_each(|c| put(vec![*c]));
    }
    for t in &m.tris {
        put(vec![3]);
        t.iter().for_each(|i| put(i.to_le_bytes().to_vec()));
    }
    d
}
fn off() -> Vec<u8> {
    let m = cube();
    let mut s = format!(
        "OFF\n# corners, faces, edges\n{} {} 0\n",
        m.verts.len(),
        m.tris.len()
    );
    m.verts
        .iter()
        .for_each(|v| s += &format!("{} {} {}\n", v[0], v[1], v[2]));
    m.tris
        .iter()
        .for_each(|t| s += &format!("3 {} {} {} 255 0 0\n", t[0], t[1], t[2]));
    s.into_bytes()
}
fn amf() -> Vec<u8> {
    let m = cube();
    let mut s = String::from(
        "<?xml version=\"1.0\"?>\n<!-- by hand -->\n<amf unit=\"inch\"><object id=\"7\"><metadata type=\"name\">Brick</metadata><mesh><vertices>",
    );
    for v in &m.verts {
        s += &format!(
            "<vertex><coordinates><x>{}</x><y>{}</y><z>{}</z></coordinates></vertex>",
            v[0], v[1], v[2]
        );
    }
    s += "</vertices><volume><color><r>1</r><g>0.5</g><b>0</b></color>";
    for t in &m.tris {
        s += &format!(
            "<triangle><v1>{}</v1><v2>{}</v2><v3>{}</v3></triangle>",
            t[0], t[1], t[2]
        );
    }
    s += "</volume></mesh></object><constellation id=\"1\"><instance objectid=\"7\"><deltax>2</deltax><rz>90</rz></instance></constellation></amf>";
    s.into_bytes()
}
/// A .glb of the cube in metres with y up, its triangles split over two
/// materials and its node turned and moved.
fn glb(change: impl Fn(&mut serde_json::Value)) -> Vec<u8> {
    let m = cube();
    let mut bin: Vec<u8> = Vec::new();
    // z up in mm to y up in m.
    for v in &m.verts {
        for x in [v[0], v[2], -v[1]] {
            bin.extend((x / 1000.0).to_le_bytes());
        }
    }
    let at = bin.len();
    for t in &m.tris {
        t.iter().for_each(|i| bin.extend((*i as u16).to_le_bytes()));
    }
    let (n, half) = (m.tris.len() * 3, m.tris.len() / 2 * 3);
    let mut v = serde_json::json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "Machine", "children": [1]}, {"name": "Block", "mesh": 0, "translation": [1.0, 0.0, 0.0]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [1.0, 0.0, 0.0, 1.0]}}, {}],
        "meshes": [{"primitives": [
            {"attributes": {"POSITION": 0}, "indices": 1, "material": 0},
            {"attributes": {"POSITION": 0}, "indices": 2, "material": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": m.verts.len(), "type": "VEC3"},
            {"bufferView": 1, "componentType": 5123, "count": half, "type": "SCALAR"},
            {"bufferView": 1, "byteOffset": half * 2, "componentType": 5123, "count": n - half, "type": "SCALAR"}],
        "bufferViews": [{"buffer": 0, "byteLength": at}, {"buffer": 0, "byteOffset": at, "byteLength": n * 2}],
        "buffers": [{"byteLength": bin.len()}]
    });
    change(&mut v);
    let mut json = v.to_string().into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend((28 + json.len() as u32 + bin.len() as u32).to_le_bytes());
    out.extend((json.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(json);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(bin);
    out
}

#[test]
fn meshes_of_every_kind_come_out_the_same() {
    for (data, format) in [
        (BOX.as_bytes().to_vec(), "OBJ"),
        (BOX.replace('\n', "\r\n").into_bytes(), "OBJ"),
        (ply_text(), "PLY"),
        (ply_binary(false), "PLY"),
        (ply_binary(true), "PLY"),
        (off(), "OFF"),
    ] {
        let i = ok(&data);
        assert_eq!((i.format, i.parts.len()), (format, 1));
        assert_eq!(i.unit_from, UnitFrom::Assumed);
        assert!(i.notes[0].contains("don't say their unit"), "{:?}", i.notes);
        near(volume(&i), 6000.0);
    }
    assert_eq!(ok(&ply_binary(true)).parts[0].color, Some([200, 30, 40]));
    near(volume(&ok(ELL.as_bytes())), (100.0 + 75.0) * 4.0);

    let i = ok(&amf());
    assert_eq!((i.format, i.unit_from), ("AMF", UnitFrom::File));
    assert_eq!(
        (i.parts[0].name.as_str(), i.parts[0].color),
        ("Brick", Some([255, 128, 0]))
    );
    near(volume(&i), 6000.0 * 25.4f64.powi(3));
    let (lo, hi) = i.parts[0].mesh.bounds();
    near(f64::from(hi[0] - lo[0]), 20.0 * 25.4);
    near(f64::from(hi[0] + lo[0]) / 2.0, 2.0 * 25.4);

    let i = ok(&glb(|_| {}));
    assert_eq!(
        (i.format, i.parts.len()),
        ("glTF", 1),
        "one closed part, not two halves"
    );
    assert_eq!(
        (i.parts[0].name.as_str(), i.parts[0].within.as_slice()),
        ("Block", &["Machine".to_string()][..])
    );
    near(volume(&i), 6000.0);
    let (lo, hi) = i.parts[0].mesh.bounds();
    near(f64::from(hi[2] - lo[2]), 30.0);
    near(f64::from(lo[0] + hi[0]) / 2.0, 1000.0);
    // Mirrored, it still faces outwards.
    near(
        volume(&ok(&glb(|v| {
            v["nodes"][1]["scale"] = serde_json::json!([-1.0, 1.0, 1.0])
        }))),
        6000.0,
    );
}

#[test]
fn an_obj_is_split_where_its_parts_are() {
    let two = format!(
        "{BOX}o Second\n{}",
        BOX.lines()
            .filter(|l| l.starts_with("v "))
            .map(|l| {
                let n: Vec<f64> = l[2..].split(' ').map(|x| x.parse().unwrap()).collect();
                format!("v {} {} {}\n", n[0] + 50.0, n[1], n[2])
            })
            .collect::<String>()
            + "f 12 11 10 9\nf 13 14 15 16\nf 9 10 14 13\nf 10 11 15 14\nf 11 12 16 15\nf 12 9 13 16\n"
    );
    let i = ok(two.as_bytes());
    let names: Vec<_> = i.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Block", "Second"], "{:?}", i.notes);
    near(volume(&i), 12000.0);
}

fn svg(head: &str, body: &str) -> Vec<u8> {
    format!("<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" {head}>{body}</svg>")
        .into_bytes()
}
const MM: &str = "width=\"100mm\" height=\"50mm\" viewBox=\"0 0 200 100\"";

#[test]
fn an_svg_is_the_area_that_is_dark() {
    // Two units to a millimetre, so areas are a quarter.
    let area = |body: &str| volume(&open(&svg(MM, body)).unwrap_or_else(|e| panic!("{e} {body}")));
    near(area("<rect width='40' height='20'/>"), 200.0);
    near(
        area("<circle cx='50' cy='50' r='20'/>"),
        std::f64::consts::PI * 100.0,
    );
    near(
        area("<path d='M0 0h40v20h-40z M10 5h10v10h-10z' fill-rule='evenodd'/>"),
        175.0,
    );
    // Wound the same way without that rule, the inner one is filled too.
    near(area("<path d='M0 0h40v20h-40z M10 5h10v10h-10z'/>"), 200.0);
    near(area("<path d='M0 0h40v20h-40z M10 5v10h10v-10z'/>"), 175.0);
    // White on dark is a hole; a white sheet behind it all is nothing.
    near(
        area(
            "<rect width='200' height='100' fill='#fff'/><rect width='40' height='20'/><rect x='10' y='5' width='10' height='10' fill='white'/>",
        ),
        175.0,
    );
    // Outlines without a fill, as for a laser, one of them line by line.
    let line = "fill='none' stroke='red'";
    near(
        area(&format!(
            "<rect width='40' height='20' {line}/><path d='M10 5H20' {line}/><path d='M20 15V5' {line}/><path d='M20 15H10V5' {line}/>"
        )),
        175.0,
    );
    // A half circle by its arc, and flags without spaces.
    close(
        area("<path d='M0 0a10 10 0 0120 0z'/>"),
        std::f64::consts::PI * 50.0 / 4.0,
    );
    // Turned, sized, reused, and painted through a class.
    near(
        area(
            "<defs><g id='a'><rect width='10' height='10'/></g></defs><g transform='translate(50 50) rotate(30) scale(2)'><use href='#a'/><use href='#a' x='20'/></g>",
        ),
        200.0,
    );
    near(
        area(
            "<style>.b,.c{fill:none}</style><rect class='b' width='90' height='90'/><rect width='40' height='20'/>",
        ),
        200.0,
    );
    let i = ok(&svg(
        MM,
        "<rect width='40' height='20'/><text>Hi</text><path d='M0 0L5 5' fill='none' stroke='black'/>",
    ));
    assert_eq!(i.unit_from, UnitFrom::File);
    assert_eq!(i.notes.len(), 2, "{:?}", i.notes);
    // It stands the right way up: y runs down in the file.
    let i = ok(&svg(MM, "<path d='M0 0h40v20h-20v20h-20z'/>"));
    let m = &i.parts[0].mesh;
    let top = m
        .verts
        .iter()
        .filter(|v| v[1] > 9.9)
        .map(|v| v[0])
        .fold(f32::MIN, f32::max);
    assert!((top - 10.0).abs() < 0.01, "the wide end is up: {top}");
    assert_eq!(
        ok(&svg("viewBox='0 0 9 9'", "<rect width='4' height='2'/>")).unit_from,
        UnitFrom::Assumed
    );
    assert!(no(&svg(MM, "<text>Hi</text>")).contains("Turn text into paths"));
}

#[test]
fn what_can_not_be_opened_says_what_it_is_and_what_to_do() {
    let igs = format!("{:72}S      1\n", "from a mill");
    for (data, word) in [
        (igs.as_bytes(), "IGES"),
        (b"AC1027\0\0\0\0", "DWG"),
        (b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0\0\0", "SolidWorks"),
        (b"%PDF-1.7", "PDF"),
        (b"\x89PNG\r\n\x1a\n", "picture"),
        (b"BLENDER-v300", "Blender"),
        (b"  0\nSECTION\n  2\nHEADER\n", "DXF"),
        (b"<html><body>Not found</body></html>", "html"),
        (b"hello there, this is only text and nothing more than that, for as long as it takes to be longer than a header", "not a kind of model"),
        (b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n1 2 3\n", "cloud of 1 points"),
        (b"v 1 2\nf 1 2 3\n", "line 1"),
        (b"v 1 2 3\nf 1 2 3\n", "line 2"),
    ] {
        let e = no(data);
        assert!(e.contains(word), "{e} without {word}");
    }
    let e = no(&glb(|v| {
        v["extensionsRequired"] = serde_json::json!(["KHR_draco_mesh_compression"])
    }));
    assert!(e.contains("without compression"), "{e}");
    let e = no(&glb(|v| {
        v["accessors"][0]["count"] = serde_json::json!(4_000_000_000u64)
    }));
    assert!(e.contains("damaged"), "{e}");
}

fn mend(m: &Mesh) -> (Import, Result<Vec<String>, String>) {
    let i = ok(&tessel::export::stl(m));
    assert!(i.parts[0].solid.is_none(), "it is broken to begin with");
    let (i, mut did) = import::mended(&i, &AtomicBool::new(false), &|_| {}).unwrap();
    (i, did.remove(0).1)
}
fn said(did: &Result<Vec<String>, String>, word: &str) {
    let all = did.as_ref().unwrap_or_else(|e| panic!("{e}")).join(" ");
    assert!(all.contains(word), "{all} without {word}");
}

#[test]
fn mending_makes_a_solid_and_lists_what_it_did() {
    // A face missing: closed flat, and exactly what it was.
    let mut m = cube();
    let top = |m: &Mesh, t: &[u32; 3]| t.iter().all(|i| m.verts[*i as usize][2] > 29.0);
    let c = m.clone();
    m.tris.retain(|t| !top(&c, t));
    let (i, did) = mend(&m);
    said(&did, "Closed 1 hole");
    assert!(!did.unwrap().join(" ").contains("guess"));
    near(volume(&i), 6000.0);

    // Some triangles the wrong way round.
    let mut m = cube();
    m.tris[3].swap(0, 1);
    m.tris[7].swap(0, 1);
    let (i, did) = mend(&m);
    said(&did, "Turned 2 triangles");
    near(volume(&i), 6000.0);

    // All of it inside out.
    let mut m = cube();
    m.tris.iter_mut().for_each(|t| t.swap(0, 1));
    let (i, did) = mend(&m);
    said(&did, "1 body that was inside out");
    near(volume(&i), 6000.0);

    // Corners that miss each other by a hair.
    let mut m = Mesh::default();
    for (n, t) in cube().tris.iter().enumerate() {
        let k = (n % 3) as f32 * 0.0004;
        m.verts
            .extend(t.map(|i| cube().verts[i as usize].map(|x| x + k)));
        let at = m.verts.len() as u32;
        m.tris.push([at - 3, at - 2, at - 1]);
    }
    let (i, did) = mend(&m);
    said(&did, "nearly met");
    near(volume(&i), 6000.0);

    // A triangle twice, and a flap that hangs off the side.
    let mut m = cube();
    m.tris.push(m.tris[0]);
    let [a, b, _] = m.tris[4];
    m.verts.push([90.0, 90.0, 10.0]);
    m.tris.push([a, b, m.verts.len() as u32 - 1]);
    let (i, did) = mend(&m);
    said(&did, "lay on another");
    said(&did, "hung loose");
    near(volume(&i), 6000.0);

    // Two boxes that share one edge.
    let two = build_simple("box(10, 10, 10)").unwrap().mesh;
    let mut m = two.clone();
    let at = m.verts.len() as u32;
    m.verts
        .extend(two.verts.iter().map(|v| [v[0] + 10.0, v[1] + 10.0, v[2]]));
    m.tris.extend(two.tris.iter().map(|t| t.map(|i| i + at)));
    let (i, did) = mend(&m);
    said(&did, "where bodies touch");
    near(volume(&i), 2000.0);

    // A hole over an edge: closed, but that is a guess and said to be one.
    let mut m = build_simple("sphere(20)").unwrap().mesh;
    let c = m.clone();
    m.tris.retain(|t| {
        !t.iter()
            .all(|i| c.verts[*i as usize][0] > 8.0 && c.verts[*i as usize][2] > 2.0)
    });
    let (_, did) = mend(&m);
    said(&did, "a guess");

    // A single sheet has no inside, whatever is done to it.
    let sheet = Mesh {
        verts: vec![
            [0.0; 3],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ],
        tris: vec![[0, 1, 2], [0, 2, 3]],
    };
    let (i, did) = mend(&sheet);
    assert!(did.is_err() && i.parts[0].solid.is_none(), "{did:?}");
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Every reader against files with bytes changed, taken out, doubled and cut
/// off: an answer each time, soon, and never a crash.
#[test]
fn no_damage_brings_a_reader_down() {
    let logo = svg(
        MM,
        "<style>.a{fill:none}</style><defs><path id='p' d='M0 0c5 5 10 -5 20 0s5 9 0 20A5 9 20 1 1 0 20z'/></defs><use href='#p' transform='rotate(20) scale(2 1)'/><g class='a' stroke='red'><polygon points='1 1 30 2 20 30'/></g><ellipse rx='9' ry='3' fill='white'/>",
    );
    let text = serde_json::to_vec(&serde_json::json!({"asset": {"version": "2.0"}, "buffers": [{"uri": "data:x;base64,AAAA", "byteLength": 3}], "nodes": [{"children": [0]}], "scenes": [{"nodes": [0]}]})).unwrap();
    let all = [
        BOX.as_bytes().to_vec(),
        ply_text(),
        ply_binary(false),
        off(),
        amf(),
        glb(|_| {}),
        text,
        logo,
    ];
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut worst = (std::time::Duration::ZERO, 0, Vec::new());
    let mut crashed = Vec::new();
    for (kind, whole) in all.iter().enumerate() {
        let mut dice = Dice(0x2545_F491_4F6C_DD1D + kind as u64);
        for _ in 0..500 {
            let mut d = whole.clone();
            for _ in 0..=dice.roll(6) {
                let at = dice.roll(d.len());
                match dice.roll(5) {
                    0 => d[at] = dice.roll(256) as u8,
                    1 => d[at] = b"0123456789-.e \n<>/\"{}[]"[dice.roll(23)],
                    2 => d.truncate(at.max(1)),
                    3 => {
                        let to = (at + dice.roll(40)).min(d.len());
                        d.drain(at..to);
                    }
                    _ => {
                        let to = (at + dice.roll(200)).min(d.len());
                        let again = d[at..to].to_vec();
                        d.splice(at..at, again);
                    }
                }
                if d.is_empty() {
                    d.push(0);
                }
            }
            let began = Instant::now();
            let r = std::panic::catch_unwind(|| {
                if let Ok(i) = open(&d) {
                    let _ = import::mended(&i, &AtomicBool::new(false), &|_| {});
                }
            });
            if r.is_err() {
                crashed.push((kind, String::from_utf8_lossy(&d).into_owned()));
            }
            if began.elapsed() > worst.0 {
                worst = (began.elapsed(), kind, d);
            }
        }
    }
    std::panic::set_hook(quiet);
    assert!(
        crashed.is_empty(),
        "{} crashed, first {:.1500?}",
        crashed.len(),
        crashed[0]
    );
    assert!(
        worst.0.as_secs() < 5,
        "{:?} for kind {}: {}",
        worst.0,
        worst.1,
        String::from_utf8_lossy(&worst.2)
    );
}

/// Small files that ask for a great deal.
#[test]
fn small_files_can_not_ask_for_much() {
    let began = Instant::now();
    let mut laughs = String::from("<g id='a0'><rect width='1' height='1'/></g>");
    for n in 1..30 {
        laughs += &format!(
            "<g id='a{n}'>{}</g>",
            format!("<use href='#a{}'/>", n - 1).repeat(10)
        );
    }
    no(&svg(MM, &laughs));
    no(&svg(MM, "<g id='a'><use href='#a'/></g>"));
    no(b"ply\nformat binary_little_endian 1.0\nelement vertex 4000000000\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uint int vertex_indices\nend_header\n1234");
    no(b"OFF\n4000000000 4000000000 0\n");
    no(b"ply\nformat ascii 1.0\nelement vertex 4000000000000\nelement face 9000000000000\nend_header\n");
    let e = no(&glb(|v| v["nodes"][1]["children"] = serde_json::json!([0])));
    assert!(e.contains("without end"), "{e}");
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

/// The calls of the window, and a script that uses what they kept.
#[test]
fn a_dropped_logo_and_a_torn_model_end_up_in_a_script() {
    use serde_json::{Value, json};
    let dir = std::env::temp_dir().join(format!("tessel-readers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let a = tessel::api::App::new(
        dir.clone(),
        tessel::api::Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    );
    let call = |n: &str, v: Value| a.call(n, &v).unwrap_or_else(|e| panic!("{n}: {e}"));
    let feed = |name: &str, data: &[u8]| {
        // In two pieces, the second one sent twice as after a hiccup.
        let (x, y) = data.split_at(data.len() / 2);
        let mut to = Value::Null;
        for (at, d) in [(0, x), (x.len(), y), (x.len(), y)] {
            to = call(
                "import_feed",
                json!({"id": 7, "name": name, "at": at, "data": base64(d)}),
            );
        }
        to
    };
    let logo = svg(MM, "<rect width='40' height='20'/>");
    let to = feed("../my logo.svg", &logo);
    assert!(
        to.as_str().unwrap().starts_with(dir.to_str().unwrap()),
        "{to}"
    );
    let told = call("import_open", json!({"path": to}));
    assert_eq!(
        (&told["format"], &told["stated"]),
        (&json!("SVG"), &json!(true))
    );
    call("import_forget", json!({"id": 7}));
    assert!(!dir.join("incoming/7").exists());
    let kept = call("import_keep", json!({}));
    let kept = kept.as_str().unwrap();
    let r = call(
        "build",
        json!({"script": format!("import_sketch(\"{kept}\", 80).extrude(2)")}),
    );
    near(r["model"]["volume"].as_f64().unwrap(), 80.0 * 40.0 * 2.0);
    let r = call(
        "build",
        json!({"script": format!("import_sketch(\"{kept}\").extrude(2)")}),
    );
    near(r["model"]["volume"].as_f64().unwrap(), 20.0 * 10.0 * 2.0);

    let mut m = cube();
    m.tris.pop();
    let told = call(
        "import_open",
        json!({"path": feed("torn.stl", &tessel::export::stl(&m))}),
    );
    assert_eq!(told["parts"][0]["usable"], false);
    let told = call("import_mend", json!({}));
    assert_eq!(
        (&told["parts"][0]["usable"], &told["stated"]),
        (&json!(true), &json!(false))
    );
    assert!(
        told["mended"][0]["did"][0]
            .as_str()
            .unwrap()
            .contains("Closed 1 hole")
    );
    let kept = call("import_keep", json!({}));
    let kept = kept.as_str().unwrap();
    assert!(
        kept.starts_with("torn mended ") && kept.ends_with(".3mf"),
        "{kept}"
    );
    let r = call(
        "build",
        json!({"script": format!("import_part(\"{kept}\")")}),
    );
    near(r["model"]["volume"].as_f64().unwrap(), 6000.0);
    let e = a.call("import_open", &json!({"name": "a.scad", "data": base64(b"cube([1, 2, 3]); // and more and more and more and more and more and more and more")}));
    assert!(e.unwrap_err().contains("OpenSCAD"));
}
fn base64(d: &[u8]) -> String {
    let c = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    d.chunks(3)
        .flat_map(|b| {
            let n = b.iter().fold(0u32, |n, x| n << 8 | u32::from(*x)) << (8 * (3 - b.len()));
            (0..4).map(move |k| {
                if k <= b.len() {
                    c[(n >> (18 - 6 * k)) as usize & 63] as char
                } else {
                    '='
                }
            })
        })
        .collect()
}
