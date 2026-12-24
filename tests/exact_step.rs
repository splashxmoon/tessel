//! STEP files with true curves, written here and opened again; and STEP files
//! as other programs write them.
#![cfg(feature = "exact")]
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use tessel::brep::{Kind, Shape, read::use_program};
use tessel::import::{Import, Options, Unit, UnitFrom, read_bytes};
use tessel::script::build_simple;
use tessel::step::{Exact, exact, step};

fn open(data: &[u8]) -> Result<Import, String> {
    // The helper is the real program, as in the app.
    use_program(PathBuf::from(env!("CARGO_BIN_EXE_tessel")));
    let options = Options::default();
    read_bytes("thing", data, &options, &AtomicBool::new(false), &|_| {})
}
fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not within {tol} of {b}");
}
fn bounds(i: &Import, k: usize) -> ([f64; 3], [f64; 3]) {
    let v = &i.parts[k].mesh.verts;
    let pick = |f: fn(f32, f32) -> f32| {
        [0, 1, 2].map(|k| v.iter().map(|p| p[k]).reduce(f).unwrap() as f64)
    };
    (pick(f32::min), pick(f32::max))
}
fn volume(m: &tessel::mesh::Mesh) -> f64 {
    let at = |i: u32| m.verts[i as usize].map(f64::from);
    let one = |t: &[u32; 3]| {
        let [a, b, c] = t.map(at);
        a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0])
    };
    m.tris.iter().map(one).sum::<f64>() / 6.0
}
/// A plate with a hole, rounded, and a ball with a hollow in it.
fn shapes() -> [Shape; 2] {
    let hole = Shape::cylinder(4.0, 20.0)
        .unwrap()
        .moved([5.0, 0.0, -5.0])
        .unwrap();
    let plate = Shape::cuboid(40.0, 30.0, 8.0).unwrap();
    let plate = plate.fillet(&[[20.0, 15.0, 4.0]], 6.0).unwrap();
    let ball = Shape::sphere(10.0)
        .unwrap()
        .moved([60.0, 0.0, 10.0])
        .unwrap();
    let hollow = Shape::sphere(6.0)
        .unwrap()
        .moved([60.0, 0.0, 10.0])
        .unwrap();
    [
        plate.subtract(&hole).unwrap(),
        ball.subtract(&hollow).unwrap(),
    ]
}
fn written(s: &[Shape; 2]) -> Vec<u8> {
    let part = |name, color, shape| Exact { name, color, shape };
    let parts = [
        part("plate, 'top'", [255, 0, 0], &s[0]),
        part("ball", [0, 128, 255], &s[1]),
    ];
    exact(&parts, "test").unwrap()
}

#[test]
fn an_exact_step_file_comes_back_with_its_volume_and_true_cylinders() {
    let s = shapes();
    let data = written(&s);
    let text = String::from_utf8_lossy(&data);
    assert!(text.contains("Faces are exact"));
    assert!(text.contains("CYLINDRICAL_SURFACE") && text.contains("SPHERICAL_SURFACE"));
    let i = open(&data).unwrap();
    assert_eq!(
        (i.format, i.unit, i.unit_from),
        ("STEP", Unit::Millimeter, UnitFrom::File)
    );
    assert_eq!(i.parts.len(), 2, "{:?}", i.notes);
    let names: Vec<_> = i.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["plate, 'top'", "ball"]);
    let colors: Vec<_> = i.parts.iter().map(|p| p.color).collect();
    assert_eq!(colors, [Some([255, 0, 0]), Some([0, 128, 255])]);
    for (p, s) in i.parts.iter().zip(&s) {
        assert!(p.faults.sound(), "{:?}", p.faults.list());
        let back = p.exact.as_ref().unwrap().open().unwrap();
        close(back.volume() / s.volume(), 1.0, 1e-7);
        close(back.area() / s.area(), 1.0, 1e-7);
        let kinds = |s: &Shape| {
            let mut l: Vec<String> = s
                .faces()
                .iter()
                .map(|f| match f.kind {
                    Kind::Cylinder { radius } => format!("cylinder {radius:.6}"),
                    Kind::Sphere { radius } => format!("sphere {radius:.6}"),
                    Kind::Flat => "flat".into(),
                    k => format!("{k:?}"),
                })
                .collect();
            l.sort();
            l
        };
        assert_eq!(kinds(&back), kinds(s));
    }
}

