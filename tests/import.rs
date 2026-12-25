use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tessel::export;
use tessel::import::{CANCELLED, Import, Options, Unit, UnitFrom, read, read_bytes};
use tessel::mesh::Mesh;
use tessel::script::build_simple;

fn open(data: &[u8]) -> Result<Import, String> {
    open_as(data, None)
}
fn open_as(data: &[u8], unit: Option<Unit>) -> Result<Import, String> {
    let options = Options {
        unit,
        ..Default::default()
    };
    read_bytes("thing", data, &options, &AtomicBool::new(false), &|_| {})
}
/// Why it would not open.
fn refusal(data: &[u8]) -> String {
    match open(data) {
        Ok(_) => panic!("it opened"),
        Err(e) => e,
    }
}
fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not within {tol} of {b}");
}
/// A box from 0 to x, y, z, facing outwards.
fn block(x: f32, y: f32, z: f32) -> Mesh {
    let verts = (0..8)
        .map(|i| {
            [
                if i & 1 > 0 { x } else { 0.0 },
                if i & 2 > 0 { y } else { 0.0 },
                if i & 4 > 0 { z } else { 0.0 },
            ]
        })
        .collect();
    let q = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let tris = q
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    Mesh { verts, tris }
}
fn joined(a: &Mesh, b: &Mesh) -> Mesh {
    let mut m = a.clone();
    let n = m.verts.len() as u32;
    m.verts.extend(&b.verts);
    m.tris.extend(b.tris.iter().map(|t| t.map(|i| i + n)));
    m
}
fn turned(mut m: Mesh) -> Mesh {
    m.tris.iter_mut().for_each(|t| t.swap(1, 2));
    m
}
fn moved(mut m: Mesh, d: f32) -> Mesh {
    m.verts.iter_mut().flatten().for_each(|x| *x += d);
    m
}
fn text(m: &Mesh, name: &str) -> String {
    let mut s = format!("solid {name}\n");
    for t in 0..m.tris.len() {
        let n = m.face_normal(t);
        s += &format!("facet normal {} {} {}\n outer loop\n", n[0], n[1], n[2]);
        for c in m.corners(t) {
            s += &format!("  vertex {:e} {:e} {:e}\n", c[0], c[1], c[2]);
        }
        s += " endloop\nendfacet\n";
    }
    s + format!("endsolid {name}\n").as_str()
}

#[test]
fn an_stl_written_here_comes_back_the_same() {
    let m =
        build_simple("(box(40, 30, 10) - cylinder(6, 30).move(5, 0, -5)).move(3, 4, 5)").unwrap();
    let f = open(&export::stl(&m.mesh)).unwrap();
    assert_eq!((f.format, f.parts.len()), ("STL", 1));
    let p = &f.parts[0];
    assert_eq!(p.name, "thing");
    assert!(p.faults.sound(), "{:?}", p.faults);
    assert_eq!(p.mesh.tris.len(), m.mesh.tris.len());
    assert_eq!(p.mesh.bounds(), m.mesh.bounds());
    close(p.mesh.volume(), m.mesh.volume(), 0.1);
    close(p.solid.as_ref().unwrap().volume(), m.solid.volume(), 0.1);
}

#[test]
fn text_stl_opens_with_every_solid_as_a_part() {
    let (a, b) = (block(10.0, 20.0, 30.0), moved(block(1.0, 2.0, 3.0), 50.0));
    let f = open((text(&a, "big one") + text(&b, "small").as_str()).as_bytes()).unwrap();
    let names: Vec<_> = f.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["big one", "small"]);
    close(f.parts[0].solid.as_ref().unwrap().volume(), 6000.0, 1e-6);
    close(f.parts[1].solid.as_ref().unwrap().volume(), 6.0, 1e-4);
    // The same name twice is told apart.
    let f = open((text(&a, "x") + text(&b, "x").as_str()).as_bytes()).unwrap();
    assert_eq!(f.parts[1].name, "x 2");
}

#[test]
fn a_binary_stl_that_starts_with_solid_is_still_binary() {
    let mut d = export::stl(&block(1.0, 2.0, 3.0));
    d[..6].copy_from_slice(b"solid ");
    assert_eq!(open(&d).unwrap().parts[0].mesh.tris.len(), 12);
}

