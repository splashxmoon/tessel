//! The Print tab's own calls: plates, painted places, filaments, profiles,
//! tuning prints and files for other slicers.
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tessel::api::{App, Secrets};

struct Desk(Arc<App>, PathBuf);
impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}
fn desk(name: &str, script: &str) -> Desk {
    let dir = std::env::temp_dir().join(format!("tessel-desk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let a = App::new(
        dir.clone(),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    );
    a.call("build", &json!({"script": script, "params": {}}))
        .unwrap();
    Desk(a, dir)
}
impl Desk {
    fn ask(&self, more: Value) -> Value {
        let mut q = json!({"plan": {"pieces": {}, "scale": 1, "apart": false}, "machine": "Prusa MK4",
            "material": "PLA", "settings": tessel::slicer::Settings::default(), "sheet": 0});
        for (k, v) in more.as_object().unwrap() {
            q[k] = v.clone();
        }
        q
    }
    fn go(&self, name: &str, more: Value) -> Value {
        self.0
            .call(name, &self.ask(more))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    }
    fn no(&self, name: &str, more: Value) -> String {
        self.0.call(name, &self.ask(more)).unwrap_err()
    }
    fn slice(&self, more: Value) -> Value {
        let what = more.to_string();
        let t = std::time::Instant::now();
        self.go("slice", more);
        for _ in 0..1200 {
            let s = self.0.call("poll", &json!({})).unwrap()["slice"].clone();
            if s["running"] == false {
                println!("{:?} for {what}", t.elapsed());
                return s;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("it never ended")
    }
}

#[test]
fn what_does_not_fit_goes_on_more_plates() {
    let d = desk("sheets", "box(60, 60, 5)");
    let key = d.go("plate", json!({}))["bodies"][0]["key"].clone();
    let up = json!([[1, 0, 0], [0, 1, 0], [0, 0, 1]]);
    let plan = json!({"pieces": {key.as_str().unwrap(): {"copies": 25, "turn": up}}, "scale": 1, "apart": false});
    let n = d.go("print_sheets", json!({"plan": plan}));
    let n: Vec<u64> = n
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert!(n.len() >= 3 && n.iter().sum::<u64>() == 25, "{n:?}");
    let last = d.go("plate", json!({"plan": plan, "sheet": n.len() - 1}));
    assert_eq!(
        last["spots"].as_array().unwrap().len() as u64,
        n[n.len() - 1]
    );
    let first = d.go("plate", json!({"plan": plan}));
    assert_eq!(first["check"]["blocked"], false);
    assert!(d.slice(json!({"plan": plan, "sheet": 1}))["error"].is_null());
    // Without naming a plate nothing is quietly left out.
    assert!(
        d.no("slice", json!({"plan": plan, "sheet": null}))
            .contains("Not everything fits")
    );
}

#[test]
fn a_painted_place_stays_on_the_piece_when_it_turns() {
    let d = desk("paint", "box(10, 10, 20) + box(40, 10, 4).move(0, 0, 20)");
    let key = d.go("plate", json!({}))["bodies"][0]["key"].clone();
    let at = d.go("print_spot", json!({"piece": 0, "at": [15.0, 0.0, 20.0]}));
    assert_eq!(at["body"], key);
    let dab = json!({"body": key, "at": at["at"], "r": 5, "what": "prop"});
    let extras = json!({"dabs": [dab]});
    let p = d.go("plate", json!({"extras": extras}));
    let there = &p["dabs"][0]["at"];
    assert!(
        (there[0].as_f64().unwrap() - 15.0).abs() < 1e-6
            && (there[2].as_f64().unwrap() - 20.0).abs() < 1e-6
    );
    let props = |v: &Value| v["summary"]["kinds"][4][1].as_f64().unwrap();
    assert!(props(&d.slice(json!({}))) == 0.0);
    assert!(props(&d.slice(json!({"extras": extras}))) > 0.05);
    // Upside down the same place is at the bottom.
    let turn = json!([[1, 0, 0], [0, -1, 0], [0, 0, -1]]);
    let plan = json!({"pieces": {key.as_str().unwrap(): {"copies": 1, "turn": turn}}, "scale": 1, "apart": false});
    let p = d.go("plate", json!({"extras": extras, "plan": plan}));
    assert!(
        (p["dabs"][0]["at"][2].as_f64().unwrap() - 4.0).abs() < 1e-6,
        "{}",
        p["dabs"]
    );
}

const TWO: &str = "part(\"Body\", box(30, 30, 6)); part(\"Badge\", box(10, 10, 6).move(20, 0, 0));";

#[test]
fn parts_in_two_filaments_and_what_that_throws_away() {
    let d = desk("tools", TWO);
    let one = d.slice(json!({}));
    assert_eq!(one["summary"]["changes"], 0);
    let extras = json!({"tools": {"Badge": 1}, "more": ["PETG"]});
    let two = d.slice(json!({"extras": extras, "machine": "Bambu Lab P1S"}));
    let s = &two["summary"];
    assert!(
        s["changes"].as_u64().unwrap() > 20 && s["waste"].as_f64().unwrap() > 3.0,
        "{s}"
    );
    assert_eq!(s["tools"].as_array().unwrap().len(), 2);
    // The window gets the filament of each line with its kind.
    let b = d.0.bin("toolpaths").unwrap();
    let n = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
    let kinds: Vec<f32> = b[b.len() - n * 20..]
        .chunks_exact(20)
        .map(|c| f32::from_le_bytes(c[16..].try_into().unwrap()))
        .collect();
    assert!(kinds.iter().any(|k| *k >= 16.0) && kinds.iter().all(|k| *k < 32.0));
}

#[test]
fn ways_up_come_with_reasons() {
    let d = desk("ways", "box(10, 10, 80)");
    let w = d.go("print_ways", json!({"piece": 0}));
    let w = w.as_array().unwrap();
    let best = &w[0];
    assert!(best["picks"].as_array().unwrap().contains(&json!("best")));
    // Lying down it is strong; standing up it snaps.
    assert!((best["high"].as_f64().unwrap() - 10.0).abs() < 0.01);
    let now = w
        .iter()
        .find(|w| w["picks"].as_array().unwrap().contains(&json!("now")))
        .unwrap();
    assert!(
        now["why"][0].as_str().unwrap().starts_with("Weaker"),
        "{now}"
    );
    assert!(best["slender"].as_f64() < now["slender"].as_f64());
}

#[test]
fn profiles_are_kept_used_and_given_back() {
    let d = desk("profiles", "box(20, 20, 10)");
    let mut p = d.go(
        "print_profile",
        json!({"what": "printer", "name": "Creality Ender 3"}),
    );
    p["name"] = json!("Desk test Ender 0.6");
    p["nozzle"] = json!(0.6);
    let l = d.go("print_keep", json!({"what": "printer", "value": p}));
    assert!(
        l["machines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["name"] == "Desk test Ender 0.6" && m["own"] == true)
    );
    let mut set = json!(tessel::slicer::Settings::default());
    set["layer"] = json!(0.3);
    let s = d.slice(json!({"machine": "Desk test Ender 0.6", "settings": set}));
    assert_eq!(s["summary"]["layers"], 33);
    // Another start of the app still has it.
    let again = App::new(
        d.1.clone(),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    );
    let l = again.call("print_profiles", &json!({})).unwrap();
    assert!(
        l["machines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["name"] == "Desk test Ender 0.6")
    );
    p["nozzle"] = json!(9.0);
    let e = d.no(
        "print_keep",
        json!({"what": "printer", "value": p, "was": "Desk test Ender 0.6"}),
    );
    assert!(e.contains("nozzle"), "{e}");
    p["name"] = json!("Prusa MK4");
    p["nozzle"] = json!(0.4);
    assert!(
        d.no("print_keep", json!({"what": "printer", "value": p}))
            .contains("comes with Tessel")
    );
    d.go(
        "print_drop",
        json!({"what": "printer", "name": "Desk test Ender 0.6"}),
    );
    // Settings of another slicer, from a file.
    let f = d.1.join("Strong.json");
    std::fs::write(
        &f,
        r#"{"type":"process","name":"Desk strong","wall_loops":"6"}"#,
    )
    .unwrap();
    let l = d.go("print_import", json!({"path": f}));
    assert_eq!(l["kept"], json!(["Desk strong"]));
    assert!(
        l["recipes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["set"]["walls"] == 6)
    );
}

#[test]
fn tuning_prints_are_cut_from_the_model() {
    let d = desk("tune", "box(60, 40, 10) - cylinder(6, 30)");
    let heat = d.go("print_tune", json!({"tune": "heat"}));
    let steps = heat["picks"].as_array().unwrap().len();
    assert!(steps >= 5, "{heat}");
    let s = d.slice(json!({"tune": "heat"}));
    assert_eq!(s["summary"]["layers"], steps * 40, "{s}");
    let out = d.1.join("t.gcode");
    d.go("save", json!({"kind": "gcode", "path": out}));
    let g = std::fs::read_to_string(&out).unwrap();
    for p in &heat["picks"].as_array().unwrap()[1..] {
        assert!(
            g.contains(&format!("M104 S{}\n", p["value"].as_f64().unwrap())),
            "{p}"
        );
    }
    let flow = d.go("print_tune", json!({"tune": "flow"}));
    assert_eq!(
        (&flow["samples"], flow["picks"].as_array().unwrap().len()),
        (&json!(7), 7)
    );
    assert!(d.slice(json!({"tune": "flow"}))["error"].is_null());
    let fit = d.go("print_tune", json!({"tune": "fit"}));
    assert!(
        fit["how"]
            .as_str()
            .unwrap()
            .contains("a hole from your model")
    );
    assert!(d.slice(json!({"tune": "fit", "machine": "Bambu Lab A1"}))["error"].is_null());
    assert!(
        d.no(
            "print_tune",
            json!({"tune": "heat", "machine": "Bambu Lab A1"})
        )
        .contains("Bambu Studio")
    );
}

/// What is in an uncompressed zip under a name.
fn inside(b: &[u8], name: &str) -> Option<String> {
    let mut at = 0;
    while b.get(at..at + 4) == Some(b"PK\x03\x04") {
        let n = u32::from_le_bytes(b[at + 18..at + 22].try_into().unwrap()) as usize;
        let l = u16::from_le_bytes(b[at + 26..at + 28].try_into().unwrap()) as usize;
        let from = at + 30 + l;
        if &b[at + 30..from] == name.as_bytes() {
            return Some(String::from_utf8(b[from..from + n].to_vec()).unwrap());
        }
        at = from + n;
    }
    None
}

#[test]
fn files_for_other_slicers_keep_every_choice() {
    let d = desk("files", TWO);
    let key = d.go("plate", json!({}))["bodies"][0]["key"].clone();
    let extras = json!({"tools": {"Badge": 1}, "more": ["PETG"], "pauses": [{"z": 3.0, "what": "pause"}],
        "dabs": [{"body": key, "at": [0, 0, 3], "r": 4, "what": "inside", "infill": 80, "walls": 5},
                 {"body": key, "at": [10, 0, 0], "r": 4, "what": "noprop"}]});
    let save = |whom: &str| {
        let f = d.1.join(format!("{whom}.3mf"));
        d.go(
            "print_save",
            json!({"path": f, "for": whom, "extras": extras}),
        );
        std::fs::read(&f).unwrap()
    };
    // Bambu Studio and OrcaSlicer: a part for each, named by its object.
    let b = save("bambu");
    let c = inside(&b, "Metadata/model_settings.config").unwrap();
    for w in [
        "key=\"extruder\" value=\"2\"",
        "subtype=\"modifier_part\"",
        "subtype=\"support_blocker\"",
        "key=\"sparse_infill_density\" value=\"80%\"",
        "key=\"wall_loops\" value=\"5\"",
    ] {
        assert!(c.contains(w), "{w} in {c}");
    }
    let m = inside(&b, "3D/3dmodel.model").unwrap();
    let ids: Vec<&str> = m
        .split("<object id=\"")
        .skip(1)
        .map(|s| s.split('"').next().unwrap())
        .collect();
    for id in c
        .split("<part id=\"")
        .skip(1)
        .map(|s| s.split('"').next().unwrap())
    {
        assert!(ids.contains(&id), "{id}");
    }
    // PrusaSlicer: one mesh, cut up by triangle numbers that add up.
    let p = save("prusa");
    let c = inside(&p, "Metadata/Slic3r_PE_model.config").unwrap();
    let m = inside(&p, "3D/3dmodel.model").unwrap();
    assert!(inside(&p, "Metadata/model_settings.config").is_none());
    let mut at = 0;
    for v in c.split("<volume firstid=\"").skip(1) {
        let mut q = v.split('"');
        assert_eq!(q.next().unwrap().parse::<usize>().unwrap(), at);
        at = q.nth(1).unwrap().parse::<usize>().unwrap() + 1;
    }
    assert_eq!(at, m.matches("<triangle ").count());
    for w in [
        "ParameterModifier",
        "SupportBlocker",
        "key=\"fill_density\" value=\"80%\"",
        "key=\"extruder\" value=\"2\"",
    ] {
        assert!(c.contains(w), "{w}");
    }
    assert!(
        inside(&p, "Metadata/Prusa_Slicer_custom_gcode_per_print_z.xml")
            .unwrap()
            .contains("M601")
    );
}

#[test]
fn a_print_never_starts_without_its_summary() {
    let d = desk("start", "box(20, 20, 10)");
    assert!(d.no("print_summary", json!({})).contains("Add a printer"));
    assert!(
        d.no("printer_send", json!({"start": true, "name": "x"}))
            .contains("Add a printer")
    );
}
