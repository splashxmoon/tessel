//! The conversations with the agent, one file each. Starting a new one never
//! loses an old one, and a deleted one waits in a trash folder for a while.
use crate::agent::{Level, Who};
use crate::api::{now_ms, write};
use crate::attach::Attachment;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// How long a deleted chat can be brought back.
const TRASH_MS: u64 = 30 * 24 * 3600 * 1000;

/// A model an agent made for the person to take or leave.
#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Offer {
    /// Never the same twice, so that the window knows a new one.
    pub rev: u64,
    /// The script it started from, and what it made of it.
    pub base: String,
    pub script: String,
    /// Which document that was, by the window's own mark, and its name.
    pub doc: String,
    pub name: String,
    pub level: Level,
    /// "open", "kept" or "dropped".
    pub state: String,
    /// Single changes the person does not want.
    pub skip: Vec<String>,
    /// The first line of what was asked for.
    pub asked: String,
    /// The agent finished. If not, this is the last version that built.
    pub whole: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    pub id: String,
    /// Empty until the person names it: the first message does until then.
    pub title: String,
    pub created: u64,
    pub used: u64,
    /// When it was deleted, or 0.
    pub deleted: u64,
    /// What the person sees, with the attachments each message came with.
    pub items: Vec<Value>,
    /// What the agent is told of it.
    pub talk: Vec<(Who, String)>,
    /// The model when this chat was last used.
    pub script: String,
    /// The agent's last suggestion here, until the next one.
    pub offer: Option<Offer>,
    /// The same for a circuit: its scripts are designs, as JSON.
    pub circuit: Option<Offer>,
}
impl Talk {
    fn offered(&mut self, board: bool) -> &mut Option<Offer> {
        if board {
            &mut self.circuit
        } else {
            &mut self.offer
        }
    }
}

impl Talk {
    fn new() -> Talk {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let now = now_ms();
        Talk {
            id: format!("{now:x}-{}", COUNT.fetch_add(1, Ordering::Relaxed)),
            created: now,
            used: now,
            ..Talk::default()
        }
    }

    pub fn name(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        let Some(first) = self.items.iter().find(|i| i["who"] == "You") else {
            return "New chat".into();
        };
        let text = first["text"].as_str().unwrap_or("");
        let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        let name = short(line, 60);
        if name.is_empty() {
            "New chat".into()
        } else {
            name
        }
    }

    /// The files sent with its messages, oldest first.
    pub fn files(&self) -> Vec<Attachment> {
        self.items
            .iter()
            .filter_map(|i| serde_json::from_value::<Vec<Attachment>>(i["files"].clone()).ok())
            .flatten()
            .collect()
    }

    /// A step cut short must not keep spinning.
    pub fn settle(&mut self) {
        for i in self.items.iter_mut().filter(|i| i["state"] == "running") {
            i["state"] = json!("error");
            i["error"] = json!("Stopped before it finished.");
        }
    }
}

/// One line of at most `most` characters, cut between words.
fn short(s: &str, most: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= most {
        return s;
    }
    let cut: String = s.chars().take(most).collect();
    let end = cut.rfind(' ').filter(|e| *e > cut.len() / 2);
    format!("{}…", cut[..end.unwrap_or(cut.len())].trim_end())
}

/// What the list needs to know of a chat without opening it.
struct Head {
    id: String,
    title: String,
    created: u64,
    used: u64,
    deleted: u64,
    preview: String,
    /// All that was said, for searching.
    words: String,
    files: Vec<String>,
    model: bool,
    /// An answer came in while the person was elsewhere.
    news: bool,
}

impl Head {
    fn of(t: &Talk) -> Head {
        let last = t.items.iter().rev().find_map(|i| i["text"].as_str());
        let said: Vec<&str> = t.talk.iter().map(|(_, s)| s.as_str()).collect();
        Head {
            id: t.id.clone(),
            title: t.name(),
            created: t.created,
            used: t.used,
            deleted: t.deleted,
            preview: short(&last.unwrap_or("").replace(['*', '`', '#'], ""), 120),
            words: said.join(" "),
            files: t.files().into_iter().map(|f| f.id).collect(),
            model: !t.script.trim().is_empty(),
            news: false,
        }
    }

