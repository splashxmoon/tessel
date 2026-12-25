//! CAD files opened in the app, used in a script, saved with a model and found
//! again: the calls the window makes, and the command line as a fresh start.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tessel::api::{App, Secrets};
use tessel::export;
use tessel::script::build_simple;
#[cfg(feature = "exact")]
use tessel::step;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tessel-files-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn app(dir: &Path) -> Arc<App> {
    App::new(
        dir.to_path_buf(),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    )
}
fn mesh(src: &str) -> tessel::mesh::Mesh {
    build_simple(src).unwrap().mesh
}
/// The command line builds a saved model with nothing in memory.
fn fresh(model: &Path) -> Result<(), String> {
    let out = model.with_extension("stl");
    let o = Command::new(env!("CARGO_BIN_EXE_tessel"))
        .arg("build")
        .args([model, &out])
        .output()
        .unwrap();
    if o.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).into_owned())
    }
}
/// These share the one file that is open in the window, so they are one test.
#[test]
fn a_cad_file_is_opened_kept_saved_and_found_again() {
    let dir = scratch("a");
    let a = app(&dir.join("app"));
    let call = |name: &str, v: Value| a.call(name, &v);
    let build = |src: &str| {
        let r = call("build", json!({"script": src}))?;
        Ok::<f64, String>(r["model"]["volume"].as_f64().unwrap())
    };

    // An STL: its unit is not known, and it has one part.
    let file = dir.join("bracket.stl");
    std::fs::write(&file, export::stl(&mesh("box(10, 20, 30)"))).unwrap();
    let told = call("import_open", json!({"path": file})).unwrap();
    assert_eq!(
        (&told["format"], &told["stated"]),
        (&json!("STL"), &json!(false))
    );
    assert_eq!(told["parts"][0]["name"], "bracket");
    assert_eq!(told["parts"][0]["usable"], true);
    let name: String = serde_json::from_value(call("import_keep", json!({})).unwrap()).unwrap();
    assert!(
        name.starts_with("bracket ") && name.ends_with(".stl"),
        "{name}"
    );
    assert!(call("import_keep", json!({})).is_err(), "it is taken once");
    let src = format!("part(\"b\", import_part(\"{name}\").scale(25.4));");
    assert!((build(&src).unwrap() / 25.4f64.powi(3) - 6000.0).abs() < 0.1);

    // The same file is the same name; another of that name is not.
    let again = call(
        "import_open",
        json!({"name": "bracket.stl", "data": base64(&std::fs::read(&file).unwrap())}),
    );
    again.unwrap();
    assert_eq!(call("import_keep", json!({})).unwrap(), json!(name));
    std::fs::write(&file, export::stl(&mesh("box(1, 2, 3)"))).unwrap();
    call("import_open", json!({"path": file})).unwrap();
    assert_ne!(call("import_keep", json!({})).unwrap(), json!(name));

    // Saved next to the model, and enough to build it on another computer.
    let model = dir.join("my model.rhai");
    call(
        "save",
        json!({"path": model, "kind": "script", "script": src}),
    )
    .unwrap();
    let copy = dir.join("my model files").join(&name);
    assert!(copy.exists());
    fresh(&model).unwrap();
    let b = app(&dir.join("other"));
    assert_eq!(b.call("open", &json!({"path": model})).unwrap(), json!(src));
    assert!(
        dir.join("other/files").join(&name).exists(),
        "it came along"
    );

    // Swapped for something else, or gone: said, and not guessed at.
    let good = std::fs::read(&copy).unwrap();
    std::fs::write(&copy, export::stl(&mesh("box(9, 9, 9)"))).unwrap();
    let e = fresh(&model).unwrap_err();
    assert!(e.contains(&name) && e.contains("has changed"), "{e}");
    std::fs::remove_file(&copy).unwrap();
    let e = fresh(&model).unwrap_err();
    assert!(e.contains(&name) && e.contains("is missing"), "{e}");
    std::fs::write(&copy, good).unwrap();
    fresh(&model).unwrap();
    let e = call(
        "save",
        json!({"path": model, "kind": "script", "script": "import_part(\"gone 12345678.stl\")"}),
    );
    assert!(e.unwrap_err().contains("missing: \"gone 12345678.stl\""));

    // Several parts, by name and joined.
    let two =
        build_simple("part(\"one\", box(10, 10, 10)); part(\"two\", box(5, 5, 5).move(20, 0, 0));")
            .unwrap();
    let data = base64(&export::threemf(&two.parts));
    let told = call("import_open", json!({"name": "two.3mf", "data": data})).unwrap();
    assert_eq!(told["stated"], true);
    let name = call("import_keep", json!({})).unwrap();
    let name = name.as_str().unwrap();
    assert!((build(&format!("import_part(\"{name}\")")).unwrap() - 1125.0).abs() < 0.01);
    assert!((build(&format!("import_part(\"{name}\", \"two\")")).unwrap() - 125.0).abs() < 0.01);
    let e = build(&format!("import_part(\"{name}\", \"three\")")).unwrap_err();
    assert!(e.contains("one, two"), "{e}");

    // A hole: seen and told, and not modelled with.
    let mut open = mesh("box(10, 10, 10)");
    open.tris.pop();
    let data = base64(&export::stl(&open));
    let told = call("import_open", json!({"name": "open.stl", "data": data})).unwrap();
    assert_eq!(told["parts"][0]["usable"], false);
    assert!(told["parts"][0]["faults"].to_string().contains("1 hole"));
    let name = call("import_keep", json!({})).unwrap();
    let e = build(&format!("import_part({name})")).unwrap_err();
    assert!(
        e.contains("not a closed solid") && e.contains("1 hole"),
        "{e}"
    );

    // Nothing outside the folder of copies can be named.
    for bad in ["../bracket.stl", "/etc/hosts", "..\\\\x.stl", ""] {
        let e = build(&format!("import_part(\"{bad}\")")).unwrap_err();
        assert!(e.contains("not the name of a file"), "{bad}: {e}");
    }

    // Reading a big file can be stopped, and leaves nothing open.
    let one = export::stl(&mesh("box(1, 2, 3)"));
    let times = 150_000u32;
    let mut big = one[..80].to_vec();
    big.extend((12 * times).to_le_bytes());
    (0..times).for_each(|_| big.extend(&one[84..]));
    std::fs::write(&file, big).unwrap();
    let r = std::thread::scope(|s| {
        let job = s.spawn(|| call("import_open", json!({"path": file})));
        // Its own progress: the last file ended at 1.
        let far = || {
            call("import_progress", json!({}))
                .unwrap()
                .as_f64()
                .unwrap()
        };
        while !(0.001..0.999).contains(&far()) && !job.is_finished() {
            std::thread::yield_now();
        }
        call("import_stop", json!({})).unwrap();
        job.join().unwrap()
    });
    assert_eq!(r.unwrap_err(), tessel::import::CANCELLED);
    assert!(call("import_keep", json!({})).is_err());

    #[cfg(feature = "exact")]
    curves_come_through(&a);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(feature = "exact")]
