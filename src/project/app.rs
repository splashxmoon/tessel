//! What the window asks of a project: start where it was left, keep, open,
//! save, versions, and the comparison of two of them. This is a part of the
//! `api` module, which holds the model and the tests.
use super::{App, Chats, Flow, Strain, arg, from_base64, guard, lock, put, renew, script};
use crate::files;
use crate::mesh::Mesh;
use crate::project::desk::{self, Mark, Version, Work, drawn, is_project, now, plain};
use crate::project::pack::{self, Entries};
use crate::project::{disk, trouble};
use crate::raster;
use crate::script::Model;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Numbers behind a picture that are larger than this stay out of a project.
const MOST_BIN: usize = 150_000_000;
/// A project file larger than this would not fit in memory unpacked.
const MOST_FILE: u64 = 2 << 30;

#[derive(Default)]
pub struct Desk {
    work: Option<Work>,
    /// Which script the model on show was built from.
    built: Option<String>,
    /// Kept tests that are on show, as nothing newer has run.
    served: BTreeSet<String>,
    /// Goes up with every project opened, so the window sees new answers.
    era: u64,
    versus: Option<Versus>,
}
/// Two versions held against each other.
struct Versus {
    meshes: Vec<Mesh>,
    pictures: [Vec<u8>; 2],
}

/// Turned as the first view of a sheet is.
const VIEW: ([f32; 3], [f32; 3]) = ([0.783, 0.622, 0.0], [-0.319, 0.402, 0.858]);

fn built_from(src: &str, upto: Option<usize>) -> String {
    disk::sum(format!("{upto:?}|{src}").as_bytes())
}
fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
/// The one name of a file, however it was reached. One that is not there yet
/// already has the name it will get, or the first save would be under another
/// name than the second.
fn real(p: &Path) -> PathBuf {
    let new = || {
        Some(
            std::fs::canonicalize(p.parent()?)
                .ok()?
                .join(p.file_name()?),
        )
    };
    (std::fs::canonicalize(p).ok().or_else(new)).unwrap_or_else(|| p.to_path_buf())
}
/// A test's own number in this run of the program.
fn number(rev: &Value) -> String {
    static RUN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    format!("{}-{rev}", RUN.get_or_init(desk::new_id))
}
/// Whether a section of "poll" has something of its own to say.
fn speaks(v: &Value) -> bool {
    v["running"] == true || v["done"] == true || !v["error"].is_null() || !v["report"].is_null()
}

/// The script in a file, or why it is none.
fn script_in(data: Vec<u8>) -> Result<String, String> {
    if data.iter().all(u8::is_ascii_whitespace) {
        return Err("the file is empty".into());
    }
    let s = String::from_utf8(data)
        .ok()
        .filter(|s| !s.contains('\0'))
        .ok_or("it is not a Tessel model: there is no readable text in it")?;
    Ok(s.trim_start_matches('\u{feff}').replace("\r\n", "\n"))
}