/// Opened here, each solid goes to the engine alone. Other programs read the
/// file whole, so the engine's own reader must manage that too.
#[test]
fn another_reader_opens_the_whole_file() {
    let s = shapes();
    let read = |d: &[u8]| cadrum::Solid::read_step(&mut &d[..], Default::default()).unwrap();
    let back = read(&written(&s));
    assert_eq!(back.len(), 2);
    for (b, s) in back.iter().zip(&s) {
        close(b.volume() / s.volume(), 1.0, 1e-7);
    }
    let i = read(assembly().as_bytes());
    let total: f64 = i.iter().map(|s| s.volume()).sum();
    close(total, 2.0 * 6000.0 * 25.4f64.powi(3), 100.0);
}

#[test]
fn a_faceted_step_file_says_so_and_comes_back_the_same() {
    let src = r##"part("block", box(20, 30, 10) - cylinder(5, 40).move(0, 0, -5), "#ff0000");
part("hollow", box(20, 20, 20).shell(2).move(40, 0, 0), "#00ff00");"##;
    let m = build_simple(src).unwrap();
    let data = step(&m.parts, "test");
    assert!(String::from_utf8_lossy(&data).contains("Faces are flat"));
    let i = open(&data).unwrap();
    let names: Vec<_> = i.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["block", "hollow"], "{:?}", i.notes);
    assert_eq!(i.parts[0].color, Some([255, 0, 0]));
    // The cylinder is a prism of flat strips here, so against the triangles.
    for (p, old) in i.parts.iter().zip(&m.parts) {
        assert!(p.faults.sound(), "{:?}", p.faults.list());
        let back = p.exact.as_ref().unwrap().open().unwrap();
        close(back.volume() / volume(&old.mesh), 1.0, 1e-4);
    }
}

/// An entry's number, found by how it starts.
fn number(f: &str, what: &str) -> String {
    let l = f
        .lines()
        .find(|l| l.contains(&format!("={what}(")))
        .unwrap();
    l[..l.find('=').unwrap()].to_string()
}