    /// The line to show under its title, if it matches: every word must be
    /// somewhere in it.
    fn matches(&self, ask: &str) -> Option<String> {
        let (title, said) = (self.title.to_lowercase(), self.words.to_lowercase());
        let words: Vec<&str> = ask.split_whitespace().collect();
        if !words.iter().all(|w| title.contains(w) || said.contains(w)) {
            return None;
        }
        let Some(at) = (words.iter())
            .find(|w| !title.contains(**w))
            .and_then(|w| said.find(w))
        else {
            return Some(self.preview.clone());
        };
        let before = said[..at].chars().count();
        let from = before.saturating_sub(24);
        let near: String = self.words.chars().skip(from).take(130).collect();
        if from == 0 {
            return Some(short(&near, 120));
        }
        // Begin with a whole word.
        let near = near.split_once(' ').map_or(near.as_str(), |(_, rest)| rest);
        Some(format!("…{}", short(near, 120)))
    }

    fn json(&self) -> Value {
        json!({"id": self.id, "title": self.title, "created": self.created, "used": self.used,
               "deleted": self.deleted, "preview": self.preview, "model": self.model, "news": self.news})
    }
}

/// What the person did with a suggestion; only what is given changes.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Settled {
    pub state: Option<String>,
    pub skip: Option<Vec<String>>,
    /// The model the chat has now.
    pub script: Option<String>,
    /// In words, for the chat and for the agent.
    pub note: Option<String>,
}

/// Every chat: the one on show, and the one an agent works in, which may be
/// another.
#[derive(Default)]
pub struct Chats {
    dir: PathBuf,
    heads: Vec<Head>,
    here: Talk,
    /// The chat at work, while the person reads another.
    away: Option<Talk>,
    busy: bool,
    /// The new chat nobody has written in yet. It is not on the disk.
    blank: String,
    /// Files that could not be read. They are left alone.
    broken: usize,
}

fn load(path: &Path) -> Option<Talk> {
    let mut t: Talk = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    t.settle();
    (path.file_stem()? == t.id.as_str()).then_some(t)
}

impl Chats {
    /// Read what is there, and tidy up: `home` is the app's own folder.
    pub fn start(home: &Path) -> Chats {
        let mut c = Chats {
            dir: home.join("chats"),
            ..Chats::default()
        };
        let _ = std::fs::create_dir_all(c.trash());
        if c.bring_old(&home.join("chat.json")).is_none() {
            c.broken += 1;
        }
        for (dir, gone) in [(c.dir.clone(), false), (c.trash(), true)] {
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = f.path();
                if p.extension().is_none_or(|e| e != "json") {
                    continue;
                }
                match load(&p) {
                    // A move that was cut short leaves two: the live one counts.
                    Some(t) if gone && c.heads.iter().any(|h| h.id == t.id) => {
                        let _ = std::fs::remove_file(&p);
                    }
                    Some(t) if gone && now_ms().saturating_sub(t.deleted) > TRASH_MS => {
                        let _ = std::fs::remove_file(&p);
                    }
                    Some(t) => c.heads.push(Head::of(&t)),
                    None => c.broken += 1,
                }
            }
        }
        // Files no chat uses can go, unless a chat we cannot read may want them.
        if c.broken == 0 {
            let all = std::fs::read_dir(home.join("attachments"));
            for f in all.into_iter().flatten().flatten() {
                let used = |h: &Head| h.files.iter().any(|id| **id == *f.file_name());
                if !c.heads.iter().any(used) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        }
        // Go on where the person left off.
        let last = std::fs::read_to_string(c.dir.join("open.txt")).ok();
        let last = last.or_else(|| {
            let live = c.heads.iter().filter(|h| h.deleted == 0);
            live.max_by_key(|h| h.used).map(|h| h.id.clone())
        });
        c.here = last.and_then(|id| c.read(&id).ok()).unwrap_or_default();
        if c.here.id.is_empty() {
            c.here = c.empty();
        }
        c
    }

    /// The one chat there used to be. None when it is there but cannot be moved.
    fn bring_old(&self, old: &Path) -> Option<()> {
        if !old.exists() {
            return Some(());
        }
        let (items, talk): (Vec<Value>, Vec<(Who, String)>) =
            serde_json::from_slice(&std::fs::read(old).ok()?).ok()?;
        if !items.is_empty() || !talk.is_empty() {
            let when = std::fs::metadata(old).and_then(|m| m.modified()).ok()?;
            let when = when.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
            // Always the same name, so a second try cannot make a second copy.
            let id = format!("{when:x}-old");
            let to = self.file(&id);
            if !to.exists() && !self.trash().join(format!("{id}.json")).exists() {
                let began = items.iter().filter_map(|i| i["at"].as_u64()).min();
                let model = old.with_file_name("session.rhai");
                let t = Talk {
                    id,
                    created: began.unwrap_or(when),
                    used: when,
                    items,
                    talk,
                    script: std::fs::read_to_string(model).unwrap_or_default(),
                    ..Talk::default()
                };
                write(&to, &serde_json::to_vec(&t).ok()?).ok()?;
                load(&to)?;
            }
        }
        std::fs::remove_file(old).ok()
    }

