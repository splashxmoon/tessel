//! Nothing gets lost: every accident here is made to happen, and then looked
//! at through the calls the window makes.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use tessel::api::{App, Secrets};
use tessel::project::{disk, pack};

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tessel-project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(d).unwrap()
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
fn call(a: &Arc<App>, name: &str, v: Value) -> Value {
    a.call(name, &v).unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn start(a: &Arc<App>) -> Value {
    call(a, "work_start", json!({}))
}
/// Types a script, as the window does a moment after the last key.
fn keep(a: &Arc<App>, id: &Value, script: &str) -> Value {
    call(
        a,
        "work_keep",
        json!({"id": id, "script": script, "cut": null, "at": ""}),
    )
}
fn save(a: &Arc<App>, id: &Value, script: &str, path: &Path) -> Value {
    let v =
        json!({"id": id, "script": script, "cut": null, "at": "", "path": path, "material": "PLA"});
    call(a, "work_save", v)
}
fn open(a: &Arc<App>, path: &Path, how: &str) -> Value {
    call(a, "work_open", json!({"path": path, "how": how}))
}
fn version(id: &str, parent: &str, at: u64, script: &str) -> Value {
    json!({"id": id, "parent": parent, "at": at, "label": "Edit", "script": script})
}

#[test]
fn the_first_start_and_what_older_versions_kept() {
    let dir = scratch("first");
    let a = app(&dir.join("new"));
    let w = start(&a);
    assert_eq!(w["name"], "Phone stand");
    assert_eq!(w["dirty"], false);
    // Asked twice, as when the window is loaded again, it is the same work.
    assert_eq!(start(&a)["id"], w["id"]);

    let old = dir.join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("session.rhai"), "box(1, 2, 3)").unwrap();
    std::fs::write(old.join("drawing.json"), r#"{"ents":[{"k":"line"}]}"#).unwrap();
    let w = start(&app(&old));
    assert_eq!(w["script"], "box(1, 2, 3)");
    assert_eq!(w["drawing"]["ents"][0]["k"], "line");
    assert_eq!(w["dirty"], true, "it is in no file yet");
}

/// Runs as a program of its own, and types until it is killed.
#[test]
#[ignore = "started by the tests below"]
fn typist() {
    let dir = PathBuf::from(std::env::var("TYPIST").unwrap());
    let a = app(&dir);
    let w = start(&a);
    let file = std::env::var("TYPIST_FILE").map(PathBuf::from);
    let w = match &file {
        Ok(f) => open(&a, f, ""),
        Err(_) => w,
    };
    for n in 0..1_000_000 {
        keep(&a, &w["id"], &format!("box({n}, 1, 1)"));
        // Swapped in, or the kill can leave it empty.
        std::fs::write(dir.join("typing"), n.to_string()).unwrap();
        std::fs::rename(dir.join("typing"), dir.join("typed")).unwrap();
        if file.is_ok() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn typing(dir: &Path, file: Option<&Path>) -> Child {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--ignored", "--exact", "typist"])
        .env("TYPIST", dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(f) = file {
        c.env("TYPIST_FILE", f);
    }
    let c = Child(c.spawn().unwrap());
    let began = Instant::now();
    while !dir.join("typed").exists() {
        assert!(began.elapsed() < Duration::from_secs(60), "it never typed");
        std::thread::sleep(Duration::from_millis(5));
    }
    c
}

#[test]
fn killed_while_it_keeps_the_work() {
    let dir = scratch("kill");
    for round in 0..12u64 {
        let c = typing(&dir, None);
        std::thread::sleep(Duration::from_millis(15 + round * 13));
        drop(c); // SIGKILL: no goodbye
        let typed: u64 = std::fs::read_to_string(dir.join("typed"))
            .unwrap()
            .parse()
            .unwrap();
        let a = app(&dir);
        let w = start(&a);
        assert_eq!(w["recovered"], true, "{w}");
        let s = w["script"].as_str().unwrap();
        let n: u64 = s[4..].split(',').next().unwrap().parse().unwrap();
        assert!(n == typed || n == typed + 1, "typed {typed}, got back {s}");
        // A build that went well counts as a good start.
        call(&a, "build", json!({"script": "box(1, 1, 1)"}));
        std::fs::remove_file(dir.join("typed")).unwrap();
    }
}

#[test]
fn a_model_that_brings_it_down_does_not_do_so_for_ever() {
    let dir = scratch("tries");
    let first = {
        let a = app(&dir);
        let w = start(&a);
        keep(&a, &w["id"], "deadly()");
        w["id"].clone()
    };
    // Never as far as a model, twice more.
    let w = start(&app(&dir));
    assert_eq!(w["id"], first);
    let a = app(&dir);
    let w = start(&a);
    assert_ne!(w["id"], first);
    assert!(w["trouble"].as_str().unwrap().contains("stopped twice"));
    let l = call(&a, "work_list", json!({}));
    assert_eq!(l[0]["id"], first, "it is still there");
    let back = call(&a, "work_resume", json!({"id": first}));
    assert_eq!(back["script"], "deadly()");
}

#[test]
fn a_damaged_session_falls_back_to_the_last_version() {
    let dir = scratch("session");
    let a = app(&dir);
    let w = start(&a);
    let id = w["id"].as_str().unwrap().to_string();
    for (v, s) in [("a1", "box(1, 1, 1)"), ("a2", "box(2, 2, 2)")] {
        let v = version(v, "", v.as_bytes()[1].into(), s);
        call(&a, "work_version", json!({"id": id, "version": v}));
    }
    drop(a);
    let at = dir.join("work").join(&id).join("session.json");
    std::fs::write(&at, "{\"name\":\"Pho").unwrap();
    let w = start(&app(&dir));
    assert_eq!(w["script"], "box(2, 2, 2)");
    assert_eq!(w["versions"].as_array().unwrap().len(), 2);
}

#[test]
fn a_file_that_changes_outside() {
    let dir = scratch("outside");
    let a = app(&dir.join("app"));
    start(&a);
    let f = dir.join("part.rhai");
    std::fs::write(&f, "box(1, 1, 1)").unwrap();
    let w = open(&a, &f, "");
    let id = &w["id"];
    let watch = || call(&a, "work_watch", json!({}));
    assert_eq!(watch()["outside"], Value::Null);
    // Written again with the same in it: nothing to say.
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&f, "box(1, 1, 1)").unwrap();
    assert_eq!(watch()["outside"], Value::Null);

    std::fs::write(&f, "box(9, 9, 9)").unwrap();
    assert_eq!(
        watch(),
        json!({"id": id, "dirty": false, "outside": "changed"})
    );
    let r = save(&a, id, "box(2, 1, 1)", &f);
    assert_eq!(r["conflict"], true);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "box(9, 9, 9)");
    // The person keeps their own; then saving is theirs to do.
    assert_eq!(call(&a, "work_watch", json!({"seen": true}))["dirty"], true);
    assert!(save(&a, id, "box(2, 1, 1)", &f)["conflict"].is_null());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "box(2, 1, 1)");
    assert_eq!(watch()["dirty"], false);

    // Or they take the one from the file.
    std::fs::write(&f, "box(7, 7, 7)").unwrap();
    keep(&a, id, "box(3, 1, 1)");
    assert_eq!(open(&a, &f, "")["same"], true);
    let w = open(&a, &f, "saved");
    assert_eq!(
        (&w["script"], &w["dirty"]),
        (&json!("box(7, 7, 7)"), &json!(false))
    );
    // What they typed is in no version, so it is set aside, not thrown away.
    let l = call(&a, "work_list", json!({}));
    assert_eq!(l[0]["name"], "part (not saved)", "{l}");
    assert!(w["notes"][0].as_str().unwrap().contains("Unsaved work"));

    std::fs::remove_file(&f).unwrap();
    assert_eq!(watch()["outside"], "gone");
    save(&a, id, "box(7, 7, 7)", &f);
    assert_eq!(watch()["outside"], Value::Null);
}

#[test]
fn a_change_that_keeps_the_length_and_the_date() {
    let dir = scratch("date");
    let a = app(&dir.join("app"));
    start(&a);
    let f = dir.join("part.rhai");
    let old = std::time::SystemTime::now() - Duration::from_secs(1000);
    let put = |s: &str| {
        std::fs::write(&f, s).unwrap();
        let h = std::fs::File::options().write(true).open(&f).unwrap();
        h.set_modified(old).unwrap();
    };
    put("box(1, 1, 1)");
    let w = open(&a, &f, "");
    put("box(9, 9, 9)");
    // Nothing shows it from outside, and still it is not written over.
    assert_eq!(save(&a, &w["id"], "box(2, 1, 1)", &f)["conflict"], true);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "box(9, 9, 9)");
}