#[test]
fn an_stl_unit_is_given_or_said_to_be_a_guess() {
    let d = export::stl(&block(1.0, 2.0, 3.0));
    let f = open(&d).unwrap();
    assert_eq!((f.unit, f.unit_from), (Unit::Millimeter, UnitFrom::Assumed));
    assert!(f.notes[0].contains("don't say their unit"), "{:?}", f.notes);
    assert!(
        f.notes[0].contains("25.4 x 50.8 x 76.2 mm"),
        "{:?}",
        f.notes
    );
    let f = open_as(&d, Some(Unit::Inch)).unwrap();
    assert_eq!((f.unit, f.unit_from), (Unit::Inch, UnitFrom::Given));
    assert!(f.notes.is_empty(), "{:?}", f.notes);
    let v = f.parts[0].solid.as_ref().unwrap().volume();
    close(v, 6.0 * 25.4f64.powi(3), 0.05);
}

#[test]
fn a_hole_is_counted_and_left_open() {
    let mut m = block(10.0, 10.0, 10.0);
    m.tris.truncate(10); // one side gone
    let mut two = m.clone();
    two.tris.truncate(8); // and the one across from it
    for (m, holes) in [(m, 1), (two, 2)] {
        let f = open(&export::stl(&m)).unwrap();
        let p = &f.parts[0];
        assert_eq!((p.faults.holes, p.faults.open_edges), (holes, 4 * holes));
        assert_eq!(p.faults.flipped, 0);
        assert!(p.solid.is_none(), "an open surface is no solid");
        assert_eq!(p.mesh.tris.len(), m.tris.len(), "nothing was added");
        assert!(f.notes.iter().any(|n| n.contains("Nothing was repaired")));
    }
}

#[test]
fn flipped_faces_are_counted_and_left_as_they_are() {
    let good = block(10.0, 10.0, 10.0);
    for some in [vec![4], vec![0, 7], (0..9).collect()] {
        let mut m = good.clone();
        some.iter().for_each(|&t: &usize| m.tris[t].swap(1, 2));
        let p = &open(&export::stl(&m)).unwrap().parts[0];
        assert_eq!(p.faults.flipped, some.len());
        assert_eq!((p.faults.holes, p.faults.inside_out), (0, 0));
        assert!(p.solid.is_none());
        close(p.mesh.volume(), m.volume(), 1e-3);
    }
}

#[test]
fn an_inside_out_body_is_told_from_a_hollow() {
    let p = |m: &Mesh| open(&export::stl(m)).unwrap().parts.remove(0);
    let out = p(&turned(block(10.0, 10.0, 10.0)));
    assert_eq!(out.faults.inside_out, 12);
    assert!(out.solid.is_none());
    let hollow = p(&joined(
        &block(10.0, 10.0, 10.0),
        &turned(moved(block(4.0, 4.0, 4.0), 3.0)),
    ));
    assert!(hollow.faults.sound(), "{:?}", hollow.faults);
    close(hollow.solid.unwrap().volume(), 1000.0 - 64.0, 1e-3);
}

#[test]
fn edges_with_too_many_faces_and_triangles_without_area_are_counted() {
    let mut m = block(10.0, 10.0, 10.0);
    m.tris.push([0, 1, 0]);
    let mut fin = m.clone();
    fin.verts.push([5.0, -5.0, 0.0]);
    fin.tris.push([0, 1, 8]);
    let p = &open(text(&m, "a").as_bytes()).unwrap().parts[0];
    assert_eq!(p.faults.empty, 1);
    assert!(p.solid.is_some(), "a triangle without area does no harm");
    let p = &open(text(&fin, "a").as_bytes()).unwrap().parts[0];
    assert_eq!(p.faults.crowded_edges, 1);
    assert!(p.solid.is_none());
}

#[test]
fn damaged_stl_files_say_what_is_wrong() {
    let d = export::stl(&block(1.0, 2.0, 3.0));
    assert!(refusal(&d[..d.len() - 20]).contains("cut short"));
    assert!(refusal(b"").contains("empty"));
    assert!(refusal(b"hello there").contains("not a kind of model"));
    assert!(refusal("words and more words ".repeat(30).as_bytes()).contains("not a kind of model"));
    let mut nan = d.clone();
    nan[84 + 12..84 + 16].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(refusal(&nan).contains("isn't a number"));
    let mut none = vec![0; 84];
    none[0] = 1;
    assert!(refusal(&none).contains("no triangles"));
    let t = text(&block(1.0, 2.0, 3.0), "a");
    assert!(refusal(&t.as_bytes()[..t.len() - 12]).contains("cut short"));
    let bad = t.replacen("vertex", "vertex oops", 1);
    assert!(refusal(bad.as_bytes()).starts_with("line 4:"));
}

const TWO: &str = r##"part("Plate & <lid>", box(20, 30, 4), "#ff8800"); part("pin", cylinder(3, 12).move(40, 0, 0), "#0000ff");"##;