/// A box of 20 x 30 x 10 inches, used twice in an assembly as other programs
/// write them: once turned a quarter and moved 100, once only moved up.
fn assembly() -> String {
    let m = build_simple(r##"part("solid", box(20, 30, 10), "#00ff00");"##).unwrap();
    let f = String::from_utf8(step(&m.parts, "wheel")).unwrap();
    let id = |w: &str| number(&f, w);
    let (pc, pd) = (id("PRODUCT_CONTEXT"), id("PRODUCT_DEFINITION"));
    let (rep, pdc) = (
        id("ADVANCED_BREP_SHAPE_REPRESENTATION"),
        id("PRODUCT_DEFINITION_CONTEXT"),
    );
    let world = id("AXIS2_PLACEMENT_3D");
    let line = f
        .lines()
        .find(|l| l.contains("GLOBAL_UNIT_ASSIGNED"))
        .unwrap();
    let ctx = &line[..line.find('=').unwrap()];
    let mut more = format!(
        "#90000=PRODUCT('frame','frame','',({pc}));\n\
         #90001=PRODUCT_DEFINITION_FORMATION('','',#90000);\n\
         #90002=PRODUCT_DEFINITION('design','',#90001,{pdc});\n\
         #90003=PRODUCT_DEFINITION_SHAPE('','',#90002);\n\
         #90004=SHAPE_REPRESENTATION('',({world},#90010,#90020),{ctx});\n\
         #90005=SHAPE_DEFINITION_REPRESENTATION(#90003,#90004);\n\
         #90006=DIRECTION('',(0.,0.,1.));\n#90007=DIRECTION('',(0.,1.,0.));\n\
         #90008=DIRECTION('',(1.,0.,0.));\n\
         #90050=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#90051);\n\
         #90051=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
         #90052=DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n"
    );
    for (n, at, x) in [
        (90010, "100.,0.,0.", "#90007"),
        (90020, "0.,0.,50.", "#90008"),
    ] {
        let i = |k: u32| n + k;
        more += &format!(
            "#{}=AXIS2_PLACEMENT_3D('',#{},#90006,{x});\n#{}=CARTESIAN_POINT('',({at}));\n\
             #{}=NEXT_ASSEMBLY_USAGE_OCCURRENCE('{n}','','',#90002,{pd},$);\n\
             #{}=PRODUCT_DEFINITION_SHAPE('','',#{});\n\
             #{}=ITEM_DEFINED_TRANSFORMATION('','',{world},#{});\n\
             #{}=(REPRESENTATION_RELATIONSHIP('','',{rep},#90004)\
             REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{})SHAPE_REPRESENTATION_RELATIONSHIP());\n\
             #{}=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{},#{});\n",
            i(0),
            i(1),
            i(1),
            i(2),
            i(3),
            i(2),
            i(4),
            i(0),
            i(5),
            i(4),
            i(6),
            i(5),
            i(3)
        );
    }
    f.replace(
        "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))",
        "(CONVERSION_BASED_UNIT('INCH',#90050)LENGTH_UNIT()NAMED_UNIT(#90052))",
    )
    .replace("'Tessel','Tessel'", "'Other','Other'")
    .replace("ENDSEC;\nEND-ISO", &format!("{more}ENDSEC;\nEND-ISO"))
}

#[test]
fn an_assembly_in_inches_opens_with_every_part_in_its_place() {
    let i = open(assembly().as_bytes()).unwrap();
    assert_eq!((i.unit, i.unit_from), (Unit::Inch, UnitFrom::File));
    assert_eq!(i.parts.len(), 2, "{:?}", i.notes);
    assert!(i.notes.is_empty(), "{:?}", i.notes);
    let names: Vec<_> = i.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["wheel", "wheel 2"]);
    let want = [
        ([85.0, -10.0, 0.0], [115.0, 10.0, 10.0]),
        ([-10.0, -15.0, 50.0], [10.0, 15.0, 60.0]),
    ];
    for (k, (lo, hi)) in want.iter().enumerate() {
        let p = &i.parts[k];
        assert_eq!(p.within, ["frame"]);
        assert_eq!(p.color, Some([0, 255, 0]));
        let (a, b) = bounds(&i, k);
        let c = p.exact.as_ref().unwrap().open().unwrap();
        close(c.volume(), 6000.0 * 25.4f64.powi(3), 100.0);
        for n in 0..3 {
            close(a[n], lo[n] * 25.4, 0.01);
            close(b[n], hi[n] * 25.4, 0.01);
            close(c.centre()[n], (lo[n] + hi[n]) / 2.0 * 25.4, 0.01);
        }
    }
}

#[test]
fn damaged_step_files_say_what_is_wrong() {
    let good = written(&shapes());
    let no = |d: &[u8]| open(d).err().expect("it opened");
    assert!(no(b"ISO-10303-21;\nHEADER;").contains("cut short"));
    assert!(no(&good[..good.len() / 2]).contains("cut short"));
    let empty = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
    assert!(no(empty).contains("no solids"));
    // One solid without its surface: that part is missing, and said to be.
    let text = String::from_utf8(good).unwrap();
    let ball = text
        .lines()
        .find(|l| l.contains("SPHERICAL_SURFACE("))
        .unwrap();
    let i = open(text.replace(ball, "").as_bytes()).unwrap();
    assert_eq!(i.parts.len(), 1);
    assert!(
        i.notes
            .iter()
            .any(|n| n.contains("\"ball\" could not be read")),
        "{:?}",
        i.notes
    );
}

/// Damaged at random, always the same way. The engine may crash on some; that
/// must cost the part and never this program.
#[test]
fn no_damaged_step_file_crashes_the_app() {
    let good = written(&shapes());
    let mut seed = 11u64;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let data = good.windows(5).position(|w| w == b"DATA;").unwrap() + 6;
    let mut opened = 0;
    for _ in 0..60 {
        let mut d = good.clone();
        for _ in 0..1 + roll(6) {
            let i = data + roll(d.len() - data);
            d[i] = b"0123456789.,#$()E-"[roll(18)];
        }
        opened += usize::from(open(&d).is_ok());
    }
    assert!(opened > 0, "some damage is harmless");
}