#[test]
fn changed_on_both_sides_while_it_was_closed() {
    let dir = scratch("both");
    let a = app(&dir.join("app"));
    start(&a);
    let (f, g) = (dir.join("part.rhai"), dir.join("other.rhai"));
    std::fs::write(&f, "box(1, 1, 1)").unwrap();
    std::fs::write(&g, "box(5, 5, 5)").unwrap();
    let w = open(&a, &f, "");
    keep(&a, &w["id"], "box(1, 1, 22)");
    // Another file, and back: the unsaved change is still there.
    open(&a, &g, "");
    let back = open(&a, &f, "");
    assert_eq!(back["script"], "box(1, 1, 22)");
    assert!(back["unsaved"].is_u64());
    open(&a, &g, "");
    std::fs::write(&f, "box(1, 1, 333)").unwrap();
    let w = open(&a, &f, "");
    assert_eq!(w["script"], "box(1, 1, 333)");
    assert!(w["notes"][0].as_str().unwrap().contains("Unsaved work"));
    let l = call(&a, "work_list", json!({}));
    let mine = l
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["name"] == "part (not saved)");
    let id = mine.expect("their own changes")["id"].clone();
    let w = call(&a, "work_resume", json!({"id": id}));
    assert_eq!(w["script"], "box(1, 1, 22)");
    // Deleting is not for good.
    open(&a, &f, "");
    call(&a, "work_drop", json!({"id": id}));
    let dropped = |a: &Arc<App>| {
        call(a, "work_list", json!({}))[0]["dropped"]
            .as_u64()
            .unwrap()
    };
    assert!(dropped(&a) > 0);
    call(&a, "work_drop", json!({"id": id, "back": true}));
    assert_eq!(dropped(&a), 0);
}