#[test]
fn a_3mf_written_here_comes_back_with_names_colours_and_places() {
    let m = build_simple(TWO).unwrap();
    let f = open(&export::threemf(&m.parts)).unwrap();
    assert_eq!((f.format, f.unit_from), ("3MF", UnitFrom::File));
    assert!(f.notes.is_empty(), "{:?}", f.notes);
    assert_eq!(f.parts.len(), 2);
    for (a, b) in f.parts.iter().zip(&m.parts) {
        assert_eq!((&a.name, a.color), (&b.name, Some(b.color)));
        assert_eq!(a.within, ["model"]);
        assert_eq!(a.mesh.bounds(), b.mesh.bounds());
        close(a.solid.as_ref().unwrap().volume(), b.mesh.volume(), 0.1);
        assert_eq!(a.part().color, b.color);
    }
}

/// A 3MF around a model, packed the way other programs do.
fn package(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    for (name, body) in files {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(body.as_bytes()).unwrap();
        let z = z.finish().unwrap();
        let mut c = flate2::Crc::new();
        c.update(body.as_bytes());
        let mut h = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0];
        for n in [c.sum(), z.len() as u32, body.len() as u32] {
            h.extend(n.to_le_bytes());
        }
        h.extend((name.len() as u32).to_le_bytes());
        let at = out.len() as u32;
        out.extend([b"PK\x03\x04", &h[..], name.as_bytes(), &z].concat());
        dir.extend(
            [
                b"PK\x01\x02\x14\0",
                &h[..],
                &[0; 10],
                &at.to_le_bytes(),
                name.as_bytes(),
            ]
            .concat(),
        );
    }
    let n = (files.len() as u16).to_le_bytes();
    let (size, at) = (
        (dir.len() as u32).to_le_bytes(),
        (out.len() as u32).to_le_bytes(),
    );
    out.extend([&dir[..], b"PK\x05\x06\0\0\0\0", &n, &n, &size, &at, &[0, 0]].concat());
    out
}
fn mesh_xml(m: &Mesh) -> String {
    let v: String = m
        .verts
        .iter()
        .map(|v| format!(r#"<vertex x="{}" y="{}" z="{}"/>"#, v[0], v[1], v[2]))
        .collect();
    let t: String = m
        .tris
        .iter()
        .map(|t| format!(r#"<triangle v1="{}" v2="{}" v3="{}"/>"#, t[0], t[1], t[2]))
        .collect();
    format!("<mesh><vertices>{v}</vertices><triangles>{t}</triangles></mesh>")
}
const MODEL: &str = "3D/3dmodel.model";

#[test]
fn a_3mf_split_over_files_in_inches_with_mirrored_copies_is_placed_right() {
    let block = mesh_xml(&block(1.0, 2.0, 3.0));
    let other = format!(
        r#"<model unit="inch"><resources><object id="7" name="block">{block}</object></resources><build/></model>"#
    );
    let main = r##"<?xml version="1.0"?><model unit="inch" requiredextensions="p b" xmlns:p="x"><resources>
        <basematerials id="1"><base name="a" displaycolor="#102030FF"/></basematerials>
        <object id="2" name="pair"><components>
          <component objectid="7" p:path="/3D/Objects/one.model" transform="1 0 0 0 1 0 0 0 1 10 0 0"/>
          <component objectid="7" p:path="/3D/Objects/one.model" transform="-1 0 0 0 1 0 0 0 1 0 0 0"/>
        </components></object>
        <object id="3" type="support"><mesh/></object></resources>
        <build><item objectid="2" transform="0 1 0 -1 0 0 0 0 1 0 0 5"/><item objectid="3"/></build></model>"##;
    let f = open(&package(&[(MODEL, main), ("3D/Objects/one.model", &other)])).unwrap();
    assert_eq!(f.unit, Unit::Inch);
    let names: Vec<_> = f.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["block", "block 2"]);
    // Turned a quarter about z: x goes to y, y to -x.
    let (lo, hi) = f.parts[0].mesh.bounds();
    for (got, inches) in lo.iter().chain(&hi).zip([-2.0, 10.0, 5.0, 0.0, 11.0, 8.0]) {
        close(*got as f64, inches * 25.4, 1e-3);
    }
    for p in &f.parts {
        assert!(
            p.faults.sound(),
            "a mirrored copy still faces out: {:?}",
            p.faults
        );
        close(
            p.solid.as_ref().unwrap().volume(),
            6.0 * 25.4f64.powi(3),
            0.1,
        );
    }
    assert!(
        f.notes.iter().any(|n| n.contains("1 support")),
        "{:?}",
        f.notes
    );
    assert!(f.notes.iter().any(|n| n.contains("(b)")), "{:?}", f.notes);
}

#[test]
fn damaged_3mf_files_say_what_is_wrong() {
    let model = |inner: &str| package(&[(MODEL, &format!("<model>{inner}</model>"))]);
    let build = r#"<build><item objectid="1"/></build>"#;
    let loop_ = format!(
        r#"<resources><object id="1"><components><component objectid="1"/></components></object></resources>{build}"#
    );
    assert!(refusal(&model(&loop_)).contains("without end"));
    // Each object is two of the next: a small file with 2^40 copies in it.
    let bomb: String = (1..40).map(|i| format!(r#"<object id="{i}"><components><component objectid="{0}"/><component objectid="{0}"/></components></object>"#, i + 1)).collect();
    let bomb = format!(r#"<resources>{bomb}<object id="40"><mesh/></object></resources>{build}"#);
    assert!(refusal(&model(&bomb)).contains("without end"));
    assert!(refusal(&model(build)).contains("missing"));
    let far = r#"<resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="9"/></triangles></mesh></object></resources>"#;
    assert!(refusal(&model(far)).contains("doesn't exist"));
    assert!(refusal(&package(&[(MODEL, "<model><resources>")])).contains("cut short"));
    assert!(refusal(&package(&[("readme.txt", "hello")])).contains("without a 3D model"));
    let good = export::threemf(&build_simple(TWO).unwrap().parts);
    assert!(refusal(&good[..good.len() / 2]).contains("damaged or cut short"));
    let mut bad = good.clone();
    let mid = bad.len() / 2;
    bad[mid] ^= 1;
    assert!(refusal(&bad).contains("damaged"), "the checksum is checked");
}

/// Files damaged at random, always the same way: an error or a file, never a crash.
#[test]
fn no_damage_crashes_the_app() {
    let m = build_simple(TWO).unwrap();
    let small = block(1.0, 2.0, 3.0);
    let xml = format!(
        r#"<model><resources><object id="1">{}</object></resources><build><item objectid="1"/></build></model>"#,
        mesh_xml(&small)
    );
    let mut seed = 7u64;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut opened = 0;
    for whole in [
        export::stl(&small),
        text(&small, "a").into_bytes(),
        export::threemf(&m.parts),
    ] {
        for _ in 0..150 {
            let mut d = whole.clone();
            for _ in 0..1 + roll(4) {
                let i = roll(d.len());
                d[i] = roll(256) as u8;
            }
            if roll(3) == 0 {
                d.truncate(roll(whole.len()));
            }
            opened += usize::from(open(&d).is_ok());
        }
    }
    for _ in 0..300 {
        // Inside the package, past its checksum.
        let mut d = xml.clone().into_bytes();
        let i = roll(d.len());
        d[i] = b"0123456789-.e<>/\"= x"[roll(20)];
        opened += usize::from(open(&package(&[(MODEL, &String::from_utf8(d).unwrap())])).is_ok());
    }
    assert!(opened > 0, "some damage is harmless");
}

#[test]
fn an_import_can_be_cancelled_and_reports_its_progress() {
    // A big sheet of triangles: over a million.
    let one = export::stl(&block(1.0, 2.0, 3.0));
    let mut d = one[..80].to_vec();
    let times = 100_000u32;
    d.extend((12 * times).to_le_bytes());
    (0..times).for_each(|_| d.extend(&one[84..]));
    let cancel = AtomicBool::new(false);
    let at = std::sync::Mutex::new(None);
    let e = read_bytes("big", &d, &Options::default(), &cancel, &|p| {
        if p > 0.1 {
            at.lock().unwrap().get_or_insert_with(Instant::now);
            cancel.store(true, Relaxed);
        }
    });
    assert_eq!(e.err().unwrap(), CANCELLED);
    let took = at.lock().unwrap().unwrap().elapsed();
    assert!(took < Duration::from_secs(1), "it took {took:?} to stop");
}

#[test]
fn files_are_opened_by_what_is_in_them() {
    let dir = std::env::temp_dir().join(format!("tessel-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let go = |p: &std::path::Path| read(p, &Options::default(), &AtomicBool::new(false), &|_| {});
    let p = dir.join("wing rib.3mf");
    std::fs::write(&p, export::stl(&block(1.0, 2.0, 3.0))).unwrap();
    let f = go(&p).unwrap();
    assert_eq!((f.format, f.parts[0].name.as_str()), ("STL", "wing rib"));
    std::fs::write(&p, b"PK nonsense").unwrap();
    assert!(go(&p).err().unwrap().starts_with("wing rib.3mf: "));
    assert!(
        go(&dir.join("none.stl"))
            .err()
            .unwrap()
            .starts_with("none.stl: ")
    );
    assert!(go(&dir).err().unwrap().contains("not a file"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(not(feature = "exact"))]
#[test]
fn step_is_refused_plainly_without_the_engine() {
    assert!(refusal(b"ISO-10303-21;\nHEADER;").contains("can't open STEP"));
}