/// What was in a file that is being opened.
struct Loaded {
    all: Entries,
    lost: Vec<String>,
    mark: Option<Mark>,
}
fn load(p: &Path) -> Result<Loaded, String> {
    let name = disk::called(p);
    let bad = |e: String| format!("{name} did not open: {e}.");
    let m = std::fs::metadata(p).map_err(|e| bad(disk::why(&e)))?;
    if !m.is_file() {
        return Err(bad("it is not a file".into()));
    }
    let most = if is_project(p) { MOST_FILE } else { 20_000_000 };
    if m.len() > most {
        return Err(bad("it is too large".into()));
    }
    let data = std::fs::read(p).map_err(|e| bad(disk::why(&e)))?;
    let mark = Mark::of(p);
    let (all, lost) = if is_project(p) {
        pack::unpack(&data).map_err(bad)?
    } else {
        let s = script_in(data).map_err(bad)?;
        (
            Entries::from([("model.rhai".into(), s.into_bytes())]),
            Vec::new(),
        )
    };
    Ok(Loaded { all, lost, mark })
}
fn entry(all: &Entries, name: &str) -> Value {
    all.get(name)
        .and_then(|b| serde_json::from_slice(b).ok())
        .unwrap_or_default()
}
/// "chats/18f.json" as "18f", when it is one of those.
fn inside<'a>(name: &'a str, dir: &str, end: &str) -> Option<&'a str> {
    let n = name.strip_prefix(dir)?.strip_suffix(end)?;
    (!n.contains('/')).then_some(n)
}
fn some(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

impl App {
    fn root(&self) -> PathBuf {
        self.dir.join("work")
    }
    fn at(&self) -> String {
        let d = lock(&self.desk);
        d.work.as_ref().map(|w| w.id.clone()).unwrap_or_default()
    }

    // ---- What the rest of the app tells ----

    /// A build came to an end, well or not: this script does not bring
    /// Tessel down.
    pub(super) fn ended<T>(&self, r: T) -> T {
        if let Some(w) = &mut lock(&self.desk).work
            && w.s.tries > 0
        {
            w.s.tries = 0;
            let _ = w.keep();
        }
        r
    }
    /// The model on show comes from this script. While a slider is held it is
    /// not the script as it stands.
    pub(super) fn built(&self, src: &str, upto: Option<usize>, held: bool) {
        lock(&self.desk).built = (!held).then(|| built_from(src, upto));
    }
    pub(super) fn keep_drawing(&self, doc: &Value) -> Result<Value, String> {
        match &mut lock(&self.desk).work {
            Some(w) => w.draw(doc.clone()),
            None => disk::write(&self.dir.join("drawing.json"), doc.to_string().as_bytes()),
        }
        .map(|_| Value::Null)
    }
    /// The app closes in good order.
    pub(super) fn put_away(&self) {
        if let Some(w) = &mut lock(&self.desk).work {
            w.s.closed = true;
            let _ = w.keep();
        }
    }

    // ---- Finished tests, kept and shown again ----

    /// Keeps every finished test of the model on show in its folder.
    fn take_tests(&self, printing: &str) -> Result<(), String> {
        let (v, m) = (self.poll(usize::MAX, None), self.model()?);
        let of = lock(&self.desk).built.clone();
        let Some(of) = of else { return Ok(()) };
        let mut found: Vec<(String, Value, Vec<String>)> = Vec::new();
        let live = |s: &Value| speaks(s) && s["running"] != true && s["kept"] != true;
        let same = (lock(&self.flow).mesh.as_ref()).is_some_and(|k| k.verts == m.mesh.verts);
        if live(&v["flow"]) && !v["flow"]["report"].is_null() && same {
            let t = json!({"at": number(&v["flow"]["field"]), "poll": v["flow"]});
            found.push(("flow".into(), t, vec!["field".into()]));
        }
        let s = &v["stress"];
        if live(s) && !s["report"].is_null() && s["fits"] == true {
            let t = json!({"at": number(&s["field"]), "poll": s});
            found.push(("stress".into(), t, vec!["stress".into()]));
        }
        for (kind, s) in v["sims"].as_object().into_iter().flatten() {
            if live(s) && s["done"] == true && s["fits"] == true {
                let report = self.lab.report(kind)?;
                let bins = match kind.as_str() {
                    "gas" => vec!["gas".into(), "gas.lines".into()],
                    "shake" => (0..20).map(|n| format!("shake.{n}")).collect(),
                    k => vec![k.to_string()],
                };
                let t = json!({"at": number(&s["rev"]), "poll": s, "report": report});
                found.push((kind.clone(), t, bins));
            }
        }
        let goals = json!(self.goals.list(&m, printing));
        let tested = |g: &Value| !g["test"].is_null() && g["state"] != "unchecked";
        if goals.as_array().is_some_and(|l| l.iter().any(tested)) {
            let t = json!({"at": number(&v["goals"]["rev"]), "report": goals});
            found.push(("goals".into(), t, Vec::new()));
        }
        for (kind, mut t, bins) in found {
            let known = |w: &Work| w.tests.get(&kind).is_some_and(|k| k["at"] == t["at"]);
            if lock(&self.desk).work.as_ref().is_none_or(known) {
                continue;
            }
            let bins: Vec<(String, Vec<u8>)> = bins
                .into_iter()
                .map_while(|n| self.bin(&n).ok().map(|b| (n, b)))
                .filter(|b| b.1.len() <= MOST_BIN)
                .collect();
            t["of"] = json!(of);
            t["version"] = json!(env!("CARGO_PKG_VERSION"));
            if let Some(w) = &mut lock(&self.desk).work {
                w.test(&kind, t, &bins)?;
            }
        }
        Ok(())
    }

    /// Puts kept answers in "poll" where no newer test has anything to say.
    pub(super) fn fill(&self, v: &mut Value) {
        let mut d = lock(&self.desk);
        let d = &mut *d;
        let Some(w) = &d.work else { return };
        for (kind, t) in &w.tests {
            let now = match kind.as_str() {
                "goals" => continue,
                "flow" | "stress" => &mut v[kind.as_str()],
                k => &mut v["sims"][k],
            };
            if speaks(now) {
                d.served.remove(kind);
                continue;
            }
            let fits = d.built.is_some() && t["of"] == json!(d.built);
            if !d.served.contains(kind) {
                // It comes up with the very model it was about, and then
                // stays until something newer does, as any answer would.
                if !fits || (kind == "flow" && !self.blow_again(w, t)) {
                    continue;
                }
                d.served.insert(kind.clone());
            }
            let (rev, model) = (json!(d.era * 1_000_000 + 1), now["model"].clone());
            *now = t["poll"].clone();
            now["kept"] = json!(true);
            now["fits"] = json!(fits);
            match kind.as_str() {
                "flow" => now["field"] = json!(lock(&self.flow).field_rev),
                "stress" => (now["field"], now["model"]) = (rev, model),
                _ => now["rev"] = rev,
            }
        }
    }
    /// The air of a kept run is put back where probes and pictures look for it.
    fn blow_again(&self, w: &Work, t: &Value) -> bool {
        let field = w.bin("field").and_then(|b| crate::project::app_field(&b));
        let settings = serde_json::from_value(t["poll"]["settings"].clone()).ok();
        let (Some(field), Some(settings), Ok(m)) = (field, settings, self.model()) else {
            return false;
        };
        let mut f = lock(&self.flow);
        f.field = Some(Arc::new(field));
        f.settings = Some(settings);
        f.direction = t["poll"]["direction"].as_str().unwrap_or("+x").into();
        f.mesh = Some(Arc::new(m.mesh.clone()));
        f.field_rev += 1;
        true
    }
    pub(super) fn kept_bin(&self, name: &str) -> Option<Vec<u8>> {
        let d = lock(&self.desk);
        if let Some(n) = name.strip_prefix("work:") {
            if let Some(id) = n.strip_prefix("picture:") {
                return d.work.as_ref()?.picture(id);
            }
            let v = d.versus.as_ref()?;
            return match n {
                "before" => Some(v.pictures[0].clone()),
                "after" => Some(v.pictures[1].clone()),
                "versus" => {
                    let mut out = (v.meshes.len() as u32).to_le_bytes().to_vec();
                    v.meshes.iter().for_each(|m| put(&mut out, m));
                    Some(out)
                }
                _ => None,
            };
        }
        let kind = name.split('.').next()?;
        (d.served.contains(kind) && kind != "flow").then(|| d.work.as_ref()?.bin(name))?
    }
    pub(super) fn kept_report(&self, kind: &str) -> Option<Value> {
        let d = lock(&self.desk);
        (d.served.contains(kind))
            .then(|| Some(d.work.as_ref()?.tests.get(kind)?["report"].clone()))?
    }
    /// Goals that were tested before the project was closed.
    pub(super) fn kept_goals(&self, mut now: Value) -> Value {
        let d = lock(&self.desk);
        let kept = d.work.as_ref().and_then(|w| w.tests.get("goals"));
        let Some(t) = kept.filter(|t| d.built.is_some() && t["of"] == json!(d.built)) else {
            return now;
        };
        for g in now.as_array_mut().into_iter().flatten() {
            let old = t["report"].as_array().and_then(|l| {
                l.iter().find(|o| {
                    ["n", "title", "limit", "part", "test"]
                        .iter()
                        .all(|k| o[k] == g[k])
                })
            });
            if let Some(o) = old
                && g["state"] == "unchecked"
            {
                *g = o.clone();
            }
        }
        now
    }
    /// Nothing that ran before is about the model that comes now.
    fn clear(&self) {
        let _ = renew(&self.build_stop);
        for s in [&self.slice_stop, &self.flow_stop, &self.stress_stop] {
            renew(s);
        }
        *lock(&self.slice) = Default::default();
        let mut f = lock(&self.flow);
        *f = Flow {
            field_rev: f.field_rev,
            ..Default::default()
        };
        drop(f);
        let mut s = lock(&self.stress);
        *s = Strain {
            rev: s.rev,
            ..Default::default()
        };
        drop(s);
        self.lab.clear();
    }

    // ---- From one project to another ----

    /// The chats, or the searches, that belong to the work on show: those that
    /// came with it and those used since it was opened.
    fn mine(&self, w: &Work) -> (Vec<String>, Vec<String>) {
        let all = lock(&self.chat).chats.list("");
        let chats = all["chats"].as_array().into_iter().flatten();
        let mut chats: Vec<(u64, String)> = chats
            .filter_map(|c| Some((c["used"].as_u64()?, c["id"].as_str()?.to_string())))
            .filter(|(used, id)| *used >= w.s.opened || w.s.chats.contains(id))
            .collect();
        chats.sort();
        let dir = std::fs::read_dir(self.dir.join("explore"));
        let mut searches: Vec<String> = dir
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".json")?.to_string()))
            .filter(|n| n.parse::<u64>().is_ok_and(|t| t >= w.s.opened) || w.s.searches.contains(n))
            .collect();
        searches.sort();
        (chats.into_iter().map(|c| c.1).collect(), searches)
    }

    fn turn_to(&self, mut next: Work) -> Result<(), String> {
        self.clear();
        let old = lock(&self.desk).work.take();
        if let Some(mut w) = old {
            (w.s.chats, w.s.searches) = self.mine(&w);
            w.s.closed = true;
            let _ = w.keep();
            if w.untouched() && w.s.chats.is_empty() {
                desk::drop_home(w);
            }
        }
        next.s.closed = false;
        next.s.dropped = 0;
        next.keep()?;
        let _ = disk::write(&self.root().join("open.txt"), next.id.as_bytes());
        let mut c = lock(&self.chat);
        // The chat it was last talked about in, or a clean page.
        let last = next.s.chats.iter().rev();
        if !last.clone().any(|id| c.chats.open(id).is_ok()) {
            c.chats.fresh();
        }
        drop(c);
        let mut d = lock(&self.desk);
        d.work = Some(next);
        d.built = None;
        d.served.clear();
        d.versus = None;
        d.era += 1;
        drop(d);
        self.hand_circuit();
        Ok(())
    }
    fn free(&self) -> Result<(), String> {
        if lock(&self.chat).running {
            return Err("The agent is working. Wait until it is done, or stop it first.".into());
        }
        Ok(())
    }

    /// Everything the window needs to show the work.
    fn told(&self, more: Value) -> Result<Value, String> {
        let d = lock(&self.desk);
        let w = d.work.as_ref().ok_or("Nothing is open.")?;
        let mut v = json!({"id": w.id, "name": w.s.name, "path": w.s.path, "script": w.s.script, "cut": w.s.cut,
            "at": w.s.at, "drawing": w.drawing, "settings": w.settings, "versions": *w.versions,
            "board": {"text": w.board, "at": w.s.board_at, "versions": *w.boards},
            "changed": w.s.changed, "dirty": w.unsaved(), "chats": w.s.chats.len(), "era": d.era});
        for (k, x) in more.as_object().into_iter().flatten() {
            v[k] = x.clone();
        }
        Ok(v)
    }

    /// Takes up the work that was open last, whatever ended it.
    fn start_work(&self) -> Result<Value, String> {
        if lock(&self.desk).work.is_some() {
            return self.told(json!({}));
        }
        let root = self.root();
        std::fs::create_dir_all(&root)
            .map_err(|e| format!("Tessel can't keep your work: {}.", disk::why(&e)))?;
        disk::sweep(&self.dir);
        disk::sweep(&root);
        let _ = std::fs::remove_dir_all(self.dir.join("incoming"));
        let last = std::fs::read_to_string(root.join("open.txt")).ok();
        let mut more = json!({});
        let mut next = None;
        if let Some(id) = &last {
            match Work::open(&root, id) {
                Ok(Some(mut w)) if w.s.tries >= 2 => {
                    // Twice it never got as far as a model: not a third time.
                    w.s.tries = 0;
                    w.s.closed = true;
                    let _ = w.keep();
                    more = json!({"trouble": format!("Tessel stopped twice while it was building \"{}\", so a new part is open instead. The other is kept in File, Unsaved work.", w.s.name)});
                }
                Ok(Some(w)) => {
                    more = json!({"recovered": !w.s.closed && w.unsaved()});
                    next = Some(w);
                }
                // Another Tessel has it open, so this one starts with a new part.
                Ok(None) => {}
                Err(e) => more = json!({"trouble": e}),
            }
        }
        let mut w = match next {
            Some(w) => w,
            None => {
                // What versions before projects kept.
                let old = std::fs::read_to_string(self.dir.join("session.rhai")).ok();
                let old = old.filter(|s| last.is_none() && !s.trim().is_empty());
                let first = super::EXAMPLES[0];
                let mut w = match &old {
                    Some(s) => Work::fresh(&root, "Untitled", s)?,
                    None => Work::fresh(&root, first.0, first.1)?,
                };
                if old.is_some() {
                    let doc = std::fs::read(self.dir.join("drawing.json")).ok();
                    if let Some(d) = doc.and_then(|b| serde_json::from_slice(&b).ok()) {
                        w.draw(d)?;
                    }
                    w.s.first.clear();
                }
                w
            }
        };
        w.s.closed = false;
        w.s.tries += 1;
        w.keep()?;
        disk::write(&root.join("open.txt"), w.id.as_bytes())?;
        let here = w.id.clone();
        let mut d = lock(&self.desk);
        d.work = Some(w);
        d.era += 1;
        drop(d);
        self.hand_circuit();
        std::thread::spawn(move || desk::tidy(&root, &here));
        self.told(more)
    }

    fn keep_work(&self, a: &Value) -> Result<Value, String> {
        let mut d = lock(&self.desk);
        // A word that comes late, about work that was put away since.
        let Some(w) = d.work.as_mut().filter(|w| a["id"] == json!(w.id)) else {
            return Ok(Value::Null);
        };
        let src: String = arg(a, "script")?;
        let settings = w.set(a["settings"].clone());
        let (cut, at) = (a["cut"].as_u64(), a["at"].as_str().unwrap_or(&w.s.at));
        if w.due || (&src, cut, at) != (&w.s.script, w.s.cut, w.s.at.as_str()) {
            w.s.at = at.into();
            if src != w.s.script {
                w.s.changed = now();
            }
            (w.s.script, w.s.cut) = (src, cut);
            w.keep()?;
        }
        settings?;
        Ok(json!({"dirty": w.unsaved()}))
    }

    fn new_work(&self, a: &Value) -> Result<Value, String> {
        self.free()?;
        let (name, src): (String, String) = (arg(a, "name")?, arg(a, "script")?);
        let mut w = Work::fresh(&self.root(), &name, &src)?;
        if a["drawing"].is_object() {
            w.draw(a["drawing"].clone())?;
        }
        self.turn_to(w)?;
        self.told(json!({}))
    }

    fn open_work(&self, a: &Value) -> Result<Value, String> {
        self.free()?;
        let path = real(&arg::<PathBuf>(a, "path")?);
        let how = a["how"].as_str().unwrap_or("");
        let name = disk::called(&path);
        let root = self.root();
        let mut notes: Vec<String> = Vec::new();
        let mut into = None;
        if how != "copy" {
            let here = {
                let d = lock(&self.desk);
                let w = d.work.as_ref();
                w.filter(|w| w.s.path.as_ref() == Some(&path))
                    .map(|w| (w.id.clone(), w.unsaved()))
            };
            if let Some((_, true)) = here
                && how != "saved"
            {
                return Ok(json!({"same": true}));
            }
            if here.is_some() {
                // The same folder, filled again from the file.
                let l = load(&path)?;
                self.clear();
                let mut w = lock(&self.desk).work.take().ok_or("Nothing is open.")?;
                let r = self.refill(&mut w, l, &path);
                lock(&self.desk).work = Some(w);
                notes.extend(r?);
                let mut d = lock(&self.desk);
                d.built = None;
                d.served.clear();
                d.era += 1;
                drop(d);
                self.hand_circuit();
                return self.told(json!({"notes": notes, "again": true}));
            }
            if let Some(id) = desk::of_file(&root, &path) {
                let Some(mut w) = Work::open(&root, &id)? else {
                    return Ok(json!({"busy": true, "name": name}));
                };
                if w.unsaved() && how != "saved" {
                    if w.outside(true).is_none() && path.exists() {
                        let when = w.s.changed;
                        self.turn_to(w)?;
                        return self.told(json!({"unsaved": when}));
                    }
                    // Both went their own way: the file opens, and the other
                    // stays as work of its own.
                    w.s.path = None;
                    w.s.name = format!("{} (not saved)", w.s.name);
                    w.keep()?;
                    notes.push(format!("{name} has changed since you last worked on it here. Your unsaved changes from then are kept in File, Unsaved work."));
                } else {
                    into = Some(w);
                }
            }
        }
        let l = load(&path)?;
        let mut w = match into {
            Some(w) => w,
            None => Work::fresh(&root, &stem(&path), "")?,
        };
        match self.refill(&mut w, l, &path) {
            Ok(n) => notes.extend(n),
            Err(e) => {
                desk::drop_home(w);
                return Err(e);
            }
        }
        if how == "copy" {
            (w.s.path, w.s.mark, w.s.saved) = (None, None, None);
            w.s.first = w.state();
        }
        self.turn_to(w)?;
        self.told(json!({"notes": notes}))
    }

    /// Puts what was in a file into a folder of work; says what to know of it.
    fn refill(&self, w: &mut Work, l: Loaded, path: &Path) -> Result<Vec<String>, String> {
        let (all, mut lost, mut notes) = (l.all, l.lost, Vec::new());
        let about = entry(&all, "tessel.json");
        let src = all.get("model.rhai").cloned().unwrap_or_default();
        // The file takes the place of what is here. What no version holds, a
        // drawing or a script that does not build yet, is set aside first.
        let doc = entry(&all, "drawing.json");
        let known = |s: &str| {
            s.trim().is_empty()
                || all.get("model.rhai").is_some_and(|b| b == s.as_bytes())
                || w.versions.iter().any(|v| v.script == s)
        };
        // A script file says nothing of a circuit, so that one stays where it is.
        let wired = all.get("board.json").map_or(&[][..], Vec::as_slice);
        let other = is_project(path) && !w.board.is_empty() && w.board.as_bytes() != wired;
        if w.unsaved() && (!known(&w.s.script) || (drawn(&w.drawing) && w.drawing != doc) || other)
        {
            let name = format!("{} (not saved)", w.s.name);
            let mut other = Work::fresh(&self.root(), &name, &w.s.script)?;
            other.draw(w.drawing.clone())?;
            other.set(w.settings.clone())?;
            other.wire(w.board.clone(), "")?;
            // It counts as changed from the start, so nothing tidies it away.
            other.s.first.clear();
            (other.s.cut, other.s.closed) = (w.s.cut, true);
            other.keep()?;
            notes.push("What you had is kept in File, Unsaved work.".into());
        }
        w.s.script = script_in(src)
            .or_else(|e| {
                // The model is damaged, but its versions may not be.
                let mut old: Vec<Version> = all
                    .iter()
                    .filter(|(n, _)| inside(n, "versions/", ".json").is_some())
                    .filter_map(|(_, b)| serde_json::from_slice(b).ok())
                    .collect();
                old.sort_by_key(|v| v.at);
                let v = old.pop().ok_or(e)?;
                notes.push(
                    "The model itself was damaged, so this is the last version of it.".into(),
                );
                Ok(v.script)
            })
            .map_err(|e: String| format!("{} did not open: {e}.", disk::called(path)))?;
        w.s.path = Some(path.to_path_buf());
        w.s.name = stem(path);
        w.s.cut = about["cut"].as_u64();
        (w.s.changed, w.s.mark) = (now(), l.mark);
        if is_project(path) {
            w.s.at = about["at"]
                .as_str()
                .filter(|i| plain(i))
                .unwrap_or("")
                .into();
            w.draw(entry(&all, "drawing.json"))?;
            w.set(entry(&all, "settings.json"))?;
            let at = about["board_at"].as_str().filter(|i| plain(i));
            w.wire(
                String::from_utf8_lossy(wired).into_owned(),
                at.unwrap_or(""),
            )?;
            w.tests.clear();
            for (kind, t) in entry(&all, "tests.json").as_object().into_iter().flatten() {
                let bins = t["bins"].as_array().into_iter().flatten();
                let bins: Vec<(String, Vec<u8>)> = bins
                    .filter_map(|b| b.as_str())
                    .filter_map(|b| Some((b.into(), all.get(&format!("tests/{b}.bin"))?.clone())))
                    .collect();
                w.test(kind, t.clone(), &bins)?;
            }
            for (n, b) in &all {
                let circuit = inside(n, "boards/", ".json");
                let Some(id) = circuit.or_else(|| inside(n, "versions/", ".json")) else {
                    continue;
                };
                match serde_json::from_slice::<Version>(b) {
                    Ok(v) if v.id == id && plain(id) => {
                        let png = all.get(&format!("versions/{id}.png"));
                        let png = png.filter(|_| circuit.is_none());
                        let line = w.line(circuit.is_some()).0;
                        line.bring(v, png.map(Vec::as_slice))?;
                    }
                    _ => lost.push(n.clone()),
                }
            }
            for board in [false, true] {
                let at = w.line(board).1.to_string();
                let line = w.line(board).0;
                line.sort();
                line.thin(&at);
            }
            for (n, b) in &all {
                if let Some(f) = n.strip_prefix("files/")
                    && !files::bring(&self.dir, f, b)
                {
                    lost.push(n.clone());
                }
            }
            (w.s.chats, w.s.searches) = self.bring_talk(&all, &mut lost);
        } else {
            files::opened(path, &w.s.script, &self.dir);
        }
        w.s.saved = Some(w.state());
        w.keep()?;
        if !lost.is_empty() {
            notes.push(format!(
                "Part of this file is damaged. Everything else is here, but {} could not be read. Save it again under another name to keep what is left.",
                if lost.len() > 4 { some(lost.len(), "part") } else { lost.join(", ") }
            ));
        }
        Ok(notes)
    }
    /// Chats, what was sent with them, and searches come along.
    fn bring_talk(&self, all: &Entries, lost: &mut Vec<String>) -> (Vec<String>, Vec<String>) {
        let used = |b: &[u8]| {
            let v: Value = serde_json::from_slice(b).ok()?;
            Some((v["used"].as_u64()?, v["id"].as_str()?.to_string()))
        };
        let quick = |dir: &str, name: &str, b: &[u8]| {
            let dir = self.dir.join(dir);
            std::fs::create_dir_all(&dir).is_ok() && disk::quick(&dir.join(name), b).is_ok()
        };
        let (mut chats, mut searches, mut fresh) = (Vec::new(), Vec::new(), false);
        for (n, b) in all {
            if let Some(f) = n.strip_prefix("attachments/") {
                let fine = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'.';
                if f.bytes().all(fine) && !self.dir.join("attachments").join(f).exists() {
                    quick("attachments", f, b);
                }
            }
        }
        for (n, b) in all {
            if let Some(id) = inside(n, "chats/", ".json") {
                match used(b).filter(|u| u.1 == id && plain(id)) {
                    Some((when, _)) => {
                        let mine = std::fs::read(self.dir.join(n)).ok();
                        // A chat that went on here is newer than the one in the file.
                        if mine.and_then(|m| used(&m)).is_none_or(|m| m.0 < when) {
                            fresh |= quick("chats", &format!("{id}.json"), b);
                        }
                        chats.push((when, id.to_string()));
                    }
                    None => lost.push(n.clone()),
                }
            }
            if let Some(id) = inside(n, "explore/", ".json")
                && id.parse::<u64>().is_ok()
            {
                if !self.dir.join(n).exists() {
                    quick("explore", &format!("{id}.json"), b);
                }
                searches.push(id.to_string());
            }
        }
        if fresh {
            lock(&self.chat).chats = Chats::start(&self.dir);
        }
        chats.sort();
        (chats.into_iter().map(|c| c.1).collect(), searches)
    }

    /// All of the work, as it goes in a file. `share` leaves out what is only
    /// the person's own: chats, searches and versions.
    fn entries(&self, share: bool) -> Result<(Entries, Vec<String>), String> {
        let d = lock(&self.desk);
        let w = d.work.as_ref().ok_or("Nothing is open.")?;
        let (mut all, mut notes) = (Entries::new(), Vec::new());
        let about = json!({"format": pack::format(!w.board.is_empty()), "board_at": if share { "" } else { &w.s.board_at }, "version": env!("CARGO_PKG_VERSION"), "app": "Tessel",
            "saved": now(), "at": if share { "" } else { &w.s.at }, "cut": w.s.cut});
        all.insert("tessel.json".into(), about.to_string().into_bytes());
        all.insert("model.rhai".into(), w.s.script.clone().into_bytes());
        if drawn(&w.drawing) {
            all.insert("drawing.json".into(), w.drawing.to_string().into_bytes());
        }
        if !w.board.is_empty() {
            all.insert("board.json".into(), w.board.clone().into_bytes());
        }
        if w.settings.is_object() {
            all.insert("settings.json".into(), w.settings.to_string().into_bytes());
        }
        if !w.tests.is_empty() {
            let mut kept = w.tests.clone();
            if share {
                kept.retain(|_, t| t["of"] == json!(built_from(&w.s.script, None)));
            }
            for t in kept.values() {
                for b in t["bins"].as_array().into_iter().flatten() {
                    let name = b.as_str().unwrap_or_default();
                    if let Some(data) = w.bin(name) {
                        all.insert(format!("tests/{name}.bin"), data);
                    }
                }
            }
            all.insert("tests.json".into(), json!(kept).to_string().into_bytes());
        }
        let mut names = files::named(&w.s.script);
        if !share {
            for v in w.boards.iter() {
                let b = serde_json::to_vec(v).map_err(|e| e.to_string())?;
                all.insert(format!("boards/{}.json", v.id), b);
            }
            for v in w.versions.iter() {
                let b = serde_json::to_vec(v).map_err(|e| e.to_string())?;
                all.insert(format!("versions/{}.json", v.id), b);
                if let Some(p) = w.picture(&v.id) {
                    all.insert(format!("versions/{}.png", v.id), p);
                }
                names.extend(files::named(&v.script));
            }
            let (chats, searches) = self.mine(w);
            for id in chats {
                let name = format!("chats/{id}.json");
                let Ok(b) = std::fs::read(self.dir.join(&name)) else {
                    continue;
                };
                let v: Value = serde_json::from_slice(&b).unwrap_or_default();
                for f in v["items"].as_array().into_iter().flatten() {
                    for f in f["files"].as_array().into_iter().flatten() {
                        let id = f["id"].as_str().unwrap_or_default();
                        let at = crate::attach::file(&self.attachments(), id);
                        if let Some(b) = at.and_then(|p| std::fs::read(p).ok()) {
                            all.insert(format!("attachments/{id}"), b);
                        }
                    }
                }
                all.insert(name, b);
            }
            for id in searches {
                let name = format!("explore/{id}.json");
                if let Ok(b) = std::fs::read(self.dir.join(&name)) {
                    all.insert(name, b);
                }
            }
        }
        names.sort();
        names.dedup();
        let now = files::named(&w.s.script);
        for n in names {
            match files::copy(&n) {
                Some(b) => {
                    all.insert(format!("files/{n}"), b);
                }
                None if now.contains(&n) => notes.push(format!(
                    "The CAD file \"{n}\" is missing here, so it is not in the project either. Open it again to keep it."
                )),
                None => {}
            }
        }
        Ok((all, notes))
    }

    fn save_work(&self, a: &Value) -> Result<Value, String> {
        let mut path: PathBuf = arg(a, "path")?;
        let share = a["share"] == true;
        // Its own folder may have no room while there is some where this goes.
        let _ = self.keep_work(a);
        if let Some(m) = a["material"].as_str() {
            let _ = self.take_tests(m);
        }
        if path.extension().is_none() {
            path.set_extension("tessel");
        }
        let path = real(&path);
        {
            let mut d = lock(&self.desk);
            let w = d.work.as_mut().ok_or("Nothing is open.")?;
            // Someone else's changes are not written over without asking.
            if !share
                && a["over"] != true
                && w.s.path.as_ref() == Some(&path)
                && w.outside(true) == Some("changed")
            {
                return Ok(json!({"conflict": true}));
            }
        }
        let other = desk::of_file(&self.root(), &path).filter(|id| *id != self.at());
        if let Some(id) = &other {
            match Work::open(&self.root(), id)? {
                Some(mut w) if !share => {
                    // The file is this work's now; that one keeps what it had.
                    w.s.path = None;
                    w.keep()?;
                }
                Some(_) => {}
                None => {
                    return Err(format!(
                        "{} is open in another Tessel. Save under another name, or close it there first.",
                        disk::called(&path)
                    ));
                }
            }
        }
        let mut notes = Vec::new();
        let state;
        if is_project(&path) {
            let (all, n) = self.entries(share)?;
            notes = n;
            state = None;
            disk::write(&path, &pack::pack(&all, &AtomicBool::new(false))?)?;
        } else {
            let src: String = arg(a, "script")?;
            disk::write(&path, src.as_bytes())?;
            state = files::saved(&path, &src).err();
            if lock(&self.desk)
                .work
                .as_ref()
                .is_some_and(|w| !w.board.is_empty())
            {
                notes.push("This kind of file holds the script only, not the circuit. Save as a project (.tessel) to keep both together.".into());
            }
        }
        notes.extend(state);
        disk::sweep(path.parent().unwrap_or(Path::new(".")));
        if !share {
            let mut d = lock(&self.desk);
            let w = d.work.as_mut().ok_or("Nothing is open.")?;
            w.s.name = stem(&path);
            w.s.mark = Mark::of(&path);
            w.s.path = Some(path.clone());
            w.s.saved = Some(w.state());
            if let Err(e) = w.keep() {
                notes.push(format!("It is saved, but Tessel's own copy is not. {e}"));
            }
        }
        Ok(json!({"path": path, "notes": notes}))
    }

    /// The script in a model, to be put into the one that is open. The CAD
    /// files it is made of come along.
    fn peek(&self, path: &Path) -> Result<Value, String> {
        let path = real(path);
        let all = load(&path)?.all;
        let src = script_in(all.get("model.rhai").cloned().unwrap_or_default())
            .map_err(|e| format!("{} did not open: {e}.", disk::called(&path)))?;
        if is_project(&path) {
            for (n, b) in &all {
                if let Some(f) = n.strip_prefix("files/") {
                    files::bring(&self.dir, f, b);
                }
            }
        } else {
            files::opened(&path, &src, &self.dir);
        }
        Ok(json!(src))
    }

    fn watch_work(&self, a: &Value) -> Result<Value, String> {
        let mut d = lock(&self.desk);
        let w = d.work.as_mut().ok_or("Nothing is open.")?;
        let mut out = w.outside(false);
        // The person has seen it and goes on with their own.
        if a["seen"] == true && out == Some("changed") {
            w.s.mark = w.s.path.as_deref().and_then(Mark::of);
            w.s.saved = Some(String::new());
            w.keep()?;
            out = None;
        }
        Ok(json!({"id": w.id, "dirty": w.unsaved(), "outside": out}))
    }

    // ---- Two versions side by side ----

    fn compare(&self, a: &Value) -> Result<Value, String> {
        let stop = renew(&self.try_stop);
        let build = |k: &str| -> Result<Model, String> {
            let src: String = arg(&a[k], "script")?;
            let upto = a[k]["upto"].as_u64().map(|n| n as usize);
            let m = script::build_upto(&src, upto, &HashMap::new(), stop.clone());
            if stop.load(Relaxed) {
                return Err("superseded".into());
            }
            m.map_err(|e| {
                format!(
                    "The {} version does not build: {e}",
                    if k == "a" { "first" } else { "second" }
                )
            })
        };
        let (m, n) = (build("a")?, build("b")?);
        let (sm, sn) = (&*m.solid, &*n.solid);
        let ways = guard(|| {
            Ok(
                [sm.intersection(sn), sn.clone() - sm, sm.clone() - sn].map(|s| {
                    let v = s.volume();
                    (Mesh::from_solid(&s), v)
                }),
            )
        });
        if stop.load(Relaxed) {
            return Err("superseded".into());
        }
        let whole = |m: &Model| {
            let (lo, hi) = m.mesh.bounds();
            json!({"volume": sm_volume(m), "size": [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]], "parts": m.parts.len()})
        };
        let find = |m: &Model, name: &str| m.parts.iter().position(|p| p.name == name);
        let mut parts = Vec::new();
        for (i, p) in m.parts.iter().enumerate() {
            let before = m.solids[i].volume();
            let v = match find(&n, &p.name) {
                None => json!({"name": p.name, "what": "gone", "before": before}),
                Some(j) => {
                    let (q, after) = (&n.parts[j], n.solids[j].volume());
                    let same = p.mesh.verts == q.mesh.verts && p.mesh.tris == q.mesh.tris;
                    let what = match (same, p.color == q.color && p.material == q.material) {
                        (false, _) => "changed",
                        (true, false) => "looks",
                        _ => "same",
                    };
                    json!({"name": p.name, "what": what, "before": before, "after": after})
                }
            };
            parts.push(v);
        }
        for (j, q) in n.parts.iter().enumerate() {
            if find(&m, &q.name).is_none() {
                parts.push(json!({"name": q.name, "what": "new", "after": n.solids[j].volume()}));
            }
        }
        // Both pictures from one place and to one scale.
        let (a0, a1) = m.mesh.bounds();
        let (b0, b1) = n.mesh.bounds();
        let lo = [0, 1, 2].map(|k| a0[k].min(b0[k]));
        let hi = [0, 1, 2].map(|k| a1[k].max(b1[k]));
        let across = |x: [f32; 3]| (0..3).map(|k| (x[k] * (hi[k] - lo[k])).abs()).sum::<f32>();
        let size = across(VIEW.0).max(across(VIEW.1)) / 0.86;
        let shot = |m: &Model| {
            raster::shots(
                &[raster::Shot {
                    parts: m.parts.clone(),
                    right: crate::mesh::norm(VIEW.0),
                    up: crate::mesh::norm(VIEW.1),
                    at: Some([0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0)),
                    size: Some(size),
                    cut: None,
                }],
                640,
            )
            .png()
        };
        let mut out = json!({"a": whole(&m), "b": whole(&n), "parts": parts});
        let mut meshes = Vec::new();
        // Without the shapes of the difference the words still hold.
        if let Ok([both, new, gone]) = ways {
            (out["added"], out["removed"]) = (json!(new.1), json!(gone.1));
            let mut colors = Vec::new();
            for (mesh, color) in [
                (both.0, [150, 154, 164]),
                (new.0, [64, 178, 110]),
                (gone.0, [222, 88, 66]),
            ] {
                if !mesh.tris.is_empty() {
                    meshes.push(mesh);
                    colors.push(color);
                }
            }
            (out["colors"], out["min"], out["max"]) = (json!(colors), json!(lo), json!(hi));
        }
        lock(&self.desk).versus = Some(Versus {
            meshes,
            pictures: [shot(&m), shot(&n)],
        });
        Ok(out)
    }

    // ---- The circuit ----

    /// The circuit and board of the project that is open.
    pub fn circuit(&self) -> Result<crate::board::Design, String> {
        let d = lock(&self.desk);
        let text = d.work.as_ref().map_or("", |w| w.board.as_str());
        if text.is_empty() {
            return Err("This project has no circuit yet.".into());
        }
        serde_json::from_str(text).map_err(|e| format!("The circuit could not be read: {e}."))
    }
    /// Told whenever the circuit on show is another one, for a model script that places the board.
    /// Never while the desk is held: it takes a look at it.
    fn hand_circuit(&self) {
        crate::board::physical::hand(self.circuit().ok().map(Arc::new));
    }

    // ---- When something goes wrong ----

    /// What a person may want to send along with a problem. They read it
    /// first; Tessel sends nothing.
    fn report(&self) -> String {
        let mut s = format!(
            "Tessel {} on {} {}\nMade {}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            trouble::stamp(now())
        );
        s += if cfg!(feature = "exact") {
            "With exact shapes\n"
        } else {
            "Without exact shapes\n"
        };
        if let Ok(m) = self.model() {
            let t: usize = m.parts.iter().map(|p| p.mesh.tris.len()).sum();
            s += &format!(
                "The model has {} and {}\n",
                some(m.parts.len(), "part"),
                some(t, "triangle")
            );
        }
        if let Some(w) = &lock(&self.desk).work {
            let kind = match &w.s.path {
                Some(_) if w.is_script() => "a .rhai file",
                Some(_) => "a project",
                None => "not saved yet",
            };
            s += &format!(
                "It is {kind}, with {} and {}\n",
                some(w.s.script.lines().count(), "line"),
                some(w.versions.len(), "version")
            );
        }
        let last = trouble::last(&self.dir, 60);
        s += "\nWhat went wrong lately\n";
        if last.is_empty() {
            s += "Nothing was written down.\n";
        }
        last.iter().for_each(|l| s += &format!("{l}\n"));
        s
    }

    pub(super) fn work(&self, name: &str, a: &Value) -> Result<Value, String> {
        let id = || arg::<String>(a, "version");
        let desk = |f: &dyn Fn(&mut Work) -> Result<(), String>| {
            let mut d = lock(&self.desk);
            let w = d.work.as_mut().filter(|w| a["id"] == json!(w.id));
            // Said about work that was put away since.
            w.map_or(Ok(()), f).map(|_| Value::Null)
        };
        let board = a["board"] == true;
        match name {
            "work_start" => self.start_work(),
            "work_keep" => self.keep_work(a),
            "work_new" => self.new_work(a),
            "work_open" => self.open_work(a),
            "work_save" => self.save_work(a),
            "work_peek" => self.peek(&arg::<PathBuf>(a, "path")?),
            "work_watch" => self.watch_work(a),
            "work_tests" => self
                .take_tests(a["material"].as_str().unwrap_or(""))
                .map(|_| Value::Null),
            // Unsaved work: what there is, back to one, or away with one.
            "work_list" => Ok(json!(desk::unsaved(&self.root(), &self.at()))),
            "work_resume" => {
                self.free()?;
                let w = Work::open(&self.root(), &arg::<String>(a, "id")?)?;
                self.turn_to(w.ok_or("That work is open in another Tessel.")?)?;
                self.told(json!({}))
            }
            "work_drop" => {
                let w = Work::open(&self.root(), &arg::<String>(a, "id")?)?;
                let mut w = w.ok_or("That work is open in another Tessel.")?;
                w.s.dropped = if a["back"] == true { 0 } else { now() };
                w.keep().map(|_| Value::Null)
            }
            "work_picture" => {
                let (d, root) = (arg::<String>(a, "of")?, self.root());
                if !plain(&d) || !plain(&id()?) {
                    return Err("There is no such picture.".into());
                }
                let p = root.join(d).join("versions").join(format!("{}.png", id()?));
                Ok(json!(
                    std::fs::read(p).ok().map(|b| crate::project::base64(&b))
                ))
            }
            // The circuit and its board, as text. "board": true below speaks of
            // its versions instead of the script's.
            "work_board" => {
                let (text, at): (String, String) = (arg(a, "text")?, arg(a, "at")?);
                desk(&|w| w.wire(text.clone(), &at))?;
                self.hand_circuit();
                let d = lock(&self.desk);
                Ok(json!({"dirty": d.work.as_ref().is_some_and(Work::unsaved)}))
            }
            "work_version" => {
                let v: Version = arg(a, "version")?;
                desk(&|w| {
                    let (line, at) = w.line(board);
                    let at = at.to_string();
                    line.add(v.clone(), &at)
                })
            }
            "work_name" => {
                let (id, name, note): (String, String, String) =
                    (id()?, arg(a, "name")?, arg(a, "note")?);
                desk(&|w| {
                    w.line(board).0.change(&id, |v| {
                        v.name = name.trim().chars().take(120).collect();
                        v.note = note.trim().chars().take(4000).collect();
                    })?;
                    w.s.changed = now();
                    w.keep()
                })
            }
            "work_show" => {
                let (id, data) = (id()?, from_base64(&arg::<String>(a, "data")?));
                desk(&|w| w.show(&id, &data))
            }
            "work_lose" => {
                let id = id()?;
                desk(&|w| {
                    let (line, at) = w.line(board);
                    let at = at.to_string();
                    line.lose(&id, &at)
                })
            }
            "work_compare" => self.compare(a),
            "work_report" => Ok(json!(self.report())),
            "work_trouble" => {
                trouble::note(&self.dir, &format!("Window: {}", arg::<String>(a, "text")?));
                Ok(Value::Null)
            }
            _ => Err(format!("unknown call {name}")),
        }
    }
}

fn sm_volume(m: &Model) -> f64 {
    m.solid.volume()
}
