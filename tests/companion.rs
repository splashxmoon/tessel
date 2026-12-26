//! Working beside an agent: how much it may do, what becomes of what it
//! suggests, and that nothing of the person's is lost on the way.
#![cfg(unix)]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Once};
use tessel::api::{App, Secrets};

fn folder() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let when = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("tessel-companion-{when}-{n}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A stand-in for the agent's program, one for all tests here: it answers its
/// nth call with the file "n" of its account's folder, once that is there,
/// and keeps what it was told.
fn stand_in() {
    use std::os::unix::fs::PermissionsExt;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let bin = folder();
        let tool = bin.join("claude");
        let script = "#!/bin/sh
cd \"$CLAUDE_CONFIG_DIR\" || exit 1
n=1; while [ -f \"told$n\" ]; do n=$((n+1)); done
{ echo \"$@\"; cat; } > telling; mv telling \"told$n\"
while [ ! -f \"$n\" ]; do sleep 0.05; done
cat \"$n\"
";
        std::fs::write(&tool, script).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        // Once, before any test here looks for the program.
        unsafe { std::env::set_var("PATH", format!("{}:{path}", bin.display())) };
    });
}

struct Desk {
    app: Arc<App>,
    dir: PathBuf,
    agent: PathBuf,
}
fn open(dir: &Path) -> Arc<App> {
    App::new(
        dir.into(),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    )
}
fn desk() -> Desk {
    stand_in();
    let (dir, agent) = (folder(), folder());
    Desk {
        app: open(&dir),
        dir,
        agent,
    }
}
const MINE: &str = "part(\"a\", box(10, 10, 10));";
const THEIRS: &str = "part(\"a\", box(20, 10, 10));";

impl Desk {
    fn call(&self, name: &str, a: Value) -> Value {
        self.app.call(name, &a).unwrap()
    }
    fn ask(&self, chat: &str, level: &str, more: Value) {
        let account = json!({"id": "x", "tool": "claude", "label": "", "dir": self.agent, "ready": true, "detail": ""});
        let mut a = json!({"chat": chat, "text": "Make it wider\nplease", "script": MINE, "machine": "",
            "material": "", "account": account, "level": level, "doc": "d1", "name": "hook.rhai"});
        for (k, v) in more.as_object().unwrap() {
            a[k] = v.clone();
        }
        self.call("ask", a);
    }
    /// What it says the nth time it is asked.
    fn say(&self, n: usize, text: &str) {
        let line = json!({"type": "result", "result": text}).to_string() + "\n";
        std::fs::write(self.agent.join("writing"), line).unwrap();
        std::fs::rename(self.agent.join("writing"), self.agent.join(n.to_string())).unwrap();
    }
    fn told(&self, n: usize) -> String {
        let file = self.agent.join(format!("told{n}"));
        self.until(&|| file.exists());
        std::fs::read_to_string(file).unwrap()
    }
    fn until(&self, what: &dyn Fn() -> bool) {
        for _ in 0..1200 {
            if what() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("it never happened: {}", self.chat());
    }
    fn chat(&self) -> Value {
        self.call("poll", json!({"chat": 0}))["chat"].clone()
    }
    fn done(&self) {
        self.until(&|| self.chat()["running"] == false);
    }
    fn offer(&self, id: &str) -> Value {
        self.call("offer", json!({"id": id}))
    }
}
fn block(script: &str) -> String {
    format!("Wider.\n```rhai\n{script}\n```")
}

#[test]
fn with_advice_only_nothing_is_built_whatever_the_agent_sends() {
    let d = desk();
    let id = d.chat()["id"].as_str().unwrap().to_string();
    d.ask("", "advise", json!({}));
    assert!(d.told(1).contains("ADVISE"));
    d.say(1, &block(THEIRS));
    assert!(d.told(2).contains("Nothing was changed"));
    d.say(2, "Make it 20 mm wide.");
    d.done();
    let c = d.chat();
    assert_eq!((&c["rev"], &c["offer"]), (&json!(0), &Value::Null));
    assert_eq!(c["items"][1]["text"], "Make it 20 mm wide.");
    assert!(d.offer(&id).is_null());
    // One that never listens still ends, with its words and without its model.
    d.ask("", "advise", json!({}));
    for n in 3..6 {
        d.say(n, &block(THEIRS));
    }
    d.done();
    let c = d.chat();
    assert_eq!((&c["rev"], &c["offer"]), (&json!(0), &Value::Null));
    assert_eq!(
        c["items"].as_array().unwrap().last().unwrap()["text"],
        "Wider."
    );
}

#[test]
fn a_suggestion_waits_and_is_kept_with_its_chat_and_its_file() {
    let d = desk();
    // No level given is Suggest.
    d.ask("", "", json!({}));
    assert!(d.told(1).contains("SUGGEST"));
    d.say(1, &block(THEIRS));
    d.told(2);
    d.say(2, "I suggest 20 mm.");
    d.done();
    let c = d.chat();
    let id = c["id"].as_str().unwrap();
    assert_eq!(
        (&c["offer"]["state"], &c["offer"]["whole"]),
        (&json!("open"), &json!(true))
    );
    let o = d.offer(id);
    assert_eq!((&o["base"], &o["script"]), (&json!(MINE), &json!(THEIRS)));
    assert_eq!(
        (&o["doc"], &o["name"], &o["asked"]),
        (&json!("d1"), &json!("hook.rhai"), &json!("Make it wider"))
    );
    // The chat's model is still the person's.
    assert_eq!(d.call("chat_model", json!({"id": id})), MINE);

    // It is there after a restart.
    let again = open(&d.dir);
    assert_eq!(again.call("offer", &json!({"id": id})).unwrap(), o);

    // An answer to an older one changes nothing.
    let old = json!({"id": id, "rev": 1, "state": "dropped", "script": "x"});
    assert_eq!(d.call("offer_set", old), false);
    assert_eq!(d.offer(id), o);

    // The next message tells the agent it still stands, or what became of it.
    d.ask(id, "suggest", json!({"offer": THEIRS}));
    let told = d.told(3);
    assert!(told.contains("HAS NOT TAKEN") && told.contains(THEIRS));
    d.say(3, "Yes.");
    d.done();
    let rev = &o["rev"];
    let kept = json!({"id": id, "rev": rev, "state": "kept", "script": THEIRS, "note": "Kept the suggestion."});
    assert_eq!(d.call("offer_set", kept), true);
    assert_eq!(d.call("chat_model", json!({"id": id})), THEIRS);
    let c = d.chat();
    assert_eq!(
        c["items"].as_array().unwrap().last().unwrap()["kind"],
        "note"
    );
    d.ask(id, "suggest", json!({}));
    assert!(d.told(4).contains("(Kept the suggestion.)"));
    d.say(4, "Good.");
    d.done();
}

#[test]
fn do_it_puts_the_model_in_as_it_is_made() {
    let d = desk();
    d.ask("", "do", json!({}));
    assert!(d.told(1).contains("DO IT"));
    d.say(1, &block(THEIRS));
    d.told(2);
    let c = d.chat();
    assert_eq!(
        (&c["level"], &c["script"], &c["scriptOf"]),
        (&json!("do"), &json!(THEIRS), &c["id"])
    );
    assert_eq!(d.call("chat_model", json!({"id": c["id"]})), THEIRS);
    d.say(2, "Done.");
    d.done();
}

#[test]
fn stopped_half_way_the_last_version_that_built_is_offered() {
    let d = desk();
    d.ask("", "suggest", json!({}));
    d.say(1, &block(THEIRS));
    d.told(2);
    d.call("ask_stop", json!({}));
    let c = d.chat();
    assert_eq!(
        (&c["running"], &c["offer"]["whole"]),
        (&json!(false), &json!(false))
    );
    assert_eq!(d.offer(c["id"].as_str().unwrap())["script"], THEIRS);
    // What the stopped run would still have said does not count.
    d.say(2, &block("part(\"a\", box(1, 1, 1));"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(d.offer(c["id"].as_str().unwrap())["script"], THEIRS);
    // One stopped before anything built leaves the one from before alone.
    d.ask("", "suggest", json!({}));
    d.told(3);
    d.call("ask_stop", json!({}));
    assert_eq!(d.offer(c["id"].as_str().unwrap())["script"], THEIRS);
}

#[test]
fn a_suggestion_stays_in_its_chat_while_another_chat_and_file_are_open() {
    let d = desk();
    d.ask("", "suggest", json!({}));
    d.told(1);
    let one = d.chat()["id"].as_str().unwrap().to_string();
    // The person opens another file, and a new chat about it.
    let other = "part(\"b\", box(3, 3, 3));";
    d.call("build", json!({"script": other}));
    d.call("chat_new", json!({}));
    let two = d.chat()["id"].as_str().unwrap().to_string();
    assert_ne!(one, two);
    d.say(1, &block(THEIRS));
    // It tested its own model, not what is open now.
    assert!(d.told(2).contains("20"));
    d.say(2, "I suggest 20 mm.");
    d.done();
    let c = d.chat();
    assert_eq!((&c["id"], &c["offer"]), (&json!(two), &Value::Null));
    assert_eq!(c["scriptOf"], one, "whose model it is");
    let o = d.offer(&one);
    assert_eq!(
        (&o["doc"], &o["base"], &o["whole"]),
        (&json!("d1"), &json!(MINE), &json!(true))
    );
    // What is open was not touched.
    let m = d.call("compare", json!({"script": other}));
    assert_eq!(m["parts"], json!([]));
}

/// A suggestion waits in its own project, whatever is opened in between, and
/// what became of it goes with the file.
#[test]
fn a_suggestion_waits_while_another_project_is_open() {
    let d = desk();
    let doc = d.call("work_start", json!({}))["id"].clone();
    let file = d.dir.join("hook.tessel");
    let save = |d: &Desk| {
        let a = json!({"id": doc, "script": MINE, "cut": null, "at": "", "settings": {}, "path": file, "material": "PLA"});
        d.call("work_save", a)
    };
    d.ask("", "suggest", json!({"doc": doc}));
    d.told(1);
    // While it works the project cannot be left, and is told why.
    let other = json!({"name": "Other", "script": MINE});
    let e = d.app.call("work_new", &other).unwrap_err();
    assert!(e.contains("agent is working"), "{e}");
    d.say(1, &block(THEIRS));
    d.say(2, "It is 20 mm wide.");
    d.done();
    let id = d.chat()["id"].as_str().unwrap().to_string();
    save(&d);

    // The other begins with the very same script, and is not offered this.
    let there = d.call("work_new", other);
    assert_ne!(there["id"], doc);
    assert_ne!(d.chat()["id"], json!(id));
    assert!(d.chat()["offer"].is_null());

    let open = || d.call("work_open", json!({"path": file, "how": ""}));
    assert_eq!(open()["id"], doc);
    assert_eq!(d.chat()["id"], json!(id), "the chat it was talked about in");
    let o = d.offer(&id);
    assert_eq!((&o["state"], &o["doc"]), (&json!("open"), &doc));
    assert_eq!(open()["script"], MINE, "looking takes nothing in");
    d.call(
        "offer_set",
        json!({"id": id, "rev": o["rev"], "state": "dropped", "note": "Dropped the suggestion."}),
    );
    save(&d);

    // On another computer it is still turned down.
    let far = desk();
    far.call("work_start", json!({}));
    far.call("work_open", json!({"path": file, "how": ""}));
    assert_eq!(far.chat()["id"], json!(id));
    assert_eq!(far.offer(&id)["state"], "dropped");
}

const WIRED: &str = "A light on 5 V.\n```circuit\nname Lamp\nboard 20 x 10\nJ1 connector_2 \"5 V in\" \"Header 1x2\"\nR1 resistor 330 0805\nD1 led red \"LED 0805\"\nnet VCC: J1.1 R1.1\nnet LED: R1.2 D1.2\nnet GND: J1.2 D1.1\nplace J1 3,5\nplace R1 9,5\nplace D1 15,5\n```";

#[test]
fn a_circuit_is_suggested_beside_the_model_and_never_for_it() {
    let d = desk();
    d.ask("", "suggest", json!({"circuit": {}}));
    let told = d.told(1);
    assert!(told.contains("THE CIRCUIT IS EMPTY") && told.contains("SUGGEST"));
    // Nothing of the model goes along, which saves the person tokens.
    assert!(!told.contains("THE SCRIPT IN THE EDITOR") && !told.contains("```rhai"));
    d.say(1, WIRED);
    let told = d.told(2);
    assert!(told.contains("3 parts, 3 nets.") && told.contains("PARTS LIST"));
    assert!(told.contains("view-0.png"), "it sees the board");
    // One that cannot be read leaves the last one as it was.
    d.say(2, "```circuit\nnet VCC: R9.1\n```");
    assert!(d.told(3).contains("there is no part R9"));
    // Only what is new is sent, and it goes on from its own last one.
    d.say(3, "Brighter.\n```circuit\nR1 resistor 220\n```");
    assert!(d.told(4).contains("1 x resistor 220 0805: R1"));
    d.say(4, "I suggest 220 ohm: (5 - 2) / 220 is 14 mA.");
    d.done();
    let c = d.chat();
    let id = c["id"].as_str().unwrap();
    assert_eq!((&c["rev"], &c["offer"]), (&json!(0), &Value::Null));
    assert_eq!(
        (&c["circuit"]["state"], &c["circuit"]["whole"]),
        (&json!("open"), &json!(true))
    );
    let o = d.call("offer", json!({"id": id, "board": true}));
    let made: Value = serde_json::from_str(o["script"].as_str().unwrap()).unwrap();
    assert_eq!(made["parts"][1]["value"], "220");
    assert!(d.offer(id).is_null());

    // Not taken yet: it hears its own lines, not both circuits whole.
    d.ask(id, "suggest", json!({"circuit": {"name": "Mine"}}));
    let told = d.told(5);
    assert!(told.contains("HAS NOT TAKEN") && told.contains("R1 resistor 220 0805"));
    d.say(5, "Yes.");
    d.done();
    let done = json!({"id": id, "board": true, "rev": o["rev"], "state": "kept", "note": "Kept the circuit."});
    assert_eq!(d.call("offer_set", done), true);
    assert_eq!(d.chat()["circuit"]["state"], "kept");
    assert_eq!(d.call("chat_model", json!({"id": id})), MINE);
}

#[test]
fn with_advice_only_no_circuit_is_made_and_danger_is_always_named() {
    let d = desk();
    let mains =
        json!({"parts": [{"id": 1, "name": "J1", "kind": "connector_2", "value": "230 V in"}]});
    d.ask("", "advise", json!({"circuit": mains}));
    d.say(1, WIRED);
    assert!(d.told(2).contains("Nothing was changed"));
    d.say(2, "Add a fuse.");
    d.done();
    let c = d.chat();
    assert!(c["circuit"].is_null());
    let last = c["items"].as_array().unwrap().last().unwrap()["text"].clone();
    let last = last.as_str().unwrap();
    assert!(last.starts_with("Add a fuse.") && last.contains("qualified person"));
}