fn curves_come_through(a: &Arc<App>) {
    use tessel::brep::Shape;
    let pin = Shape::cylinder(5.0, 20.0).unwrap();
    let parts = [step::Exact {
        name: "pin",
        color: [9, 9, 9],
        shape: &pin,
    }];
    let data = base64(&step::exact(&parts, "pin").unwrap());
    let told = a
        .call("import_open", &json!({"name": "pin.stp", "data": data}))
        .unwrap();
    assert_eq!(
        (&told["parts"][0]["exact"], &told["format"]),
        (&json!(true), &json!("STEP"))
    );
    let file = a.call("import_keep", &json!({})).unwrap();
    let src = format!(
        "let p = import_part({file}, \"pin\");
         part(\"moved\", p.scale(2).rotate(30, 40, 50).mirror_x().move(1, 2, 3));
         part(\"cut\", p.move(60, 0, 0) - box(4, 4, 99));
         part(\"stretched\", p.scale(1, 2, 1).move(-60, 0, 0));"
    );
    let m = build_simple(&src).unwrap();
    let (d, whys) = step::model(&m, "mixed");
    // Cut by a box it stays exact; stretched it can't.
    assert_eq!((&whys[0], &whys[1]), (&None, &None));
    assert!(whys[2].as_ref().unwrap().contains("stretched"));
    let text = String::from_utf8_lossy(&d);
    assert!(text.contains("2 of 3 parts are exact") && text.contains("facets in: stretched ("));
    let read = cadrum::Solid::read_step(&mut &d[..], Default::default()).unwrap();
    assert_eq!(read.len(), 3);
    let want = std::f64::consts::PI * 25.0 * 20.0 * 8.0;
    assert!((read[0].volume() / want - 1.0).abs() < 1e-7);
    assert_eq!(read[0].iter_face().count(), 3, "a true cylinder");
    // Where the triangles are, too.
    let (lo, hi) = m.parts[0].mesh.bounds();
    let [a, b] = read[0].bounding_box();
    for k in 0..3 {
        assert!((a[k] - lo[k] as f64).abs() < 0.2 && (b[k] - hi[k] as f64).abs() < 0.2);
    }
    let m = build_simple(&format!("import_part({file})")).unwrap();
    let (d, whys) = step::model(&m, "one");
    assert!(whys[0].is_none() && String::from_utf8_lossy(&d).contains("Faces are exact"));
}

fn base64(d: &[u8]) -> String {
    const C: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    d.chunks(3)
        .flat_map(|c| {
            let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
            let at = move |k: usize| {
                if k <= c.len() {
                    C[(n >> (18 - 6 * k)) as usize & 63] as char
                } else {
                    '='
                }
            };
            (0..4).map(at)
        })
        .collect()
}