    fn trash(&self) -> PathBuf {
        self.dir.join("trash")
    }
    /// Only for names that came from here: see `head`.
    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }
    fn head(&mut self, id: &str, deleted: bool) -> Result<&mut Head, String> {
        (self.heads.iter_mut())
            .find(|h| h.id == id && (h.deleted > 0) == deleted)
            .ok_or("That chat is gone.".into())
    }
    fn read(&mut self, id: &str) -> Result<Talk, String> {
        self.head(id, false)?;
        load(&self.file(id)).ok_or("That chat could not be read.".into())
    }
    fn empty(&mut self) -> Talk {
        let mut t = Talk::new();
        if !self.blank.is_empty() {
            t.id = self.blank.clone();
        }
        self.blank = t.id.clone();
        t
    }

    fn store(&mut self, t: &Talk) -> Result<(), String> {
        let data = serde_json::to_vec(t).map_err(|e| e.to_string())?;
        let to = if t.deleted > 0 {
            self.trash().join(format!("{}.json", t.id))
        } else {
            self.file(&t.id)
        };
        write(&to, &data)?;
        if self.blank == t.id {
            self.blank.clear();
        }
        let mut head = Head::of(t);
        match self.heads.iter_mut().find(|h| h.id == t.id) {
            Some(h) => {
                head.news = h.news;
                *h = head;
            }
            None => self.heads.push(head),
        }
        Ok(())
    }

    /// The chat on show.
    pub fn here(&self) -> &Talk {
        &self.here
    }
    /// The chat an agent works in, or the one on show when none does.
    pub fn work(&mut self) -> &mut Talk {
        self.away.as_mut().unwrap_or(&mut self.here)
    }
    /// Keep the chat at work, as used just now.
    pub fn keep(&mut self) -> Result<(), String> {
        let t = self.work();
        t.used = now_ms();
        let t = t.clone();
        self.store(&t)
    }

    /// An agent starts in this chat, on show or not.
    pub fn begin(&mut self, id: &str) -> Result<(), String> {
        self.away = if id.is_empty() || id == self.here.id {
            None
        } else if id == self.blank {
            Some(self.empty())
        } else {
            Some(self.read(id)?)
        };
        self.busy = true;
        Ok(())
    }
    /// It is done: its answer stays in its own chat.
    pub fn end(&mut self) {
        self.work().settle();
        let _ = self.keep();
        self.busy = false;
        if let Some(t) = self.away.take()
            && let Ok(h) = self.head(&t.id, false)
        {
            h.news = true;
        }
    }

    fn turn_to(&mut self, next: Talk, working: bool) {
        let old = std::mem::replace(&mut self.here, next);
        if working {
            self.away = Some(old);
        }
        let _ = write(&self.dir.join("open.txt"), self.here.id.as_bytes());
    }
    pub fn open(&mut self, id: &str) -> Result<(), String> {
        if id != self.here.id {
            let working = self.busy && self.away.is_none();
            let next = match self.away.take_if(|t| t.id == id) {
                Some(t) => t,
                None if !id.is_empty() && id == self.blank => self.empty(),
                None => self.read(id)?,
            };
            self.turn_to(next, working);
        }
        if let Ok(h) = self.head(id, false) {
            h.news = false;
        }
        Ok(())
    }
    pub fn fresh(&mut self) {
        if self.here.id != self.blank {
            let working = self.busy && self.away.is_none();
            let next = self.empty();
            self.turn_to(next, working);
        }
    }

    /// An empty title goes back to the one from the first message.
    pub fn rename(&mut self, id: &str, title: &str) -> Result<(), String> {
        self.head(id, false)?;
        let title = short(title, 80);
        let held = if self.here.id == id {
            Some(&mut self.here)
        } else {
            self.away.as_mut().filter(|t| t.id == id)
        };
        let t = if let Some(t) = held {
            t.title = title;
            t.clone()
        } else {
            let mut t = self.read(id)?;
            t.title = title;
            t
        };
        self.store(&t)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        if self.busy && self.work().id == id {
            return Err("The agent is working in that chat. Stop it first.".into());
        }
        let mut t = self.read(id)?;
        t.deleted = now_ms();
        self.store(&t)?;
        let _ = std::fs::remove_file(self.file(id));
        if self.here.id == id {
            let next = self.empty();
            self.turn_to(next, false);
        }
        Ok(())
    }
    pub fn restore(&mut self, id: &str) -> Result<(), String> {
        self.head(id, true)?;
        let old = self.trash().join(format!("{id}.json"));
        let mut t = load(&old).ok_or("That chat could not be read.")?;
        t.deleted = 0;
        self.store(&t)?;
        let _ = std::fs::remove_file(old);
        Ok(())
    }

    /// The model as it was when that chat was last used.
    pub fn model(&mut self, id: &str) -> Result<String, String> {
        for t in [Some(&self.here), self.away.as_ref()].into_iter().flatten() {
            if t.id == id {
                return Ok(t.script.clone());
            }
        }
        self.read(id).map(|t| t.script)
    }

    /// Something done to a chat, wherever it is kept just now.
    fn change<T>(&mut self, id: &str, f: impl FnOnce(&mut Talk) -> T) -> Result<T, String> {
        let held = if self.here.id == id {
            Some(&mut self.here)
        } else {
            self.away.as_mut().filter(|t| t.id == id)
        };
        let (r, t) = if let Some(t) = held {
            (f(t), t.clone())
        } else {
            let mut t = self.read(id)?;
            (f(&mut t), t)
        };
        self.store(&t)?;
        Ok(r)
    }
    /// The agent's last suggestion in a chat: a model, or a circuit.
    pub fn offer(&mut self, id: &str, board: bool) -> Result<Option<Offer>, String> {
        let of = |t: &Talk| if board { &t.circuit } else { &t.offer }.clone();
        for t in [Some(&self.here), self.away.as_ref()].into_iter().flatten() {
            if t.id == id {
                return Ok(of(t));
            }
        }
        self.read(id).map(|t| of(&t))
    }
    /// What became of a suggestion. False when a newer one took its place,
    /// which this then says nothing about.
    pub fn settle_offer(
        &mut self,
        id: &str,
        rev: u64,
        done: &Settled,
        board: bool,
    ) -> Result<bool, String> {
        if self.offer(id, board)?.is_none_or(|o| o.rev != rev) {
            return Ok(false);
        }
        self.change(id, |t| {
            if let Some(o) = t.offered(board) {
                if let Some(s) = &done.state {
                    o.state.clone_from(s);
                }
                if let Some(l) = &done.skip {
                    o.skip.clone_from(l);
                }
            }
            if let Some(s) = done.script.as_ref().filter(|_| !board) {
                t.script.clone_from(s);
            }
            // The agent hears of it with the next message.
            if let Some(n) = done.note.as_ref().filter(|n| !n.trim().is_empty()) {
                t.items.push(json!({"kind": "note", "text": n}));
                t.talk.push((Who::You, format!("({n})")));
            }
        })?;
        Ok(true)
    }

    /// Newest first; only those that match, when something is asked for.
    pub fn list(&self, ask: &str) -> Value {
        let ask = ask.trim().to_lowercase();
        let mut all: Vec<(&Head, Value)> = (self.heads.iter())
            .filter_map(|h| {
                let mut v = h.json();
                if !ask.is_empty() {
                    v["preview"] = json!(h.matches(&ask)?);
                }
                Some((h, v))
            })
            .collect();
        all.sort_by_key(|(h, _)| std::cmp::Reverse(h.used.max(h.deleted)));
        let (gone, live): (Vec<_>, Vec<_>) = all.into_iter().partition(|(h, _)| h.deleted > 0);
        let only = |l: Vec<(&Head, Value)>| l.into_iter().map(|(_, v)| v).collect::<Vec<_>>();
        json!({"chats": only(live), "deleted": only(gone), "broken": self.broken,
               "total": self.heads.iter().filter(|h| h.deleted == 0).count()})
    }

    /// Where the agent is, when it is somewhere.
    pub fn working(&self) -> Option<Value> {
        let t = self.away.as_ref().unwrap_or(&self.here);
        self.busy.then(|| json!({"id": t.id, "title": t.name()}))
    }
    /// A chat with an answer the person has not seen.
    pub fn news(&self) -> Option<Value> {
        let h = self.heads.iter().find(|h| h.news && h.deleted == 0)?;
        Some(json!({"id": h.id, "title": h.title}))
    }
}
