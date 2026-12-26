//! The folder a model is worked on in: its script, drawing, tests and every
//! version, kept as they change.
use super::disk;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Versions nobody named are thinned out past this many, the oldest first,
/// and past this many bytes. Named ones stay until a person deletes them.
pub const MOST_VERSIONS: usize = 300;
pub const MOST_BYTES: usize = 40_000_000;
/// A circuit is written whole for each version, so fewer are kept.
pub const MOST_BOARDS: usize = 100;
pub const MOST_BOARD_BYTES: usize = 15_000_000;
const DAY: u64 = 24 * 3600 * 1000;
/// How long deleted work can be brought back, and how long the folder of a
/// file that was saved stays after its last use.
pub const TRASH: u64 = 30 * DAY;
const IDLE: u64 = 90 * DAY;

/// The model as it was after one change.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    pub id: String,
    /// The version it was made from; empty for the first.
    pub parent: String,
    pub at: u64,
    /// What was done, in words.
    pub label: String,
    /// What a person calls it, and what they wrote about it.
    pub name: String,
    pub note: String,
    pub script: String,
    /// Where it was rolled back to, as the window counts.
    pub cut: Option<u64>,
    pub picture: bool,
}

/// A file on the disk as it was when last read or written.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub len: u64,
    pub modified: u64,
    pub sum: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub name: String,
    /// The file it was opened from or saved to.
    pub path: Option<PathBuf>,
    pub script: String,
    pub cut: Option<u64>,
    /// The version on show.
    pub at: String,
    pub opened: u64,
    pub changed: u64,
    pub mark: Option<Mark>,
    /// What `state` said when it was last saved, and at the very beginning.
    pub saved: Option<String>,
    pub first: String,
    /// Put away in good order, not cut off.
    pub closed: bool,
    /// Starts that never got as far as a model.
    pub tries: u32,
    /// When a person deleted it, or 0.
    pub dropped: u64,
    pub chats: Vec<String>,
    pub searches: Vec<String>,
    /// The version of the circuit on show.
    pub board_at: String,
}

/// Versions of one thing, each in a file of its own: the script's, and those
/// of the circuit, which go back and forth by themselves.
pub struct Line {
    dir: PathBuf,
    list: Vec<Version>,
    most: usize,
    bytes: usize,
}
impl std::ops::Deref for Line {
    type Target = Vec<Version>;
    fn deref(&self) -> &Vec<Version> {
        &self.list
    }
}

pub struct Work {
    pub id: String,
    pub home: PathBuf,
    pub s: Session,
    pub versions: Line,
    /// The circuit and its board as text, or empty. It is kept as it came, so
    /// that one that cannot be read is not lost either.
    pub board: String,
    /// Every version of it, with that text as its script.
    pub boards: Line,
    pub drawing: Value,
    pub settings: Value,
    /// Finished tests by kind: what was asked, the answer, the model it is of.
    pub tests: Map<String, Value>,
    /// The disk does not have what is here, as the last try failed.
    pub due: bool,
    _lock: File,
}

