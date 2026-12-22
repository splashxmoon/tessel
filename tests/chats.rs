//! Several conversations: kept apart, kept safe, and never lost.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use tessel::api::{App, Secrets};

fn folder() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let when = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("tessel-chats-{when}-{n}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn app(dir: &Path) -> Arc<App> {
    App::new(
        dir.into(),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    )
}
fn you(text: &str) -> Value {
    json!({"kind": "say", "who": "You", "text": text})
}
/// A chat as it lies on the disk.
fn put(dir: &Path, id: &str, used: u64, text: &str) {
    let t = json!({"id": id, "created": used, "used": used, "items": [you(text)],
                   "talk": [["You", text]], "script": format!("// {id}")});
    std::fs::create_dir_all(dir.join("chats/trash")).unwrap();
    std::fs::write(dir.join(format!("chats/{id}.json")), t.to_string()).unwrap();
}
fn ids(a: &Arc<App>, which: &str, find: &str) -> Vec<String> {
    let l = a.call("chats", &json!({"find": find})).unwrap();
    let l = l[which].as_array().unwrap().iter();
    l.map(|c| c["id"].as_str().unwrap().to_string()).collect()
}
fn chat(a: &Arc<App>) -> Value {
    a.call("poll", &json!({"chat": 0})).unwrap()["chat"].clone()
}

#[test]
fn the_one_old_chat_moves_in_whole() {
    let dir = folder();
    let file = json!({"id": "a.txt", "name": "a.txt", "kind": "text"});
    let old = json!([
        [{"kind": "say", "who": "You", "text": "A desk hook\nfor a headset", "files": [file]},
         {"kind": "step", "id": 1, "state": "success", "at": 5}],
        [["You", "A desk hook"], ["Designer", "Done."]]
    ]);
    std::fs::write(dir.join("chat.json"), old.to_string()).unwrap();
    std::fs::write(dir.join("session.rhai"), "box(1, 2, 3)").unwrap();
    std::fs::create_dir(dir.join("attachments")).unwrap();
    std::fs::write(dir.join("attachments/a.txt"), "hi").unwrap();
    std::fs::write(dir.join("attachments/unsent.txt"), "no").unwrap();
    for _ in 0..2 {
        let a = app(&dir);
        assert!(!dir.join("chat.json").exists());
        let c = chat(&a);
        assert_eq!(c["title"], "A desk hook");
        assert_eq!(c["items"], old[0]);
        assert_eq!(ids(&a, "chats", ""), [c["id"].as_str().unwrap()]);
        let was = a.call("chat_model", &json!({"id": c["id"]})).unwrap();
        assert_eq!(was, "box(1, 2, 3)");
        assert_eq!(a.bin("file:a.txt").unwrap(), b"hi");
        assert!(a.bin("file:unsent.txt").is_err());
    }
}

#[test]
fn a_broken_file_does_not_stop_the_app_or_cost_anything() {
    let dir = folder();
    put(&dir, "good", 5, "A funnel");
    std::fs::write(dir.join("chats/bad.json"), "{\"id\": \"bad\", \"items\": [").unwrap();
    std::fs::write(dir.join("chat.json"), "[[{").unwrap();
    std::fs::create_dir(dir.join("attachments")).unwrap();
    std::fs::write(dir.join("attachments/maybe.txt"), "hi").unwrap();
    let a = app(&dir);
    assert_eq!(ids(&a, "chats", ""), ["good"]);
    assert_eq!(a.call("chats", &json!({})).unwrap()["broken"], 2);
    assert!(dir.join("chats/bad.json").exists() && dir.join("chat.json").exists());
    // A chat that cannot be read may still want it.
    assert!(a.bin("file:maybe.txt").is_ok());
}

#[test]
fn chats_are_listed_found_named_and_opened() {
    let dir = folder();
    put(&dir, "one", 1, "A drip-free funnel");
    put(&dir, "two", 2, "A GEAR for a clock");
    let a = app(&dir);
    assert_eq!(chat(&a)["id"], "two", "the last one used");
    assert_eq!(ids(&a, "chats", ""), ["two", "one"]);
    assert_eq!(ids(&a, "chats", "clock gear"), ["two"]);
    assert!(ids(&a, "chats", "gear funnel").is_empty());

    a.call(
        "chat_rename",
        &json!({"id": "one", "title": "  Oil  funnel "}),
    )
    .unwrap();
    // Named, it is still found by what was said.
    let l = a.call("chats", &json!({"find": "drip"})).unwrap();
    assert_eq!(l["chats"][0]["title"], "Oil funnel");
    assert_eq!(l["chats"][0]["preview"], "A drip-free funnel");
    assert_eq!(ids(&a, "chats", ""), ["two", "one"], "naming is not using");

    a.call("chat_open", &json!({"id": "one"})).unwrap();
    // The window had seen one message of the other chat.
    let c = a.call("poll", &json!({"chat": 1, "of": "two"})).unwrap()["chat"].clone();
    assert_eq!((&c["id"], &c["from"]), (&json!("one"), &json!(0)));
    assert_eq!(c["items"][0]["text"], "A drip-free funnel");
    assert_eq!(chat(&app(&dir))["id"], "one", "still open after a restart");

    a.call("chat_rename", &json!({"id": "one", "title": ""}))
        .unwrap();
    assert_eq!(chat(&a)["title"], "A drip-free funnel");
    for bad in ["../session", "three", ""] {
        assert!(a.call("chat_open", &json!({"id": bad})).is_err());
        assert!(a.call("chat_delete", &json!({"id": bad})).is_err());
    }
}

