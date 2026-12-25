//! Whole jobs, from an empty app to a finished file, done the way six people
//! would do them: through the calls the window makes, in the order it makes
//! them, without a screen. Then what goes wrong on the way.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tessel::api::{App, Secrets};

/// One window, on a folder of its own.
struct Window {
    app: Arc<App>,
    dir: PathBuf,
}

fn folder() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tessel-journey-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn at(dir: &Path) -> Window {
    let secrets = Secrets {
        get: Box::new(|_| None),
        set: Box::new(|_, _| Ok(())),
    };
    Window {
        app: App::new(dir.into(), secrets),
        dir: dir.into(),
    }
}
fn window() -> Window {
    at(&folder())
}
impl Drop for Window {
    fn drop(&mut self) {
        self.app.stop_all();
    }
}

impl Window {
    fn try_call(&self, name: &str, a: Value) -> Result<Value, String> {
        self.app.call(name, &a)
    }
    fn call(&self, name: &str, a: Value) -> Value {
        self.try_call(name, a)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    }
    fn build(&self, src: &str) -> Value {
        self.call("build", json!({"script": src}))["model"].clone()
    }
    /// The project that is open, as the window learns of it.
    fn start(&self) -> Value {
        self.call("work_start", json!({}))
    }
    /// What the window keeps a moment after every change.
    fn keep(&self, id: &Value, src: &str, settings: Value) {
        let a = json!({"id": id, "script": src, "cut": null, "at": "", "settings": settings});
        self.call("work_keep", a);
    }
    fn keep_as(&self, id: &Value, src: &str, settings: Value, path: &Path) -> Value {
        let a = json!({"id": id, "script": src, "cut": null, "at": "", "settings": settings, "path": path, "material": "PLA"});
        self.call("work_save", a)
    }
    fn open(&self, path: &Path) -> Value {
        self.call("work_open", json!({"path": path, "how": ""}))
    }
    fn refused(&self, src: &str) -> String {
        let r = self.try_call("build", json!({"script": src}));
        r.err().unwrap_or_else(|| panic!("it built: {src}"))
    }
    fn poll(&self) -> Value {
        self.call("poll", json!({"chat": 0}))
    }
    /// Wait until a job is no longer at work, and give back how it ended.
    fn done(&self, of: &[&str]) -> Value {
        let began = Instant::now();
        loop {
            let all = self.poll();
            let now = of.iter().fold(&all, |v, k| &v[*k]);
            if now["running"] != true {
                return now.clone();
            }
            assert!(
                began.elapsed() < Duration::from_secs(180),
                "{of:?} never ended"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn save(&self, name: &str, kind: &str, more: Value) -> Vec<u8> {
        let to = self.dir.join(name);
        let mut a = json!({"path": to, "kind": kind});
        for (k, v) in more.as_object().into_iter().flatten() {
            a[k] = v.clone();
        }
        self.call("save", a);
        std::fs::read(to).unwrap()
    }
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}
fn close(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b} within {by}");
}
/// As the Print tab asks.
fn bed(machine: &str) -> Value {
    json!({"plan": {"pieces": {}, "scale": 1.0, "apart": false}, "machine": machine, "material": "PLA",
        "settings": {"layer": 0.2, "walls": 3, "infill": 15.0, "shells": 4, "supports": false, "brim": false, "speed": 100.0}})
}

// ---- the six people ----

#[test]
fn a_beginner_prints_a_phone_stand() {
    let w = window();
    let first = w.start();
    assert_eq!(
        first["name"], "Phone stand",
        "there is something to begin with"
    );
    let src = first["script"].as_str().unwrap().to_string();
    let m = w.build(&src);
    let width = |m: &Value| num(&m["max"][2]) - num(&m["min"][2]);
    close(width(&m), 70.0, 0.1);

    // Dragging a slider builds with a value; letting go writes it down.
    let live = w.call("build", json!({"script": src, "set": {"width": 90.0}}));
    close(width(&live["model"]), 90.0, 0.1);
    let src = w.call(
        "bake",
        json!({"script": src, "name": "width", "value": 90.0, "whole": false}),
    );
    let src = src.as_str().unwrap().to_string();
    close(width(&w.build(&src)), 90.0, 0.1);

    // It is on the bed, nothing stands in the way, and slicing ends in a file.
    let plate = w.call("plate", bed("Prusa MK4"));
    assert_eq!(plate["bodies"].as_array().unwrap().len(), 1);
    assert_eq!(plate["check"]["blocked"], false, "{plate}");
    w.call("slice", bed("Prusa MK4"));
    let sliced = w.done(&["slice"]);
    assert!(sliced["error"].is_null(), "{sliced}");
    assert!(num(&sliced["summary"]["grams"]) > 5.0, "{sliced}");
    let gcode = String::from_utf8(w.save("stand.gcode", "gcode", json!({}))).unwrap();
    assert!(gcode.lines().filter(|l| l.starts_with("G1")).count() > 1000);
    let more = bed("Prusa MK4");
    assert_eq!(&w.save("stand.3mf", "3mf", more)[..2], b"PK");

    // The next day it is as it was left, though it was never saved.
    w.keep(&first["id"], &src, json!({"material": "PLA"}));
    let dir = w.dir.clone();
    drop(w);
    assert_eq!(at(&dir).start()["script"], json!(src));
}

const BRACKET: &str = r#"let wide = param("width", 60.0, 40.0, 120.0);
let t = 6.0;
let b = box(wide, 40, t).move(0, 20, 0) + box(wide, t, 50).move(0, t / 2, 0);
b = b.round_edges([[0, t, t]], 4);
for x in [-1, 1] {
  b = b.hole([x * (wide / 2 - 12), 26, t], [0, 0, 1], 6.6);
  b = b.hole([x * (wide / 2 - 12), t, 36], [0, 1, 0], 6.6);
}
part("bracket", b);
made_of("bracket", "6061");
let held = #{ part: "bracket", detail: "quick",
  holds: [#{ Box: #{ lo: [-wide / 2 - 1, -0.5, -1], hi: [wide / 2 + 1, 0.5, 51] } }],
  loads: [#{ Force: #{ at: [0, 26, t], newtons: [0, 0, -200], spread_mm: 10 } }] };
goal("safety >= 2", held);
goal("weight < 120 g");"#;

#[test]
fn a_machine_designer_makes_a_bracket_for_a_shop() {
    let w = window();
    w.build(BRACKET);
    let f = w.call("facts", json!({}));
    let p = &f["parts"][0];
    assert_eq!(p["material"], "6061-T6 aluminium", "{p}");
    let holes: Vec<f64> = (p["rounds"].as_array().unwrap().iter())
        .filter(|r| r["hole"] == true)
        .map(|r| num(&r["diameter"]))
        .collect();
    let through = holes.iter().filter(|d| (**d - 6.6).abs() < 0.05).count();
    assert_eq!(through, 4, "{holes:?}");

    // Whether it holds, and whether a shop can make it.
    w.call("goals_run", json!({"material": "PLA"}));
    let ran = w.done(&["goals"]);
    assert!(ran["error"].is_null(), "{ran}");
    let goals = w.call("goals", json!({"material": "PLA"}));
    for g in goals.as_array().unwrap() {
        assert_eq!(g["state"], "pass", "{g}");
    }
    let shop = w.call("making", json!({}));
    let ways = shop["pieces"][0]["ways"].as_array().unwrap();
    assert!(ways.iter().any(|w| w["process"] == "mill"), "{shop}");

    // The drawing sees the size the model has, and follows a change.
    let ask = json!({"do": "views", "views": [{"spec": {"right": [1, 0, 0], "up": [0, 0, 1]}, "pins": []}]});
    let d = w.call("drawing", ask);
    close(num(&d["max"][0]) - num(&d["min"][0]), 60.0, 0.01);
    let stamp = |w: &Window| w.call("drawing", json!({"do": "stamp"}))["stamp"].clone();
    let before = stamp(&w);
    w.build(&BRACKET.replace("60.0, 40.0", "80.0, 40.0"));
    assert_ne!(stamp(&w), before, "the drawing knows it is out of date");
    // The answer belongs to the bracket that was tested.
    let goals = w.call("goals", json!({"material": "PLA"}));
    assert_eq!(goals[0]["state"], "stale", "{goals}");
    let step = w.save("bracket.step", "step", json!({}));
    assert!(step.starts_with(b"ISO-10303-21"));
}

const PEDALS: &str = r##"let r = 30.0;
part("frame", box(200, 60, 8).move(60, 0, -8.5), "#555555");
part("pedal", hull([cylinder(8, 8), cylinder(8, 8).move(r, 0, 0)]), "#e08a3c");
part("rod", hull([cylinder(6, 6), cylinder(6, 6).move(90, 0, 0)]).move(r, 0, 8.3));
part("slide", box(24, 20, 7.8).move(r + 90, 0, 0.2));
for p in ["frame", "pedal", "rod", "slide"] { made_of(p, "7075"); }
fix("frame");
hinge("pivot", "frame", "pedal", [0, 0, 0], [0, 0, 1]);
hinge("clevis", "pedal", "rod", [r, 0, 8], [0, 0, 1]);
hinge("end", "rod", "slide", [r + 90, 0, 8], [0, 0, 1]);
slider("bore", "frame", "slide", [r + 90, 0, 4], [1, 0, 0]);
motor_speed("pivot", 60, 0.05);
motion_time(1);
goal("no collisions");
goal("weight < 900 g");"##;

#[test]
fn a_race_team_member_moves_an_assembly() {
    let w = window();
    let m = w.build(PEDALS);
    assert_eq!(
        (m["parts"].as_array().unwrap().len(), &m["joints"]),
        (4, &json!(4))
    );
    assert_eq!(w.call("facts", json!({}))["clashes"], json!([]));
    w.call(
        "sim_run",
        json!({"kind": "motion", "settings": {}, "material": "PLA"}),
    );
    let ran = w.done(&["sims", "motion"]);
    assert!(ran["error"].is_null(), "{ran}");
    let r = w.call("sim_report", json!({"kind": "motion"}));
    assert_eq!(r["hits"], json!([]), "{r}");
    w.call("goals_run", json!({"material": "PLA"}));
    w.done(&["goals"]);
    let goals = w.call("goals", json!({"material": "PLA"}));
    assert!(
        (goals.as_array().unwrap().iter()).all(|g| g["state"] == "pass"),
        "{goals}"
    );

    // Something put in the way is found by moving, not by looking.
    let post = PEDALS.replace(
        "fix(\"frame\");",
        "part(\"post\", cylinder(4, 8).move(0, 34, 0)); made_of(\"post\", \"7075\"); fix(\"post\"); fix(\"frame\");",
    );
    w.build(&post);
    assert_eq!(w.call("facts", json!({}))["clashes"], json!([]));
    w.call("goals_run", json!({"material": "PLA"}));
    w.done(&["goals"]);
    let goals = w.call("goals", json!({"material": "PLA"}));
    assert_eq!(goals[0]["state"], "fail", "{goals}");
}

#[test]
fn someone_opens_a_customers_file() {
    let (theirs, w) = (window(), window());
    theirs.build("part(\"housing\", box(40, 30, 20) - cylinder(5, 30).move(0, 0, -5));");
    let open = |kind: &str| {
        theirs.save(&format!("housing.{kind}"), kind, json!({}));
        let path = theirs.dir.join(format!("housing.{kind}"));
        let told = w.try_call("import_open", json!({"path": path}))?;
        let name = w.call("import_keep", json!({}));
        Ok::<_, String>((told, name.as_str().unwrap().to_string()))
    };
    for kind in ["stl", "3mf"] {
        let (told, name) = open(kind).unwrap();
        assert_eq!(told["parts"].as_array().unwrap().len(), 1, "{told}");
        // Worked on as any solid: another hole, and what it weighs.
        let src =
            format!("part(\"h\", import_part(\"{name}\") - cylinder(2, 60).move(14, 0, -20));");
        let v = num(&w.build(&src)["volume"]);
        let pi = std::f64::consts::PI;
        close(v, 24000.0 - pi * 25.0 * 20.0 - pi * 4.0 * 20.0, 25.0);
        // The model takes the file along to another place.
        let to = w.dir.join(format!("{kind}/mine.rhai"));
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        w.call("save", json!({"path": to, "kind": "script", "script": src}));
        assert!(std::fs::read_dir(to.parent().unwrap()).unwrap().count() > 1);
    }
    match open("step") {
        Ok((told, _)) => assert_eq!(told["parts"].as_array().unwrap().len(), 1),
        // Built without the exact engine it says so, and offers a way on.
        Err(e) => assert!(!cfg!(feature = "exact") && e.contains("STEP"), "{e}"),
    }
    // What is no CAD file, is cut short, or is gone, is refused in words.
    let bad = w.dir.join("bad.stl");
    for data in [&b""[..], b"solid x\nfacet", b"\0\0\0\0", &[7; 90]] {
        std::fs::write(&bad, data).unwrap();
        let e = w.try_call("import_open", json!({"path": bad})).unwrap_err();
        assert!(e.len() > 15 && !e.contains("inside Tessel"), "{e}");
    }
    std::fs::remove_file(&bad).unwrap();
    assert!(w.try_call("import_open", json!({"path": bad})).is_err());
}

const TRAY: &str = r#"let deep = param("depth", 20.0, 10.0, 40.0);
let s = sheet_metal(rect(100, 60), 2, #{ radius: 2, k: 0.4 });
s = s.flange([50, 0, 0], deep);
s = s.flange([-50, 0, 0], deep);
s = s - cylinder(3, 10).move(0, 0, -4);
part("tray", s);
made_of("tray", "5052");"#;

#[test]
fn a_sheet_metal_designer_gets_a_flat_pattern() {
    let w = window();
    let m = w.build(TRAY);
    close(num(&m["max"][2]), 20.0, 1e-3);
    let flat = |w: &Window| {
        let f = w.call("making_flat", json!({"part": 0}));
        let wide = |k: usize| num(&f["hi"][k]) - num(&f["lo"][k]);
        [wide(0), wide(1)]
    };
    // Two legs of 20 and a base of 100 outside, less two bends: each takes
    // away 2 (r + t) - pi / 2 (r + k t), the usual bend deduction.
    let less = 2.0 * 4.0 - std::f64::consts::FRAC_PI_2 * (2.0 + 0.4 * 2.0);
    let [long, wide] = flat(&w);
    close(long, 140.0 - 2.0 * less, 0.01);
    close(wide, 60.0, 0.01);
    // The slider moves the flat pattern with it.
    w.build(&TRAY.replace("20.0, 10.0", "30.0, 10.0"));
    close(flat(&w)[0], 160.0 - 2.0 * less, 0.01);
    let dxf = w.call("flat_pattern", json!({"part": 0}));
    assert!(dxf.as_str().unwrap().contains("SECTION"));
    let shop = w.call("making", json!({}));
    assert_eq!(shop["pieces"][0]["best"], "sheet", "{shop}");
    // A flange with nowhere to stand is refused, and says which.
    let e = w.refused(&TRAY.replace("[50, 0, 0], deep", "[50, 0, 0], 1"));
    assert!(e.len() > 20, "{e}");
}

const MOTOR_MOUNT: &str = r#"let t = 6.0;
let holes = [[-15, -15, t], [15, -15, t], [-15, 15, t], [15, 15, t]];
part("plate", box(50, 50, t).hole(holes, [0, 0, 1], 4.5));
made_of("plate", "6061");
for i in 0..4 {
  let p = holes[i];
  part(`screw ${i + 1}`, stock("ISO 4762", "M4x16").move(p[0], p[1], t));
}
goal("weight < 60 g");
goal("weight < 60 g", #{ part: "plate" });"#;

/// One count of bought parts, wherever it is read.
#[test]
fn bought_parts_are_the_same_in_every_list() {
    let w = window();
    let m = w.build(MOTOR_MOUNT);
    assert_eq!(m["parts"].as_array().unwrap().len(), 5);
    let bill = w.call("assembly", json!({"do": "bill"}));
    let text = bill.to_string();
    let bought: Vec<&Value> = find_rows(&bill)
        .into_iter()
        .filter(|r| r["kind"] == "bought")
        .collect();
    assert_eq!(bought.len(), 1, "{text}");
    assert_eq!(bought[0]["count"], 4, "{text}");
    let table = w.call("drawing", json!({"do": "parts"}));
    let rows = table["parts"].as_array().unwrap();
    let screws = rows.iter().find(|r| r["aid"] == true).unwrap();
    assert_eq!(screws["quantity"], 4, "{table}");
    assert_eq!(screws["grams"], bought[0]["grams"]);
    // The printer gets the plate alone, and so does the shop.
    let bed = w.call("plate", bed("Prusa MK4"));
    assert_eq!(bed["bodies"].as_array().unwrap().len(), 1, "{bed}");
    let shop = w.call("making", json!({}));
    assert_eq!(shop["pieces"].as_array().unwrap().len(), 1);
    assert_eq!(shop["skipped"].as_array().unwrap().len(), 4);
    // Goals weigh what is made, and say so in the report.
    let goals = w.call("goals", json!({"material": "PLA"}));
    assert_eq!(goals[0]["figure"], goals[1]["figure"], "{goals}");
    let page = w.call(
        "report_page",
        json!({"paper": {}, "script": MOTOR_MOUNT, "material": "PLA"}),
    );
    let page = page["html"].as_str().unwrap();
    assert!(
        page.contains("ISO 4762") && page.contains("M4"),
        "no screws in the report"
    );
}
fn find_rows(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(l) => l.iter().flat_map(find_rows).collect(),
        Value::Object(o) if o.contains_key("count") && o.contains_key("kind") => vec![v],
        Value::Object(o) => o.values().flat_map(find_rows).collect(),
        _ => Vec::new(),
    }
}

/// Plates, painted places and goals that were checked come back from a file,
/// here and on another computer; another project in between takes nothing.
#[test]
fn a_project_comes_back_whole() {
    let w = window();
    let id = w.start()["id"].clone();
    w.build(BAR);
    w.call("goals_run", json!({"material": "PLA"}));
    w.done(&["goals"]);
    let settings = json!({"machine": "Prusa MK4", "material": "PLA",
        "plan": {"pieces": {"bar": {"copies": 3, "turn": [[1, 0, 0], [0, 1, 0], [0, 0, 1]]}}, "scale": 1.0, "apart": false},
        "extras": {"dabs": [{"body": "bar", "at": [0, 0, 5], "r": 4, "what": "prop"}], "pauses": [{"z": 4.0, "what": "pause"}],
            "tools": {}, "more": [], "purge": 0}});
    let file = w.dir.join("bar.tessel");
    w.keep_as(&id, BAR, settings.clone(), &file);
    let state = |w: &Window| w.call("goals", json!({"material": "PLA"}))[0]["state"].clone();
    assert_eq!(state(&w), "pass");

    // Something else, then back.
    let other = w.call(
        "work_new",
        json!({"name": "Other", "script": "box(5, 5, 5)"}),
    );
    assert_ne!(other["id"], id);
    w.build("box(5, 5, 5)");
    assert_eq!(w.call("goals", json!({"material": "PLA"})), json!([]));
    let back = w.open(&file);
    assert_eq!((&back["id"], &back["settings"]), (&id, &settings), "{back}");
    w.build(back["script"].as_str().unwrap());
    assert_eq!(state(&w), "pass", "its test came back with it");
    let mut ask = bed("Prusa MK4");
    ask["plan"] = back["settings"]["plan"].clone();
    assert_eq!(w.call("plate", ask)["bodies"][0]["key"], "bar");

    let far = window();
    far.start();
    let there = far.open(&file);
    assert_eq!(there["settings"], settings);
    far.build(there["script"].as_str().unwrap());
    assert_eq!(state(&far), "pass");
}

/// Another program saves the file while it is open here.
#[test]
fn a_file_changed_underneath_costs_neither_side() {
    let w = window();
    let id = w.start()["id"].clone();
    let file = w.dir.join("part.rhai");
    let mine = "part(\"a\", box(10, 10, 10));";
    w.keep_as(&id, mine, json!({}), &file);
    assert!(w.call("work_watch", json!({}))["outside"].is_null());
    let theirs = "part(\"a\", box(20, 20, 20)); // theirs";
    std::fs::write(&file, theirs).unwrap();
    assert_eq!(w.call("work_watch", json!({}))["outside"], "changed");
    // Saving over it asks first.
    let own = "part(\"a\", box(10, 10, 11));";
    assert_eq!(w.keep_as(&id, own, json!({}), &file)["conflict"], true);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
    // Taking theirs leaves mine among the unsaved work.
    let now = w.call("work_open", json!({"path": file, "how": "saved"}));
    assert_eq!(now["script"], theirs);
    let list = w.call("work_list", json!({})).to_string();
    let kept = now["versions"].to_string() + list.as_str();
    assert!(
        kept.contains("not saved") || kept.contains("box(10, 10, 11)"),
        "{kept}"
    );
    // Gone altogether is noticed too, and nothing here is lost.
    std::fs::remove_file(&file).unwrap();
    assert_eq!(w.call("work_watch", json!({}))["outside"], "gone");
    assert_eq!(w.start()["script"], theirs);
}

// ---- what goes wrong ----

/// Whatever is typed, there is an answer: a sound model, or words that say
/// what is wrong. Never a crash, a hang or an empty message.
#[test]
fn nonsense_gets_an_answer() {
    let w = window();
    let good = "part(\"a\", box(10, 10, 10));";
    w.build(good);
    let mut bad = Vec::new();
    for src in [
        "",
        "   \n",
        "box(",
        "}",
        "part(\"a\", 5);",
        "box(0, 1, 1)",
        "box(-1, 1, 1)",
        "box(1e300, 1, 1)",
        "box(1.0 / 0.0, 1, 1)",
        "sphere(0.0 / 0.0)",
        "cylinder(\"a\", 5)",
        "cylinder(5, 0)",
        "param(\"w\", 5.0, 10.0, 1.0); box(1, 1, 1)",
        "loop { }",
        "fn f(x) { f(x + 1) } f(0)",
        "let a = []; loop { a.push(1); }",
        "let s = \"a\"; loop { s += s; }",
        "nothing()",
        "part(\"a\", nothing());",
        "part(\"\", box(1, 1, 1)); drop_part(\"b\");",
        "box(10, 10, 10).shell(20)",
        "box(10, 10, 10).round_edges(\"all\", 50)",
        "box(10, 10, 10).round_edges(\"all\", -1)",
        "box(10, 10, 10) - box(20, 20, 20).move(0, 0, -5)",
        "cylinder(5, 10).repeat(1000000, 20, 0, 0)",
        "box(1, 1, 1).repeat(-3, 5, 0, 0)",
        "gear(0, 0).extrude(5)",
        "gear(1, 1000000).extrude(5)",
        "gyroid(500, 500, 500, 0.5, 0.1)",
        "text(\"\", 10).extrude(1)",
        "text(\"a\", 0).extrude(1)",
        "polygon([[0, 0], [10, 10], [10, 0], [0, 10]]).extrude(5)",
        "polygon([[0, 0], [0, 0], [0, 0]]).extrude(5)",
        "polygon([]).extrude(5)",
        "spring(10, 1, 0.0, 5)",
        "spring(10, 1, 3, 1e9)",
        "circle(5).extrude(5, 1e9, 1)",
        "circle(5).revolve(0)",
        "circle(5).sweep([])",
        "circle(5).sweep([[0, 0, 0], [0, 0, 0]])",
        "loft([], [])",
        "part(\"a\", box(1, 1, 1)); part(\"a\", box(1, 1, 1));",
        "hinge(\"a\", \"b\", \"c\", [0, 0, 0], [0, 0, 1]); box(1, 1, 1)",
        "goal(\"weight < -5 g\"); box(1, 1, 1)",
        "box(1, 1, 1).rotate(1e308, 0, 0).move(1e308, 0, 0)",
        "sphere(1e-12)",
        "import_part(\"../../etc/passwd\")",
        "import_part(\"\")",
    ] {
        let began = Instant::now();
        let mut say = |why: String| bad.push(format!("{src}: {why}"));
        match w.try_call("build", json!({"script": src})) {
            Ok(r) => {
                let m = &r["model"];
                let sound = m["volume"].as_f64().is_some_and(|v| v >= 0.0)
                    && ["min", "max"]
                        .iter()
                        .all(|k| (0..3).all(|i| m[*k][i].as_f64().is_some()));
                if !sound {
                    say(format!("built {} to {}", m["min"], m["max"]));
                }
            }
            Err(e) => {
                let inside = ["inside Tessel", "panicked"];
                if e.trim().len() <= 8 || inside.iter().any(|i| e.contains(i)) {
                    say(e);
                }
            }
        }
        let took = began.elapsed().as_secs_f64();
        if took > 10.0 {
            bad.push(format!("{src}: {took:.0} s"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    // And it goes on as if nothing had been.
    close(num(&w.build(good)["volume"]), 1000.0, 1e-6);
}

/// A script that does not build leaves the last model in place, whole.
#[test]
fn a_mistake_does_not_cost_the_model() {
    let w = window();
    let id = w.start()["id"].clone();
    w.build("part(\"a\", box(10, 10, 10));");
    let e = w.refused("part(\"a\", box(10, 10, ));");
    assert!(e.contains("line 1"), "{e}");
    let f = w.call("facts", json!({}));
    close(num(&f["volume_mm3"]), 1000.0, 1e-6);
    // What was typed is kept too, mistake and all.
    w.keep(&id, "part(\"a\", box(10, 10, ));", json!({}));
    let dir = w.dir.clone();
    drop(w);
    let back = at(&dir);
    assert_eq!(back.start()["script"], "part(\"a\", box(10, 10, ));");
}

#[test]
fn calls_with_nothing_or_the_wrong_thing_are_refused_in_words() {
    let w = window();
    for name in [
        "facts",
        "check",
        "plate",
        "slice",
        "flow",
        "stress",
        "sim_run",
        "goals",
        "goals_run",
        "making",
        "flat_pattern",
        "drawing",
        "clearance",
        "save",
        "open",
        "lay",
        "build",
        "try",
        "pieces",
        "bake",
        "printer_connect",
        "printer_do",
        "printer_send",
        "import_open",
        "import_keep",
        "chat_open",
        "explore_start",
        "no_such_call",
        "",
    ] {
        for a in [
            json!({}),
            json!(null),
            json!([]),
            json!({"script": 5, "plan": "x", "settings": [], "kind": {}}),
        ] {
            let e = w.try_call(name, a.clone()).err();
            let e = e.unwrap_or_else(|| panic!("{name} took {a} without a model"));
            assert!(e.len() > 8 && !e.contains("inside Tessel"), "{name}: {e:?}");
        }
    }
    for name in [
        "mesh",
        "live",
        "plate",
        "try",
        "thickness",
        "toolpaths",
        "field",
        "stress",
        "streamlines",
        "motion",
        "heat",
        "file:../../etc/passwd",
        "file:",
        "rake:",
        "nothing",
    ] {
        assert!(w.app.bin(name).is_err(), "{name}");
    }
}

/// From a grain to a ship: built, measured and laid on the bed, and what will
/// not print is said to be so.
#[test]
fn very_small_and_very_large_things_are_measured_right() {
    let w = window();
    for side in [0.01f64, 0.1, 1.0, 1e3, 1e5] {
        let m = w.build(&format!(
            "part(\"a\", box({side:?}, {side:?}, {side:?}) - cylinder({:?}, {:?}).move(0, 0, {:?}));",
            side / 4.0,
            side * 3.0,
            -side
        ));
        let want = side.powi(3) * (1.0 - std::f64::consts::PI / 16.0);
        close(num(&m["volume"]) / want, 1.0, 0.01);
        let plate = w.call("plate", bed("Prusa MK4"));
        let issues = plate["check"]["issues"].as_array().unwrap();
        if side < 0.2 || side > 500.0 {
            assert!(
                issues
                    .iter()
                    .any(|i| i["level"] == "stop" || i["level"] == "warn"),
                "{side} mm is not questioned: {plate}"
            );
        }
        let sliced = w.try_call("slice", bed("Prusa MK4"));
        if sliced.is_ok() {
            let end = w.done(&["slice"]);
            assert!(end["error"].is_string() || end["summary"].is_object());
        } else {
            assert!(side > 200.0, "{side} mm: {sliced:?}");
        }
    }
}

#[test]
fn five_hundred_parts_stay_workable() {
    let w = window();
    let src = "for i in 0..500 { part(`post ${i}`, box(4, 4, 6 + i % 7).move((i % 25) * 6, (i / 25).to_int() * 6, 0)); }";
    let began = Instant::now();
    let m = w.build(src);
    assert_eq!(m["parts"].as_array().unwrap().len(), 500);
    assert_eq!(
        w.call("facts", json!({}))["parts"]
            .as_array()
            .unwrap()
            .len(),
        500
    );
    w.app.bin("mesh").unwrap();
    w.call("clearance", json!({"least": 1.0, "pair": null}));
    w.call("plate", bed("Prusa MK4"));
    w.call("check", json!({"machine": "Prusa MK4", "material": "PLA"}));
    w.call("drawing", json!({"do": "parts"}));
    let took = began.elapsed().as_secs_f64();
    println!("500 parts: {took:.1} s");
    assert!(took < 40.0, "{took:.0} s");
}

/// Copies that never meet used to be joined one after another: a sheet of
/// 1600 holes took a minute and a half and then gave up.
#[test]
fn patterns_of_many_copies_are_quick_and_whole() {
    let w = window();
    let began = Instant::now();
    let m = w.build("box(410, 410, 5) - cylinder(2, 9).move(0, 0, -2).grid(40, 40, 10, 10)");
    let v = num(&m["volume"]);
    let pi = std::f64::consts::PI;
    close(v, 410.0 * 410.0 * 5.0 - 1600.0 * 4.0 * pi * 5.0, 1500.0);
    // Copies that do meet become one body, and nothing is counted twice.
    let m = w.build("box(10, 10, 10).repeat(200, 5, 0, 0)");
    close(num(&m["volume"]), 100.0 * 1005.0, 0.1);
    let f = w.call("facts", json!({}));
    assert_eq!(f["parts"][0]["loose"], json!([]));
    let took = began.elapsed().as_secs_f64();
    assert!(took < 20.0, "{took:.0} s");
}

const BAR: &str = r#"part("bar", box(100, 10, 10)); made_of("bar", "6061");
let held = #{ part: "bar", detail: "quick",
  holds: [#{ Box: #{ lo: [-51, -6, -1], hi: [-50, 6, 11] } }],
  loads: [#{ Force: #{ at: [50, 0, 5], newtons: [0, 0, -100], spread_mm: 4 } }] };
goal("bend < 1 mm", held);"#;

/// Stop is pressed at once, a little later, and late. Each time the job ends,
/// says no more than that it was stopped, and the next one runs whole.
#[test]
fn stop_works_at_every_moment() {
    let w = window();
    w.build(BAR);
    let flow = json!({"settings": {"direction": "+x", "speed": 10.0, "fluid": "air", "cells": 16, "ground": false, "passes": 1.0}, "device": "cpu"});
    let stress = json!({"settings": {"part": "bar", "detail": "quick",
        "holds": [{"Box": {"lo": [-51, -6, -1], "hi": [-50, 6, 11]}}],
        "loads": [{"Force": {"at": [50, 0, 5], "newtons": [0, 0, -100], "spread_mm": 4}}]}, "material": "PLA"});
    let heat = json!({"kind": "heat", "material": "PLA", "settings": {"part": "bar", "watts": 5.0, "detail": "quick", "surfaces": [{"Film": {"on": "All", "w_m2k": 8, "celsius": 25}}]}});
    let jobs = [
        (
            "slice",
            bed("Prusa MK4"),
            "slice_stop",
            json!({}),
            vec!["slice"],
            "summary",
        ),
        (
            "stress",
            stress,
            "stress_stop",
            json!({}),
            vec!["stress"],
            "report",
        ),
        ("flow", flow, "flow_stop", json!({}), vec!["flow"], "report"),
        (
            "sim_run",
            heat,
            "sim_stop",
            json!({"kind": "heat"}),
            vec!["sims", "heat"],
            "",
        ),
        (
            "goals_run",
            json!({"material": "PLA"}),
            "goals_stop",
            json!({}),
            vec!["goals"],
            "",
        ),
    ];
    for (go, ask, stop, more, at, answer) in &jobs {
        for wait in [0, 1, 8, 60, 250] {
            w.call(go, ask.clone());
            std::thread::sleep(Duration::from_millis(wait));
            let pressed = Instant::now();
            w.call(stop, more.clone());
            let end = w.done(at);
            let took = pressed.elapsed().as_secs_f64();
            assert!(took < 5.0, "{go} went on {took:.1} s after Stop");
            if let Some(e) = end["error"].as_str() {
                assert!(e.to_lowercase().contains("stop"), "{go}: {e}");
            }
        }
        // Pressed with nothing at work, it does nothing to the next run.
        w.call(stop, more.clone());
        w.call(go, ask.clone());
        let end = w.done(at);
        assert!(end["error"].is_null(), "{go} after Stop: {end}");
        if !answer.is_empty() {
            assert!(end[*answer].is_object(), "{go} gave nothing: {end}");
        }
    }
}

/// The model changes while its test runs: the answer that comes belongs to
/// the shape that was tested, and says so.
#[test]
fn a_model_changed_under_a_test_is_not_given_its_answer() {
    let w = window();
    w.build(BAR);
    w.call("goals_run", json!({"material": "PLA"}));
    w.build(&BAR.replace("box(100, 10, 10)", "box(100, 10, 4)"));
    let end = w.done(&["goals"]);
    assert!(end["error"].is_null(), "{end}");
    let goals = w.call("goals", json!({"material": "PLA"}));
    assert_ne!(goals[0]["state"], "pass", "{goals}");
    // Closing in the middle of everything is quick.
    w.call("goals_run", json!({"material": "PLA"}));
    let began = Instant::now();
    w.app.stop_all();
    w.done(&["goals"]);
    assert!(began.elapsed() < Duration::from_secs(5));
}

/// Two builds at once, as when a slider is dragged: the last asked for wins.
#[test]
fn the_last_of_many_builds_is_the_one_on_show() {
    let w = window();
    std::thread::scope(|s| {
        for i in 1..=12 {
            let w = &w;
            s.spawn(move || {
                let src = format!("part(\"a\", box({i}, 1, 1));");
                let _ = w.try_call("build", json!({"script": src}));
            });
            std::thread::sleep(Duration::from_millis(3));
        }
    });
    let m = w.build("part(\"a\", box(99, 1, 1));");
    close(num(&m["volume"]), 99.0, 1e-6);
    close(num(&w.call("facts", json!({}))["volume_mm3"]), 99.0, 1e-6);
}

/// No printer there and nobody to ask: it is said in seconds, and the app
/// goes on.
#[test]
fn without_a_network_or_an_agent_it_says_so() {
    let w = window();
    w.build("part(\"a\", box(10, 10, 10));");
    let printer = json!({"name": "x", "ip": "127.0.0.1", "serial": "X", "model": "A1",
        "access_code": "12345678", "mqtt_port": 9, "ftps_port": 9});
    let began = Instant::now();
    let e = w
        .try_call("printer_connect", json!({"printer": printer}))
        .unwrap_err();
    assert!(e.len() > 15, "{e}");
    assert!(began.elapsed() < Duration::from_secs(20));
    // A sign-in folder that holds no sign-in.
    let account = json!({"id": "x", "tool": "nobody", "label": "", "dir": w.dir.join("none"), "ready": false, "detail": ""});
    let asked = w.try_call(
        "ask",
        json!({"text": "Make it wider", "script": "box(1, 1, 1)", "machine": "", "material": "", "account": account}),
    );
    if asked.is_ok() {
        let chat = w.done(&["chat"]);
        let last = chat["items"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["kind"], "error", "{chat}");
    }
    close(num(&w.call("facts", json!({}))["volume_mm3"]), 1000.0, 1e-6);
}