pub fn now() -> u64 {
    crate::api::now_ms()
}
pub fn new_id() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("{:x}-{:x}-{n:x}", now(), std::process::id())
}
/// Ids become file names, and may come from someone else's project.
pub fn plain(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Mark {
    pub fn of(path: &Path) -> Option<Mark> {
        let m = std::fs::metadata(path).ok()?;
        let sum = disk::sum(&std::fs::read(path).ok()?);
        Some(Mark {
            sum,
            ..Mark::glance(&m)
        })
    }
    fn glance(m: &std::fs::Metadata) -> Mark {
        let t = m.modified().ok();
        let t = t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        Mark {
            len: m.len(),
            modified: t.map_or(0, |t| t.as_millis() as u64),
            sum: String::new(),
        }
    }
}

/// Holds a folder, with a moment's patience: a look through all the work, here
/// or in another Tessel, holds each folder for an instant.
fn soon(home: &Path) -> std::io::Result<Option<File>> {
    for _ in 0..20 {
        if let Some(f) = disk::hold(home)? {
            return Ok(Some(f));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Ok(None)
}

/// A drawing with nothing on it is no drawing.
pub fn drawn(doc: &Value) -> bool {
    let some = |v: &Value| match v {
        Value::Array(l) => !l.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => false,
    };
    some(&doc["ents"]) || some(&doc["sheets"])
}

fn json_at<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

impl Work {
    /// An empty folder for new work.
    pub fn fresh(root: &Path, name: &str, script: &str) -> Result<Work, String> {
        let id = new_id();
        let home = root.join(&id);
        let bad = |e: std::io::Error| format!("Could not keep your work: {}.", disk::why(&e));
        std::fs::create_dir_all(&home).map_err(bad)?;
        let (versions, boards) = (Line::of_script(&home), Line::of_board(&home));
        std::fs::create_dir_all(&versions.dir).map_err(bad)?;
        let lock = soon(&home).map_err(bad)?;
        let mut w = Work {
            id,
            home,
            s: Session {
                name: name.into(),
                script: script.into(),
                opened: now(),
                changed: now(),
                ..Default::default()
            },
            versions,
            board: String::new(),
            boards,
            drawing: Value::Null,
            settings: Value::Null,
            tests: Map::new(),
            due: false,
            _lock: lock.ok_or("That work is open in another Tessel.")?,
        };
        w.s.first = w.state();
        w.keep()?;
        Ok(w)
    }

    /// Work that was put away or cut off. Ok(None) while another Tessel has it.
    pub fn open(root: &Path, id: &str) -> Result<Option<Work>, String> {
        Work::take(root, id, soon)
    }
    fn take(
        root: &Path,
        id: &str,
        hold: impl Fn(&Path) -> std::io::Result<Option<File>>,
    ) -> Result<Option<Work>, String> {
        let home = root.join(id);
        if !plain(id) || !home.is_dir() {
            return Err("That work is gone.".into());
        }
        let Some(lock) = hold(&home).map_err(|e| disk::why(&e))? else {
            return Ok(None);
        };
        disk::sweep(&home);
        let (mut versions, mut boards) = (Line::of_script(&home), Line::of_board(&home));
        let _ = std::fs::create_dir_all(&versions.dir);
        versions.read();
        boards.read();
        // The disk lost the session itself: the last version is the next best.
        let s = json_at::<Session>(&home.join("session.json")).or_else(|| {
            let v = versions.last()?;
            Some(Session {
                name: "Recovered".into(),
                script: v.script.clone(),
                at: v.id.clone(),
                opened: v.at,
                changed: v.at,
                ..Default::default()
            })
        });
        Ok(Some(Work {
            id: id.into(),
            s: s.ok_or("That work could not be read.")?,
            versions,
            // Not looked into here: what is in it, the window can say.
            board: std::fs::read(home.join("board.json"))
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default(),
            boards,
            drawing: json_at(&home.join("drawing.json")).unwrap_or_default(),
            settings: json_at(&home.join("settings.json")).unwrap_or_default(),
            tests: json_at(&home.join("tests.json")).unwrap_or_default(),
            home,
            due: false,
            _lock: lock,
        }))
    }

    /// Writes the session down, and everything else as well when the disk did
    /// not take it last time.
    pub fn keep(&mut self) -> Result<(), String> {
        let b = serde_json::to_vec(&self.s).map_err(|e| e.to_string())?;
        if std::mem::replace(&mut self.due, true) {
            self.part("drawing.json", &self.drawing)?;
            self.part("settings.json", &self.settings)?;
            self.part("tests.json", &Value::Object(self.tests.clone()))?;
            self.put_board()?;
        }
        disk::write(&self.home.join("session.json"), &b)?;
        self.due = false;
        Ok(())
    }
    fn part(&self, name: &str, v: &Value) -> Result<(), String> {
        disk::write(&self.home.join(name), v.to_string().as_bytes())
    }
    pub fn draw(&mut self, doc: Value) -> Result<(), String> {
        if doc != self.drawing {
            self.drawing = doc;
            self.s.changed = now();
            let done = self.part("drawing.json", &self.drawing);
            self.due |= done.is_err();
            done?;
            self.keep()?;
        }
        Ok(())
    }
    fn put_board(&self) -> Result<(), String> {
        let to = self.home.join("board.json");
        if self.board.is_empty() && !to.exists() {
            return Ok(());
        }
        disk::write(&to, self.board.as_bytes())
    }
    /// The circuit as it is now, and which of its versions that is.
    pub fn wire(&mut self, text: String, at: &str) -> Result<(), String> {
        if text != self.board {
            self.board = text;
            self.s.changed = now();
            let done = self.put_board();
            self.due |= done.is_err();
            done?;
        } else if !self.due && at == self.s.board_at {
            return Ok(());
        }
        self.s.board_at = at.into();
        self.keep()
    }
    pub fn set(&mut self, settings: Value) -> Result<(), String> {
        if settings.is_object() && settings != self.settings {
            self.settings = settings;
            let done = self.part("settings.json", &self.settings);
            self.due |= done.is_err();
            done?;
        }
        Ok(())
    }
    /// Keeps the answer of a test, with the numbers its picture is made of.
    pub fn test(
        &mut self,
        kind: &str,
        mut told: Value,
        bins: &[(String, Vec<u8>)],
    ) -> Result<(), String> {
        let dir = self.home.join("tests");
        std::fs::create_dir_all(&dir).map_err(|e| disk::why(&e))?;
        for (name, data) in bins {
            disk::write(&dir.join(format!("{name}.bin")), data)?;
        }
        told["bins"] = json!(bins.iter().map(|b| &b.0).collect::<Vec<_>>());
        let mut all = self.tests.clone();
        all.insert(kind.into(), told);
        self.part("tests.json", &Value::Object(all.clone()))?;
        self.tests = all;
        self.s.changed = now();
        self.keep()
    }
    pub fn bin(&self, name: &str) -> Option<Vec<u8>> {
        let known = |t: &Value| {
            t["bins"]
                .as_array()
                .is_some_and(|l| l.iter().any(|b| b == name))
        };
        let kept = self.tests.values().any(known);
        (kept && !name.contains(['/', '\\']))
            .then(|| std::fs::read(self.home.join("tests").join(format!("{name}.bin"))).ok())?
    }

    pub fn is_script(&self) -> bool {
        let p = self.s.path.as_ref();
        p.is_some_and(|p| !is_project(p))
    }
    /// A mark for everything a person would miss if it were not saved. A
    /// `.rhai` file holds only the script, so only that counts there.
    pub fn state(&self) -> String {
        let mut all = self.s.script.clone();
        if !self.is_script() {
            if drawn(&self.drawing) {
                all += &self.drawing.to_string();
            }
            if !self.board.is_empty() {
                all += &format!("\nboard {}", self.board);
            }
            for (k, t) in &self.tests {
                all += &format!("\n{k} {} {}", t["at"], t["of"]);
            }
            let own = |v: &&Version| !v.name.is_empty() || !v.note.is_empty();
            for v in self.versions.iter().chain(self.boards.iter()).filter(own) {
                all += &format!("\n{} {:?} {:?}", v.id, v.name, v.note);
            }
        }
        disk::sum(all.as_bytes())
    }
    /// Nobody has done anything to it yet.
    pub fn untouched(&self) -> bool {
        self.s.path.is_none() && self.state() == self.s.first
    }
    /// Whether there is more here than in the file.
    pub fn unsaved(&self) -> bool {
        !self.untouched() && self.s.saved.as_ref() != Some(&self.state())
    }

    /// "changed" or "gone" when the file is no longer what was read from it
    /// or written to it. Its length and date are enough for a look now and then,
    /// unless it was written moments ago: a second change can carry the same
    /// date. Be `sure` before anything is written over it.
    pub fn outside(&mut self, sure: bool) -> Option<&'static str> {
        let (path, mark) = (self.s.path.as_ref()?, self.s.mark.as_ref()?);
        let Ok(m) = std::fs::metadata(path) else {
            return Some("gone");
        };
        let g = Mark::glance(&m);
        let fresh = now() < g.modified.saturating_add(3000);
        if !sure && !fresh && (g.len, g.modified) == (mark.len, mark.modified) {
            return None;
        }
        // Only touched, or written again with the same in it.
        let new = Mark::of(path)?;
        if new.sum != mark.sum {
            return Some("changed");
        }
        self.s.mark = Some(new);
        None
    }

    // ---- Versions ----

    pub fn picture(&self, id: &str) -> Option<Vec<u8>> {
        plain(id)
            .then(|| std::fs::read(self.home.join("versions").join(format!("{id}.png"))).ok())?
    }
    pub fn show(&mut self, id: &str, png: &[u8]) -> Result<(), String> {
        let webp = png.starts_with(b"RIFF") && png.get(8..12) == Some(b"WEBP");
        if !png.starts_with(b"\x89PNG") && !webp || png.len() > 2_000_000 {
            return Err("That is not a picture.".into());
        }
        self.versions.change(id, |v| v.picture = true)?;
        disk::write(&self.home.join("versions").join(format!("{id}.png")), png)
    }
    /// The script's versions, or the circuit's, and the one of them on show.
    pub fn line(&mut self, board: bool) -> (&mut Line, &str) {
        if board {
            (&mut self.boards, &self.s.board_at)
        } else {
            (&mut self.versions, &self.s.at)
        }
    }

    /// For the list of work that is in no file.
    fn told(&self) -> Value {
        json!({"id": self.id, "name": self.s.name, "changed": self.s.changed, "dropped": self.s.dropped,
            "path": self.s.path, "lines": self.s.script.lines().count(),
            "picture": self.versions.iter().rev().find(|v| v.picture).map(|v| &v.id)})
    }
}

impl Line {
    fn of_script(home: &Path) -> Line {
        Line::new(home.join("versions"), MOST_VERSIONS, MOST_BYTES)
    }
    fn of_board(home: &Path) -> Line {
        Line::new(home.join("boards"), MOST_BOARDS, MOST_BOARD_BYTES)
    }
    fn new(dir: PathBuf, most: usize, bytes: usize) -> Line {
        Line {
            dir,
            list: Vec::new(),
            most,
            bytes,
        }
    }
    fn read(&mut self) {
        self.list = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .filter_map(|f| json_at::<Version>(&f.path()))
            .filter(|v| plain(&v.id))
            .collect();
        self.sort();
    }
    pub fn sort(&mut self) {
        self.list.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    }
    fn file(&self, id: &str, end: &str) -> PathBuf {
        self.dir.join(format!("{id}.{end}"))
    }
    fn store(&self, v: &Version) -> Result<(), String> {
        let b = serde_json::to_vec(v).map_err(|e| e.to_string())?;
        let _ = std::fs::create_dir_all(&self.dir);
        disk::write(&self.file(&v.id, "json"), &b)
    }
    fn put(&mut self, v: Version) {
        match self.list.iter_mut().find(|o| o.id == v.id) {
            Some(o) => *o = v,
            None => self.list.push(v),
        }
    }

    /// Versions out of a project file, where they still are.
    /// A name or a note given here stays when the file has none.
    pub fn bring(&mut self, mut v: Version, picture: Option<&[u8]>) -> Result<(), String> {
        if let Some(o) = self.list.iter().find(|o| o.id == v.id) {
            for (new, old) in [(&mut v.name, &o.name), (&mut v.note, &o.note)] {
                if new.is_empty() {
                    new.clone_from(old);
                }
            }
        }
        let b = serde_json::to_vec(&v).map_err(|e| e.to_string())?;
        let _ = std::fs::create_dir_all(&self.dir);
        disk::quick(&self.file(&v.id, "json"), &b)?;
        if let Some(p) = picture {
            disk::quick(&self.file(&v.id, "png"), p)?;
        }
        self.put(v);
        Ok(())
    }

    /// Adds a version, or writes over the one of the same id. `at` is the one on show.
    pub fn add(&mut self, v: Version, at: &str) -> Result<(), String> {
        if !plain(&v.id) {
            return Err("That version has no proper name.".into());
        }
        self.store(&v)?;
        self.put(v);
        self.thin(at);
        Ok(())
    }
    pub fn change(&mut self, id: &str, f: impl FnOnce(&mut Version)) -> Result<(), String> {
        let v = self.list.iter_mut().find(|v| v.id == id);
        let v = v.ok_or("That version is gone.")?;
        f(v);
        let v = v.clone();
        self.store(&v)
    }
    /// Takes a version out. Those made from it now come from the one before.
    pub fn lose(&mut self, id: &str, at: &str) -> Result<(), String> {
        if id == at {
            return Err("That version is on show. Go to another one first.".into());
        }
        let i = self.list.iter().position(|v| v.id == id);
        let old = self.list.remove(i.ok_or("That version is gone.")?);
        let mut turned = Vec::new();
        for v in self.list.iter_mut().filter(|v| v.parent == id) {
            v.parent = old.parent.clone();
            turned.push(v.clone());
        }
        // The children first: a crash here leaves one version too many, not a gap.
        turned.iter().try_for_each(|v| self.store(v))?;
        for end in ["json", "png"] {
            let _ = std::fs::remove_file(self.file(id, end));
        }
        Ok(())
    }
    pub fn thin(&mut self, at: &str) {
        loop {
            let own = |v: &&Version| v.name.is_empty() && v.note.is_empty() && v.id != at;
            let free = self.list.iter().filter(own).count();
            let bytes: usize = self.list.iter().map(|v| v.script.len() + 12_000).sum();
            // The newest twenty stay whatever they weigh.
            if free <= 20 || (free <= self.most && bytes <= self.bytes) {
                return;
            }
            let Some(id) = self.list.iter().find(own).map(|v| v.id.clone()) else {
                return;
            };
            if self.lose(&id, at).is_err() {
                return;
            }
        }
    }
}

pub fn is_project(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("tessel"))
}

/// Every folder of work in `root`.
fn ids(root: &Path) -> Vec<String> {
    let l = std::fs::read_dir(root).into_iter().flatten().flatten();
    l.filter(|f| f.path().is_dir())
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|n| plain(n))
        .collect()
}