#[test]
fn a_new_chat_is_only_kept_once_something_is_said() {
    let dir = folder();
    put(&dir, "one", 1, "A funnel");
    let a = app(&dir);
    a.call("chat_new", &json!({})).unwrap();
    let c = chat(&a);
    assert_eq!((&c["title"], &c["items"]), (&json!("New chat"), &json!([])));
    a.call("chat_open", &json!({"id": "one"})).unwrap();
    a.call("chat_new", &json!({})).unwrap();
    assert_eq!(chat(&a)["id"], c["id"], "the same empty one");
    assert_eq!(ids(&a, "chats", ""), ["one"]);
}

#[test]
fn a_deleted_chat_can_come_back_with_its_files() {
    let dir = folder();
    put(&dir, "old", 1, "Long gone");
    put(&dir, "one", 2, "A funnel");
    std::fs::create_dir(dir.join("attachments")).unwrap();
    std::fs::write(dir.join("attachments/a.txt"), "hi").unwrap();
    let path = dir.join("chats/one.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    t["items"][0]["files"] = json!([{"id": "a.txt", "name": "a.txt", "kind": "text"}]);
    std::fs::write(&path, t.to_string()).unwrap();

    let a = app(&dir);
    a.call("chat_delete", &json!({"id": "one"})).unwrap();
    a.call("chat_delete", &json!({"id": "old"})).unwrap();
    assert!(!path.exists() && chat(&a)["items"] == json!([]));
    assert!(ids(&a, "chats", "").is_empty());
    assert_eq!(ids(&a, "deleted", "").len(), 2);

    // Deleted more than a month ago.
    let old = dir.join("chats/trash/old.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&old).unwrap()).unwrap();
    t["deleted"] = json!(1);
    std::fs::write(&old, t.to_string()).unwrap();
    let a = app(&dir);
    assert!(!old.exists());
    assert_eq!(ids(&a, "deleted", ""), ["one"]);

    a.call("chat_restore", &json!({"id": "one"})).unwrap();
    a.call("chat_open", &json!({"id": "one"})).unwrap();
    assert_eq!(chat(&a)["items"][0]["text"], "A funnel");
    assert_eq!(a.bin("file:a.txt").unwrap(), b"hi");
    assert!(path.exists() && !dir.join("chats/trash/one.json").exists());
}

/// A stand-in for the agent's program: it repeats what it was told, waits for
/// a file to appear, and answers.
#[cfg(unix)]
#[test]
fn an_agent_keeps_to_its_own_chat_while_another_is_read() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, bin) = (folder(), folder());
    let tool = bin.join("claude");
    let script = format!(
        "#!/bin/sh\ncat > '{0}/told'\nmv '{0}/told' '{0}/heard'\nwhile [ ! -f '{0}/go' ]; do sleep 0.05; done\necho '{{\"type\":\"result\",\"result\":\"All done.\"}}'\n",
        bin.display()
    );
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    // The only test here that reads or changes it.
    unsafe { std::env::set_var("PATH", format!("{}:{path}", bin.display())) };

    put(&dir, "one", 1, "SECRET funnel");
    put(&dir, "two", 2, "A gear");
    let a = app(&dir);
    let ask = |id: &str, text: &str| {
        let account = json!({"id": "x", "tool": "claude", "label": "", "dir": "", "ready": true, "detail": ""});
        a.call(
            "ask",
            &json!({"chat": id, "text": text, "script": "box(1, 1, 1)", "machine": "",
                              "material": "", "account": account}),
        )
    };
    let until = |what: &dyn Fn() -> bool| {
        for _ in 0..400 {
            if what() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("it never happened");
    };
    assert!(ask("three", "x").is_err());
    assert_eq!(chat(&a)["running"], false);

    ask("two", "Add a tooth").unwrap();
    until(&|| bin.join("heard").exists());
    let told = std::fs::read_to_string(bin.join("heard")).unwrap();
    assert!(told.contains("A gear") && told.contains("Add a tooth"));
    assert!(!told.contains("SECRET"), "{told}");

    // Read another, start a new one, and come back while it works.
    a.call("chat_open", &json!({"id": "one"})).unwrap();
    let c = chat(&a);
    assert_eq!((&c["id"], &c["work"]["id"]), (&json!("one"), &json!("two")));
    assert_eq!(c["items"].as_array().unwrap().len(), 1);
    a.call("chat_new", &json!({})).unwrap();
    a.call("chat_open", &json!({"id": "two"})).unwrap();
    assert_eq!(chat(&a)["items"].as_array().unwrap().len(), 2);
    assert!(a.call("chat_delete", &json!({"id": "two"})).is_err());
    assert!(ask("one", "Me too").is_err(), "one at a time");
    a.call("chat_open", &json!({"id": "one"})).unwrap();
    a.call("chat_rename", &json!({"id": "two", "title": "Clock"}))
        .unwrap();

    std::fs::write(bin.join("go"), "").unwrap();
    until(&|| chat(&a)["running"] == false);
    let c = chat(&a);
    assert_eq!(c["items"], json!([you("SECRET funnel")]));
    assert_eq!(
        (&c["news"]["title"], &c["work"]),
        (&json!("Clock"), &Value::Null)
    );
    a.call("chat_open", &json!({"id": "two"})).unwrap();
    let c = chat(&a);
    assert_eq!(c["items"][2]["text"], "All done.");
    assert!(c["news"].is_null());
    let was = a.call("chat_model", &json!({"id": "two"})).unwrap();
    assert_eq!(was, "box(1, 1, 1)");

    // Sent to a chat that is not on show, as a waiting message is.
    ask("one", "Wider").unwrap();
    assert_eq!(chat(&a)["id"], "two");
    until(&|| chat(&a)["running"] == false);
    let b = app(&dir);
    b.call("chat_open", &json!({"id": "one"})).unwrap();
    assert_eq!(chat(&b)["items"][2]["text"], "All done.");
}