#[test]
fn the_same_file_twice() {
    let dir = scratch("twice");
    let (data, f) = (dir.join("app"), dir.join("part.rhai"));
    std::fs::write(&f, "box(1, 1, 1)").unwrap();
    let c = typing(&data, Some(&f));
    let a = app(&data);
    // The other program has the last work open, so this one begins anew.
    let w = start(&a);
    let r = open(&a, &f, "");
    assert_eq!(
        (&r["busy"], &r["name"]),
        (&json!(true), &json!("part.rhai"))
    );
    // Nor is the file written over behind its back.
    let v = json!({"id": w["id"], "script": "box(4, 4, 4)", "path": f, "at": ""});
    let e = a.call("work_save", &v).unwrap_err();
    assert!(e.contains("open in another Tessel"), "{e}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "box(1, 1, 1)");
    let copy = open(&a, &f, "copy");
    assert_eq!(
        (&copy["script"], &copy["path"]),
        (&json!("box(1, 1, 1)"), &Value::Null)
    );
    drop(c);
    // It was killed: what it typed is there for this one.
    let w = open(&a, &f, "");
    assert!(w["unsaved"].is_u64(), "{w}");
    assert_ne!(w["script"], "box(1, 1, 1)");
}

const TALL: &str = "// Tall\nlet h = 40; //: 10..80\nbox(10, 10, h)\n";

fn poll(a: &Arc<App>) -> Value {
    call(a, "poll", json!({}))
}
fn wait(a: &Arc<App>, what: impl Fn(&Value) -> bool) -> Value {
    let began = Instant::now();
    loop {
        let v = poll(a);
        if what(&v) {
            return v;
        }
        assert!(began.elapsed() < Duration::from_secs(120), "{v}");
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn a_project_opens_the_same_on_another_computer() {
    let dir = scratch("round");
    let (a, f) = (app(&dir.join("mine")), dir.join("tower.tessel"));
    let w = start(&a);
    let w = call(
        &a,
        "work_new",
        json!({"name": "Tower", "script": TALL, "was": w["id"]}),
    );
    let id = &w["id"];
    call(
        &a,
        "keep_drawing",
        json!({"doc": {"ents": [{"k": "circle", "r": 4.5}], "sheets": []}}),
    );
    for (v, parent, s) in [("a1", "", "box(1, 1, 1)"), ("a2", "a1", TALL)] {
        let v = version(v, parent, v.as_bytes()[1].into(), s);
        call(&a, "work_version", json!({"id": id, "version": v}));
    }
    call(
        &a,
        "work_name",
        json!({"id": id, "version": "a1", "name": "Before", "note": "Too low."}),
    );
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    call(
        &a,
        "work_show",
        json!({"id": id, "version": "a2", "data": png}),
    );
    call(&a, "build", json!({"script": TALL}));
    let load = json!({"settings": {"detail": "quick",
        "holds": [{"Box": {"lo": [-6, -6, -1], "hi": [6, 6, 1]}}],
        "loads": [{"Force": {"at": [0, 0, 40], "newtons": [5, 0, 0], "spread_mm": 4}}]}, "material": "PLA"});
    call(&a, "stress", load);
    let v = wait(&a, |v| {
        v["stress"]["running"] != true
            && !(v["stress"]["report"].is_null() && v["stress"]["error"].is_null())
    });
    assert!(v["stress"]["error"].is_null(), "{}", v["stress"]["error"]);
    let field = a.bin("stress").unwrap();
    let mut k =
        json!({"id": id, "script": TALL, "cut": null, "at": "a2", "path": f, "material": "PLA"});
    k["settings"] = json!({"plan": {"layer": 0.16}});
    let r = call(&a, "work_save", k);
    assert_eq!(r["notes"], json!([]));
    assert_eq!(call(&a, "work_watch", json!({}))["dirty"], false);

    // Another person, another computer: only the file goes across.
    let b = app(&dir.join("theirs"));
    start(&b);
    let w = open(&b, &f, "");
    assert_eq!(
        (&w["name"], &w["script"], &w["at"]),
        (&json!("tower"), &json!(TALL), &json!("a2"))
    );
    assert_eq!(w["drawing"]["ents"][0]["r"], 4.5);
    assert_eq!(w["settings"]["plan"]["layer"], 0.16);
    assert_eq!(w["versions"][0]["name"], "Before");
    assert_eq!(w["versions"][0]["note"], "Too low.");
    assert_eq!(w["versions"][1]["parent"], "a1");
    assert_eq!(w["dirty"], false);
    assert!(b.bin("work:picture:a2").unwrap().starts_with(b"\x89PNG"));
    assert!(
        poll(&b)["stress"]["report"].is_null(),
        "before the model is there"
    );
    call(&b, "build", json!({"script": TALL}));
    let s = poll(&b)["stress"].clone();
    assert_eq!(s["report"], v["stress"]["report"], "the test came along");
    assert_eq!((&s["kept"], &s["fits"]), (&json!(true), &json!(true)));
    assert_eq!(b.bin("stress").unwrap(), field);
    // Of another model it says so, as a live one does.
    call(&b, "build", json!({"script": "box(1, 2, 3)"}));
    assert_eq!(poll(&b)["stress"]["fits"], false);
    // New work shows no old answers.
    call(&b, "work_new", json!({"name": "Next", "script": TALL}));
    call(&b, "build", json!({"script": TALL}));
    assert!(poll(&b)["stress"]["report"].is_null());

    // A copy to share holds the model, not the way there.
    let g = dir.join("share.tessel");
    let v = json!({"id": id, "script": TALL, "at": "a2", "path": g, "share": true});
    call(&a, "work_save", v);
    let (all, _) = pack::unpack(&std::fs::read(&g).unwrap()).unwrap();
    let names: Vec<_> = all.keys().map(|k| k.split('/').next().unwrap()).collect();
    assert!(
        names.contains(&"model.rhai") && names.contains(&"tests.json"),
        "{names:?}"
    );
    assert!(
        !names
            .iter()
            .any(|n| ["versions", "chats", "attachments"].contains(n))
    );
    assert_eq!(call(&a, "work_watch", json!({}))["dirty"], false);
}

#[test]
fn damaged_projects_give_back_what_they_can() {
    let dir = scratch("damaged");
    let (a, f) = (app(&dir.join("app")), dir.join("p.tessel"));
    let w = start(&a);
    for n in 1..40u64 {
        let v = version(&format!("a{n}"), "", n, &format!("box({n}, 1, 1)"));
        call(&a, "work_version", json!({"id": w["id"], "version": v}));
    }
    save(&a, &w["id"], TALL, &f);
    let whole = std::fs::read(&f).unwrap();
    // Cut short in a download.
    std::fs::write(&f, &whole[..whole.len() / 2]).unwrap();
    let b = app(&dir.join("b"));
    start(&b);
    let w = open(&b, &f, "");
    assert_eq!(w["script"], TALL);
    assert!(!w["versions"].as_array().unwrap().is_empty());
    assert!(w["notes"][0].as_str().unwrap().contains("damaged"), "{w}");

    let refused = |data: &[u8], word: &str| {
        std::fs::write(&f, data).unwrap();
        let e = b
            .call("work_open", &json!({"path": f, "how": "copy"}))
            .unwrap_err();
        assert!(e.contains(word), "{e}");
    };
    refused(b"", "empty");
    refused(b"solid thing", "not a Tessel project");
    let about = pack::Entries::from([
        (
            "tessel.json".into(),
            br#"{"format":9,"version":"4.2.0"}"#.to_vec(),
        ),
        ("model.rhai".into(), b"box(1,1,1)".to_vec()),
    ]);
    refused(
        &pack::pack(&about, &AtomicBool::new(false)).unwrap(),
        "newer Tessel (4.2.0)",
    );
    let no = pack::Entries::from([("a.txt".into(), b"x".to_vec())]);
    refused(
        &pack::pack(&no, &AtomicBool::new(false)).unwrap(),
        "not a Tessel project",
    );

    // Every kind of damage: an answer each time, and never a crash.
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut roll = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    for _ in 0..1500 {
        let mut d = whole.clone();
        for _ in 0..=roll(12) {
            let i = roll(d.len());
            d[i] = roll(256) as u8;
        }
        d.truncate(d.len() - if roll(3) == 0 { roll(d.len()) } else { 0 });
        let _ = pack::unpack(&d);
    }
}

#[test]
fn scripts_from_other_editors() {
    let dir = scratch("editors");
    let a = app(&dir.join("app"));
    start(&a);
    let f = dir.join("dos.rhai");
    std::fs::write(&f, b"\xef\xbb\xbflet a = 1;\r\nbox(a, 1, 1)\r\n").unwrap();
    let w = open(&a, &f, "");
    assert_eq!(
        (&w["script"], &w["dirty"]),
        (&json!("let a = 1;\nbox(a, 1, 1)\n"), &json!(false))
    );
    for (data, word) in [
        (&b""[..], "empty"),
        (b"\xff\xfe\x00\x01", "no readable text"),
    ] {
        std::fs::write(&f, data).unwrap();
        let e = a
            .call("work_open", &json!({"path": f, "how": "copy"}))
            .unwrap_err();
        assert!(e.contains(word), "{e}");
    }
    let e = a
        .call("work_open", &json!({"path": dir.join("none.rhai")}))
        .unwrap_err();
    assert_eq!(e, "none.rhai did not open: that folder or file is gone.");
    let e = a.call("work_open", &json!({"path": dir})).unwrap_err();
    assert!(e.contains("not a file"), "{e}");
}

#[test]
fn versions_branch_and_are_thinned_but_named_ones_stay() {
    let dir = scratch("versions");
    let a = app(&dir);
    let id = start(&a)["id"].clone();
    for n in 1..=330u64 {
        let mut v = version(&format!("a{n}"), &format!("a{}", n - 1), n, "box(1, 1, 1)");
        if n == 3 {
            v["name"] = json!("Keep me");
        }
        call(&a, "work_version", json!({"id": id, "version": v}));
    }
    drop(a);
    let a = app(&dir);
    let w = start(&a);
    let l = w["versions"].as_array().unwrap();
    assert_eq!(l.len(), 301, "300 and the named one");
    assert_eq!(
        (&l[0]["id"], &l[0]["name"]),
        (&json!("a3"), &json!("Keep me"))
    );
    // Whoever lost the one it came from comes from the one before that.
    assert_eq!(l[1]["parent"], "a3");
    let e = a.call(
        "work_version",
        &json!({"id": id, "version": version("../x", "", 1, "")}),
    );
    assert!(e.is_err());
}

#[test]
fn two_versions_side_by_side() {
    let dir = scratch("compare");
    let a = app(&dir);
    let one = "part(\"Base\", box(10, 10, 10), \"#3060c0\");\npart(\"Pin\", box(2, 2, 5).move(20, 0, 0), \"#c03030\");";
    let two = "part(\"Base\", box(10, 10, 12), \"#3060c0\");\npart(\"Cap\", box(3, 3, 3).move(20, 0, 0), \"#c03030\");";
    let r = call(
        &a,
        "work_compare",
        json!({"a": {"script": one}, "b": {"script": two}}),
    );
    let near = |v: &Value, x: f64| assert!((v.as_f64().unwrap() - x).abs() < 0.01, "{v} for {x}");
    near(&r["a"]["volume"], 1020.0);
    near(&r["b"]["volume"], 1227.0);
    // The two share the base and what cap and pin have in common.
    let (added, gone) = (r["added"].as_f64().unwrap(), r["removed"].as_f64().unwrap());
    assert!((added - gone - 207.0).abs() < 0.01, "{added} {gone}");
    let what: Vec<_> = r["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["what"].as_str().unwrap())
        .collect();
    assert_eq!(what, ["changed", "gone", "new"]);
    assert!(a.bin("work:before").unwrap().starts_with(b"\x89PNG"));
    assert_ne!(a.bin("work:before").unwrap(), a.bin("work:after").unwrap());
    assert!(a.bin("work:versus").unwrap().len() > 100);
    let e = a.call(
        "work_compare",
        &json!({"a": {"script": "box("}, "b": {"script": two}}),
    );
    assert!(
        e.unwrap_err()
            .starts_with("The first version does not build")
    );
}

#[test]
fn a_problem_report_names_nobody() {
    let dir = scratch("report");
    let a = app(&dir);
    start(&a);
    let home = std::env::var("HOME").unwrap_or("/Users/somebody".into());
    call(
        &a,
        "work_trouble",
        json!({"text": format!("TypeError in {home}/Secret plan.tessel")}),
    );
    let r = call(&a, "work_report", json!({}));
    let r = r.as_str().unwrap();
    assert!(r.starts_with("Tessel ") && r.contains("TypeError"), "{r}");
    assert!(!r.contains(&home), "{r}");
}

#[test]
fn files_are_swapped_in_whole() {
    let dir = scratch("disk");
    let f = dir.join("a.tessel");
    disk::write(&f, b"one").unwrap();
    disk::write(&f, b"two").unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), b"two");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        1,
        "nothing left over"
    );
    let e = disk::write(&dir.join("no/such/folder.txt"), b"x").unwrap_err();
    assert!(e.contains("gone"), "{e}");
    let mut p = std::fs::metadata(&f).unwrap().permissions();
    p.set_readonly(true);
    std::fs::set_permissions(&f, p).unwrap();
    let e = disk::write(&f, b"three").unwrap_err();
    assert!(e.contains("locked") && e.contains("unchanged"), "{e}");
    assert_eq!(std::fs::read(&f).unwrap(), b"two");
    #[cfg(unix)]
    {
        let (real, link) = (dir.join("real"), dir.join("link"));
        std::fs::write(&real, b"1").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        disk::write(&link, b"2").unwrap();
        assert_eq!(std::fs::read(&real).unwrap(), b"2");
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    }
}

/// On a disk that is really full: a small one, made for this.
/// `cargo test --test project -- --ignored full_disk`
#[test]
#[cfg(target_os = "macos")]
#[ignore = "makes and mounts a small disk image"]
fn full_disk() {
    let dir = scratch("full");
    let (image, at) = (dir.join("small.dmg"), dir.join("small"));
    std::fs::create_dir_all(&at).unwrap();
    let run = |args: &[&str]| {
        let o = Command::new("hdiutil").args(args).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    let (i, m) = (image.to_str().unwrap(), at.to_str().unwrap());
    run(&[
        "create", "-size", "8m", "-fs", "HFS+", "-volname", "Small", i,
    ]);
    run(&["attach", "-nobrowse", "-mountpoint", m, i]);
    struct Off(String);
    impl Drop for Off {
        fn drop(&mut self) {
            let _ = Command::new("hdiutil")
                .args(["detach", "-force", &self.0])
                .output();
        }
    }
    let _off = Off(m.into());
    let a = app(&at.join("app"));
    let id = start(&a)["id"].clone();
    keep(&a, &id, "box(1, 1, 1)");
    let f = at.join("part.tessel");
    save(&a, &id, "box(1, 1, 1)", &f);
    let before = std::fs::read(&f).unwrap();
    // Fill it to the last byte.
    use std::io::Write;
    let mut fill = std::fs::File::create(at.join("fill")).unwrap();
    for size in [65536, 512, 1] {
        while fill.write_all(&vec![7; size]).is_ok() {}
    }
    let _ = fill.sync_all();
    let long = format!("box(2, 2, 2) // {}", "x".repeat(300_000));
    let v = json!({"id": id, "script": long, "cut": null, "at": ""});
    let e = a.call("work_keep", &v).unwrap_err();
    assert!(e.contains("the disk is full"), "{e}");
    let mut v = v.clone();
    v["path"] = json!(f);
    let e = a.call("work_save", &v).unwrap_err();
    assert!(e.contains("the disk is full"), "{e}");
    assert_eq!(std::fs::read(&f).unwrap(), before, "the file is as it was");
    // Elsewhere there is room, and that must work at once.
    let g = dir.join("elsewhere.tessel");
    v["path"] = json!(g);
    let r = a.call("work_save", &v);
    assert!(r.is_ok() && g.exists(), "{r:?}");
    let (all, _) = pack::unpack(&std::fs::read(&g).unwrap()).unwrap();
    assert_eq!(all["model.rhai"], long.as_bytes());
    drop(fill);
    std::fs::remove_file(at.join("fill")).unwrap();
    keep(&a, &id, &long);
    drop(a);
    assert_eq!(start(&app(&at.join("app")))["script"], long);
}

#[test]
fn a_project_goes_into_another_model_with_its_files() {
    let dir = scratch("peek");
    let stl = dir.join("cube.stl");
    let m = tessel::script::build(
        "box(10, 10, 10)",
        &Default::default(),
        Arc::new(AtomicBool::new(false)),
    );
    std::fs::write(&stl, tessel::export::stl(&m.unwrap().mesh)).unwrap();
    let here = app(&dir.join("here"));
    let id = start(&here)["id"].clone();
    call(&here, "import_open", json!({"path": stl}));
    let kept = call(&here, "import_keep", json!({}));
    let src = format!("import_part({kept})");
    let file = dir.join("cube.tessel");
    save(&here, &id, &src, &file);

    // Looked into elsewhere: the script comes, and what it is made of too.
    let there = app(&dir.join("there"));
    let open = start(&there)["id"].clone();
    assert_eq!(call(&there, "work_peek", json!({"path": file})), src);
    let kept = dir.join("there/files").join(kept.as_str().unwrap());
    assert!(kept.exists(), "{}", kept.display());
    assert_eq!(
        start(&there)["id"],
        open,
        "what was open there is still open"
    );
    std::fs::write(&file, b"PK\x03\x04 nothing").unwrap();
    let e = there.call("work_peek", &json!({"path": file})).unwrap_err();
    assert!(e.contains("cube.tessel did not open"), "{e}");
}

#[test]
fn going_back_to_the_file_takes_nothing_away() {
    let dir = scratch("back");
    let a = app(&dir.join("app"));
    let w = start(&a);
    let (id, f) = (&w["id"], dir.join("part.tessel"));
    let v = version("a-1", "", 5, "box(1, 1, 1)");
    call(&a, "work_version", json!({"id": id, "version": v}));
    save(&a, id, "box(1, 1, 1)", &f);

    // A name given since stays, and as the model is in a version there is
    // nothing to set aside.
    let named = json!({"id": id, "version": "a-1", "name": "The good one", "note": "Holds 5 kg"});
    call(&a, "work_name", named);
    let w = open(&a, &f, "saved");
    assert_eq!(w["versions"][0]["name"], "The good one");
    assert_eq!(w["versions"][0]["note"], "Holds 5 kg");
    assert_eq!(call(&a, "work_list", json!({})), json!([]));

    // A drawing is in no version.
    let doc = json!({"ents": [{"k": "line"}], "layers": []});
    call(&a, "keep_drawing", json!({"doc": doc}));
    assert!(open(&a, &f, "saved")["drawing"]["ents"].is_null());
    let l = call(&a, "work_list", json!({}));
    let other = call(&a, "work_resume", json!({"id": l[0]["id"]}));
    assert_eq!(other["drawing"], doc);
    assert_eq!(other["script"], "box(1, 1, 1)");
}

/// Draws a circuit, as the window sends it.
fn wire(a: &Arc<App>, id: &Value, text: &str, at: &str) -> Value {
    call(a, "work_board", json!({"id": id, "text": text, "at": at}))
}
const LAMP: &str = r#"{"name":"Lamp","parts":[{"id":1,"name":"R1","kind":"resistor","later":7}]}"#;

#[test]
fn a_circuit_is_kept_beside_the_script_and_goes_into_the_file() {
    let dir = scratch("circuit");
    let (a, file) = (app(&dir.join("one")), dir.join("lamp.tessel"));
    let w = start(&a);
    assert_eq!(w["board"]["text"], "", "a project without one");
    assert!(a.circuit().is_err());
    // Without a circuit older versions of Tessel open the file as before.
    save(&a, &w["id"], "box(1, 1, 1)", &file);
    let was = std::fs::read(&file).unwrap();

    assert_eq!(wire(&a, &w["id"], LAMP, "b1")["dirty"], true);
    assert_eq!(a.circuit().unwrap().parts[0].name, "R1");
    let mut v = version("b1", "", 5, LAMP);
    v["name"] = json!("First light");
    call(
        &a,
        "work_version",
        json!({"id": w["id"], "version": v, "board": true}),
    );
    // Closed without a word, and started again.
    drop(a);
    let a = app(&dir.join("one"));
    let again = start(&a);
    assert_eq!(again["id"], w["id"]);
    assert_eq!(
        (&again["board"]["text"], &again["board"]["at"]),
        (&json!(LAMP), &json!("b1"))
    );
    assert_eq!(again["dirty"], true);

    assert_eq!(
        save(&a, &w["id"], "box(1, 1, 1)", &file)["notes"],
        json!([])
    );
    assert_ne!(std::fs::read(&file).unwrap(), was);
    // On another computer it is all there, letter for letter: what a newer
    // Tessel wrote into it too.
    let b = app(&dir.join("two"));
    start(&b);
    let w = open(&b, &file, "");
    assert_eq!(w["board"]["text"], LAMP);
    assert_eq!(w["board"]["versions"][0]["name"], "First light");
    assert_eq!(w["dirty"], false);
    // Other work, other circuit.
    let w = call(
        &b,
        "work_new",
        json!({"name": "x", "script": "box(2, 2, 2)"}),
    );
    assert_eq!(w["board"]["text"], "");
    assert!(b.circuit().is_err());
}

#[test]
fn a_circuit_that_cannot_be_read_is_still_there() {
    let dir = scratch("odd-circuit");
    let (a, file) = (app(&dir.join("one")), dir.join("odd.tessel"));
    let w = start(&a);
    let odd = "{\"parts\": [oh no";
    wire(&a, &w["id"], odd, "");
    assert!(a.circuit().unwrap_err().contains("could not be read"));
    save(&a, &w["id"], "box(1, 1, 1)", &file);
    let b = app(&dir.join("two"));
    start(&b);
    assert_eq!(open(&b, &file, "")["board"]["text"], odd);
}

#[test]
fn a_script_file_says_that_the_circuit_is_not_in_it() {
    let dir = scratch("script-circuit");
    let (a, file) = (app(&dir.join("one")), dir.join("plain.rhai"));
    let w = start(&a);
    wire(&a, &w["id"], LAMP, "");
    let r = save(&a, &w["id"], "box(1, 1, 1)", &file);
    assert!(r["notes"].to_string().contains("circuit"), "{r}");
    // It stays with the app, and is there when the file is opened again.
    call(
        &a,
        "work_new",
        json!({"name": "x", "script": "box(2, 2, 2)"}),
    );
    assert_eq!(open(&a, &file, "")["board"]["text"], LAMP);
}