/// The work a file belongs to, by a look at each session.
pub fn of_file(root: &Path, path: &Path) -> Option<String> {
    let mut l: Vec<(u64, String)> = ids(root)
        .into_iter()
        .filter_map(|id| {
            let s: Session = json_at(&root.join(&id).join("session.json"))?;
            (s.path.as_deref() == Some(path) && s.dropped == 0).then_some((s.changed, id))
        })
        .collect();
    l.sort();
    l.pop().map(|l| l.1)
}

/// Work with changes that are in no file, the newest first, but for the one
/// that is open here. What another Tessel has open is its own business.
pub fn unsaved(root: &Path, here: &str) -> Vec<Value> {
    let mut l: Vec<(u64, Value)> = ids(root)
        .into_iter()
        .filter(|id| id != here)
        .filter_map(|id| Work::open(root, &id).ok().flatten())
        .filter(Work::unsaved)
        .map(|w| (w.s.changed, w.told()))
        .collect();
    l.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    l.into_iter().map(|l| l.1).collect()
}

/// Lets go of folders nobody can miss: deleted a while ago, or saved in a file
/// that is still there and not used for long. Unsaved work is never touched.
pub fn tidy(root: &Path, here: &str) {
    for id in ids(root).into_iter().filter(|id| id != here) {
        let Ok(Some(w)) = Work::take(root, &id, disk::hold) else {
            continue;
        };
        let age = now().saturating_sub(w.s.changed.max(w.s.opened));
        let there = w.s.path.as_ref().is_some_and(|p| p.exists());
        let gone = w.s.dropped > 0 && now().saturating_sub(w.s.dropped) > TRASH;
        // A script file has no room for a circuit: this folder is all there is of it.
        let only = w.is_script() && !w.board.is_empty();
        if gone || w.untouched() || (there && age > IDLE && !w.unsaved() && !only) {
            drop_home(w);
        }
    }
}
pub fn drop_home(w: Work) {
    let home = w.home.clone();
    // While it is still held, so nobody can open it in between. Windows only
    // lets go of it afterwards.
    let _ = std::fs::remove_dir_all(&home);
    drop(w);
    let _ = std::fs::remove_dir_all(home);
}
